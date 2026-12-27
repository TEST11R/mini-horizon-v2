//! Deterministic in-memory registration metadata.
//!
//! This is not an authentication or authorization boundary. The caller must
//! obtain the tenant scope from an authenticated binding before exposing it.

use crate::contracts::{
    CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, ProviderDescriptor, ProviderId,
    TenantId,
};
use std::cmp::Ordering;

/// Inference-only slots. Neither exposes tool, shell or storage operations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntelligenceProvider {
    LocalLlm,
    R2d2,
}

impl IntelligenceProvider {
    fn descriptors(self) -> (CapabilityDescriptor, ProviderDescriptor) {
        use crate::contracts::{SupportedVersions, Version};
        let (capability, provider) = match self {
            Self::LocalLlm => ("ai.local-inference", "ai.local-llm"),
            Self::R2d2 => ("ai.distributed-intelligence", "ai.r2d2"),
        };
        let version = Version {
            major: std::num::NonZeroU32::MIN,
            minor: 0,
            patch: 0,
        };
        let capability = CapabilityDescriptor {
            id: CapabilityId::new(capability).expect("static capability ID"),
            contract_version: version,
            dependencies: BTreeMap::new(),
        };
        let provider = ProviderDescriptor {
            id: ProviderId::new(provider).expect("static provider ID"),
            implementation_version: version,
            capability: capability.id.clone(),
            supports: SupportedVersions::new(version.major, 0, 0).expect("exact adapter version"),
        };
        (capability, provider)
    }
}

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryError {
    Duplicate,
    Missing,
    StaleRevision,
    IncompatibleContract,
    LimitReached,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record<D> {
    pub revision: NonZeroU64,
    pub descriptor: D,
}

type Registry<K, D> = BTreeMap<(TenantId, K), Record<D>>;

const MAX_CLIENTS: usize = 4096;
const MAX_CLIENTS_PER_TENANT: usize = 256;
const MAX_CAPABILITIES: usize = 4096;
const MAX_CAPABILITIES_PER_TENANT: usize = 256;
const MAX_PROVIDERS: usize = 8192;
const MAX_PROVIDERS_PER_TENANT: usize = 512;
const MAX_PROVIDERS_PER_CAPABILITY: usize = 64;

#[derive(Default)]
pub struct Catalogues {
    clients: Registry<ClientId, ClientDescriptor>,
    client_counts: BTreeMap<TenantId, usize>,
    capabilities: Registry<CapabilityId, CapabilityDescriptor>,
    providers: Registry<ProviderId, ProviderDescriptor>,
    providers_by_capability: BTreeMap<(TenantId, CapabilityId), BTreeSet<ProviderId>>,
}

pub(crate) struct PendingProviderMetadata<'a> {
    current: &'a mut Record<ProviderDescriptor>,
    replacement: ProviderDescriptor,
    revision: NonZeroU64,
}

impl PendingProviderMetadata<'_> {
    pub(crate) fn commit(self) -> NonZeroU64 {
        *self.current = Record {
            revision: self.revision,
            descriptor: self.replacement,
        };
        self.revision
    }
}

pub(crate) const INITIAL_CATALOGUE_REVISION: NonZeroU64 = NonZeroU64::MIN;

fn register<K: Ord, D>(
    map: &mut Registry<K, D>,
    key: (TenantId, K),
    descriptor: D,
) -> Result<(), RegistryError> {
    match map.entry(key) {
        Entry::Occupied(_) => Err(RegistryError::Duplicate),
        Entry::Vacant(slot) => {
            slot.insert(Record {
                revision: INITIAL_CATALOGUE_REVISION,
                descriptor,
            });
            Ok(())
        }
    }
}

impl Catalogues {
    /// Keep bounded client identity metadata, including retired identities.
    /// Replacement updates the existing record; it does not consume a slot.
    pub fn register_client(
        &mut self,
        tenant: &TenantId,
        descriptor: ClientDescriptor,
    ) -> Result<(), RegistryError> {
        self.insert_client_at(tenant, descriptor, INITIAL_CATALOGUE_REVISION)
    }

