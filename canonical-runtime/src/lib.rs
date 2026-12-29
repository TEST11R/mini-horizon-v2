#![forbid(unsafe_code)]

use std::path::Path;
use std::sync::Arc;
#[cfg(any(feature = "native-auth", feature = "external-auth"))]
pub mod auth_login;
#[cfg(any(feature = "native-auth", feature = "external-auth"))]
pub mod auth_session;
pub mod connector_custody;
#[cfg(feature = "external-auth")]
pub mod external_auth;
#[cfg(feature = "external-auth")]
pub mod external_destination;
#[cfg(feature = "external-auth")]
mod external_oidc;
#[cfg(feature = "native-auth")]
pub mod native_auth;
pub mod publisher_trust;

use amf_contracts::{Identifier, InvocationScope};
use amf_core::durable::{CatalogueError, DurableCatalogue};
use amf_core::durable_services::{DurableServiceError, DurableServiceRegistry};
use amf_core::workflow::{
    ApprovalRequirement, StepEffect, WorkflowDefinition, WorkflowError, WorkflowStep,
};
use amf_storage::{KvStore, SsdbKvStore};
use mh_amf::LaboratoryGuard;
use mini_horizon_v2::amf_adapter::{
    AmfAdapter, AmfCataloguePin, AmfCatalogueSnapshot, AmfEffect, AmfOperationDescriptor,
    AmfServiceDescriptor, AmfWorkflowDefinition, CanonicalAmfPort, CanonicalGuardDenial,
    CanonicalInvocationScope, CanonicalWorkflowError, CanonicalWorkflowPlan,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanonicalRuntimeError {
    InvalidIdentifier,
    StorageUnavailable,
    CatalogueIncomplete,
    CatalogueRevisionMismatch,
    InvalidSnapshot,
    EmptyCatalogue,
    AdapterRejected,
}

impl std::fmt::Display for CanonicalRuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidIdentifier => "canonical AMF identifier is invalid",
            Self::StorageUnavailable => "canonical AMF SSDB storage is unavailable",
            Self::CatalogueIncomplete => "canonical AMF service metadata is incomplete",
            Self::CatalogueRevisionMismatch => "canonical AMF service/catalogue revisions disagree",
            Self::InvalidSnapshot => "canonical AMF catalogue snapshot is invalid",
            Self::EmptyCatalogue => "canonical AMF tenant/router catalogue is empty",
            Self::AdapterRejected => "Mini Horizon V2 rejected the canonical AMF snapshot",
        })
    }
}

impl std::error::Error for CanonicalRuntimeError {}

pub struct SsdbCanonicalAmfPort {
    guard: LaboratoryGuard,
    services: DurableServiceRegistry,
    catalogue: DurableCatalogue,
    connector_store: Option<Arc<dyn KvStore>>,
}

impl SsdbCanonicalAmfPort {
    pub fn open(
        connection_file: impl AsRef<Path>,
        table_name: &str,
    ) -> Result<Self, CanonicalRuntimeError> {
        // Bind the enrolled table exactly once. Opening the descriptor
        // independently for each reader could mix storage identities across
        // a descriptor replacement. All three canonical authorities now
        // share the same opened table without caching authorization results.
        let store = SsdbKvStore::open_table(connection_file, table_name)
            .map_err(|_| CanonicalRuntimeError::StorageUnavailable)?;
        Ok(Self::from_canonical_store(Arc::new(store)))
    }

    fn from_canonical_store(store: Arc<dyn KvStore>) -> Self {
        Self {
            guard: LaboratoryGuard::from_store(Arc::clone(&store)),
            services: DurableServiceRegistry::from_store(Arc::clone(&store)),
            catalogue: DurableCatalogue::from_store(Arc::clone(&store)),
            connector_store: Some(store),
        }
    }

    pub fn from_parts(
        guard: LaboratoryGuard,
        services: DurableServiceRegistry,
        catalogue: DurableCatalogue,
    ) -> Self {
        Self {
            guard,
            services,
            catalogue,
            connector_store: None,
        }
    }

    /// Use the very same opened canonical store for signed connector
    /// custody. Manually assembled ports have no proven shared store.
    pub fn connector_catalogue(
        &self,
        trust: Arc<
            dyn mini_horizon_v2::amf_adapter::connector::ConnectorPublisherTrust + Send + Sync,
        >,
    ) -> Result<Arc<connector_custody::DurableConnectorCatalogue>, CanonicalRuntimeError> {
        let store = self
            .connector_store
            .as_ref()
            .ok_or(CanonicalRuntimeError::StorageUnavailable)?;
        Ok(Arc::new(connector_custody::DurableConnectorCatalogue::new(
            store.clone(),
            trust,
        )))
    }

    /// Bind current connector publisher trust to the same enrolled native
    /// store, using an independently provisioned owner verification key.
    /// The resulting reader cannot issue or modify an authority record.
    pub fn publisher_trust(
        &self,
        owner_public_key: [u8; 32],
    ) -> Result<Arc<publisher_trust::DurablePublisherTrust>, CanonicalRuntimeError> {
        let store = self
            .connector_store
            .as_ref()
            .ok_or(CanonicalRuntimeError::StorageUnavailable)?;
        publisher_trust::DurablePublisherTrust::new(store.clone(), owner_public_key).map(Arc::new)
    }

    pub fn build_adapter(self: &Arc<Self>, max_catalogue_age_seconds: u64) -> AmfAdapter {
        AmfAdapter::with_canonical_port(self.clone(), max_catalogue_age_seconds)
    }

    /// Load the canonical SSDB catalogue and publish it into the V2 adapter.
    /// The generation is a V2 fence; the policy revision is read from the
    /// canonical per-service records and must be consistent across the scope.
    pub fn refresh_catalogue(
        &self,
        adapter: &mut AmfAdapter,
        tenant: &str,
        app_router: &str,
        generation: u64,
        now_unix: u64,
        ttl_seconds: u64,
    ) -> Result<AmfCataloguePin, CanonicalRuntimeError> {
        let expires_at_unix = now_unix
            .checked_add(ttl_seconds)
            .filter(|expiry| *expiry > now_unix)
            .ok_or(CanonicalRuntimeError::InvalidSnapshot)?;
        let snapshot = self.load_catalogue_snapshot(
            tenant,
            app_router,
            generation,
            now_unix,
            expires_at_unix,
        )?;
        adapter
            .publish_catalogue(snapshot, now_unix)
            .map_err(|_| CanonicalRuntimeError::AdapterRejected)
    }

    pub fn load_catalogue_snapshot(
        &self,
        tenant: &str,
        app_router: &str,
        generation: u64,
        observed_at_unix: u64,
        expires_at_unix: u64,
    ) -> Result<AmfCatalogueSnapshot, CanonicalRuntimeError> {
        let tenant_id =
            Identifier::parse(tenant).map_err(|_| CanonicalRuntimeError::InvalidIdentifier)?;
        let router_id =
            Identifier::parse(app_router).map_err(|_| CanonicalRuntimeError::InvalidIdentifier)?;
        if generation == 0 || observed_at_unix == 0 || expires_at_unix <= observed_at_unix {
            return Err(CanonicalRuntimeError::InvalidSnapshot);
        }

        let registry = self
            .services
            .load_snapshot()
            .map_err(map_service_storage_error)?;
        let manifests = registry.catalogue(&tenant_id, &router_id);
        if manifests.is_empty() {
            return Err(CanonicalRuntimeError::EmptyCatalogue);
        }

        let mut policy_revision = None;
        let mut services = Vec::with_capacity(manifests.len());
        for manifest in manifests {
            let service_id = manifest.service_id.clone();
            // These two exact, read-only observations are independent.
            // Keep both native reads and compare the same revision/spec
            // below; bounded concurrency overlaps transport without a
            // cached authority decision or retry of rejected storage.
            let (versioned, metadata) = std::thread::scope(|scope| {
                let service = scope.spawn(|| {
                    self.services
                        .lookup(&tenant_id, &router_id, &service_id)
                        .map_err(map_service_storage_error)
                });
                let metadata = self
                    .catalogue
                    .lookup(&tenant_id, &service_id)
                    .map_err(map_catalogue_storage_error);
                let service = service
                    .join()
                    .map_err(|_| CanonicalRuntimeError::StorageUnavailable)?;
                Ok::<_, CanonicalRuntimeError>((service?, metadata?))
            })?;
            let versioned = versioned.ok_or(CanonicalRuntimeError::CatalogueIncomplete)?;
            if !versioned.active {
                return Err(CanonicalRuntimeError::CatalogueIncomplete);
            }
            let spec = registry
                .resolve(&tenant_id, &router_id, &service_id)
                .ok_or(CanonicalRuntimeError::CatalogueIncomplete)?;
            // The scan and exact revision read are independent observations.
            // Never stamp a superseded operation list with a newer revision
            // or accept an unexpected scope from a substituted durable row.
            if &versioned.spec != spec {
                return Err(CanonicalRuntimeError::CatalogueRevisionMismatch);
            }

            let metadata = metadata.ok_or(CanonicalRuntimeError::CatalogueIncomplete)?;
            if metadata.tenant != tenant_id
                || metadata.service != service_id
                || metadata.revision != versioned.revision
            {
                return Err(CanonicalRuntimeError::CatalogueRevisionMismatch);
            }

            match policy_revision {
                None => policy_revision = Some(versioned.revision),
                Some(revision) if revision == versioned.revision => {}
                Some(_) => return Err(CanonicalRuntimeError::CatalogueRevisionMismatch),
            }

            let operations = spec
                .operations
                .iter()
                .map(|name| AmfOperationDescriptor {
                    name: name.clone(),
                    effect: if spec.write_operations.iter().any(|write| write == name) {
                        AmfEffect::Write
                    } else {
                        AmfEffect::Read
                    },
                })
                .collect();

            services.push(AmfServiceDescriptor {
                service_id: service_id.to_string(),
                provider_id: metadata.provider.to_string(),
                metadata_digest: metadata.metadata_digest,
                max_payload_bytes: spec.max_payload_bytes,
                max_result_bytes: spec.max_result_bytes,
                operations,
            });
        }

        let snapshot = AmfCatalogueSnapshot {
            tenant: tenant.to_owned(),
            app_router: app_router.to_owned(),
            generation,
            policy_revision: policy_revision.ok_or(CanonicalRuntimeError::EmptyCatalogue)?,
            observed_at_unix,
            expires_at_unix,
            services,
        };
        snapshot
            .validate()
            .map_err(|_| CanonicalRuntimeError::InvalidSnapshot)?;
        Ok(snapshot)
    }
}

