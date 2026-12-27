//! In-process provider lifecycle and scoped handles, not a provider host.
//! Controller methods are for the trusted embedding, not app-facing endpoints.

use crate::bootstrap::{
    AppVerifier, ApplicationClients, BootstrapError, Manifest, PlanState, Selection, VerifiedApp,
};
use crate::contracts::{
    AppResourceId, CapabilityId, ClientId, OperationId, ProviderId, TenantId, Version,
};
use crate::registry::{Catalogues, prefer_provider};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::num::NonZeroU64;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderState {
    Registered,
    Enabled,
    Draining,
    Disabled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingError {
    Client(BootstrapError),
    AuthorityUnavailable,
    Denied,
    Unqualified,
    Stale,
    InvalidTransition,
}

/// An app-owned resource coordinate, resolved by the trusted authority.
/// It is not a path, host, remote lease or proof of entitlement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResourceScope {
    pub id: AppResourceId,
    pub generation: NonZeroU64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scope {
    pub tenant: TenantId,
    pub client: ClientId,
    pub capability: CapabilityId,
    pub provider: ProviderId,
    pub contract: Version,
    pub operation: OperationId,
    pub provider_generation: NonZeroU64,
    pub resource: Option<ResourceScope>,
}

/// An embedding supplies canonical authorization for the exact scope.
/// An absent adapter or deny decision must never turn into a binding.
pub trait OperationAuthority {
    fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError>;

    /// Confirm the exact resource and generation in this fully scoped
    /// request. An app-wide grant cannot substitute for this authorization.
    fn resource_grant_revision(&self, _scope: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }
}

fn scoped_grant(
    authority: &dyn OperationAuthority,
    scope: &Scope,
) -> Result<NonZeroU64, BindingError> {
    if scope.resource.is_some() {
        authority.resource_grant_revision(scope)
    } else {
        authority.grant_revision(scope)
    }
}

pub struct AppContext<'a> {
    pub manifest: &'a Manifest,
    pub evidence: &'a [u8],
    pub verifier: Option<&'a dyn AppVerifier>,
}

pub struct BindRequest<'a> {
    pub capability: &'a CapabilityId,
    pub operation: &'a OperationId,
}

/// Diagnostic coverage only. It does not start providers, mint authority,
/// or mark an app ready for production.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BindingCoverage {
    pub plan_state: PlanState,
    pub missing_required: BTreeSet<(CapabilityId, OperationId)>,
    pub missing_optional: BTreeSet<(CapabilityId, OperationId)>,
}

pub struct Binding {
    scope: Scope,
    grant_revision: NonZeroU64,
    client_revision: NonZeroU64,
    manager: Arc<()>,
}

struct Provider {
    state: ProviderState,
    generation: NonZeroU64,
    qualified: bool,
    healthy: bool,
    operations: BTreeSet<OperationId>,
}

#[derive(Default)]
pub struct BindingManager {
    providers: BTreeMap<(TenantId, ProviderId), Provider>,
    resource_required: BTreeSet<(TenantId, CapabilityId, OperationId)>,
    identity: Arc<()>,
}

impl BindingManager {
    /// Read-only registration check for trusted adapters performing a
    /// preflight before inserting a versioned provider projection.
    pub fn contains_provider(&self, tenant: &TenantId, provider: &ProviderId) -> bool {
        self.providers
            .contains_key(&(tenant.clone(), provider.clone()))
    }

    /// Trusted configuration, not app metadata. This is monotonic for
    /// this manager: previously issued app-wide handles stop working.
    pub fn require_resource(
        &mut self,
        tenant: &TenantId,
        capability: &CapabilityId,
        operation: &OperationId,
    ) -> Result<(), BindingError> {
        self.require_resources(
            tenant,
            &[BindRequest {
                capability,
                operation,
            }],
        )
    }