    pub(crate) fn insert_client_at(
        &mut self,
        tenant: &TenantId,
        descriptor: ClientDescriptor,
        revision: NonZeroU64,
    ) -> Result<(), RegistryError> {
        let key = (tenant.clone(), descriptor.id.clone());
        if self.clients.contains_key(&key) {
            return Err(RegistryError::Duplicate);
        }
        if self.clients.len() >= MAX_CLIENTS
            || self.client_counts.get(tenant).copied().unwrap_or(0) >= MAX_CLIENTS_PER_TENANT
        {
            return Err(RegistryError::LimitReached);
        }
        self.clients.insert(
            key,
            Record {
                revision,
                descriptor,
            },
        );
        *self.client_counts.entry(tenant.clone()).or_default() += 1;
        Ok(())
    }

    pub fn client(&self, tenant: &TenantId, id: &ClientId) -> Option<&Record<ClientDescriptor>> {
        self.clients.get(&(tenant.clone(), id.clone()))
    }

    /// Preserve the install authority's generation exactly, including gaps
    /// for deployments this runtime did not observe. Never rewind a slot.
    pub(crate) fn advance_installed_client(
        &mut self,
        tenant: &TenantId,
        expected: NonZeroU64,
        descriptor: ClientDescriptor,
        revision: NonZeroU64,
    ) -> Result<(), RegistryError> {
        let record = self
            .clients
            .get_mut(&(tenant.clone(), descriptor.id.clone()))
            .ok_or(RegistryError::Missing)?;
        if record.revision != expected || revision <= expected {
            return Err(RegistryError::StaleRevision);
        }
        *record = Record {
            revision,
            descriptor,
        };
        Ok(())
    }

    /// Atomically compare the current revision and increment it before
    /// replacing metadata. This creates no new identity or app grant.
    pub fn update_client(
        &mut self,
        tenant: &TenantId,
        expected: NonZeroU64,
        descriptor: ClientDescriptor,
    ) -> Result<NonZeroU64, RegistryError> {
        let record = self
            .clients
            .get_mut(&(tenant.clone(), descriptor.id.clone()))
            .ok_or(RegistryError::Missing)?;
        if record.revision != expected {
            return Err(RegistryError::StaleRevision);
        }
        let revision = NonZeroU64::new(
            expected
                .get()
                .checked_add(1)
                .ok_or(RegistryError::StaleRevision)?,
        )
        .ok_or(RegistryError::StaleRevision)?;
        *record = Record {
            revision,
            descriptor,
        };
        Ok(revision)
    }

    pub fn register_capability(
        &mut self,
        tenant: &TenantId,
        descriptor: CapabilityDescriptor,
    ) -> Result<(), RegistryError> {
        if descriptor.dependencies.len() > 32 {
            return Err(RegistryError::LimitReached);
        }
        let tenant_count = self
            .capabilities
            .keys()
            .filter(|(owner, _)| owner == tenant)
            .count();
        if self.capabilities.len() >= MAX_CAPABILITIES
            || tenant_count >= MAX_CAPABILITIES_PER_TENANT
        {
            return Err(RegistryError::LimitReached);
        }
        register(
            &mut self.capabilities,
            (tenant.clone(), descriptor.id.clone()),
            descriptor,
        )
    }

    pub fn contains_provider(&self, tenant: &TenantId, provider: &ProviderId) -> bool {
        self.providers
            .contains_key(&(tenant.clone(), provider.clone()))
    }