impl CanonicalAmfPort for SsdbCanonicalAmfPort {
    fn authorize(
        &self,
        scope: &CanonicalInvocationScope,
        now_unix: u64,
    ) -> Result<(), CanonicalGuardDenial> {
        let canonical_scope =
            to_invocation_scope(scope).map_err(|_| CanonicalGuardDenial::InvalidScope)?;
        self.guard
            .authorize(&canonical_scope, now_unix)
            .map_err(map_guard_denial)
    }

    fn revoke(&self, scope: &CanonicalInvocationScope) -> Result<bool, CanonicalGuardDenial> {
        let canonical_scope =
            to_invocation_scope(scope).map_err(|_| CanonicalGuardDenial::InvalidScope)?;
        self.guard
            .revoke(&canonical_scope)
            .map_err(|_| CanonicalGuardDenial::Unavailable)
    }

    fn plan_workflow(
        &self,
        definition: &AmfWorkflowDefinition,
    ) -> Result<CanonicalWorkflowPlan, CanonicalWorkflowError> {
        let canonical = to_workflow_definition(definition)?;
        let registry = self
            .services
            .load_snapshot()
            .map_err(|_| CanonicalWorkflowError::Unavailable)?;
        let plan =
            mh_amf::workflow::plan_workflow(&canonical, &registry).map_err(map_workflow_error)?;
        Ok(CanonicalWorkflowPlan {
            tenant: plan.tenant.to_string(),
            app_router: plan.app_router.to_string(),
            workflow_id: plan.workflow_id.to_string(),
            revision: plan.revision,
            trigger_event: plan.trigger_event.to_string(),
            topological_order: plan
                .topological_order
                .into_iter()
                .map(|step| step.to_string())
                .collect(),
            approval_required_steps: plan
                .approval_required_steps
                .into_iter()
                .map(|step| step.to_string())
                .collect(),
        })
    }
}

fn to_invocation_scope(
    scope: &CanonicalInvocationScope,
) -> Result<InvocationScope, CanonicalGuardDenial> {
    let ident =
        |value: &str| Identifier::parse(value).map_err(|_| CanonicalGuardDenial::InvalidScope);
    let operation = Identifier::parse_operation(&scope.operation)
        .map_err(|_| CanonicalGuardDenial::InvalidScope)?;
    let value = InvocationScope {
        tenant: ident(&scope.tenant)?,
        caller: ident(&scope.caller)?,
        service: ident(&scope.service)?,
        operation,
        argument_digest: scope.argument_digest.clone(),
        expires_at_unix: scope.expires_at_unix,
        nonce: scope.nonce,
        policy_revision: scope.policy_revision,
    };
    value
        .validate()
        .map_err(|_| CanonicalGuardDenial::InvalidScope)?;
    Ok(value)
}

fn map_guard_denial(denial: amf_guard::Denial) -> CanonicalGuardDenial {
    match denial {
        amf_guard::Denial::InvalidScope => CanonicalGuardDenial::InvalidScope,
        amf_guard::Denial::Expired => CanonicalGuardDenial::Expired,
        amf_guard::Denial::Revoked => CanonicalGuardDenial::Revoked,
        amf_guard::Denial::ScopeMismatch => CanonicalGuardDenial::ScopeMismatch,
        amf_guard::Denial::Replay => CanonicalGuardDenial::Replay,
    }
}

fn to_workflow_definition(
    definition: &AmfWorkflowDefinition,
) -> Result<WorkflowDefinition, CanonicalWorkflowError> {
    let ident = |value: &str| {
        Identifier::parse(value).map_err(|_| CanonicalWorkflowError::InvalidDefinition)
    };
    let mut steps = Vec::with_capacity(definition.steps.len());
    for step in &definition.steps {
        let operation = Identifier::parse_operation(&step.operation)
            .map_err(|_| CanonicalWorkflowError::InvalidDefinition)?;
        steps.push(WorkflowStep {
            step_id: ident(&step.step_id)?,
            service_id: ident(&step.service_id)?,
            operation,
            depends_on: step
                .depends_on
                .iter()
                .map(|dependency| ident(dependency))
                .collect::<Result<Vec<_>, _>>()?,
            effect: match step.effect {
                AmfEffect::Read => StepEffect::Read,
                AmfEffect::Write => StepEffect::Write,
            },
            approval: if step.exact_action_approval {
                ApprovalRequirement::ExactAction
            } else {
                ApprovalRequirement::None
            },
            max_attempts: step.max_attempts,
            timeout_seconds: step.timeout_seconds,
            max_input_bytes: step.max_input_bytes,
            max_output_bytes: step.max_output_bytes,
        });
    }
    Ok(WorkflowDefinition {
        tenant: ident(&definition.tenant)?,
        app_router: ident(&definition.app_router)?,
        workflow_id: ident(&definition.workflow_id)?,
        revision: definition.revision,
        trigger_event: ident(&definition.trigger_event)?,
        steps,
    })
}

fn map_workflow_error(error: WorkflowError) -> CanonicalWorkflowError {
    match error {
        WorkflowError::InvalidDefinition
        | WorkflowError::TooManySteps
        | WorkflowError::TooManyDependencies
        | WorkflowError::DuplicateStep
        | WorkflowError::DuplicateDependency
        | WorkflowError::SelfDependency
        | WorkflowError::InvalidRetryPolicy
        | WorkflowError::InvalidTimeout
        | WorkflowError::InvalidQuota => CanonicalWorkflowError::InvalidDefinition,
        WorkflowError::UnknownDependency => CanonicalWorkflowError::InvalidDependency,
        WorkflowError::CyclicDependency => CanonicalWorkflowError::CyclicDependency,
        WorkflowError::UnknownService => CanonicalWorkflowError::UnknownService,
        WorkflowError::UnknownOperation => CanonicalWorkflowError::UnknownOperation,
        WorkflowError::EffectMismatch => CanonicalWorkflowError::EffectMismatch,
        WorkflowError::MissingExactApproval => CanonicalWorkflowError::MissingExactApproval,
        WorkflowError::UnexpectedApproval => CanonicalWorkflowError::UnexpectedApproval,
    }
}

fn map_service_storage_error(_: DurableServiceError) -> CanonicalRuntimeError {
    CanonicalRuntimeError::StorageUnavailable
}

fn map_catalogue_storage_error(_: CatalogueError) -> CanonicalRuntimeError {
    CanonicalRuntimeError::StorageUnavailable
}

/// Synchronous node-local service. Install one instance per tenant/router.
/// Only trusted host startup supplies the identity and destination authorities.
pub mod gateway {
    use super::*;
    use mini_horizon_v2::amf_adapter::connector::{
        ConnectorError, ConnectorPublisherTrust, SignedConnector,
    };
    use mini_horizon_v2::amf_adapter::{
        AmfAdapterError, AmfEffectBoundary, AmfInvocationRequest, AmfServiceSummary,
    };

    /// Trusted platform custody, not a Terminal-supplied manifest or key.
    pub trait ConnectorCatalogue: ConnectorPublisherTrust + Send + Sync {
        fn current(&self, tenant: &str, router: &str, service: &str) -> Option<SignedConnector>;
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Principal {
        pub tenant: String,
        pub router: String,
        pub ship: String,
        pub pilot: String,
        pub expires: u64,
    }

    impl Principal {
        /// The grant issuer and consumer must use the same unambiguous scope.
        pub fn caller(&self) -> Result<String, Denial> {
            let mut bytes = b"terminal-v4/mcp/v1".to_vec();
            for field in [&self.tenant, &self.router, &self.ship, &self.pilot] {
                Identifier::parse(field.as_str()).map_err(|_| Denial::Identity)?;
                bytes.extend_from_slice(&(field.len() as u32).to_be_bytes());
                bytes.extend_from_slice(field.as_bytes());
            }
            Ok(format!(
                "terminal-v4.{}",
                amf_contracts::sha256_digest(&bytes)
            ))
        }
    }

    /// Resolve an existing authenticated session and check current Ship membership,
    /// active Ship, pilot and tenant against the authoritative identity service.
    pub trait Identity: Send + Sync {
        fn resolve(&self, session_pin: &[u8; 32], now: u64) -> Option<Principal>;
    }

    pub struct Session<'a> {
        pub pin: &'a [u8; 32],
        pub ship: &'a str,
        pub pilot: &'a str,
    }