    /// Install a complete tenant policy group or leave the existing policy
    /// unchanged. The trusted embedding must not expose app access until
    /// all configured operations have been accepted.
    pub fn require_resources(
        &mut self,
        tenant: &TenantId,
        requests: &[BindRequest<'_>],
    ) -> Result<(), BindingError> {
        const MAX_REQUESTS: usize = 32;
        const MAX_RESOURCE_RULES: usize = 4096;
        if requests.is_empty() || requests.len() > MAX_REQUESTS {
            return Err(BindingError::InvalidTransition);
        }

        let mut entries = BTreeSet::new();
        for request in requests {
            if !entries.insert((
                tenant.clone(),
                request.capability.clone(),
                request.operation.clone(),
            )) {
                return Err(BindingError::InvalidTransition);
            }
        }

        let additions = entries.difference(&self.resource_required).count();
        if self.resource_required.len() + additions > MAX_RESOURCE_RULES {
            return Err(BindingError::InvalidTransition);
        }
        self.resource_required.extend(entries);
        Ok(())
    }

    fn resource_is_required(
        &self,
        tenant: &TenantId,
        capability: &CapabilityId,
        operation: &OperationId,
    ) -> bool {
        self.resource_required
            .contains(&(tenant.clone(), capability.clone(), operation.clone()))
    }

    pub fn register(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        operations: BTreeSet<OperationId>,
    ) -> Result<(), BindingError> {
        if operations.is_empty() || operations.len() > 128 {
            return Err(BindingError::InvalidTransition);
        }
        match self.providers.entry((tenant.clone(), provider.clone())) {
            Entry::Occupied(_) => Err(BindingError::InvalidTransition),
            Entry::Vacant(slot) => {
                slot.insert(Provider {
                    state: ProviderState::Registered,
                    generation: NonZeroU64::MIN,
                    qualified: false,
                    healthy: false,
                    operations,
                });
                Ok(())
            }
        }
    }

    fn get_mut(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected: NonZeroU64,
    ) -> Result<&mut Provider, BindingError> {
        let p = self
            .providers
            .get_mut(&(tenant.clone(), provider.clone()))
            .ok_or(BindingError::Denied)?;
        if p.generation == expected {
            Ok(p)
        } else {
            Err(BindingError::Stale)
        }
    }

    /// A transient health loss can recover in place while qualification
    /// remains valid. Once an enabled generation loses qualification it
    /// must be disabled and freshly enabled before serving again.
    pub fn observe(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected: NonZeroU64,
        healthy: bool,
        qualified: bool,
    ) -> Result<(), BindingError> {
        let p = self.get_mut(tenant, provider, expected)?;
        if p.state == ProviderState::Enabled && !p.qualified && qualified {
            return Err(BindingError::InvalidTransition);
        }
        p.healthy = healthy;
        p.qualified = qualified;
        Ok(())
    }

    /// The trusted runtime uses this boundary when a qualification
    /// observation should fence the current enabled generation immediately.
    pub(crate) fn observe_or_fence(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected: NonZeroU64,
        healthy: bool,
        qualified: bool,
    ) -> Result<Option<NonZeroU64>, BindingError> {
        let serving_or_draining = matches!(
            self.get_mut(tenant, provider, expected)?.state,
            ProviderState::Enabled | ProviderState::Draining
        );
        if serving_or_draining && !qualified {
            return self
                .transition(tenant, provider, expected, ProviderState::Disabled)
                .map(Some);
        }
        self.observe(tenant, provider, expected, healthy, qualified)?;
        Ok(None)
    }

    pub fn transition(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected: NonZeroU64,
        next: ProviderState,
    ) -> Result<NonZeroU64, BindingError> {
        let p = self.get_mut(tenant, provider, expected)?;
        let allowed = matches!(
            (p.state, next),
            (
                ProviderState::Registered | ProviderState::Disabled,
                ProviderState::Enabled
            ) | (
                ProviderState::Enabled,
                ProviderState::Draining | ProviderState::Disabled
            ) | (ProviderState::Draining, ProviderState::Disabled)
        );
        if !allowed {
            return Err(BindingError::InvalidTransition);
        }
        if next == ProviderState::Enabled && !(p.healthy && p.qualified) {
            return Err(BindingError::Unqualified);
        }
        p.generation = p
            .generation
            .get()
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(BindingError::Stale)?;
        p.state = next;
        if next == ProviderState::Disabled {
            p.healthy = false;
            p.qualified = false;
        }
        Ok(p.generation)
    }

    /// Replace the disabled installation's operation set. The replacement
    /// starts unqualified and must receive fresh health evidence.
    pub fn replace_disabled(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected: NonZeroU64,
        operations: BTreeSet<OperationId>,
    ) -> Result<NonZeroU64, BindingError> {
        let p = self.get_mut(tenant, provider, expected)?;
        if p.state != ProviderState::Disabled || operations.is_empty() || operations.len() > 128 {
            return Err(BindingError::InvalidTransition);
        }
        let generation = expected
            .get()
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(BindingError::Stale)?;
        *p = Provider {
            state: ProviderState::Registered,
            generation,
            qualified: false,
            healthy: false,
            operations,
        };
        Ok(generation)
    }

    fn enabled(&self, scope: &Scope) -> Result<(), BindingError> {
        let p = self
            .providers
            .get(&(scope.tenant.clone(), scope.provider.clone()))
            .ok_or(BindingError::Denied)?;
        if p.generation != scope.provider_generation {
            return Err(BindingError::Stale);
        }
        if p.state != ProviderState::Enabled || !p.operations.contains(&scope.operation) {
            return Err(BindingError::Denied);
        }
        if !(p.qualified && p.healthy) {
            return Err(BindingError::Unqualified);
        }
        Ok(())
    }

    fn require_live_dependencies(
        &self,
        catalogues: &Catalogues,
        actor: &VerifiedApp,
        manifest: &Manifest,
        capability: &CapabilityId,
    ) -> Result<(), BindingError> {
        let requirement = manifest
            .requirements
            .iter()
            .find(|r| &r.capability == capability)
            .ok_or(BindingError::Denied)?;
        let scoped = Manifest {
            client: manifest.client.clone(),
            requirements: vec![requirement.clone()],
        };
        let plan = ApplicationClients::plan_verified(catalogues, actor, &scoped);
        if !matches!(
            plan.selections.get(capability),
            Some(Selection::Candidate { .. })
        ) {
            return Err(BindingError::Unqualified);
        }
        for dependency in plan.startup_order.iter().filter(|id| *id != capability) {
            let available = catalogues
                .providers_for(&actor.tenant, dependency)
                .any(|candidate| {
                    self.providers
                        .get(&(actor.tenant.clone(), candidate.descriptor.id.clone()))
                        .is_some_and(|p| {
                            p.state == ProviderState::Enabled && p.healthy && p.qualified
                        })
                });
            if !available {
                return Err(BindingError::Unqualified);
            }
        }
        Ok(())
    }

    pub fn bind(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        request: BindRequest<'_>,
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<Binding, BindingError> {
        self.bind_exact(apps, catalogues, app, request, None, authority)
    }

    pub fn bind_resource(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        request: BindRequest<'_>,
        resource: ResourceScope,
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<Binding, BindingError> {
        self.bind_exact(apps, catalogues, app, request, Some(resource), authority)
    }

    fn bind_exact(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        request: BindRequest<'_>,
        resource: Option<ResourceScope>,
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<Binding, BindingError> {
        let authority = authority.ok_or(BindingError::AuthorityUnavailable)?;
        let actor = apps
            .current_app(catalogues, app.verifier, app.evidence, app.manifest)
            .map_err(BindingError::Client)?;
        if !app.manifest.requirements.iter().any(|r| {
            &r.capability == request.capability && r.operations.contains(request.operation)
        }) {
            return Err(BindingError::Denied);
        }
        if self.resource_is_required(&actor.tenant, request.capability, request.operation)
            != resource.is_some()
        {
            return Err(BindingError::Denied);
        }
        let plan = ApplicationClients::plan_verified(catalogues, &actor, app.manifest);
        let (crate::bootstrap::PlanState::NeedsBindings | crate::bootstrap::PlanState::Degraded) =
            plan.state
        else {
            return Err(BindingError::Denied);
        };
        let Some(Selection::Candidate { contract, .. }) = plan.selections.get(request.capability)
        else {
            return Err(BindingError::Denied);
        };
        self.require_live_dependencies(catalogues, &actor, app.manifest, request.capability)?;
        let record = catalogues
            .client(&actor.tenant, &actor.client)
            .ok_or(BindingError::Denied)?;
        let (provider, generation) = catalogues
            .providers_for(&actor.tenant, request.capability)
            .filter_map(|candidate| {
                let descriptor = &candidate.descriptor;
                let live = self
                    .providers
                    .get(&(actor.tenant.clone(), descriptor.id.clone()))?;
                (live.state == ProviderState::Enabled
                    && live.healthy
                    && live.qualified
                    && live.operations.contains(request.operation))
                .then_some((descriptor, live.generation))
            })
            .max_by(|(a, _), (b, _)| prefer_provider(a, b))
            .map(|(descriptor, generation)| (descriptor.id.clone(), generation))
            .ok_or(BindingError::Denied)?;
        let scope = Scope {
            tenant: actor.tenant.clone(),
            client: actor.client.clone(),
            capability: request.capability.clone(),
            provider,
            contract: *contract,
            operation: request.operation.clone(),
            provider_generation: generation,
            resource,
        };
        self.enabled(&scope)?;
        // An explicit policy denial for this exact eligible provider never
        // causes an unrequested fallback to another implementation.
        let grant_revision = scoped_grant(authority, &scope)?;
        // A slow or separate grant store cannot validate an earlier installed
        // app record on behalf of the install authority.
        apps.recheck_installed(catalogues, app.verifier, &actor, app.manifest)
            .map_err(BindingError::Client)?;
        Ok(Binding {
            scope,
            grant_revision,
            client_revision: record.revision,
            manager: Arc::clone(&self.identity),
        })
    }

    pub fn revalidate(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        binding: &Binding,
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<(), BindingError> {
        self.revalidate_exact(apps, catalogues, app, binding, None, authority)
    }

    /// Check against the adapter's actual resource on every use.
    /// This does not execute an operation or qualify a provider.
    pub fn revalidate_resource(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        binding: &Binding,
        resource: &ResourceScope,
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<(), BindingError> {
        self.revalidate_exact(apps, catalogues, app, binding, Some(resource), authority)
    }

    fn revalidate_exact(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        binding: &Binding,
        resource: Option<&ResourceScope>,
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<(), BindingError> {
        if binding.scope.resource.as_ref() != resource {
            return Err(BindingError::Denied);
        }
        let authority = authority.ok_or(BindingError::AuthorityUnavailable)?;
        let actor = apps
            .current_app(catalogues, app.verifier, app.evidence, app.manifest)
            .map_err(BindingError::Client)?;
        self.revalidate_for_actor(catalogues, &actor, app.manifest, binding, authority)?;
        apps.recheck_installed(catalogues, app.verifier, &actor, app.manifest)
            .map_err(BindingError::Client)
    }

    fn revalidate_for_actor(
        &self,
        catalogues: &Catalogues,
        actor: &VerifiedApp,
        manifest: &Manifest,
        binding: &Binding,
        authority: &dyn OperationAuthority,
    ) -> Result<(), BindingError> {
        if !Arc::ptr_eq(&binding.manager, &self.identity) {
            return Err(BindingError::Stale);
        }
        let scope = &binding.scope;
        if actor.tenant != scope.tenant
            || actor.client != scope.client
            || self.resource_is_required(&scope.tenant, &scope.capability, &scope.operation)
                != scope.resource.is_some()
        {
            return Err(BindingError::Denied);
        }
        let record = catalogues
            .client(&actor.tenant, &actor.client)
            .ok_or(BindingError::Denied)?;
        if record.revision != binding.client_revision {
            return Err(BindingError::Stale);
        }
        self.enabled(scope)?;
        self.require_live_dependencies(catalogues, actor, manifest, &scope.capability)?;
        if scoped_grant(authority, scope)? == binding.grant_revision {
            Ok(())
        } else {
            Err(BindingError::Stale)
        }
    }
    /// Compare the exact verified manifest's operations with currently valid
    /// handles. Supplying a foreign, stale, duplicated, or undeclared handle
    /// fails the check instead of silently treating it as coverage.
    pub fn coverage(
        &self,
        apps: &ApplicationClients,
        catalogues: &Catalogues,
        app: AppContext<'_>,
        bindings: &[&Binding],
        authority: Option<&dyn OperationAuthority>,
    ) -> Result<BindingCoverage, BindingError> {
        const MAX_BINDINGS: usize = 64 * 32;
        let authority = authority.ok_or(BindingError::AuthorityUnavailable)?;
        if bindings.len() > MAX_BINDINGS {
            return Err(BindingError::Denied);
        }
        let actor = apps
            .current_app(catalogues, app.verifier, app.evidence, app.manifest)
            .map_err(BindingError::Client)?;
        let plan = ApplicationClients::plan_verified(catalogues, &actor, app.manifest);
        let mut report = BindingCoverage {
            plan_state: plan.state,
            missing_required: BTreeSet::new(),
            missing_optional: BTreeSet::new(),
        };
        for requirement in &app.manifest.requirements {
            let target = if requirement.required {
                &mut report.missing_required
            } else {
                &mut report.missing_optional
            };
            for op in &requirement.operations {
                target.insert((requirement.capability.clone(), op.clone()));
            }
        }
        for binding in bindings {
            // Manifest-wide coverage cannot be proven with one resource.
            if binding.scope.resource.is_some() {
                return Err(BindingError::Denied);
            }
            self.revalidate_for_actor(catalogues, &actor, app.manifest, binding, authority)?;
            let item = (
                binding.scope.capability.clone(),
                binding.scope.operation.clone(),
            );
            if !report.missing_required.remove(&item) && !report.missing_optional.remove(&item) {
                return Err(BindingError::Denied);
            }
        }
        if !bindings.is_empty() {
            apps.recheck_installed(catalogues, app.verifier, &actor, app.manifest)
                .map_err(BindingError::Client)?;
        }
        Ok(report)
    }
}

impl Binding {
    pub(crate) fn client_revision(&self) -> NonZeroU64 {
        self.client_revision
    }

    pub(crate) fn scope(&self) -> &Scope {
        &self.scope
    }
}

#[cfg(test)]
mod resource_policy_tests {
    use super::{BindRequest, BindingError, BindingManager, CapabilityId, OperationId, TenantId};

    #[test]
    fn resource_policy_groups_are_atomic_at_capacity_and_tenant_scoped() {
        let first = TenantId::new("fixture.first").unwrap();
        let second = TenantId::new("fixture.second").unwrap();
        let capability = CapabilityId::new("fixture.resource").unwrap();
        let read = OperationId::new("read").unwrap();
        let list = OperationId::new("list").unwrap();
        let request = |operation| BindRequest {
            capability: &capability,
            operation,
        };
        let mut manager = BindingManager::default();

        assert_eq!(
            manager.require_resources(&first, &[request(&read), request(&read)]),
            Err(BindingError::InvalidTransition)
        );
        assert_eq!(
            manager.require_resources(&first, &[]),
            Err(BindingError::InvalidTransition)
        );
        let oversized_operations: Vec<_> = (0..33)
            .map(|i| OperationId::new(&format!("unique-{i}")).unwrap())
            .collect();
        let oversized: Vec<_> = oversized_operations.iter().map(request).collect();
        assert_eq!(
            manager.require_resources(&first, &oversized),
            Err(BindingError::InvalidTransition)
        );
        assert!(manager.resource_required.is_empty());
        assert_eq!(
            manager.require_resources(&second, &[request(&read), request(&list)]),
            Ok(())
        );
        assert!(!manager.resource_is_required(&first, &capability, &read));
        assert!(!manager.resource_is_required(&first, &capability, &list));

        for i in 0..4093 {
            manager
                .require_resource(
                    &second,
                    &capability,
                    &OperationId::new(&format!("reserved-{i}")).unwrap(),
                )
                .unwrap();
        }
        assert_eq!(
            manager.require_resources(&first, &[request(&read), request(&list)]),
            Err(BindingError::InvalidTransition)
        );
        assert!(!manager.resource_is_required(&first, &capability, &read));
        assert!(!manager.resource_is_required(&first, &capability, &list));
        assert!(manager.resource_is_required(&second, &capability, &read));

        assert_eq!(manager.require_resource(&first, &capability, &read), Ok(()));
        assert_eq!(manager.require_resources(&first, &[request(&read)]), Ok(()));
        assert_eq!(
            manager.require_resources(&first, &[request(&read), request(&list)]),
            Err(BindingError::InvalidTransition)
        );
        assert!(manager.resource_is_required(&first, &capability, &read));
        assert!(!manager.resource_is_required(&first, &capability, &list));
        assert_eq!(manager.resource_required.len(), 4096);
    }
}