    /// Preflight a complete AMF metadata projection before the adapter mutates
    /// either V2 catalogue. This checks IDs, references, contract versions,
    /// per-tenant/global capacity and per-capability provider ceilings.
    pub fn preflight_amf_projection(
        &self,
        tenant: &TenantId,
        capabilities: &[CapabilityDescriptor],
        providers: &[ProviderDescriptor],
    ) -> Result<(), RegistryError> {
        if capabilities.is_empty()
            || capabilities.len() != providers.len()
            || capabilities.len() > MAX_CAPABILITIES_PER_TENANT
        {
            return Err(RegistryError::LimitReached);
        }

        let mut capability_ids = BTreeSet::new();
        for descriptor in capabilities {
            if descriptor.dependencies.len() > 32
                || self.capability(tenant, &descriptor.id).is_some()
                || !capability_ids.insert(descriptor.id.clone())
            {
                return Err(RegistryError::Duplicate);
            }
        }

        let existing_capability_count = self
            .capabilities
            .keys()
            .filter(|(owner, _)| owner == tenant)
            .count();
        if self.capabilities.len().saturating_add(capabilities.len()) > MAX_CAPABILITIES
            || existing_capability_count.saturating_add(capabilities.len())
                > MAX_CAPABILITIES_PER_TENANT
        {
            return Err(RegistryError::LimitReached);
        }

        let existing_provider_count = self
            .providers
            .keys()
            .filter(|(owner, _)| owner == tenant)
            .count();
        if self.providers.len().saturating_add(providers.len()) > MAX_PROVIDERS
            || existing_provider_count.saturating_add(providers.len()) > MAX_PROVIDERS_PER_TENANT
        {
            return Err(RegistryError::LimitReached);
        }

        let mut provider_ids = BTreeSet::new();
        let mut per_capability = BTreeMap::<CapabilityId, usize>::new();
        for descriptor in providers {
            let capability = capabilities
                .iter()
                .find(|candidate| candidate.id == descriptor.capability)
                .or_else(|| {
                    self.capability(tenant, &descriptor.capability)
                        .map(|r| &r.descriptor)
                })
                .ok_or(RegistryError::Missing)?;
            if !descriptor.supports.supports(capability.contract_version) {
                return Err(RegistryError::IncompatibleContract);
            }
            if self.contains_provider(tenant, &descriptor.id)
                || !provider_ids.insert(descriptor.id.clone())
            {
                return Err(RegistryError::Duplicate);
            }
            let count = per_capability
                .entry(descriptor.capability.clone())
                .or_default();
            *count = count.saturating_add(1);
            let existing = self
                .providers_by_capability
                .get(&(tenant.clone(), descriptor.capability.clone()))
                .map_or(0, BTreeSet::len);
            if existing.saturating_add(*count) > MAX_PROVIDERS_PER_CAPABILITY {
                return Err(RegistryError::LimitReached);
            }
        }
        Ok(())
    }

    pub fn capability(
        &self,
        tenant: &TenantId,
        id: &CapabilityId,
    ) -> Option<&Record<CapabilityDescriptor>> {
        self.capabilities.get(&(tenant.clone(), id.clone()))
    }

    /// Opt-in R2D2 adapter catalogue slot for an authenticated tenant.
    /// Version 1 describes the V2 adapter contract, not the 0.1.0 core build.
    /// This registers no process, Guard grant, destination rights or storage access.
    pub fn register_r2d2_slot(&mut self, tenant: &TenantId) -> Result<(), RegistryError> {
        let (capability, provider) = IntelligenceProvider::R2d2.descriptors();
        self.register_intelligence_slot(tenant, capability, provider)
    }

    /// Trusted setup only. Start at generation one, unhealthy and unqualified.
    /// Reuse exact catalogue metadata but never adopt an existing binding.
    pub fn stage_intelligence_provider(
        &mut self,
        bindings: &mut crate::bindings::BindingManager,
        tenant: &TenantId,
        slot: IntelligenceProvider,
    ) -> Result<ProviderId, RegistryError> {
        let (capability, provider) = slot.descriptors();
        let id = provider.id.clone();
        if bindings.contains_provider(tenant, &id) {
            return Err(RegistryError::Duplicate);
        }
        if let Some(current) = self.providers.get(&(tenant.clone(), id.clone())) {
            if current.descriptor != provider
                || self
                    .capability(tenant, &capability.id)
                    .map(|c| &c.descriptor)
                    != Some(&capability)
            {
                return Err(RegistryError::IncompatibleContract);
            }
        } else {
            self.register_intelligence_slot(tenant, capability, provider)?;
        }
        // Exclusive access and a single fixed operation satisfy register's preconditions.
        let operation = crate::contracts::OperationId::new("ai.infer").expect("static operation");
        bindings
            .register(tenant, &id, BTreeSet::from([operation]))
            .map_err(|_| RegistryError::Duplicate)?;
        Ok(id)
    }