    pub struct Call<'a> {
        pub pin: &'a AmfCataloguePin,
        pub service: &'a str,
        pub operation: &'a str,
        pub payload: &'a [u8],
        pub expires: u64,
        pub nonce: [u8; 16],
    }

    /// A client supplies only the observed catalogue revision/digest and
    /// operation. The node supplies current tenant/router/generation.
    pub struct ClientCall<'a> {
        pub revision: u64,
        pub digest: &'a str,
        pub service: &'a str,
        pub operation: &'a str,
        pub payload: &'a [u8],
        pub expires: u64,
        pub nonce: [u8; 16],
    }

    pub trait Destination: AmfEffectBoundary {
        /// Perform the exact authorized operation, enforcing local destination
        /// policy at the point of effect. Never return transferable authority.
        fn execute(&self, principal: &Principal, call: &Call<'_>) -> Result<Vec<u8>, Denial>;
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum Denial {
        Identity,
        Offline,
        Stale,
        Destination,
        Catalogue(CanonicalRuntimeError),
        Adapter(AmfAdapterError),
        Connector(ConnectorError),
    }

    pub struct Observation {
        pub pin: AmfCataloguePin,
        pub services: Vec<AmfServiceSummary>,
    }

    pub struct Node {
        port: Arc<SsdbCanonicalAmfPort>,
        adapter: AmfAdapter,
        tenant: String,
        router: String,
        identity: Option<Arc<dyn Identity>>,
        destination: Option<Arc<dyn Destination>>,
        connectors: Option<Arc<dyn ConnectorCatalogue>>,
        clock: fn() -> Option<u64>,
    }

    impl Node {
        pub fn new(
            port: Arc<SsdbCanonicalAmfPort>,
            tenant: String,
            router: String,
            identity: Option<Arc<dyn Identity>>,
            destination: Option<Arc<dyn Destination>>,
        ) -> Self {
            Self {
                adapter: port.build_adapter(60),
                port,
                tenant,
                router,
                identity,
                destination,
                connectors: None,
                clock: || {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_secs())
                },
            }
        }

        /// The signed contract mode belongs to the existing canonical node.
        /// Existing legacy fixtures retain their explicit trusted metadata path.
        pub fn new_signed(
            port: Arc<SsdbCanonicalAmfPort>,
            tenant: String,
            router: String,
            identity: Option<Arc<dyn Identity>>,
            destination: Option<Arc<dyn Destination>>,
            connectors: Arc<dyn ConnectorCatalogue>,
        ) -> Self {
            let mut node = Self::new(port, tenant, router, identity, destination);
            node.connectors = Some(connectors);
            node
        }

        fn current_connector(
            &self,
            service: &str,
            now: u64,
        ) -> Result<Option<SignedConnector>, Denial> {
            let Some(source) = &self.connectors else {
                return Ok(None);
            };
            let signed = source
                .current(&self.tenant, &self.router, service)
                .ok_or(Denial::Connector(ConnectorError::CatalogueMismatch))?;
            let m = &signed.manifest;
            if m.tenant.as_str() != self.tenant
                || m.app_router != self.router
                || m.service_id != service
            {
                return Err(Denial::Connector(ConnectorError::CatalogueMismatch));
            }
            self.adapter
                .verify_connector_metadata(&signed, source.as_ref(), now)
                .map_err(Denial::Connector)?;
            Ok(Some(signed))
        }

        fn verify_connectors(
            &self,
            services: &[AmfServiceSummary],
            now: u64,
        ) -> Result<(), Denial> {
            // All current manifest and publisher signature checks remain
            // mandatory. Two independent read-only services can overlap.
            // A failed read or worker panic denies the entire observation.
            for batch in services.chunks(2) {
                if let [first, second] = batch {
                    std::thread::scope(|scope| {
                        let a = scope.spawn(|| self.current_connector(&first.service_id, now));
                        let b = self.current_connector(&second.service_id, now);
                        a.join().map_err(|_| Denial::Offline)??;
                        b?;
                        Ok::<_, Denial>(())
                    })?;
                } else if let [only] = batch {
                    self.current_connector(&only.service_id, now)?;
                }
            }
            Ok(())
        }

        pub fn stop(&mut self) {
            self.identity = None;
            self.destination = None;
        }

        fn verify(&self, session: &Session<'_>) -> Result<(Principal, u64), Denial> {
            let now = (self.clock)().filter(|t| *t > 0).ok_or(Denial::Offline)?;
            let authority = self.identity.as_ref().ok_or(Denial::Offline)?;
            if *session.pin == [0; 32] {
                return Err(Denial::Identity);
            }
            let p = authority
                .resolve(session.pin, now)
                .ok_or(Denial::Identity)?;
            if p.tenant != self.tenant
                || p.router != self.router
                || p.ship != session.ship
                || p.pilot != session.pilot
                || p.expires <= now
            {
                return Err(Denial::Identity);
            }
            p.caller()?;
            Ok((p, now))
        }

        fn refresh(&mut self, now: u64) -> Result<AmfCataloguePin, Denial> {
            let end = now.checked_add(60).ok_or(Denial::Stale)?;
            let mut snapshot = self
                .port
                .load_catalogue_snapshot(&self.tenant, &self.router, 1, now, end)
                .map_err(Denial::Catalogue)?;
            // Repeated reads may renew freshness but cannot advance policy.
            snapshot.generation = snapshot.policy_revision;
            self.adapter
                .publish_catalogue(snapshot, now)
                .map_err(Denial::Adapter)
        }

        /// Authenticated discovery only. No transport or execution readiness claim.
        pub fn observe(&mut self, session: &Session<'_>) -> Result<Observation, Denial> {
            let (principal, now) = self.verify(session)?;
            let pin = self.refresh(now)?;
            let (current, at) = self.verify(session)?;
            if principal != current || at < now {
                return Err(Denial::Identity);
            }
            let services = self
                .adapter
                .discover(&self.tenant, &self.router, at)
                .map_err(Denial::Adapter)?;
            // No signed-mode discovery of an untrusted or missing connector.
            self.verify_connectors(&services, at)?;
            Ok(Observation { pin, services })
        }

        /// Current result-release observation for the exact completed
        /// operation. The two current identity checks and whole catalogue
        /// refresh are identical to authenticated discovery. Only the invoked
        /// service's signed current publisher authority is relevant to releasing
        /// this result; do not rediscover unrelated publishers (no catalogue
        /// listing, grant, or execution is returned). Normal observe() retains
        /// every connector discovery check.
        pub fn revalidate_effect_result(
            &mut self,
            session: &Session<'_>,
            used_pin: &AmfCataloguePin,
            service: &str,
            expires: u64,
        ) -> Result<AmfCataloguePin, Denial> {
            let (principal, now) = self.verify(session)?;
            if expires <= now || expires > principal.expires || expires > used_pin.expires_at_unix {
                return Err(Denial::Stale);
            }
            let pin = self.refresh(now)?;
            let (current, at) = self.verify(session)?;
            if current != principal || at < now || at >= expires {
                return Err(Denial::Identity);
            }
            if pin.tenant != used_pin.tenant
                || pin.app_router != used_pin.app_router
                || pin.digest != used_pin.digest
                || pin.policy_revision != used_pin.policy_revision
                || pin.generation != used_pin.generation
            {
                return Err(Denial::Stale);
            }
            // Confirm the exact invoked service remains present and its
            // current signature/owner trust/contract are still valid.
            let services = self
                .adapter
                .discover(&self.tenant, &self.router, at)
                .map_err(Denial::Adapter)?;
            if !services.iter().any(|entry| entry.service_id == service) {
                return Err(Denial::Stale);
            }
            self.current_connector(service, at)?;
            let final_time = (self.clock)().ok_or(Denial::Offline)?;
            if final_time < at || final_time >= expires {
                return Err(Denial::Stale);
            }
            Ok(pin)
        }

        pub fn dispatch(
            &mut self,
            session: &Session<'_>,
            call: &Call<'_>,
        ) -> Result<Vec<u8>, Denial> {
            let (principal, now) = self.verify(session)?;
            let pin = self.refresh(now)?;
            if call.pin.tenant != pin.tenant
                || call.pin.app_router != pin.app_router
                || call.pin.digest != pin.digest
                || call.pin.policy_revision != pin.policy_revision
                || call.pin.generation != pin.generation
                || call.expires > call.pin.expires_at_unix
                || call.expires > principal.expires
            {
                return Err(Denial::Stale);
            }
            self.dispatch_prepared(session, call, principal, now, &pin)
        }

        /// Use exactly the dispatch's own fresh initial snapshot for typed
        /// client preflight. This avoids an immediate redundant native
        /// catalogue refresh; the independent final refresh, identity and
        /// effect checks are unchanged. The callback is trusted composition,
        /// never an application-supplied handler or authorization decision.
        pub fn dispatch_checked<T>(
            &mut self,
            session: &Session<'_>,
            request: &ClientCall<'_>,
            preflight: impl FnOnce(&Observation) -> Result<T, Denial>,
        ) -> Result<(Vec<u8>, T, AmfCataloguePin), Denial> {
            let (principal, now) = self.verify(session)?;
            let pin = self.refresh(now)?;
            if request.revision != pin.policy_revision
                || request.digest != pin.digest
                || request.expires <= now
                || request.expires > pin.expires_at_unix
                || request.expires > principal.expires
            {
                return Err(Denial::Stale);
            }
            let (before, observed_at) = self.verify(session)?;
            if principal != before || observed_at < now {
                return Err(Denial::Identity);
            }
            let services = self
                .adapter
                .discover(&self.tenant, &self.router, observed_at)
                .map_err(Denial::Adapter)?;
            // Preserve the exact prior signed discovery checks. This reads
            // current manifest custody but does not repeat catalogue loading.
            self.verify_connectors(&services, observed_at)?;
            let checked = preflight(&Observation {
                pin: pin.clone(),
                services,
            })?;
            // No callback can turn stale app identity or expiry into authority.
            let (current, dispatch_at) = self.verify(session)?;
            if current != principal || dispatch_at < observed_at || dispatch_at >= request.expires {
                return Err(Denial::Identity);
            }
            let call = Call {
                pin: &pin,
                service: request.service,
                operation: request.operation,
                payload: request.payload,
                expires: request.expires,
                nonce: request.nonce,
            };
            let value = self.dispatch_prepared(session, &call, current, dispatch_at, &pin)?;
            Ok((value, checked, pin))
        }

        fn dispatch_prepared(
            &mut self,
            session: &Session<'_>,
            call: &Call<'_>,
            principal: Principal,
            now: u64,
            pin: &AmfCataloguePin,
        ) -> Result<Vec<u8>, Denial> {
            let destination = self.destination.clone().ok_or(Denial::Destination)?;
            let caller = principal.caller()?;
            let request = AmfInvocationRequest {
                tenant: &principal.tenant,
                app_router: &principal.router,
                caller: &caller,
                service: call.service,
                operation: call.operation,
                payload: call.payload,
                expires_at_unix: call.expires,
                nonce: call.nonce,
                policy_revision: pin.policy_revision,
            };
            let connector = self.current_connector(call.service, now)?;
            let proof = if let (Some(source), Some(signed)) = (&self.connectors, &connector) {
                self.adapter
                    .authorize_connector(
                        signed,
                        source.as_ref(),
                        request,
                        Some(destination.as_ref()),
                        now,
                    )
                    .map_err(Denial::Connector)?
            } else {
                self.adapter
                    .authorize(request, Some(destination.as_ref()), now)
                    .map_err(Denial::Adapter)?
            };
            // A consumed nonce is never retried after a failed final check.
            self.refresh(now)?;
            let (current, at) = self.verify(session)?;
            if principal != current || at < now {
                return Err(Denial::Identity);
            }
            let latest = self.current_connector(call.service, at)?;
            if latest != connector {
                return Err(Denial::Connector(ConnectorError::CatalogueMismatch));
            }
            if let (Some(source), Some(signed)) = (&self.connectors, &latest) {
                self.adapter
                    .revalidate_connector_proof(
                        signed,
                        source.as_ref(),
                        &proof,
                        Some(destination.as_ref()),
                        at,
                    )
                    .map_err(Denial::Connector)?;
            } else {
                self.adapter
                    .revalidate_proof(&proof, Some(destination.as_ref()), at)
                    .map_err(Denial::Adapter)?;
            }
            let final_time = (self.clock)().ok_or(Denial::Offline)?;
            if final_time < at || final_time >= call.expires {
                return Err(Denial::Stale);
            }
            if latest
                .as_ref()
                .is_some_and(|signed| final_time >= signed.manifest.expires_at_unix)
            {
                return Err(Denial::Stale);
            }
            let result = destination.execute(&current, call)?;
            if latest
                .as_ref()
                .is_some_and(|signed| result.len() > signed.manifest.max_result_bytes as usize)
            {
                return Err(Denial::Destination);
            }
            Ok(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use amf_core::ServiceRecord;
    use amf_core::services::{ServiceKind, ServiceSpec};
    use amf_storage::MemoryKvStore;
    use mini_horizon_v2::amf_adapter::{
        AmfAdapterError, AmfEffectBoundary, AmfEffectDenial, AmfInvocationRequest,
    };
    use std::sync::Arc;

    fn id(value: &str) -> Identifier {
        Identifier::parse(value).unwrap()
    }

    fn fixture(revision: u64) -> SsdbCanonicalAmfPort {
        let store: Arc<dyn KvStore> = Arc::new(MemoryKvStore::default());
        fixture_with_store(revision, store)
    }

    fn fixture_with_store(revision: u64, store: Arc<dyn KvStore>) -> SsdbCanonicalAmfPort {
        fixture_with_digest(revision, store, "a".repeat(64))
    }

    pub(super) fn fixture_with_digest(
        revision: u64,
        store: Arc<dyn KvStore>,
        digest: String,
    ) -> SsdbCanonicalAmfPort {
        let port = SsdbCanonicalAmfPort::from_canonical_store(store);
        let spec = ServiceSpec {
            service_id: id("inventory"),
            kind: ServiceKind::Mcp,
            tenant_id: id("tenant-a"),
            app_router_id: id("router-a"),
            operations: vec!["tools/call:lookup".into(), "tools/call:update".into()],
            write_operations: vec!["tools/call:update".into()],
            max_payload_bytes: 4096,
            max_result_bytes: 8192,
        };
        port.services.register(&spec, revision).unwrap();
        port.catalogue
            .publish_metadata(&ServiceRecord {
                tenant: id("tenant-a"),
                service: id("inventory"),
                provider: id("ssdb-grid"),
                revision,
                metadata_digest: digest,
            })
            .unwrap();
        port
    }

    #[test]
    fn independent_catalogue_exact_reads_overlap_and_fail_closed() {
        use amf_storage::{Mutation, StoreError};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        struct Tracked {
            inner: MemoryKvStore,
            enabled: AtomicBool,
            entered: AtomicUsize,
            refuse_metadata: AtomicBool,
        }
        impl KvStore for Tracked {
            fn get(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
                if self.enabled.load(SeqCst)
                    && (key.starts_with("services/") || key.starts_with("catalogue/"))
                {
                    self.entered.fetch_add(1, SeqCst);
                    let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
                    while self.entered.load(SeqCst) < 2 {
                        if std::time::Instant::now() >= until {
                            return Err(StoreError::Backend(
                                "independent read did not overlap".into(),
                            ));
                        }
                        std::thread::yield_now();
                    }
                    if key.starts_with("catalogue/") && self.refuse_metadata.load(SeqCst) {
                        return Err(StoreError::Conflict);
                    }
                }
                self.inner.get(key)
            }
            fn scan_prefix(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, StoreError> {
                self.inner.scan_prefix(prefix)
            }
            fn apply(&self, mutations: &[Mutation<'_>]) -> Result<(), StoreError> {
                self.inner.apply(mutations)
            }
        }
        let store = Arc::new(Tracked {
            inner: MemoryKvStore::default(),
            enabled: AtomicBool::new(false),
            entered: AtomicUsize::new(0),
            refuse_metadata: AtomicBool::new(false),
        });
        let port = fixture_with_store(7, store.clone());
        store.enabled.store(true, SeqCst);
        let snapshot = port
            .load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 160)
            .unwrap();
        assert_eq!(snapshot.policy_revision, 7);
        assert_eq!(snapshot.services.len(), 1);
        assert_eq!(store.entered.load(SeqCst), 2);
        store.entered.store(0, SeqCst);
        store.refuse_metadata.store(true, SeqCst);
        assert!(
            port.load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 160)
                .is_err()
        );
        assert_eq!(store.entered.load(SeqCst), 2);
    }

    pub(super) fn canonical_scope(nonce: u8) -> CanonicalInvocationScope {
        CanonicalInvocationScope {
            tenant: "tenant-a".into(),
            caller: "terminal-v4".into(),
            service: "inventory".into(),
            operation: "tools/call:lookup".into(),
            argument_digest: amf_contracts::sha256_digest(b"{}"),
            expires_at_unix: 500,
            nonce: [nonce; 16],
            policy_revision: 7,
        }
    }

    #[test]
    fn exact_guard_authorization_replay_and_revocation_delegate_to_canonical_mh_amf() {
        let port = fixture(7);
        let scope = canonical_scope(1);
        let canonical = to_invocation_scope(&scope).unwrap();
        port.guard.insert(&mh_amf::grant_for(canonical)).unwrap();
        assert_eq!(port.authorize(&scope, 100), Ok(()));
        assert_eq!(
            port.authorize(&scope, 100),
            Err(CanonicalGuardDenial::Replay)
        );
        assert_eq!(port.revoke(&scope), Ok(true));
        let revoked = canonical_scope(2);
        let revoked_scope = to_invocation_scope(&revoked).unwrap();
        port.guard
            .insert(&mh_amf::grant_for(revoked_scope))
            .unwrap();
        assert_eq!(port.revoke(&revoked), Ok(true));
        assert_eq!(
            port.authorize(&revoked, 100),
            Err(CanonicalGuardDenial::Revoked)
        );
    }

    #[test]
    fn reopened_composition_uses_same_canonical_table_without_reissuing_grants() {
        let store: Arc<dyn KvStore> = Arc::new(MemoryKvStore::default());
        let first = fixture_with_store(7, Arc::clone(&store));
        let scope = canonical_scope(15);
        first
            .guard
            .insert(&mh_amf::grant_for(to_invocation_scope(&scope).unwrap()))
            .unwrap();
        assert_eq!(first.authorize(&scope, 100), Ok(()));
        let before = first
            .load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 400)
            .unwrap();
        drop(first);
        let reopened = SsdbCanonicalAmfPort::from_canonical_store(store);
        let after = reopened
            .load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 400)
            .unwrap();
        assert_eq!(before.digest(), after.digest());
        assert_eq!(
            reopened.authorize(&scope, 100),
            Err(CanonicalGuardDenial::Replay)
        );
        assert!(reopened.authorize(&canonical_scope(16), 100).is_err());
        assert!(
            reopened
                .load_catalogue_snapshot("tenant-a", "router-b", 7, 100, 400)
                .is_err()
        );
    }

    /// Only the disposable runner may enable this test. The two phases
    /// execute in distinct processes across an actual native engine restart.
    #[test]
    #[ignore = "requires a newly enrolled disposable native SSDB engine"]
    fn native_ssdb_disposable_restart() {
        let root = std::path::PathBuf::from(std::env::var_os("AMF_LAB_ROOT").unwrap());
        let connection = std::path::PathBuf::from(std::env::var_os("AMF_LAB_CONNECTION").unwrap());
        assert!(root.is_absolute());
        assert!(
            root.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("mhv2-amf-native.")
        );
        assert_eq!(
            std::fs::read_to_string(root.join("fixture-marker")).unwrap(),
            "AMF_DISPOSABLE_NATIVE_V1\n"
        );
        assert!(
            connection
                .canonicalize()
                .unwrap()
                .starts_with(root.canonicalize().unwrap().join("db"))
        );
        let port = SsdbCanonicalAmfPort::open(&connection, "amf-lab").unwrap();
        let phase = std::env::var("AMF_LAB_PHASE").unwrap();
        // Isolate the signed custody/dispatch/restart contract from the
        // unrelated primitive, revocation and catalogue negative cases.
        // Each scenario uses its own disposable enrollment at the same quota.
        let scenario = std::env::var("AMF_LAB_SCENARIO").unwrap_or_else(|_| "combined".into());
        if scenario == "publisher-archive" {
            super::publisher_trust::archive_phase(Arc::new(port), &phase);
            return;
        }
        if scenario == "publisher-only" {
            match phase.as_str() {
                "seed" => super::publisher_trust::native_phase(Arc::new(port), true),
                "check" => super::publisher_trust::native_phase(Arc::new(port), false),
                _ => panic!("invalid native phase"),
            }
            return;
        }
        if scenario == "signed-only" {
            match phase.as_str() {
                "seed" => {
                    let spec = ServiceSpec {
                        service_id: id("inventory"),
                        kind: ServiceKind::Mcp,
                        tenant_id: id("tenant-a"),
                        app_router_id: id("router-a"),
                        operations: vec!["tools/call:lookup".into(), "tools/call:update".into()],
                        write_operations: vec!["tools/call:update".into()],
                        max_payload_bytes: 4096,
                        max_result_bytes: 8192,
                    };
                    port.services.register(&spec, 7).unwrap();
                    port.catalogue
                        .publish_metadata(&ServiceRecord {
                            tenant: id("tenant-a"),
                            service: id("inventory"),
                            provider: id("ssdb-grid"),
                            revision: 7,
                            metadata_digest: super::signed_node_tests::signed_fixture()
                                .manifest
                                .metadata_digest()
                                .unwrap(),
                        })
                        .unwrap();
                    super::signed_node_tests::native_phase(Arc::new(port), &root, true);
                }
                "check" => super::signed_node_tests::native_phase(Arc::new(port), &root, false),
                _ => panic!("invalid native phase"),
            }
            return;
        }
        if scenario == "combined-windowed" && phase == "quota-boundary" {
            super::signed_node_tests::check_persisted_wake_limit(Arc::new(port));
            return;
        }
        assert!(matches!(
            scenario.as_str(),
            "combined" | "combined-windowed" | "catalogue-only"
        ));
        let scope = canonical_scope(17);
        let revoked = canonical_scope(18);
        match phase.as_str() {
            "seed" => {
                // Isolate the actual native storage prerequisite before
                // exercising higher-level canonical service registration.
                // Never print the underlying backend error or descriptor.
                let probe = SsdbKvStore::open_table(&connection, "amf-lab").unwrap();
                let key = "lab/native-primitive";
                let got = probe.get(key);
                assert!(got.is_ok(), "native table exact select failed");
                assert!(got.unwrap().is_none());
                assert!(
                    probe.scan_prefix("lab/").is_ok(),
                    "native projection scan failed"
                );
                if let Err(error) = probe.compare_put(key, None, b"fixture") {
                    use amf_storage::StoreError;
                    let class = match error {
                        StoreError::Conflict => "conflict",
                        StoreError::Indeterminate => "indeterminate",
                        StoreError::InvalidKey => "invalid-key",
                        StoreError::Capacity => "capacity",
                        StoreError::Corrupt => "corrupt",
                        StoreError::Backend(ref detail)
                            if detail == "the request could not be encoded or signed" =>
                        {
                            "request-encoding"
                        }
                        StoreError::Backend(ref detail)
                            if detail == "the listener queue is full; no request was sent" =>
                        {
                            "busy"
                        }
                        StoreError::Backend(_) => "backend",
                        _ => "other",
                    };
                    panic!("native compare-insert failed: {class}");
                }
                assert_eq!(probe.get(key).unwrap(), Some(b"fixture".to_vec()));
                assert!(
                    probe.compare_delete(key, b"fixture").is_ok(),
                    "native compare-delete failed"
                );
                assert!(probe.get(key).unwrap().is_none());
                let spec = ServiceSpec {
                    service_id: id("inventory"),
                    kind: ServiceKind::Mcp,
                    tenant_id: id("tenant-a"),
                    app_router_id: id("router-a"),
                    operations: vec!["tools/call:lookup".into(), "tools/call:update".into()],
                    write_operations: vec!["tools/call:update".into()],
                    max_payload_bytes: 4096,
                    max_result_bytes: 8192,
                };
                port.services.register(&spec, 7).unwrap();
                port.catalogue
                    .publish_metadata(&ServiceRecord {
                        tenant: id("tenant-a"),
                        service: id("inventory"),
                        provider: id("ssdb-grid"),
                        revision: 7,
                        metadata_digest: super::signed_node_tests::signed_fixture()
                            .manifest
                            .metadata_digest()
                            .unwrap(),
                    })
                    .unwrap();
                for item in [&scope, &revoked] {
                    port.guard
                        .insert(&mh_amf::grant_for(to_invocation_scope(item).unwrap()))
                        .unwrap();
                }
                assert_eq!(port.authorize(&scope, 100), Ok(()));
                assert_eq!(port.revoke(&revoked), Ok(true));
                let pin = port
                    .load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 400)
                    .unwrap();
                std::fs::write(root.join("catalogue-digest"), pin.digest()).unwrap();
                if matches!(scenario.as_str(), "combined" | "combined-windowed") {
                    super::signed_node_tests::native_phase(Arc::new(port), &root, true);
                }
            }
            "check" => {
                let pin = port
                    .load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 400)
                    .unwrap();
                assert_eq!(
                    std::fs::read(root.join("catalogue-digest")).unwrap(),
                    pin.digest().as_bytes()
                );
                assert_eq!(
                    port.authorize(&scope, 100),
                    Err(CanonicalGuardDenial::Replay)
                );
                assert_eq!(
                    port.authorize(&revoked, 100),
                    Err(CanonicalGuardDenial::Revoked)
                );
                assert!(port.authorize(&canonical_scope(19), 100).is_err());
                assert!(
                    port.load_catalogue_snapshot("tenant-a", "router-b", 7, 100, 400)
                        .is_err()
                );
                if matches!(scenario.as_str(), "combined" | "combined-windowed") {
                    super::signed_node_tests::native_phase(Arc::new(port), &root, false);
                }
            }
            _ => panic!("invalid disposable test phase"),
        }
    }

    #[test]
    fn snapshot_rejects_service_replacement_between_scan_and_lookup() {
        use amf_storage::{Mutation, StoreError};
        use std::sync::atomic::{AtomicBool, Ordering};

        struct ReplaceOnLookup {
            inner: Arc<dyn KvStore>,
            armed: AtomicBool,
        }
        impl KvStore for ReplaceOnLookup {
            fn get(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
                if key == "services/tenant-a|router-a|inventory"
                    && self.armed.swap(false, Ordering::SeqCst)
                {
                    let registry = DurableServiceRegistry::from_store(Arc::clone(&self.inner));
                    let mut replacement = registry
                        .lookup(&id("tenant-a"), &id("router-a"), &id("inventory"))
                        .unwrap()
                        .unwrap()
                        .spec;
                    replacement.operations = vec!["tools/call:replacement".into()];
                    replacement.write_operations.clear();
                    registry.register(&replacement, 8).unwrap();
                    DurableCatalogue::from_store(Arc::clone(&self.inner))
                        .publish_metadata(&ServiceRecord {
                            tenant: id("tenant-a"),
                            service: id("inventory"),
                            provider: id("ssdb-grid"),
                            revision: 8,
                            metadata_digest: "b".repeat(64),
                        })
                        .unwrap();
                }
                self.inner.get(key)
            }
            fn scan_prefix(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, StoreError> {
                self.inner.scan_prefix(prefix)
            }
            fn apply(&self, mutations: &[Mutation<'_>]) -> Result<(), StoreError> {
                self.inner.apply(mutations)
            }
        }
        let raw: Arc<dyn KvStore> = Arc::new(MemoryKvStore::default());
        let _ = fixture_with_store(7, Arc::clone(&raw));
        let port = SsdbCanonicalAmfPort::from_canonical_store(Arc::new(ReplaceOnLookup {
            inner: raw,
            armed: AtomicBool::new(true),
        }));
        assert_eq!(
            port.load_catalogue_snapshot("tenant-a", "router-a", 7, 100, 400),
            Err(CanonicalRuntimeError::CatalogueRevisionMismatch)
        );
        // A fresh read can observe the complete replacement normally.
        let fresh = port
            .load_catalogue_snapshot("tenant-a", "router-a", 8, 100, 400)
            .unwrap();
        assert_eq!(fresh.policy_revision, 8);
        assert_eq!(
            fresh.services[0].operations[0].name,
            "tools/call:replacement"
        );
    }

    #[test]
    fn snapshot_reads_canonical_durable_services_and_metadata_catalogue() {
        let port = fixture(7);
        let snapshot = port
            .load_catalogue_snapshot("tenant-a", "router-a", 3, 100, 400)
            .unwrap();
        assert_eq!(snapshot.policy_revision, 7);
        assert_eq!(snapshot.generation, 3);
        assert_eq!(snapshot.services.len(), 1);
        let service = &snapshot.services[0];
        assert_eq!(service.service_id, "inventory");
        assert_eq!(service.provider_id, "ssdb-grid");
        assert_eq!(service.metadata_digest, "a".repeat(64));
        assert_eq!(service.max_result_bytes, 8192);
        assert_eq!(
            service
                .operations
                .iter()
                .find(|op| op.name == "tools/call:update")
                .unwrap()
                .effect,
            AmfEffect::Write
        );
    }

    #[test]
    fn snapshot_rejects_mismatched_service_and_catalogue_revisions() {
        let port = fixture(7);
        let record = ServiceRecord {
            tenant: id("tenant-a"),
            service: id("inventory"),
            provider: id("ssdb-grid"),
            revision: 8,
            metadata_digest: "b".repeat(64),
        };
        port.catalogue.publish_metadata(&record).unwrap();
        assert_eq!(
            port.load_catalogue_snapshot("tenant-a", "router-a", 4, 100, 400),
            Err(CanonicalRuntimeError::CatalogueRevisionMismatch)
        );
    }

    #[test]
    fn workflow_planning_delegates_to_canonical_mh_amf_planner() {
        let port = fixture(7);
        let definition = AmfWorkflowDefinition {
            tenant: "tenant-a".into(),
            app_router: "router-a".into(),
            workflow_id: "inventory-daily".into(),
            revision: 1,
            trigger_event: "schedule.daily".into(),
            steps: vec![
                mini_horizon_v2::amf_adapter::AmfWorkflowStep {
                    step_id: "update".into(),
                    service_id: "inventory".into(),
                    operation: "tools/call:update".into(),
                    depends_on: vec!["lookup".into()],
                    effect: AmfEffect::Write,
                    exact_action_approval: true,
                    max_attempts: 2,
                    timeout_seconds: 30,
                    max_input_bytes: 1024,
                    max_output_bytes: 2048,
                },
                mini_horizon_v2::amf_adapter::AmfWorkflowStep {
                    step_id: "lookup".into(),
                    service_id: "inventory".into(),
                    operation: "tools/call:lookup".into(),
                    depends_on: vec![],
                    effect: AmfEffect::Read,
                    exact_action_approval: false,
                    max_attempts: 1,
                    timeout_seconds: 20,
                    max_input_bytes: 1024,
                    max_output_bytes: 2048,
                },
            ],
        };
        let plan = port.plan_workflow(&definition).unwrap();
        assert_eq!(plan.topological_order, vec!["lookup", "update"]);
        assert_eq!(plan.approval_required_steps, vec!["update"]);
    }

    struct AllowEffect;

    impl AmfEffectBoundary for AllowEffect {
        fn authorize_effect(
            &self,
            _pin: &AmfCataloguePin,
            _scope: &CanonicalInvocationScope,
            _effect: AmfEffect,
            _now_unix: u64,
        ) -> Result<(), AmfEffectDenial> {
            Ok(())
        }
    }

    #[test]
    fn v2_adapter_uses_real_canonical_port_and_keeps_effect_authority_separate() {
        let port = Arc::new(fixture(7));
        let mut adapter = port.build_adapter(300);
        port.refresh_catalogue(&mut adapter, "tenant-a", "router-a", 3, 100, 300)
            .unwrap();

        let make_request = || AmfInvocationRequest {
            tenant: "tenant-a",
            app_router: "router-a",
            caller: "terminal-v4",
            service: "inventory",
            operation: "tools/call:lookup",
            payload: b"{}",
            expires_at_unix: 250,
            nonce: [4; 16],
            policy_revision: 7,
        };
        let request = make_request();
        let scope = CanonicalInvocationScope {
            tenant: request.tenant.into(),
            caller: request.caller.into(),
            service: request.service.into(),
            operation: request.operation.into(),
            argument_digest: amf_contracts::sha256_digest(request.payload),
            expires_at_unix: request.expires_at_unix,
            nonce: request.nonce,
            policy_revision: request.policy_revision,
        };
        let canonical = to_invocation_scope(&scope).unwrap();
        port.guard.insert(&mh_amf::grant_for(canonical)).unwrap();

        assert!(matches!(
            adapter.authorize(make_request(), None, 100),
            Err(AmfAdapterError::EffectBoundaryUnavailable)
        ));
        let effect = AllowEffect;
        let proof = adapter
            .authorize(make_request(), Some(&effect), 100)
            .unwrap();
        assert_eq!(adapter.revalidate_proof(&proof, Some(&effect), 110), Ok(()));
        assert!(matches!(
            adapter.authorize(make_request(), Some(&effect), 100),
            Err(AmfAdapterError::GuardDenied)
        ));
    }

    #[test]
    fn production_open_fails_closed_when_enrolled_ssdb_connection_is_missing() {
        assert!(matches!(
            SsdbCanonicalAmfPort::open("/tmp/mh-amf-runtime-no-such-connection", "tenant_amf"),
            Err(CanonicalRuntimeError::StorageUnavailable)
        ));
    }

    use gateway::{Call, ClientCall, Denial, Destination, Identity, Node, Principal, Session};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    pub(super) struct Accounts(pub(super) AtomicUsize);
    pub(super) fn principal() -> Principal {
        Principal {
            tenant: "tenant-a".into(),
            router: "router-a".into(),
            ship: "ship-a".into(),
            pilot: "pilot-a".into(),
            expires: 4_000_000_000,
        }
    }
    impl Identity for Accounts {
        fn resolve(&self, pin: &[u8; 32], _: u64) -> Option<Principal> {
            (*pin == [1; 32]
                && self
                    .0
                    .fetch_update(SeqCst, SeqCst, |v| v.checked_sub(1))
                    .is_ok())
            .then(principal)
        }
    }
    #[derive(Default)]
    pub(super) struct Target {
        checks: AtomicUsize,
        pub(super) executions: AtomicUsize,
        deny_second: bool,
    }
    impl AmfEffectBoundary for Target {
        fn authorize_effect(
            &self,
            _: &AmfCataloguePin,
            scope: &CanonicalInvocationScope,
            _: AmfEffect,
            _: u64,
        ) -> Result<(), AmfEffectDenial> {
            assert_eq!(scope.caller, principal().caller().unwrap());
            if self.checks.fetch_add(1, SeqCst) == 1 && self.deny_second {
                Err(AmfEffectDenial::Denied)
            } else {
                Ok(())
            }
        }
    }
    impl Destination for Target {
        fn execute(&self, p: &Principal, c: &Call<'_>) -> Result<Vec<u8>, Denial> {
            assert_eq!(p, &principal());
            self.executions.fetch_add(1, SeqCst);
            Ok(c.payload.to_vec())
        }
    }
    pub(super) fn session() -> Session<'static> {
        Session {
            pin: &[1; 32],
            ship: "ship-a",
            pilot: "pilot-a",
        }
    }
    fn node(port: Arc<SsdbCanonicalAmfPort>, accounts: Arc<Accounts>, target: Arc<Target>) -> Node {
        Node::new(
            port,
            "tenant-a".into(),
            "router-a".into(),
            Some(accounts),
            Some(target),
        )
    }
    #[test]
    fn discovery_requires_current_exact_session_and_stops_closed() {
        let port = Arc::new(fixture(7));
        let mut offline = Node::new(
            port.clone(),
            "tenant-a".into(),
            "router-a".into(),
            None,
            None,
        );
        assert!(matches!(offline.observe(&session()), Err(Denial::Offline)));
        let mut n = node(
            port,
            Arc::new(Accounts(AtomicUsize::new(20))),
            Arc::default(),
        );
        for bad in [
            Session {
                ship: "ship-b",
                ..session()
            },
            Session {
                pilot: "pilot-b",
                ..session()
            },
            Session {
                pin: &[2; 32],
                ..session()
            },
        ] {
            assert!(matches!(n.observe(&bad), Err(Denial::Identity)));
        }
        let status = n.observe(&session()).unwrap();
        assert_eq!(status.pin.policy_revision, 7);
        assert_eq!(status.services[0].service_id, "inventory");
        n.stop();
        assert!(matches!(n.observe(&session()), Err(Denial::Offline)));
    }

    #[test]
    fn checked_dispatch_uses_current_snapshot_and_never_consumes_on_bad_preflight() {
        let port = Arc::new(fixture(7));
        let accounts = Arc::new(Accounts(AtomicUsize::new(100)));
        let target = Arc::new(Target::default());
        let mut n = node(port.clone(), accounts.clone(), target.clone());
        let pin = n.observe(&session()).unwrap().pin;
        let mut grant = canonical_scope(50);
        grant.expires_at_unix = pin.expires_at_unix - 1;
        grant.caller = principal().caller().unwrap();
        port.guard
            .insert(&mh_amf::grant_for(to_invocation_scope(&grant).unwrap()))
            .unwrap();
        let make = |digest| ClientCall {
            revision: pin.policy_revision,
            digest,
            service: "inventory",
            operation: "tools/call:lookup",
            payload: b"{}",
            expires: grant.expires_at_unix,
            nonce: [50; 16],
        };
        assert!(matches!(
            n.dispatch_checked(&session(), &make("wrong"), |_| -> Result<(), Denial> {
                panic!("stale preflight ran")
            }),
            Err(Denial::Stale)
        ));
        assert!(matches!(
            n.dispatch_checked(&session(), &make(&pin.digest), |o| {
                assert_eq!(o.pin.digest, pin.digest);
                assert_eq!(o.services[0].service_id, "inventory");
                Err::<(), _>(Denial::Destination)
            }),
            Err(Denial::Destination)
        ));
        assert_eq!(target.checks.load(SeqCst), 0);
        assert!(matches!(
            n.dispatch_checked(&session(), &make(&pin.digest), |_| {
                accounts.0.store(0, SeqCst);
                Ok(())
            }),
            Err(Denial::Identity)
        ));
        assert_eq!(target.checks.load(SeqCst), 0);
        accounts.0.store(100, SeqCst);
        let (result, metadata, used) = n
            .dispatch_checked(&session(), &make(&pin.digest), |o| {
                Ok(o.services[0].metadata_digest.clone())
            })
            .unwrap();
        assert_eq!(result, b"{}".to_vec());
        assert_eq!(metadata, "a".repeat(64));
        assert_eq!(used.digest, pin.digest);
        assert_eq!(target.executions.load(SeqCst), 1);
        assert!(
            n.dispatch_checked(&session(), &make(&pin.digest), |_| Ok(()))
                .is_err()
        );
        assert_eq!(target.executions.load(SeqCst), 1);
    }

    #[test]
    fn checked_dispatch_removes_only_redundant_catalogue_scan() {
        use amf_storage::{Mutation, StoreError};
        struct Counted {
            inner: Arc<dyn KvStore>,
            service_scans: AtomicUsize,
        }
        impl KvStore for Counted {
            fn get(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
                self.inner.get(key)
            }
            fn scan_prefix(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, StoreError> {
                if prefix == "services/" {
                    self.service_scans.fetch_add(1, SeqCst);
                }
                self.inner.scan_prefix(prefix)
            }
            fn apply(&self, mutations: &[Mutation<'_>]) -> Result<(), StoreError> {
                self.inner.apply(mutations)
            }
        }
        for checked in [false, true] {
            let storage = Arc::new(Counted {
                inner: Arc::new(MemoryKvStore::default()),
                service_scans: AtomicUsize::new(0),
            });
            let port = Arc::new(fixture_with_store(7, storage.clone()));
            let target = Arc::new(Target::default());
            let mut n = node(
                port.clone(),
                Arc::new(Accounts(AtomicUsize::new(100))),
                target.clone(),
            );
            let pin = n.observe(&session()).unwrap().pin;
            let mut grant = canonical_scope(53);
            grant.expires_at_unix = pin.expires_at_unix - 1;
            grant.caller = principal().caller().unwrap();
            port.guard
                .insert(&mh_amf::grant_for(to_invocation_scope(&grant).unwrap()))
                .unwrap();
            storage.service_scans.store(0, SeqCst);
            if checked {
                let request = ClientCall {
                    revision: pin.policy_revision,
                    digest: &pin.digest,
                    service: "inventory",
                    operation: "tools/call:lookup",
                    payload: b"{}",
                    expires: grant.expires_at_unix,
                    nonce: [53; 16],
                };
                let (result, _, _) = n
                    .dispatch_checked(&session(), &request, |_| Ok(()))
                    .unwrap();
                assert_eq!(result, b"{}".to_vec());
            } else {
                let observed = n.observe(&session()).unwrap();
                let call = Call {
                    pin: &observed.pin,
                    service: "inventory",
                    operation: "tools/call:lookup",
                    payload: b"{}",
                    expires: grant.expires_at_unix,
                    nonce: [53; 16],
                };
                assert_eq!(n.dispatch(&session(), &call), Ok(b"{}".to_vec()));
            }
            assert_eq!(
                storage.service_scans.load(SeqCst),
                if checked { 2 } else { 3 }
            );
            assert_eq!(target.checks.load(SeqCst), 2);
            assert_eq!(target.executions.load(SeqCst), 1);
        }
    }

    #[test]
    fn terminal_dispatch_consumes_exact_grant_and_rechecks_both_authorities() {
        for scenario in [
            "success",
            "revoked",
            "effect",
            "missing",
            "wrong-ship",
            "stale",
        ] {
            let port = Arc::new(fixture(7));
            let target = Arc::new(Target {
                deny_second: scenario == "effect",
                ..Default::default()
            });
            let accounts = Arc::new(Accounts(AtomicUsize::new(if scenario == "revoked" {
                3
            } else {
                30
            })));
            let mut n = node(port.clone(), accounts, target.clone());
            let mut pin = n.observe(&session()).unwrap().pin;
            if scenario == "stale" {
                pin.digest = "0".repeat(64);
            }
            let call = Call {
                pin: &pin,
                service: "inventory",
                operation: "tools/call:lookup",
                payload: b"{}",
                expires: pin.expires_at_unix - 1,
                nonce: [9; 16],
            };
            let mut grant = canonical_scope(9);
            grant.expires_at_unix = call.expires;
            let mut owner = principal();
            if scenario == "wrong-ship" {
                owner.ship = "other".into();
            }
            grant.caller = owner.caller().unwrap();
            if scenario != "missing" {
                port.guard
                    .insert(&mh_amf::grant_for(to_invocation_scope(&grant).unwrap()))
                    .unwrap();
            }
            let result = n.dispatch(&session(), &call);
            match scenario {
                "success" => {
                    assert_eq!(result, Ok(b"{}".to_vec()));
                    assert_eq!(target.checks.load(SeqCst), 2);
                    assert_eq!(
                        n.dispatch(&session(), &call),
                        Err(Denial::Adapter(AmfAdapterError::GuardDenied))
                    );
                }
                "revoked" => assert_eq!(result, Err(Denial::Identity)),
                "effect" => assert_eq!(result, Err(Denial::Adapter(AmfAdapterError::EffectDenied))),
                "stale" => assert_eq!(result, Err(Denial::Stale)),
                _ => assert_eq!(result, Err(Denial::Adapter(AmfAdapterError::GuardDenied))),
            }
            assert_eq!(
                target.executions.load(SeqCst),
                usize::from(scenario == "success")
            );
        }
    }
}

// Signed mode uses the real canonical Guard and catalogue implementation.
// This fixture uses an in-memory canonical store and public test key.
#[cfg(test)]
mod signed_node_tests {
    use super::tests::*;
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use gateway::{Call, ConnectorCatalogue, Denial, Node};
    use mini_horizon_v2::amf_adapter::AmfAdapterError;
    use mini_horizon_v2::amf_adapter::connector::{
        ConnectorError, ConnectorFamily, ConnectorManifest, ConnectorPublisherTrust,
        SignedConnector,
    };
    use mini_horizon_v2::contracts::{PublisherId, PublisherKeyId, TenantId};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    struct Current {
        signed: SignedConnector,
        remaining_checks: AtomicUsize,
    }
    impl ConnectorPublisherTrust for Current {
        fn public_key(&self, m: &ConnectorManifest) -> Option<[u8; 32]> {
            (m == &self.signed.manifest
                && self
                    .remaining_checks
                    .fetch_update(SeqCst, SeqCst, |v| v.checked_sub(1))
                    .is_ok())
            .then(|| SigningKey::from_bytes(&[91; 32]).verifying_key().to_bytes())
        }
    }
    impl ConnectorCatalogue for Current {
        fn current(&self, tenant: &str, router: &str, service: &str) -> Option<SignedConnector> {
            let m = &self.signed.manifest;
            (tenant == m.tenant.as_str() && router == m.app_router && service == m.service_id)
                .then(|| self.signed.clone())
        }
    }
    pub(super) fn signed_fixture() -> SignedConnector {
        let manifest = ConnectorManifest {
            format: 1,
            family: ConnectorFamily::Infrastructure,
            publisher: PublisherId::new("fixture.publisher").unwrap(),
            key: PublisherKeyId::new("fixture.key").unwrap(),
            tenant: TenantId::new("tenant-a").unwrap(),
            app_router: "router-a".into(),
            service_id: "inventory".into(),
            provider_id: "ssdb-grid".into(),
            revision: 7,
            generation: 7,
            policy_revision: 7,
            issued_at_unix: 1,
            expires_at_unix: 4_000_000_000,
            max_payload_bytes: 4096,
            max_result_bytes: 8192,
            operations: [
                ("tools/call:lookup".into(), AmfEffect::Read),
                ("tools/call:update".into(), AmfEffect::Write),
            ]
            .into(),
        };
        let signature = SigningKey::from_bytes(&[91; 32])
            .sign(&manifest.signing_bytes().unwrap())
            .to_bytes();
        SignedConnector {
            manifest,
            signature,
        }
    }

    // Disposable, read-only proof that a restart cannot reset the
    // enrolled 100-wake window. Do not use this probe in production.
    pub(super) fn check_persisted_wake_limit(port: Arc<SsdbCanonicalAmfPort>) {
        use crate::connector_custody::ConnectorReadError;
        let signed = signed_fixture();
        let trust = Arc::new(Current {
            signed: signed.clone(),
            remaining_checks: AtomicUsize::new(100),
        });
        let custody = port.connector_catalogue(trust).unwrap();
        let mut denied = false;
        // At least one wake was spent by seed before the real engine restart.
        // Therefore strictly fewer than 100 further successful reads are allowed.
        for _ in 0..100 {
            match custody.read_current("tenant-a", "router-a", "inventory") {
                Ok(Some(actual)) => assert_eq!(actual, signed),
                Err(ConnectorReadError::StorageUnavailable) => {
                    denied = true;
                    break;
                }
                other => panic!("unexpected recovery read outcome: {:?}", other.err()),
            }
        }
        assert!(denied, "restart reset the pinned wake limit");
        assert!(
            custody
                .current("tenant-a", "router-a", "inventory")
                .is_none()
        );
        eprintln!("AMF-RESTART-WAKE-LIMIT-PRESERVED");
    }

    // Actual native SSDB: use the same independently authorized disposable
    // engine and a real restart, preserving the original exact grant checks.
    pub(super) fn native_phase(
        port: Arc<SsdbCanonicalAmfPort>,
        root: &std::path::Path,
        seed: bool,
    ) {
        let signed = signed_fixture();
        let row =
            connector_custody::connector_record_key("tenant-a", "router-a", "inventory").unwrap();
        let bytes = signed.encode().unwrap();
        // Test-only issuer writes exactly one disposable row. The production
        // reader cannot create, replace or delete a record.
        if seed {
            port.connector_store
                .as_ref()
                .unwrap()
                .compare_put(&row, None, &bytes)
                .unwrap();
        }
        let trust = Arc::new(Current {
            signed: signed.clone(),
            remaining_checks: AtomicUsize::new(100),
        });
        let custody = port.connector_catalogue(trust).unwrap();
        assert_eq!(
            custody.current("tenant-a", "router-a", "inventory"),
            Some(signed)
        );
        assert!(
            custody
                .current("tenant-a", "router-b", "inventory")
                .is_none()
        );
        let target = Arc::new(Target::default());
        let mut node = Node::new_signed(
            port.clone(),
            "tenant-a".into(),
            "router-a".into(),
            Some(Arc::new(Accounts(AtomicUsize::new(20)))),
            Some(target.clone()),
            custody,
        );
        let pin = node.observe(&session()).unwrap().pin;
        let expiry_path = root.join("signed-call-expiry");
        let expires = if seed {
            let expiry = pin.expires_at_unix - 1;
            std::fs::write(&expiry_path, expiry.to_string()).unwrap();
            expiry
        } else {
            std::fs::read_to_string(&expiry_path)
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        let call = gateway::ClientCall {
            revision: pin.policy_revision,
            digest: &pin.digest,
            service: "inventory",
            operation: "tools/call:lookup",
            payload: b"{}",
            expires,
            nonce: [45; 16],
        };
        let mut grant = canonical_scope(45);
        grant.expires_at_unix = expires;
        grant.caller = principal().caller().unwrap();
        if seed {
            port.guard
                .insert(&mh_amf::grant_for(to_invocation_scope(&grant).unwrap()))
                .unwrap();
            let (result, metadata, used) = node
                .dispatch_checked(&session(), &call, |o| {
                    Ok(o.services[0].metadata_digest.clone())
                })
                .unwrap();
            assert_eq!(result, b"{}".to_vec());
            assert_eq!(
                metadata,
                signed_fixture().manifest.metadata_digest().unwrap()
            );
            assert_eq!(used.digest, pin.digest);
            assert_eq!(target.executions.load(SeqCst), 1);
        } else {
            // Exact same unexpired native Guard grant remains consumed across
            // process and engine restart, regardless of a newly loaded manifest.
            let outcome = node.dispatch_checked(&session(), &call, |_| Ok(()));
            if std::env::var("AMF_LAB_SCENARIO").as_deref() == Ok("combined-windowed") {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs();
                assert!(
                    now >= call.expires,
                    "the original call must really have expired"
                );
                assert!(matches!(outcome, Err(Denial::Stale)));
            } else {
                assert!(matches!(
                    outcome,
                    Err(Denial::Connector(ConnectorError::Adapter(
                        AmfAdapterError::GuardDenied
                    )))
                ));
            }
            assert_eq!(target.executions.load(SeqCst), 0);
        }
    }

    #[test]
    fn durable_reader_checks_exact_row_and_never_uses_embedded_trust() {
        let signed = signed_fixture();
        let store: Arc<dyn KvStore> = Arc::new(amf_storage::MemoryKvStore::default());
        let port = Arc::new(fixture_with_digest(
            7,
            store.clone(),
            signed.manifest.metadata_digest().unwrap(),
        ));
        let trust = Arc::new(Current {
            signed: signed.clone(),
            remaining_checks: AtomicUsize::new(100),
        });
        let reader = port.connector_catalogue(trust).unwrap();
        let key =
            connector_custody::connector_record_key("tenant-a", "router-a", "inventory").unwrap();
        let alternate =
            connector_custody::connector_record_key("tenant-a", "router-b", "inventory").unwrap();
        assert_ne!(key, alternate);
        assert!(
            reader
                .current("tenant-a", "router-a", "inventory")
                .is_none()
        );
        let bytes = signed.encode().unwrap();
        store.compare_put(&alternate, None, &bytes).unwrap();
        assert!(
            reader
                .current("tenant-a", "router-b", "inventory")
                .is_none()
        );
        store.compare_put(&key, None, &bytes).unwrap();
        assert_eq!(
            reader.current("tenant-a", "router-a", "inventory"),
            Some(signed.clone())
        );
        let mut bad = signed;
        bad.signature[0] ^= 1;
        store
            .compare_put(&key, Some(&bytes), &bad.encode().unwrap())
            .unwrap();
        let mut node = Node::new_signed(
            port,
            "tenant-a".into(),
            "router-a".into(),
            Some(Arc::new(Accounts(AtomicUsize::new(20)))),
            Some(Arc::new(Target::default())),
            reader,
        );
        assert!(matches!(
            node.observe(&session()),
            Err(Denial::Connector(ConnectorError::InvalidSignature))
        ));
    }

    #[test]
    fn result_release_checks_current_exact_scope_without_unrelated_discovery() {
        use amf_core::services::{ServiceKind, ServiceSpec};
        use std::sync::atomic::AtomicBool;
        struct Two {
            inventory: SignedConnector,
            extra: SignedConnector,
            inventory_revoked: AtomicBool,
            extra_revoked: AtomicBool,
        }
        impl ConnectorPublisherTrust for Two {
            fn public_key(&self, m: &ConnectorManifest) -> Option<[u8; 32]> {
                ((m == &self.inventory.manifest && !self.inventory_revoked.load(SeqCst))
                    || (m == &self.extra.manifest && !self.extra_revoked.load(SeqCst)))
                .then(|| SigningKey::from_bytes(&[91; 32]).verifying_key().to_bytes())
            }
        }
        impl ConnectorCatalogue for Two {
            fn current(
                &self,
                tenant: &str,
                router: &str,
                service: &str,
            ) -> Option<SignedConnector> {
                [&self.inventory, &self.extra]
                    .into_iter()
                    .find(|signed| {
                        signed.manifest.tenant.as_str() == tenant
                            && signed.manifest.app_router == router
                            && signed.manifest.service_id == service
                    })
                    .cloned()
            }
        }
        let inventory = signed_fixture();
        let mut extra = inventory.clone();
        extra.manifest.service_id = "extra".into();
        extra.signature = SigningKey::from_bytes(&[91; 32])
            .sign(&extra.manifest.signing_bytes().unwrap())
            .to_bytes();
        let store: Arc<dyn KvStore> = Arc::new(amf_storage::MemoryKvStore::default());
        let port = Arc::new(fixture_with_digest(
            7,
            store.clone(),
            inventory.manifest.metadata_digest().unwrap(),
        ));
        let id = |s: &str| Identifier::parse(s).unwrap();
        DurableServiceRegistry::from_store(store.clone())
            .register(
                &ServiceSpec {
                    service_id: id("extra"),
                    kind: ServiceKind::Mcp,
                    tenant_id: id("tenant-a"),
                    app_router_id: id("router-a"),
                    operations: vec!["tools/call:lookup".into(), "tools/call:update".into()],
                    write_operations: vec!["tools/call:update".into()],
                    max_payload_bytes: 4096,
                    max_result_bytes: 8192,
                },
                7,
            )
            .unwrap();
        DurableCatalogue::from_store(store)
            .publish_metadata(&amf_core::ServiceRecord {
                tenant: id("tenant-a"),
                service: id("extra"),
                provider: id("ssdb-grid"),
                revision: 7,
                metadata_digest: extra.manifest.metadata_digest().unwrap(),
            })
            .unwrap();
        let trust = Arc::new(Two {
            inventory,
            extra,
            inventory_revoked: AtomicBool::new(false),
            extra_revoked: AtomicBool::new(false),
        });
        let accounts = Arc::new(Accounts(AtomicUsize::new(100)));
        let mut node = Node::new_signed(
            port,
            "tenant-a".into(),
            "router-a".into(),
            Some(accounts.clone()),
            None,
            trust.clone(),
        );
        let prior = node.observe(&session()).unwrap().pin;
        let expires = prior.expires_at_unix - 1;
        trust.extra_revoked.store(true, SeqCst);
        assert!(node.observe(&session()).is_err());
        // Result release is not a discovery of another service. It still
        // refreshes the whole catalogue and verifies both current identities.
        let current = node
            .revalidate_effect_result(&session(), &prior, "inventory", expires)
            .unwrap();
        assert_eq!(current.digest, prior.digest);
        assert!(
            node.revalidate_effect_result(&session(), &prior, "extra", expires)
                .is_err()
        );
        let mut wrong = prior.clone();
        wrong.digest = "f".repeat(64);
        assert!(
            node.revalidate_effect_result(&session(), &wrong, "inventory", expires)
                .is_err()
        );
        trust.inventory_revoked.store(true, SeqCst);
        assert!(
            node.revalidate_effect_result(&session(), &prior, "inventory", expires)
                .is_err()
        );
        trust.inventory_revoked.store(false, SeqCst);
        accounts.0.store(1, SeqCst);
        assert_eq!(
            node.revalidate_effect_result(&session(), &prior, "inventory", expires),
            Err(Denial::Identity)
        );
    }

    #[test]
    fn canonical_signed_node_uses_exact_catalogue_and_one_guard_nonce() {
        for scenario in ["success", "withdrawn", "missing-grant", "wrong-publisher"] {
            let good = signed_fixture();
            let port = Arc::new(fixture_with_digest(
                7,
                Arc::new(amf_storage::MemoryKvStore::default()),
                good.manifest.metadata_digest().unwrap(),
            ));
            let mut signed = good;
            if scenario == "wrong-publisher" {
                signed.signature[0] ^= 1;
            }
            let custody = Arc::new(Current {
                signed,
                remaining_checks: AtomicUsize::new(if scenario == "withdrawn" { 3 } else { 100 }),
            });
            let target = Arc::new(Target::default());
            let mut n = Node::new_signed(
                port.clone(),
                "tenant-a".into(),
                "router-a".into(),
                Some(Arc::new(Accounts(AtomicUsize::new(20)))),
                Some(target.clone()),
                custody,
            );
            if scenario == "wrong-publisher" {
                assert!(matches!(
                    n.observe(&session()),
                    Err(Denial::Connector(ConnectorError::InvalidSignature))
                ));
                assert_eq!(target.executions.load(SeqCst), 0);
                continue;
            }
            let pin = n.observe(&session()).unwrap().pin;
            let call = Call {
                pin: &pin,
                service: "inventory",
                operation: "tools/call:lookup",
                payload: b"{}",
                expires: pin.expires_at_unix - 1,
                nonce: [44; 16],
            };
            let mut grant = canonical_scope(44);
            grant.expires_at_unix = call.expires;
            grant.caller = principal().caller().unwrap();
            if scenario != "missing-grant" {
                port.guard
                    .insert(&mh_amf::grant_for(to_invocation_scope(&grant).unwrap()))
                    .unwrap();
            }
            let result = n.dispatch(&session(), &call);
            if scenario == "success" {
                assert_eq!(result, Ok(b"{}".to_vec()));
                assert_eq!(target.executions.load(SeqCst), 1);
                assert!(n.dispatch(&session(), &call).is_err());
                assert_eq!(target.executions.load(SeqCst), 1);
            } else {
                assert!(result.is_err(), "{scenario}");
                assert_eq!(target.executions.load(SeqCst), 0);
                if scenario == "withdrawn" {
                    assert!(matches!(
                        result,
                        Err(Denial::Connector(ConnectorError::UntrustedPublisher))
                    ));
                    assert_eq!(
                        port.authorize(&grant, pin.expires_at_unix - 2),
                        Err(CanonicalGuardDenial::Replay)
                    );
                }
            }
        }
    }
}
