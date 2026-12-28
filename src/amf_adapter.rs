//! Fail-closed wrapper boundary for the canonical Mini Horizon AMF component.
//!
//! This module deliberately does not implement a second Guard, catalogue, or
//! workflow planner. A deployment supplies CanonicalAmfPort, whose production
//! implementation delegates to the pinned mh-amf APIs. With no port, guarded
//! operations and planning are unavailable. Catalogue projection is metadata
//! only and never qualifies or enables a provider.

use crate::bindings::{BindingError, BindingManager};
use crate::contracts::{
    CapabilityDescriptor, CapabilityId, OperationId, ProviderDescriptor, ProviderId,
    SupportedVersions, TenantId, Version,
};
use crate::registry::{Catalogues, RegistryError};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

pub mod connector;

pub const MAX_AMF_SERVICES: usize = 128;
pub const MAX_AMF_OPERATIONS_PER_SERVICE: usize = 64;
pub const DEFAULT_MAX_CATALOGUE_AGE_SECONDS: u64 = 300;
pub const AMF_CAPABILITY_CONTRACT_MAJOR: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmfEffect {
    Read,
    Write,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfOperationDescriptor {
    pub name: String,
    pub effect: AmfEffect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfServiceDescriptor {
    pub service_id: String,
    pub provider_id: String,
    /// Digest supplied by the canonical AMF metadata publisher.
    pub metadata_digest: String,
    pub max_payload_bytes: usize,
    pub max_result_bytes: usize,
    pub operations: Vec<AmfOperationDescriptor>,
}

/// The generation is a monotonic adapter fence, not the canonical mh-amf
/// ServiceRecord revision (the current mh-amf helper publishes revision 1).
/// The trusted publisher must advance it whenever any service, operation,
/// metadata digest, or policy projection changes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfCatalogueSnapshot {
    pub tenant: String,
    pub app_router: String,
    pub generation: u64,
    pub policy_revision: u64,
    pub observed_at_unix: u64,
    pub expires_at_unix: u64,
    pub services: Vec<AmfServiceDescriptor>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfCataloguePin {
    pub tenant: String,
    pub app_router: String,
    pub generation: u64,
    pub policy_revision: u64,
    pub digest: String,
    pub expires_at_unix: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AmfAdapterError {
    InvalidSnapshot,
    InvalidIdentifier,
    InvalidDigest,
    DuplicateService,
    DuplicateOperation,
    StaleCatalogue,
    CatalogueRevisionConflict,
    CatalogueMissing,
    ServiceMissing,
    OperationMissing,
    PayloadTooLarge,
    PolicyRevisionMismatch,
    InvalidInvocation,
    BackendUnavailable,
    GuardDenied,
    EffectBoundaryUnavailable,
    EffectDenied,
    WorkflowDenied,
    WorkflowPlanMismatch,
    AlreadyProjected,
    Registry(RegistryError),
    Binding(BindingError),
}

impl From<RegistryError> for AmfAdapterError {
    fn from(value: RegistryError) -> Self {
        Self::Registry(value)
    }
}

impl From<BindingError> for AmfAdapterError {
    fn from(value: BindingError) -> Self {
        Self::Binding(value)
    }
}

fn valid_amf_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._:-".contains(&byte))
}

fn valid_amf_operation(value: &str) -> bool {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    value.len() <= 160
        && first.is_ascii_alphabetic()
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || b"._:/+ -".contains(&byte))
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn put_bytes(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
}

fn put_string(out: &mut Vec<u8>, value: &str) {
    put_bytes(out, value.as_bytes());
}

fn digest_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl AmfCatalogueSnapshot {
    pub fn validate(&self) -> Result<(), AmfAdapterError> {
        if !valid_amf_identifier(&self.tenant)
            || !valid_amf_identifier(&self.app_router)
            || self.generation == 0
            || self.policy_revision == 0
            || self.observed_at_unix == 0
            || self.expires_at_unix <= self.observed_at_unix
            || self.services.is_empty()
            || self.services.len() > MAX_AMF_SERVICES
        {
            return Err(AmfAdapterError::InvalidSnapshot);
        }

        let mut services = BTreeSet::new();
        for service in &self.services {
            if !valid_amf_identifier(&service.service_id)
                || !valid_amf_identifier(&service.provider_id)
                || !valid_sha256(&service.metadata_digest)
                || !(64..=65_536).contains(&service.max_payload_bytes)
                || !(64..=65_536).contains(&service.max_result_bytes)
                || service.operations.is_empty()
                || service.operations.len() > MAX_AMF_OPERATIONS_PER_SERVICE
            {
                return Err(AmfAdapterError::InvalidSnapshot);
            }
            if !services.insert(service.service_id.as_str()) {
                return Err(AmfAdapterError::DuplicateService);
            }
            let mut operations = BTreeSet::new();
            for operation in &service.operations {
                if !valid_amf_operation(&operation.name) {
                    return Err(AmfAdapterError::InvalidIdentifier);
                }
                if !operations.insert(operation.name.as_str()) {
                    return Err(AmfAdapterError::DuplicateOperation);
                }
            }
        }
        Ok(())
    }

    /// Stable, length-delimited digest of the complete projected catalogue.
    /// It includes the adapter generation and policy revision, so a new
    /// generation cannot silently reuse an old approval pin.
    pub fn digest(&self) -> String {
        let mut out = Vec::new();
        put_string(&mut out, &self.tenant);
        put_string(&mut out, &self.app_router);
        out.extend_from_slice(&self.generation.to_be_bytes());
        out.extend_from_slice(&self.policy_revision.to_be_bytes());
        let mut services = self.services.iter().collect::<Vec<_>>();
        services.sort_by(|a, b| a.service_id.cmp(&b.service_id));
        out.extend_from_slice(&(services.len() as u32).to_be_bytes());
        for service in services {
            put_string(&mut out, &service.service_id);
            put_string(&mut out, &service.provider_id);
            put_string(&mut out, &service.metadata_digest.to_ascii_lowercase());
            out.extend_from_slice(&(service.max_payload_bytes as u64).to_be_bytes());
            out.extend_from_slice(&(service.max_result_bytes as u64).to_be_bytes());

            let mut operations = service.operations.iter().collect::<Vec<_>>();
            operations.sort_by(|a, b| a.name.cmp(&b.name));
            out.extend_from_slice(&(operations.len() as u32).to_be_bytes());
            for operation in operations {
                put_string(&mut out, &operation.name);
                out.push(match operation.effect {
                    AmfEffect::Read => 0,
                    AmfEffect::Write => 1,
                });
            }
        }
        digest_hex(&out)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanonicalInvocationScope {
    pub tenant: String,
    pub caller: String,
    pub service: String,
    pub operation: String,
    pub argument_digest: String,
    pub expires_at_unix: u64,
    pub nonce: [u8; 16],
    pub policy_revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanonicalGuardDenial {
    InvalidScope,
    Expired,
    Revoked,
    ScopeMismatch,
    Replay,
    Unavailable,
}

/// Exact workflow input shape mapped to mh-amf WorkflowDefinition by the
/// canonical port implementation. No workflow code is run by this adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfWorkflowStep {
    pub step_id: String,
    pub service_id: String,
    pub operation: String,
    pub depends_on: Vec<String>,
    pub effect: AmfEffect,
    pub exact_action_approval: bool,
    pub max_attempts: u8,
    pub timeout_seconds: u32,
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfWorkflowDefinition {
    pub tenant: String,
    pub app_router: String,
    pub workflow_id: String,
    pub revision: u64,
    pub trigger_event: String,
    pub steps: Vec<AmfWorkflowStep>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanonicalWorkflowPlan {
    pub tenant: String,
    pub app_router: String,
    pub workflow_id: String,
    pub revision: u64,
    pub trigger_event: String,
    pub topological_order: Vec<String>,
    pub approval_required_steps: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanonicalWorkflowError {
    InvalidDefinition,
    UnknownService,
    UnknownOperation,
    EffectMismatch,
    MissingExactApproval,
    UnexpectedApproval,
    InvalidDependency,
    CyclicDependency,
    Unavailable,
}

/// Production implementations must be thin adapters over the pinned
/// TEST11R/mini-horizon mh-amf APIs:
/// - LaboratoryGuard::authorize(scope, now_unix)
/// - LaboratoryGuard::revoke(scope)
/// - mh_amf::workflow::plan_workflow(definition, canonical_service_registry)
///
/// This interface intentionally contains no local grant store or planner.
pub trait CanonicalAmfPort: Send + Sync {
    fn authorize(
        &self,
        scope: &CanonicalInvocationScope,
        now_unix: u64,
    ) -> Result<(), CanonicalGuardDenial>;

    fn revoke(&self, scope: &CanonicalInvocationScope) -> Result<bool, CanonicalGuardDenial>;

    fn plan_workflow(
        &self,
        definition: &AmfWorkflowDefinition,
    ) -> Result<CanonicalWorkflowPlan, CanonicalWorkflowError>;
}

/// This is the existing trusted destination/effect boundary supplied by the
/// embedding runtime. The AMF wrapper never substitutes its own policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmfEffectDenial {
    Denied,
    Unavailable,
    Stale,
}

pub trait AmfEffectBoundary: Send + Sync {
    fn authorize_effect(
        &self,
        pin: &AmfCataloguePin,
        scope: &CanonicalInvocationScope,
        effect: AmfEffect,
        now_unix: u64,
    ) -> Result<(), AmfEffectDenial>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfServiceSummary {
    pub service_id: String,
    pub provider_id: String,
    pub metadata_digest: String,
    pub operations: Vec<AmfOperationDescriptor>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmfWorkflowProposal {
    pin: AmfCataloguePin,
    plan: CanonicalWorkflowPlan,
    definition_digest: String,
}

impl AmfWorkflowProposal {
    pub fn catalogue_pin(&self) -> &AmfCataloguePin {
        &self.pin
    }

    pub fn plan(&self) -> &CanonicalWorkflowPlan {
        &self.plan
    }

    /// Verify the complete canonical definition, not just its public plan
    /// coordinates. The proposal remains inert and grants no authority.
    pub(crate) fn matches_definition(&self, definition: &AmfWorkflowDefinition) -> bool {
        validate_workflow_definition(definition).is_ok()
            && self.definition_digest == workflow_digest(definition)
    }
}

/// Opaque proof returned only after the canonical Guard and effect boundary
/// both accept the exact invocation. It is not an executor or a reusable grant.
#[derive(Debug)]
pub struct AmfAuthorizationProof {
    pin: AmfCataloguePin,
    scope: CanonicalInvocationScope,
    effect: AmfEffect,
    authorized_at_unix: u64,
}

impl AmfAuthorizationProof {
    pub fn catalogue_pin(&self) -> &AmfCataloguePin {
        &self.pin
    }

    pub fn operation(&self) -> &str {
        &self.scope.operation
    }

    pub fn effect(&self) -> AmfEffect {
        self.effect
    }

    pub fn authorized_at_unix(&self) -> u64 {
        self.authorized_at_unix
    }
}

pub struct AmfInvocationRequest<'a> {
    /// These identity fields must come from the embedding's verified principal
    /// and exact application/tenant context, never from app-controlled input.
    pub tenant: &'a str,
    pub app_router: &'a str,
    pub caller: &'a str,
    pub service: &'a str,
    pub operation: &'a str,
    pub payload: &'a [u8],
    pub expires_at_unix: u64,
    pub nonce: [u8; 16],
    pub policy_revision: u64,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AmfProviderProjection {
    pub tenant: String,
    pub app_router: String,
    pub service_id: String,
    pub metadata_digest: String,
    pub catalogue_digest: String,
    pub capability: CapabilityId,
    pub provider: ProviderId,
    pub operation_ids: BTreeMap<String, OperationId>,
    pub catalogue_generation: u64,
}

/// One derivation shared by the trusted registry projection and the thin
/// application SDK. It is only deterministic naming, never authorization.
pub(crate) fn projection_for(
    pin: &AmfCataloguePin,
    service: &str,
    metadata: &str,
    operations: &[AmfOperationDescriptor],
) -> Result<AmfProviderProjection, AmfAdapterError> {
    let mut scope = b"arcum.amf.projection.v2".to_vec();
    put_string(&mut scope, &pin.tenant);
    put_string(&mut scope, &pin.app_router);
    put_string(&mut scope, service);
    let service_hash = digest_hex(&scope);
    let capability = CapabilityId::new(&format!(
        "arcum.amf.service.v2.s{service_hash}.r{}",
        pin.generation
    ))
    .map_err(|_| AmfAdapterError::InvalidIdentifier)?;
    let provider = ProviderId::new(&format!(
        "arcum.amf.provider.v2.s{service_hash}.r{}",
        pin.generation
    ))
    .map_err(|_| AmfAdapterError::InvalidIdentifier)?;
    let mut operation_ids = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for op in operations {
        let operation_id = OperationId::new(&format!("amf.op.s{}", digest_hex(op.name.as_bytes())))
            .map_err(|_| AmfAdapterError::InvalidIdentifier)?;
        if !seen.insert(operation_id.clone())
            || operation_ids
                .insert(op.name.clone(), operation_id)
                .is_some()
        {
            return Err(AmfAdapterError::DuplicateOperation);
        }
    }
    Ok(AmfProviderProjection {
        tenant: pin.tenant.clone(),
        app_router: pin.app_router.clone(),
        service_id: service.into(),
        metadata_digest: metadata.to_ascii_lowercase(),
        catalogue_digest: pin.digest.clone(),
        capability,
        provider,
        operation_ids,
        catalogue_generation: pin.generation,
    })
}

fn validate_workflow_definition(definition: &AmfWorkflowDefinition) -> Result<(), AmfAdapterError> {
    if !valid_amf_identifier(&definition.tenant)
        || !valid_amf_identifier(&definition.app_router)
        || !valid_amf_identifier(&definition.workflow_id)
        || definition.revision == 0
        || definition.trigger_event.is_empty()
        || definition.trigger_event.len() > 128
        || definition.steps.is_empty()
        || definition.steps.len() > 64
    {
        return Err(AmfAdapterError::WorkflowPlanMismatch);
    }

    let mut step_ids = BTreeSet::new();
    for step in &definition.steps {
        if !valid_amf_identifier(&step.step_id)
            || !valid_amf_identifier(&step.service_id)
            || !valid_amf_operation(&step.operation)
            || !step_ids.insert(step.step_id.as_str())
            || step.depends_on.len() > 32
            || step.max_attempts == 0
            || step.max_attempts > 8
            || step.timeout_seconds == 0
            || step.timeout_seconds > 3600
            || !(1..=65_536).contains(&step.max_input_bytes)
            || !(1..=65_536).contains(&step.max_output_bytes)
            || (step.effect == AmfEffect::Write && !step.exact_action_approval)
            || (step.effect == AmfEffect::Read && step.exact_action_approval)
        {
            return Err(AmfAdapterError::WorkflowPlanMismatch);
        }
        let mut dependencies = BTreeSet::new();
        for dependency in &step.depends_on {
            if !valid_amf_identifier(dependency)
                || dependency == &step.step_id
                || !dependencies.insert(dependency.as_str())
            {
                return Err(AmfAdapterError::WorkflowPlanMismatch);
            }
        }
    }
    for step in &definition.steps {
        if step
            .depends_on
            .iter()
            .any(|dependency| !step_ids.contains(dependency.as_str()))
        {
            return Err(AmfAdapterError::WorkflowPlanMismatch);
        }
    }
    Ok(())
}

fn workflow_digest(definition: &AmfWorkflowDefinition) -> String {
    let mut out = Vec::new();
    put_string(&mut out, &definition.tenant);
    put_string(&mut out, &definition.app_router);
    put_string(&mut out, &definition.workflow_id);
    out.extend_from_slice(&definition.revision.to_be_bytes());
    put_string(&mut out, &definition.trigger_event);
    let mut steps = definition.steps.iter().collect::<Vec<_>>();
    steps.sort_by(|a, b| a.step_id.cmp(&b.step_id));
    out.extend_from_slice(&(steps.len() as u32).to_be_bytes());
    for step in steps {
        put_string(&mut out, &step.step_id);
        put_string(&mut out, &step.service_id);
        put_string(&mut out, &step.operation);
        out.push(match step.effect {
            AmfEffect::Read => 0,
            AmfEffect::Write => 1,
        });
        out.push(u8::from(step.exact_action_approval));
        out.push(step.max_attempts);
        out.extend_from_slice(&step.timeout_seconds.to_be_bytes());
        out.extend_from_slice(&(step.max_input_bytes as u64).to_be_bytes());
        out.extend_from_slice(&(step.max_output_bytes as u64).to_be_bytes());
        let mut dependencies = step.depends_on.iter().collect::<Vec<_>>();
        dependencies.sort();
        out.extend_from_slice(&(dependencies.len() as u32).to_be_bytes());
        for dependency in dependencies {
            put_string(&mut out, dependency);
        }
    }
    digest_hex(&out)
}

/// Mini Horizon V2 wrapper. There is deliberately no default canonical port:
/// deployments that have not installed the real mh-amf adapter remain closed.
pub struct AmfAdapter {
    port: Option<Arc<dyn CanonicalAmfPort>>,
    max_catalogue_age_seconds: u64,
    snapshots: BTreeMap<(TenantId, String), AmfCatalogueSnapshot>,
    projected: BTreeSet<(TenantId, String, u64)>,
}

impl Default for AmfAdapter {
    fn default() -> Self {
        Self::without_backend()
    }
}

impl AmfAdapter {
    pub fn without_backend() -> Self {
        Self {
            port: None,
            max_catalogue_age_seconds: DEFAULT_MAX_CATALOGUE_AGE_SECONDS,
            snapshots: BTreeMap::new(),
            projected: BTreeSet::new(),
        }
    }

    pub fn with_canonical_port(
        port: Arc<dyn CanonicalAmfPort>,
        max_catalogue_age_seconds: u64,
    ) -> Self {
        Self {
            port: Some(port),
            max_catalogue_age_seconds: max_catalogue_age_seconds.max(1),
            snapshots: BTreeMap::new(),
            projected: BTreeSet::new(),
        }
    }

    pub fn publish_catalogue(
        &mut self,
        snapshot: AmfCatalogueSnapshot,
        now_unix: u64,
    ) -> Result<AmfCataloguePin, AmfAdapterError> {
        snapshot.validate()?;
        if snapshot.observed_at_unix > now_unix
            || now_unix >= snapshot.expires_at_unix
            || now_unix.saturating_sub(snapshot.observed_at_unix) > self.max_catalogue_age_seconds
        {
            return Err(AmfAdapterError::StaleCatalogue);
        }

        let tenant =
            TenantId::new(&snapshot.tenant).map_err(|_| AmfAdapterError::InvalidIdentifier)?;
        let key = (tenant.clone(), snapshot.app_router.clone());
        let digest = snapshot.digest();
        if let Some(current) = self.snapshots.get(&key) {
            if snapshot.generation < current.generation {
                return Err(AmfAdapterError::StaleCatalogue);
            }
            if snapshot.generation == current.generation {
                if digest == current.digest() {
                    self.snapshots.insert(key.clone(), snapshot);
                    let refreshed = self
                        .snapshots
                        .get(&key)
                        .ok_or(AmfAdapterError::CatalogueMissing)?;
                    return Ok(pin_for(refreshed));
                }
                return Err(AmfAdapterError::CatalogueRevisionConflict);
            }
            if snapshot.policy_revision <= current.policy_revision {
                // The canonical Guard sees policy_revision in InvocationScope.
                // Advancing the adapter generation without advancing this
                // authority revision would let an old exact grant survive.
                return Err(AmfAdapterError::PolicyRevisionMismatch);
            }
        }

        self.snapshots.insert(key.clone(), snapshot);
        let stored = self
            .snapshots
            .get(&key)
            .ok_or(AmfAdapterError::CatalogueMissing)?;
        Ok(pin_for(stored))
    }

    fn snapshot(
        &self,
        tenant: &str,
        app_router: &str,
        now_unix: u64,
    ) -> Result<(&AmfCatalogueSnapshot, AmfCataloguePin), AmfAdapterError> {
        let tenant_id = TenantId::new(tenant).map_err(|_| AmfAdapterError::InvalidIdentifier)?;
        let snapshot = self
            .snapshots
            .get(&(tenant_id, app_router.to_owned()))
            .ok_or(AmfAdapterError::CatalogueMissing)?;
        if snapshot.observed_at_unix > now_unix
            || now_unix >= snapshot.expires_at_unix
            || now_unix.saturating_sub(snapshot.observed_at_unix) > self.max_catalogue_age_seconds
        {
            return Err(AmfAdapterError::StaleCatalogue);
        }
        Ok((snapshot, pin_for(snapshot)))
    }

    pub fn discover(
        &self,
        tenant: &str,
        app_router: &str,
        now_unix: u64,
    ) -> Result<Vec<AmfServiceSummary>, AmfAdapterError> {
        let (snapshot, _) = self.snapshot(tenant, app_router, now_unix)?;
        let mut services = snapshot
            .services
            .iter()
            .map(|service| AmfServiceSummary {
                service_id: service.service_id.clone(),
                provider_id: service.provider_id.clone(),
                metadata_digest: service.metadata_digest.to_ascii_lowercase(),
                operations: service.operations.clone(),
            })
            .collect::<Vec<_>>();
        services.sort_by(|a, b| a.service_id.cmp(&b.service_id));
        Ok(services)
    }

    pub fn authorize(
        &self,
        request: AmfInvocationRequest<'_>,
        effect_boundary: Option<&dyn AmfEffectBoundary>,
        now_unix: u64,
    ) -> Result<AmfAuthorizationProof, AmfAdapterError> {
        let (snapshot, pin) = self.snapshot(request.tenant, request.app_router, now_unix)?;
        if request.policy_revision != snapshot.policy_revision
            || request.expires_at_unix <= now_unix
            || request.expires_at_unix > snapshot.expires_at_unix
            || request.nonce.iter().all(|byte| *byte == 0)
            || !valid_amf_identifier(request.caller)
            || !valid_amf_identifier(request.service)
            || !valid_amf_operation(request.operation)
        {
            return Err(AmfAdapterError::InvalidInvocation);
        }

        let service = snapshot
            .services
            .iter()
            .find(|service| service.service_id == request.service)
            .ok_or(AmfAdapterError::ServiceMissing)?;
        if request.payload.len() > service.max_payload_bytes {
            return Err(AmfAdapterError::PayloadTooLarge);
        }
        let operation = service
            .operations
            .iter()
            .find(|operation| operation.name == request.operation)
            .ok_or(AmfAdapterError::OperationMissing)?;

        let scope = CanonicalInvocationScope {
            tenant: request.tenant.to_owned(),
            caller: request.caller.to_owned(),
            service: request.service.to_owned(),
            operation: request.operation.to_owned(),
            argument_digest: digest_hex(request.payload),
            expires_at_unix: request.expires_at_unix,
            nonce: request.nonce,
            policy_revision: request.policy_revision,
        };

        // Destination/effect authority is independent of canonical AMF Guard.
        // Missing or negative evidence denies before the one-use Guard nonce is
        // consumed. Execution must still revalidate the effect at dispatch.
        let boundary = effect_boundary.ok_or(AmfAdapterError::EffectBoundaryUnavailable)?;
        boundary
            .authorize_effect(&pin, &scope, operation.effect, now_unix)
            .map_err(|_| AmfAdapterError::EffectDenied)?;

        let port = self
            .port
            .as_ref()
            .ok_or(AmfAdapterError::BackendUnavailable)?;
        port.authorize(&scope, now_unix)
            .map_err(|_| AmfAdapterError::GuardDenied)?;

        Ok(AmfAuthorizationProof {
            pin,
            scope,
            effect: operation.effect,
            authorized_at_unix: now_unix,
        })
    }

    pub fn revoke(
        &self,
        request: AmfInvocationRequest<'_>,
        now_unix: u64,
    ) -> Result<bool, AmfAdapterError> {
        let (snapshot, _) = self.snapshot(request.tenant, request.app_router, now_unix)?;
        if request.policy_revision != snapshot.policy_revision
            || request.expires_at_unix <= now_unix
            || request.expires_at_unix > snapshot.expires_at_unix
            || request.nonce.iter().all(|byte| *byte == 0)
            || !valid_amf_identifier(request.caller)
            || !valid_amf_identifier(request.service)
            || !valid_amf_operation(request.operation)
        {
            return Err(AmfAdapterError::InvalidInvocation);
        }
        let service = snapshot
            .services
            .iter()
            .find(|service| service.service_id == request.service)
            .ok_or(AmfAdapterError::ServiceMissing)?;
        if !service
            .operations
            .iter()
            .any(|operation| operation.name == request.operation)
        {
            return Err(AmfAdapterError::OperationMissing);
        }
        let scope = CanonicalInvocationScope {
            tenant: request.tenant.to_owned(),
            caller: request.caller.to_owned(),
            service: request.service.to_owned(),
            operation: request.operation.to_owned(),
            argument_digest: digest_hex(request.payload),
            expires_at_unix: request.expires_at_unix,
            nonce: request.nonce,
            policy_revision: request.policy_revision,
        };
        self.port
            .as_ref()
            .ok_or(AmfAdapterError::BackendUnavailable)?
            .revoke(&scope)
            .map_err(|_| AmfAdapterError::GuardDenied)
    }

    /// Recheck the exact catalogue fence and destination effect authority
    /// immediately before a downstream dispatch. This does not consume a
    /// second AMF nonce and is not a substitute for the dispatcher's own
    /// last-moment authorization check.
    pub fn revalidate_proof(
        &self,
        proof: &AmfAuthorizationProof,
        effect_boundary: Option<&dyn AmfEffectBoundary>,
        now_unix: u64,
    ) -> Result<(), AmfAdapterError> {
        let (snapshot, current_pin) =
            self.snapshot(&proof.pin.tenant, &proof.pin.app_router, now_unix)?;
        if !same_catalogue(&proof.pin, &current_pin)
            || proof.scope.expires_at_unix <= now_unix
            || proof.scope.policy_revision != snapshot.policy_revision
        {
            return Err(AmfAdapterError::StaleCatalogue);
        }
        effect_boundary
            .ok_or(AmfAdapterError::EffectBoundaryUnavailable)?
            .authorize_effect(&current_pin, &proof.scope, proof.effect, now_unix)
            .map_err(|_| AmfAdapterError::EffectDenied)
    }

    /// Authorize one exact step from a canonical workflow proposal. A plan
    /// ticket alone never grants invocation; each step must pass this Guard
    /// plus destination-effect boundary and must still match the current pin.
    pub fn authorize_workflow_step(
        &self,
        proposal: &AmfWorkflowProposal,
        definition: &AmfWorkflowDefinition,
        step_id: &str,
        request: AmfInvocationRequest<'_>,
        effect_boundary: Option<&dyn AmfEffectBoundary>,
        now_unix: u64,
    ) -> Result<AmfAuthorizationProof, AmfAdapterError> {
        let (_, current_pin) = self.snapshot(request.tenant, request.app_router, now_unix)?;
        if !same_catalogue(&proposal.pin, &current_pin)
            || proposal.plan.tenant != definition.tenant
            || proposal.plan.app_router != definition.app_router
            || proposal.plan.workflow_id != definition.workflow_id
            || proposal.plan.revision != definition.revision
            || proposal.definition_digest != workflow_digest(definition)
        {
            return Err(AmfAdapterError::StaleCatalogue);
        }
        let step = definition
            .steps
            .iter()
            .find(|step| step.step_id == step_id)
            .ok_or(AmfAdapterError::WorkflowPlanMismatch)?;
        if !proposal
            .plan
            .topological_order
            .iter()
            .any(|id| id == step_id)
            || step.service_id != request.service
            || step.operation != request.operation
            || step.effect
                != self.operation_effect(
                    request.tenant,
                    request.app_router,
                    request.service,
                    request.operation,
                    now_unix,
                )?
            || (step.effect == AmfEffect::Write && !step.exact_action_approval)
            || (step.effect == AmfEffect::Read && step.exact_action_approval)
            || (step.effect == AmfEffect::Write
                && !proposal
                    .plan
                    .approval_required_steps
                    .iter()
                    .any(|id| id == step_id))
        {
            return Err(AmfAdapterError::WorkflowPlanMismatch);
        }
        self.authorize(request, effect_boundary, now_unix)
    }

    fn operation_effect(
        &self,
        tenant: &str,
        app_router: &str,
        service_id: &str,
        operation_name: &str,
        now_unix: u64,
    ) -> Result<AmfEffect, AmfAdapterError> {
        let (snapshot, _) = self.snapshot(tenant, app_router, now_unix)?;
        snapshot
            .services
            .iter()
            .find(|service| service.service_id == service_id)
            .ok_or(AmfAdapterError::ServiceMissing)?
            .operations
            .iter()
            .find(|operation| operation.name == operation_name)
            .map(|operation| operation.effect)
            .ok_or(AmfAdapterError::OperationMissing)
    }

    pub fn plan_workflow(
        &self,
        tenant: &str,
        app_router: &str,
        definition: &AmfWorkflowDefinition,
        now_unix: u64,
    ) -> Result<AmfWorkflowProposal, AmfAdapterError> {
        let (snapshot, pin) = self.snapshot(tenant, app_router, now_unix)?;
        if definition.tenant != tenant || definition.app_router != app_router {
            return Err(AmfAdapterError::WorkflowPlanMismatch);
        }
        validate_workflow_definition(definition)?;
        for step in &definition.steps {
            let service = snapshot
                .services
                .iter()
                .find(|service| service.service_id == step.service_id)
                .ok_or(AmfAdapterError::ServiceMissing)?;
            let operation = service
                .operations
                .iter()
                .find(|operation| operation.name == step.operation)
                .ok_or(AmfAdapterError::OperationMissing)?;
            if operation.effect != step.effect
                || (operation.effect == AmfEffect::Write && !step.exact_action_approval)
                || (operation.effect == AmfEffect::Read && step.exact_action_approval)
            {
                return Err(AmfAdapterError::WorkflowPlanMismatch);
            }
        }

        let plan = self
            .port
            .as_ref()
            .ok_or(AmfAdapterError::BackendUnavailable)?
            .plan_workflow(definition)
            .map_err(|_| AmfAdapterError::WorkflowDenied)?;

        let expected_steps = definition
            .steps
            .iter()
            .map(|step| step.step_id.as_str())
            .collect::<BTreeSet<_>>();
        let planned_steps = plan
            .topological_order
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        if plan.tenant != tenant
            || plan.app_router != app_router
            || plan.workflow_id != definition.workflow_id
            || plan.revision != definition.revision
            || plan.trigger_event != definition.trigger_event
            || expected_steps != planned_steps
            || plan.topological_order.len() != definition.steps.len()
        {
            return Err(AmfAdapterError::WorkflowPlanMismatch);
        }

        let expected_approvals = definition
            .steps
            .iter()
            .filter(|step| step.effect == AmfEffect::Write)
            .map(|step| step.step_id.as_str())
            .collect::<BTreeSet<_>>();
        let actual_approvals = plan
            .approval_required_steps
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        if expected_approvals != actual_approvals
            || plan.approval_required_steps.len() != expected_approvals.len()
        {
            return Err(AmfAdapterError::WorkflowPlanMismatch);
        }

        let positions = plan
            .topological_order
            .iter()
            .enumerate()
            .map(|(index, step_id)| (step_id.as_str(), index))
            .collect::<BTreeMap<_, _>>();
        for step in &definition.steps {
            let step_position = *positions
                .get(step.step_id.as_str())
                .ok_or(AmfAdapterError::WorkflowPlanMismatch)?;
            if step.depends_on.iter().any(|dependency| {
                positions
                    .get(dependency.as_str())
                    .is_none_or(|dependency_position| *dependency_position >= step_position)
            }) {
                return Err(AmfAdapterError::WorkflowPlanMismatch);
            }
        }

        Ok(AmfWorkflowProposal {
            pin,
            plan,
            definition_digest: workflow_digest(definition),
        })
    }

    /// Bind AMF services into V2's normal capability and provider catalogues.
    /// Every imported provider remains Registered, unhealthy and unqualified;
    /// no operation binding or execution authority is created here.
    pub fn project_into_v2(
        &mut self,
        catalogues: &mut Catalogues,
        bindings: &mut BindingManager,
        tenant: &TenantId,
        app_router: &str,
        now_unix: u64,
    ) -> Result<Vec<AmfProviderProjection>, AmfAdapterError> {
        let (snapshot, pin) = self.snapshot(tenant.as_str(), app_router, now_unix)?;
        let projection_key = (tenant.clone(), app_router.to_owned(), snapshot.generation);
        if self.projected.contains(&projection_key) {
            return Err(AmfAdapterError::AlreadyProjected);
        }

        let contract_major =
            NonZeroU32::new(AMF_CAPABILITY_CONTRACT_MAJOR).expect("non-zero constant");
        let version = Version {
            major: contract_major,
            minor: 0,
            patch: 0,
        };
        let supported = SupportedVersions::new(contract_major, 0, 0)
            .map_err(|_| AmfAdapterError::InvalidSnapshot)?;

        let mut pending = Vec::new();
        for service in &snapshot.services {
            // Use the same exact scope derivation exposed to the application SDK.
            let projection = projection_for(
                &pin,
                &service.service_id,
                &service.metadata_digest,
                &service.operations,
            )?;
            let capability = projection.capability.clone();
            let provider = projection.provider.clone();
            if catalogues.capability(tenant, &capability).is_some()
                || catalogues.contains_provider(tenant, &provider)
                || bindings.contains_provider(tenant, &provider)
            {
                return Err(AmfAdapterError::AlreadyProjected);
            }
            let operations = projection
                .operation_ids
                .values()
                .cloned()
                .collect::<BTreeSet<_>>();
            pending.push((
                CapabilityDescriptor {
                    id: capability.clone(),
                    contract_version: version,
                    dependencies: BTreeMap::new(),
                },
                ProviderDescriptor {
                    id: provider.clone(),
                    implementation_version: version,
                    capability: capability.clone(),
                    supports: supported,
                },
                projection,
                operations,
            ));
        }

        // All IDs, catalogue capacity, references, versions and binding
        // operation bounds are checked before the first mutation.
        let capability_descriptors = pending
            .iter()
            .map(|(capability, _, _, _)| capability.clone())
            .collect::<Vec<_>>();
        let provider_descriptors = pending
            .iter()
            .map(|(_, provider, _, _)| provider.clone())
            .collect::<Vec<_>>();
        catalogues.preflight_amf_projection(
            tenant,
            &capability_descriptors,
            &provider_descriptors,
        )?;
        if pending.iter().any(|(_, _, projection, operations)| {
            bindings.contains_provider(tenant, &projection.provider)
                || operations.is_empty()
                || operations.len() > 128
        }) {
            return Err(AmfAdapterError::AlreadyProjected);
        }
        for (capability, provider, _, _) in &pending {
            catalogues.register_capability(tenant, capability.clone())?;
            catalogues.register_provider(tenant, provider.clone())?;
        }
        for (_, _, projection, operations) in &pending {
            bindings.register(tenant, &projection.provider, operations.clone())?;
        }

        self.projected.insert(projection_key);
        Ok(pending
            .into_iter()
            .map(|(_, _, projection, _)| projection)
            .collect())
    }
}

fn pin_for(snapshot: &AmfCatalogueSnapshot) -> AmfCataloguePin {
    AmfCataloguePin {
        tenant: snapshot.tenant.clone(),
        app_router: snapshot.app_router.clone(),
        generation: snapshot.generation,
        policy_revision: snapshot.policy_revision,
        digest: snapshot.digest(),
        expires_at_unix: snapshot.expires_at_unix,
    }
}

fn same_catalogue(a: &AmfCataloguePin, b: &AmfCataloguePin) -> bool {
    a.tenant == b.tenant
        && a.app_router == b.app_router
        && a.generation == b.generation
        && a.policy_revision == b.policy_revision
        && a.digest == b.digest
}