    fn register_intelligence_slot(
        &mut self,
        tenant: &TenantId,
        capability: CapabilityDescriptor,
        provider: ProviderDescriptor,
    ) -> Result<(), RegistryError> {
        if let Some(existing) = self.capability(tenant, &capability.id) {
            if existing.descriptor != capability {
                return Err(RegistryError::IncompatibleContract);
            }
        } else {
            self.preflight_amf_projection(
                tenant,
                std::slice::from_ref(&capability),
                std::slice::from_ref(&provider),
            )?;
            self.register_capability(tenant, capability)?;
        }
        self.register_provider(tenant, provider)
    }

    pub fn register_provider(
        &mut self,
        tenant: &TenantId,
        descriptor: ProviderDescriptor,
    ) -> Result<(), RegistryError> {
        let tenant_count = self
            .providers
            .keys()
            .filter(|(owner, _)| owner == tenant)
            .count();
        if self.providers.len() >= MAX_PROVIDERS
            || tenant_count >= MAX_PROVIDERS_PER_TENANT
            || self
                .providers_by_capability
                .get(&(tenant.clone(), descriptor.capability.clone()))
                .is_some_and(|ids| ids.len() >= MAX_PROVIDERS_PER_CAPABILITY)
        {
            return Err(RegistryError::LimitReached);
        }
        let capability = self
            .capabilities
            .get(&(tenant.clone(), descriptor.capability.clone()))
            .ok_or(RegistryError::Missing)?;
        if !descriptor
            .supports
            .supports(capability.descriptor.contract_version)
        {
            return Err(RegistryError::IncompatibleContract);
        }
        let provider = descriptor.id.clone();
        let scope = (tenant.clone(), descriptor.capability.clone());
        register(
            &mut self.providers,
            (tenant.clone(), provider.clone()),
            descriptor,
        )?;
        self.providers_by_capability
            .entry(scope)
            .or_default()
            .insert(provider);
        Ok(())
    }

    /// Preflight a same-capability metadata update and reserve the mutable
    /// record, so its eventual commit cannot race or fail.
    pub(crate) fn prepare_provider_replacement(
        &mut self,
        tenant: &TenantId,
        expected: NonZeroU64,
        replacement: ProviderDescriptor,
    ) -> Result<PendingProviderMetadata<'_>, RegistryError> {
        let current = self
            .providers
            .get_mut(&(tenant.clone(), replacement.id.clone()))
            .ok_or(RegistryError::Missing)?;
        if current.revision != expected {
            return Err(RegistryError::StaleRevision);
        }
        if current.descriptor.capability != replacement.capability {
            return Err(RegistryError::IncompatibleContract);
        }
        let capability = self
            .capabilities
            .get(&(tenant.clone(), replacement.capability.clone()))
            .ok_or(RegistryError::Missing)?;
        if !replacement
            .supports
            .supports(capability.descriptor.contract_version)
        {
            return Err(RegistryError::IncompatibleContract);
        }
        let revision = expected
            .get()
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(RegistryError::StaleRevision)?;
        Ok(PendingProviderMetadata {
            current,
            replacement,
            revision,
        })
    }

    pub fn providers_for<'a>(
        &'a self,
        tenant: &'a TenantId,
        capability: &'a CapabilityId,
    ) -> impl Iterator<Item = &'a Record<ProviderDescriptor>> + 'a {
        self.providers_by_capability
            .get(&(tenant.clone(), capability.clone()))
            .into_iter()
            .flatten()
            .filter_map(move |id| self.providers.get(&(tenant.clone(), id.clone())))
    }
}

