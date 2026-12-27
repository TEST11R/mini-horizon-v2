#![forbid(unsafe_code)]

use std::path::Path;
use std::sync::Arc;

use amf_contracts::{Identifier, InvocationScope};
use amf_core::durable::{CatalogueError, DurableCatalogue};
use amf_core::durable_services::{DurableServiceError, DurableServiceRegistry};
use amf_core::workflow::{
    ApprovalRequirement, StepEffect, WorkflowDefinition, WorkflowError, WorkflowStep,
};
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
}

impl SsdbCanonicalAmfPort {
    pub fn open(
        connection_file: impl AsRef<Path>,
        table_name: &str,
    ) -> Result<Self, CanonicalRuntimeError> {
        let guard = LaboratoryGuard::open_ssdb(&connection_file, table_name)
            .map_err(|_| CanonicalRuntimeError::StorageUnavailable)?;
        let services = DurableServiceRegistry::open_ssdb(&connection_file, table_name)
            .map_err(|_| CanonicalRuntimeError::StorageUnavailable)?;
        let catalogue = DurableCatalogue::open_ssdb(&connection_file, table_name)
            .map_err(|_| CanonicalRuntimeError::StorageUnavailable)?;
        Ok(Self {
            guard,
            services,
            catalogue,
        })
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
        }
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
            let versioned = self
                .services
                .lookup(&tenant_id, &router_id, &service_id)
                .map_err(map_service_storage_error)?
                .ok_or(CanonicalRuntimeError::CatalogueIncomplete)?;
            if !versioned.active {
                return Err(CanonicalRuntimeError::CatalogueIncomplete);
            }

            let metadata = self
                .catalogue
                .lookup(&tenant_id, &service_id)
                .map_err(map_catalogue_storage_error)?
                .ok_or(CanonicalRuntimeError::CatalogueIncomplete)?;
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

            let spec = registry
                .resolve(&tenant_id, &router_id, &service_id)
                .ok_or(CanonicalRuntimeError::CatalogueIncomplete)?;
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
        let store: Arc<dyn amf_storage::KvStore> = Arc::new(MemoryKvStore::default());
        let services = DurableServiceRegistry::from_store(Arc::clone(&store));
        let catalogue = DurableCatalogue::from_store(store);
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
        services.register(&spec, revision).unwrap();
        catalogue
            .publish_metadata(&ServiceRecord {
                tenant: id("tenant-a"),
                service: id("inventory"),
                provider: id("ssdb-grid"),
                revision,
                metadata_digest: "a".repeat(64),
            })
            .unwrap();
        SsdbCanonicalAmfPort::from_parts(LaboratoryGuard::memory(), services, catalogue)
    }

    fn canonical_scope(nonce: u8) -> CanonicalInvocationScope {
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
}