/// Deterministic preference among candidates already deemed eligible by the caller.
pub(crate) fn prefer_provider(a: &ProviderDescriptor, b: &ProviderDescriptor) -> Ordering {
    a.implementation_version
        .cmp(&b.implementation_version)
        .then_with(|| b.id.cmp(&a.id))
}

#[cfg(test)]
mod intelligence_tests {
    use super::*;

    #[test]
    fn r2d2_is_opt_in_and_tenant_scoped() {
        let mut registry = Catalogues::default();
        let tenant = TenantId::new("first").unwrap();
        let other = TenantId::new("second").unwrap();
        let id = CapabilityId::new("ai.distributed-intelligence").unwrap();
        assert_eq!(registry.providers_for(&tenant, &id).count(), 0);
        registry.register_r2d2_slot(&tenant).unwrap();
        assert_eq!(
            registry.register_r2d2_slot(&tenant),
            Err(RegistryError::Duplicate)
        );
        assert_eq!(registry.providers_for(&tenant, &id).count(), 1);
        assert_eq!(registry.providers_for(&other, &id).count(), 0);
        registry.register_r2d2_slot(&other).unwrap();
    }

    #[test]
    fn conflicting_provider_leaves_no_capability() {
        let tenant = TenantId::new("first").unwrap();
        let id = CapabilityId::new("ai.distributed-intelligence").unwrap();
        let mut source = Catalogues::default();
        source.register_r2d2_slot(&tenant).unwrap();
        let mut capability = source.capability(&tenant, &id).unwrap().descriptor.clone();
        let mut provider = source
            .providers_for(&tenant, &id)
            .next()
            .unwrap()
            .descriptor
            .clone();
        capability.id = CapabilityId::new("unrelated").unwrap();
        provider.capability = capability.id.clone();
        let mut registry = Catalogues::default();
        registry.register_capability(&tenant, capability).unwrap();
        registry.register_provider(&tenant, provider).unwrap();
        assert_eq!(
            registry.register_r2d2_slot(&tenant),
            Err(RegistryError::Duplicate)
        );
        assert!(registry.capability(&tenant, &id).is_none());
    }

    #[test]
    fn inference_providers_require_fresh_qualification_and_generation() {
        use crate::bindings::{BindingError, BindingManager, ProviderState};
        let mut registry = Catalogues::default();
        let mut bindings = BindingManager::default();
        let tenant = TenantId::new("first").unwrap();
        let other = TenantId::new("other").unwrap();
        registry.register_r2d2_slot(&tenant).unwrap();
        for slot in [IntelligenceProvider::LocalLlm, IntelligenceProvider::R2d2] {
            let id = registry
                .stage_intelligence_provider(&mut bindings, &tenant, slot)
                .unwrap();
            let first = NonZeroU64::MIN;
            assert!(!bindings.contains_provider(&other, &id));
            assert_eq!(
                registry.stage_intelligence_provider(&mut bindings, &tenant, slot),
                Err(RegistryError::Duplicate)
            );
            assert_eq!(
                bindings.transition(&tenant, &id, first, ProviderState::Enabled),
                Err(BindingError::Unqualified)
            );
            bindings.observe(&tenant, &id, first, true, false).unwrap();
            assert_eq!(
                bindings.transition(&tenant, &id, first, ProviderState::Enabled),
                Err(BindingError::Unqualified)
            );
            bindings.observe(&tenant, &id, first, true, true).unwrap();
            let enabled = bindings
                .transition(&tenant, &id, first, ProviderState::Enabled)
                .unwrap();
            let fenced = bindings
                .observe_or_fence(&tenant, &id, enabled, false, false)
                .unwrap()
                .unwrap();
            assert_eq!(
                bindings.observe(&tenant, &id, enabled, true, true),
                Err(BindingError::Stale)
            );
            assert_eq!(
                bindings.transition(&tenant, &id, fenced, ProviderState::Enabled),
                Err(BindingError::Unqualified)
            );
        }
    }
}
