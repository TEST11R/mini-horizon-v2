//! Ordinary in-process assembly for the native host and application catalogue.
//! There is no default authority implementation, socket, or remote fallback.
//! The embedding must keep catalogue control private from applications.

use crate::bindings::{
    AppContext, BindRequest, Binding, BindingCoverage, BindingError, BindingManager,
    OperationAuthority, ProviderState, ResourceScope,
};
use crate::bootstrap::{
    AppVerifier, ApplicationClients, BootstrapError, ClientState, DeploymentView, Manifest, Plan,
    PlanState, RegistrationView, RetirementReceipt,
};
use crate::contracts::{CapabilityId, OperationId, ProviderDescriptor, ProviderId, TenantId};
use crate::native_host::{HostCapacity, HostUsage, NativeHost};
use crate::registry::{Catalogues, RegistryError};
use crate::tasks::{
    Access, CapturedWindow, CheckedAdd, NativeCleanup, NativeQueue, NativeSnapshotResult,
    SnapshotRead, Start, TaskAttempt, TaskError, TaskEvent, TaskProgress, TaskSnapshot, TaskState,
    Ticket,
};
use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::time::Instant;

/// Trusted host input only. The embedding supplies a snapshot it already
/// obtained lawfully for this exact app resource; no path is resolved here.
pub struct NativeSnapshotSubmission<'a> {
    pub resource: &'a ResourceScope,
    pub binding: Binding,
    pub idempotency: NonZeroU64,
    pub read: SnapshotRead,
    pub snapshot: &'a [u8],
    pub deadline: Instant,
}

/// A bounded window already obtained by the trusted host for this exact
/// preview. The host must independently verify the source's authorization,
/// requested offset, length and returned bytes. No path or file handle crosses
/// this interface, and the app-facing client cannot construct a native task.
pub struct NativeCapturedWindowSubmission<'a> {
    pub resource: &'a ResourceScope,
    pub binding: Binding,
    pub idempotency: NonZeroU64,
    pub read: SnapshotRead,
    pub bytes: &'a [u8],
    pub deadline: Instant,
}

pub type NativeCapturedPreviewSubmission<'a> = NativeCapturedWindowSubmission<'a>;

/// An exact window with an independently checked file identity. The
/// host gets the expected pin from its authorized request and the verified
/// pin from the trusted source's exact successful read. The core compares
/// the two pins but cannot authenticate a producer or prove filesystem state.
pub struct NativeCapturedExactSubmission<'a> {
    pub window: NativeCapturedWindowSubmission<'a>,
    pub expected_file_identity: [u8; 32],
    pub verified_file_identity: [u8; 32],
}

pub struct LocalRuntime<'trust> {
    catalogues: Catalogues,
    clients: ApplicationClients,
    bindings: BindingManager,
    tasks: NativeQueue,
    verifier: &'trust dyn AppVerifier,
    authority: &'trust dyn OperationAuthority,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClientTransition {
    pub revision: NonZeroU64,
    pub native_cleanup: NativeCleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderHealthUpdate {
    pub provider_generation: NonZeroU64,
    pub disabled_by_observation: bool,
    pub native_cleanup: NativeCleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderDisable {
    pub provider_generation: NonZeroU64,
    pub native_cleanup: NativeCleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderReplacement {
    pub catalogue_revision: NonZeroU64,
    pub provider_generation: NonZeroU64,
    pub native_cleanup: NativeCleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderReplacementError {
    Catalogue(RegistryError),
    Binding(BindingError),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrepareError {
    App(BootstrapError),
    BlockedPlan,
    InvalidResourceBatch,
    Required {
        capability: CapabilityId,
        operation: OperationId,
        reason: BindingError,
    },
    Revalidation(BindingError),
    Incomplete,
}

/// An initial set of scoped handles, not an activation or a readiness
/// guarantee. Every use still rechecks catalogue state and authority.
pub struct PreparedBindings {
    handles: BTreeMap<(CapabilityId, OperationId), Binding>,
    coverage: BindingCoverage,
}

impl PreparedBindings {
    /// Startup-time diagnostic only; not a live authorization decision.
    pub fn initial_coverage(&self) -> &BindingCoverage {
        &self.coverage
    }

    /// Consume one exact prepared handle. A different operation, capability
    /// or app cannot use it, and removing a handle cannot mint another.
    pub fn take(&mut self, capability: &CapabilityId, operation: &OperationId) -> Option<Binding> {
        self.handles
            .remove(&(capability.clone(), operation.clone()))
    }
}

/// A checked set for one explicit resource only. It cannot be used as
/// app-wide manifest coverage; extraction does not remove the use-time check.
pub struct PreparedResourceBindings {
    resource: crate::bindings::ResourceScope,
    handles: BTreeMap<(CapabilityId, OperationId), Binding>,
}

impl PreparedResourceBindings {
    pub fn resource(&self) -> &crate::bindings::ResourceScope {
        &self.resource
    }

    pub fn take(&mut self, capability: &CapabilityId, operation: &OperationId) -> Option<Binding> {
        self.handles
            .remove(&(capability.clone(), operation.clone()))
    }
}

pub struct LocalClient<'run, 'trust, 'app> {
    runtime: &'run mut LocalRuntime<'trust>,
    manifest: &'app Manifest,
    evidence: &'app [u8],
}

impl<'trust> LocalRuntime<'trust> {
    /// Trusted host registration only; projections remain unqualified until
    /// the existing provider lifecycle and operation authority approve them.
    pub fn project_amf(
        &mut self,
        adapter: &mut crate::amf_adapter::AmfAdapter,
        tenant: &TenantId,
        router: &str,
        now: u64,
    ) -> Result<Vec<crate::amf_adapter::AmfProviderProjection>, crate::amf_adapter::AmfAdapterError>
    {
        adapter.project_into_v2(
            &mut self.catalogues,
            &mut self.bindings,
            tenant,
            router,
            now,
        )
    }

    /// Native host resources are discovered locally, never registered as a
    /// worker instance. A trusted embedding supplies both authority interfaces.
    pub fn new(
        verifier: &'trust dyn AppVerifier,
        authority: &'trust dyn OperationAuthority,
        cpu_ceiling: NonZeroUsize,
        task_limit: NonZeroUsize,
    ) -> Self {
        Self::with_native_host(
            verifier,
            authority,
            NativeHost::new(HostCapacity::detect(), cpu_ceiling),
            task_limit,
        )
    }

    /// For environments that supply their own measured native budgets.
    pub fn with_native_host(
        verifier: &'trust dyn AppVerifier,
        authority: &'trust dyn OperationAuthority,
        host: NativeHost,
        task_limit: NonZeroUsize,
    ) -> Self {
        Self {
            catalogues: Catalogues::default(),
            clients: ApplicationClients::default(),
            bindings: BindingManager::default(),
            tasks: NativeQueue::new(host, task_limit),
            verifier,
            authority,
        }
    }

    /// Trusted embedding only: never export these mutable references as an
    /// app or provider capability.
    pub fn configure(&mut self) -> (&mut Catalogues, &mut BindingManager) {
        (&mut self.catalogues, &mut self.bindings)
    }

    /// Record a trusted health/qualification observation for this exact
    /// generation. Losing qualification while enabled or draining disables
    /// the provider and cleans up local work in the same call. A positive
    /// observation never enables a provider; the trusted embedding still
    /// owns verification and activation.
    pub fn observe_provider_health(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected_generation: NonZeroU64,
        healthy: bool,
        qualified: bool,
    ) -> Result<ProviderHealthUpdate, BindingError> {
        let fenced = self.bindings.observe_or_fence(
            tenant,
            provider,
            expected_generation,
            healthy,
            qualified,
        )?;
        Ok(ProviderHealthUpdate {
            provider_generation: fenced.unwrap_or(expected_generation),
            disabled_by_observation: fenced.is_some(),
            native_cleanup: fenced.map_or_else(NativeCleanup::default, |generation| {
                self.tasks
                    .drain_replaced_provider(tenant, provider, generation)
            }),
        })
    }

    /// Trusted embedding only. Disable the exact current generation and
    /// release its old native reservations without replacing metadata.
    /// Local bookkeeping does not assert an external process has stopped.
    pub fn disable_provider(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        expected_generation: NonZeroU64,
    ) -> Result<ProviderDisable, BindingError> {
        let provider_generation = self.bindings.transition(
            tenant,
            provider,
            expected_generation,
            ProviderState::Disabled,
        )?;
        Ok(ProviderDisable {
            provider_generation,
            native_cleanup: self.tasks.drain_replaced_provider(
                tenant,
                provider,
                provider_generation,
            ),
        })
    }

    /// Trusted embedding only. Update compatible metadata and replace a
    /// disabled installation together. Both revisions must be current.
    /// The replacement starts unqualified and cannot serve operations.
    /// Only old local task custody is cleaned up, not provider processes.
    pub fn replace_disabled_provider(
        &mut self,
        tenant: &TenantId,
        expected_catalogue: NonZeroU64,
        expected_generation: NonZeroU64,
        replacement: ProviderDescriptor,
        operations: BTreeSet<OperationId>,
    ) -> Result<ProviderReplacement, ProviderReplacementError> {
        let provider = replacement.id.clone();
        let metadata = self
            .catalogues
            .prepare_provider_replacement(tenant, expected_catalogue, replacement)
            .map_err(ProviderReplacementError::Catalogue)?;
        let provider_generation = self
            .bindings
            .replace_disabled(tenant, &provider, expected_generation, operations)
            .map_err(ProviderReplacementError::Binding)?;
        Ok(ProviderReplacement {
            catalogue_revision: metadata.commit(),
            provider_generation,
            native_cleanup: self.tasks.drain_replaced_provider(
                tenant,
                &provider,
                provider_generation,
            ),
        })
    }

    pub fn register_client(
        &mut self,
        evidence: &[u8],
        manifest: Manifest,
    ) -> Result<ClientState, BootstrapError> {
        self.clients.register(
            &mut self.catalogues,
            Some(self.verifier),
            evidence,
            manifest,
        )
    }

    /// Returns the app's exact registration receipt from the successful
    /// admission, without presenting the same proof to the verifier again.
    pub fn enroll_client(
        &mut self,
        evidence: &[u8],
        manifest: Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        self.clients.enroll(
            &mut self.catalogues,
            Some(self.verifier),
            evidence,
            manifest,
        )
    }

    /// Reattach the installed, authoritative revision in a clean runtime.
    /// Subsequent client access must still match the current installed record.
    pub fn attach_installed_client(
        &mut self,
        evidence: &[u8],
        manifest: Manifest,
        expected: &RegistrationView,
    ) -> Result<RegistrationView, BootstrapError> {
        self.clients.attach_installed(
            &mut self.catalogues,
            self.verifier,
            evidence,
            manifest,
            expected,
        )
    }

    /// Switch to a newer exact registration verified by the existing install
    /// authority, without restarting this runtime or affecting other apps.
    /// A transition grants no operation and closes no external dispatch.
    pub fn advance_installed_client(
        &mut self,
        evidence: &[u8],
        manifest: Manifest,
        previous: &RegistrationView,
        expected: &RegistrationView,
    ) -> Result<(RegistrationView, ClientTransition), BootstrapError> {
        let receipt = self.clients.advance_installed(
            &mut self.catalogues,
            self.verifier,
            evidence,
            manifest,
            previous,
            expected,
        )?;
        let transition = ClientTransition {
            revision: receipt.deployment_revision,
            native_cleanup: self
                .tasks
                .drain_client(&receipt.identity, previous.deployment_revision),
        };
        Ok((receipt, transition))
    }

    /// Read a deployment and compatible candidates without creating a
    /// client session or consulting the operation authority.
    pub fn inspect_client_deployment(
        &self,
        manifest: &Manifest,
        evidence: &[u8],
    ) -> Result<DeploymentView, BootstrapError> {
        self.clients
            .deployment(&self.catalogues, Some(self.verifier), evidence, manifest)
    }

    /// Compare a separately authenticated deployment pin with the current
    /// catalogue before exposing the plan. The caller must establish the
    /// pin's provenance. A match grants no operation or future access.
    pub fn inspect_pinned_deployment(
        &self,
        manifest: &Manifest,
        evidence: &[u8],
        expected: &RegistrationView,
    ) -> Result<DeploymentView, BootstrapError> {
        let current = self.inspect_client_deployment(manifest, evidence)?;
        if &current.registration != expected {
            return Err(BootstrapError::Denied);
        }
        Ok(current)
    }

    pub fn client<'run, 'app>(
        &'run mut self,
        manifest: &'app Manifest,
        evidence: &'app [u8],
    ) -> Result<LocalClient<'run, 'trust, 'app>, BootstrapError> {
        self.clients
            .current_app(&self.catalogues, Some(self.verifier), evidence, manifest)?;
        Ok(LocalClient {
            runtime: self,
            manifest,
            evidence,
        })
    }

    /// Open a local client only for this independently authenticated
    /// deployment pin. An identical manifest reinstalled at a new revision
    /// does not match. This does not grant any operation or resource access.
    pub fn client_for_pinned_deployment<'run, 'app>(
        &'run mut self,
        manifest: &'app Manifest,
        evidence: &'app [u8],
        expected: &RegistrationView,
    ) -> Result<LocalClient<'run, 'trust, 'app>, BootstrapError> {
        let current =
            self.clients
                .registration(&self.catalogues, Some(self.verifier), evidence, manifest)?;
        if &current != expected {
            return Err(BootstrapError::Denied);
        }
        Ok(LocalClient {
            runtime: self,
            manifest,
            evidence,
        })
    }

    /// Fence one verified deployment and release its local reservations.
    /// This is not provider shutdown or cancellation of a remote effect.
    pub fn retire_client(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        expected_revision: NonZeroU64,
    ) -> Result<ClientTransition, BootstrapError> {
        self.retire_client_with_receipt(manifest, evidence, expected_revision)
            .map(|(_, transition)| transition)
    }

    /// Return the fenced deployment's historical receipt and only its native
    /// task cleanup. Never infer remote cancellation or closure from this.
    pub fn retire_client_with_receipt(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        expected_revision: NonZeroU64,
    ) -> Result<(RetirementReceipt, ClientTransition), BootstrapError> {
        let receipt = self.clients.retire_with_receipt(
            &mut self.catalogues,
            Some(self.verifier),
            evidence,
            manifest,
            expected_revision,
        )?;
        let transition = ClientTransition {
            revision: receipt.fence_revision,
            native_cleanup: self
                .tasks
                .drain_client(&receipt.identity, receipt.retired_revision),
        };
        Ok((receipt, transition))
    }

    /// Cut over to the verified replacement before reclaiming the previous
    /// revision. The new revision cannot read or finish old work.
    pub fn replace_client(
        &mut self,
        replacement: Manifest,
        evidence: &[u8],
        expected_revision: NonZeroU64,
    ) -> Result<ClientTransition, BootstrapError> {
        self.replace_client_with_receipt(replacement, evidence, expected_revision)
            .map(|(_, transition)| transition)
    }

    /// Return the exact admitted replacement and the fenced old generation's
    /// cleanup in one transition. The receipt is metadata, not authorization.
    pub fn replace_client_with_receipt(
        &mut self,
        replacement: Manifest,
        evidence: &[u8],
        expected_revision: NonZeroU64,
    ) -> Result<(RegistrationView, ClientTransition), BootstrapError> {
        let receipt = self.clients.replace_with_receipt(
            &mut self.catalogues,
            Some(self.verifier),
            evidence,
            replacement,
            expected_revision,
        )?;
        let transition = ClientTransition {
            revision: receipt.deployment_revision,
            native_cleanup: self
                .tasks
                .drain_client(&receipt.identity, expected_revision),
        };
        Ok((receipt, transition))
    }

    /// Trusted host ingestion; applications cannot inject bytes through the
    /// app-facing LocalClient. The normal binding, quota and deadline apply.
    pub fn submit_native_snapshot(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        input: NativeSnapshotSubmission<'_>,
    ) -> Result<Ticket, TaskError> {
        self.with_task_access(manifest, evidence, Some(input.resource), |queue, access| {
            queue.submit_snapshot(
                access,
                input.binding,
                input.idempotency,
                input.read,
                input.snapshot,
                input.deadline,
            )
        })
    }

    /// Preview from a complete snapshot supplied by the trusted embedding.
    /// This is an explicit preview operation, not an exact pinned download
    /// or proof that a partial kernel read reached the end of a file.
    pub fn submit_native_snapshot_preview(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        input: NativeSnapshotSubmission<'_>,
    ) -> Result<Ticket, TaskError> {
        self.with_task_access(manifest, evidence, Some(input.resource), |queue, access| {
            queue.submit_snapshot_preview(
                access,
                input.binding,
                input.idempotency,
                input.read,
                input.snapshot,
                input.deadline,
            )
        })
    }

    /// Use a verified, already captured preview window without reading or
    /// copying an entire file. A short response is data, not an EOF assertion.
    pub fn submit_native_captured_preview(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        input: NativeCapturedPreviewSubmission<'_>,
    ) -> Result<Ticket, TaskError> {
        self.with_task_access(manifest, evidence, Some(input.resource), |queue, access| {
            queue.submit_captured_window(
                access,
                input.binding,
                input.idempotency,
                CapturedWindow {
                    read: input.read,
                    bytes: input.bytes,
                    pin: None,
                },
                input.deadline,
            )
        })
    }

    /// Ingest a verified exact capture under the exact-read grant.
    /// A short response or different source pin is rejected, without
    /// claiming the supplied file identity was authenticated by V2.
    pub fn submit_native_captured_exact(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        input: NativeCapturedExactSubmission<'_>,
    ) -> Result<Ticket, TaskError> {
        let window = input.window;
        self.with_task_access(
            manifest,
            evidence,
            Some(window.resource),
            |queue, access| {
                queue.submit_captured_window(
                    access,
                    window.binding,
                    window.idempotency,
                    CapturedWindow {
                        read: window.read,
                        bytes: window.bytes,
                        pin: Some((input.expected_file_identity, input.verified_file_identity)),
                    },
                    window.deadline,
                )
            },
        )
    }

    /// Host-driver operation, not part of the application interface.
    pub fn start_native(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        ticket: &Ticket,
    ) -> Result<Start, TaskError> {
        self.with_task_access(manifest, evidence, None, |queue, access| {
            queue.start(access, ticket)
        })
    }

    /// Host-driver operation. The token is exact and still requires current
    /// identity and grant, and no caller-supplied output is accepted.
    pub fn finish_native(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        attempt: &TaskAttempt,
    ) -> Result<TaskState, TaskError> {
        self.with_task_access(manifest, evidence, None, |queue, access| {
            queue.finish_attempt(access, attempt)
        })
    }

    /// Start only if the trusted driver supplies the exact resource.
    /// No endpoint, external operation or remote worker is contacted.
    pub fn start_native_for_resource(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        resource: &ResourceScope,
        ticket: &Ticket,
    ) -> Result<Start, TaskError> {
        self.with_task_access(manifest, evidence, Some(resource), |queue, access| {
            queue.start(access, ticket)
        })
    }

    /// Recheck current identity and grant against the driver's exact target.
    pub fn finish_native_for_resource(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        resource: &ResourceScope,
        attempt: &TaskAttempt,
    ) -> Result<TaskState, TaskError> {
        self.with_task_access(manifest, evidence, Some(resource), |queue, access| {
            queue.finish_attempt(access, attempt)
        })
    }

    /// Release the exact native slot after denial/revocation. Applications
    /// never receive the driver token and this method reveals no task result.
    pub fn abandon_native(&mut self, attempt: &TaskAttempt) -> Result<(), TaskError> {
        self.tasks.abandon_attempt(attempt)
    }

    /// Trusted embedding only: aggregate host accounting is not an
    /// application endpoint and reveals no task or tenant identities.
    pub fn native_usage(&self) -> HostUsage {
        self.tasks.host_usage()
    }

    pub fn collect_expired_tasks(&mut self) -> usize {
        self.tasks.collect_expired()
    }

    fn with_task_access<R>(
        &mut self,
        manifest: &Manifest,
        evidence: &[u8],
        resource: Option<&ResourceScope>,
        call: impl FnOnce(&mut NativeQueue, &Access<'_>) -> R,
    ) -> R {
        let access = Access {
            bindings: &self.bindings,
            clients: &self.clients,
            catalogues: &self.catalogues,
            app: AppContext {
                manifest,
                evidence,
                verifier: Some(self.verifier),
            },
            authority: Some(self.authority),
            resource,
        };
        call(&mut self.tasks, &access)
    }
}

impl LocalClient<'_, '_, '_> {
    /// Read-only current binding check from the verified application context.
    /// It does not issue authority, run an operation, or refresh an expired grant.
    pub(crate) fn revalidate_amf_binding(&self, binding: &Binding) -> Result<(), BindingError> {
        self.runtime.bindings.revalidate(
            &self.runtime.clients,
            &self.runtime.catalogues,
            self.context(),
            binding,
            Some(self.runtime.authority),
        )
    }

    fn context(&self) -> AppContext<'_> {
        AppContext {
            manifest: self.manifest,
            evidence: self.evidence,
            verifier: Some(self.runtime.verifier),
        }
    }

    /// Discover this deployment's app identity and generation only.
    pub fn registration(&self) -> Result<RegistrationView, BootstrapError> {
        self.runtime.clients.registration(
            &self.runtime.catalogues,
            Some(self.runtime.verifier),
            self.evidence,
            self.manifest,
        )
    }

    pub fn plan(&self) -> Result<Plan, BootstrapError> {
        self.runtime.clients.plan(
            &self.runtime.catalogues,
            Some(self.runtime.verifier),
            self.evidence,
            self.manifest,
        )
    }

    pub fn bind(&self, request: BindRequest<'_>) -> Result<Binding, BindingError> {
        self.runtime.bindings.bind(
            &self.runtime.clients,
            &self.runtime.catalogues,
            self.context(),
            request,
            Some(self.runtime.authority),
        )
    }

    /// Resource-specific handles are opt-in and never stand for app-wide readiness.
    pub fn bind_resource(
        &self,
        request: BindRequest<'_>,
        resource: crate::bindings::ResourceScope,
    ) -> Result<Binding, BindingError> {
        self.runtime.bindings.bind_resource(
            &self.runtime.clients,
            &self.runtime.catalogues,
            self.context(),
            request,
            resource,
            Some(self.runtime.authority),
        )
    }

    pub fn verify_resource_binding(
        &self,
        binding: &Binding,
        resource: &crate::bindings::ResourceScope,
    ) -> Result<(), BindingError> {
        self.runtime.bindings.revalidate_resource(
            &self.runtime.clients,
            &self.runtime.catalogues,
            self.context(),
            binding,
            resource,
            Some(self.runtime.authority),
        )
    }

    /// Resolve exactly the explicitly requested operations on one resource.
    /// A denial or stale grant returns no handles, even if other operations
    /// in the same batch passed. Each operation still revalidates on use.
    pub fn prepare_resource_bindings(
        &self,
        resource: crate::bindings::ResourceScope,
        requests: &[BindRequest<'_>],
    ) -> Result<PreparedResourceBindings, PrepareError> {
        const MAX_RESOURCE_OPERATIONS: usize = 32;
        if requests.is_empty() || requests.len() > MAX_RESOURCE_OPERATIONS {
            return Err(PrepareError::InvalidResourceBatch);
        }
        let mut ops = BTreeSet::new();
        for request in requests {
            if !ops.insert((request.capability, request.operation)) {
                return Err(PrepareError::InvalidResourceBatch);
            }
        }

        let mut handles = BTreeMap::new();
        for (capability, operation) in ops {
            let handle = self
                .bind_resource(
                    BindRequest {
                        capability,
                        operation,
                    },
                    resource.clone(),
                )
                .map_err(|reason| PrepareError::Required {
                    capability: capability.clone(),
                    operation: operation.clone(),
                    reason,
                })?;
            handles.insert((capability.clone(), operation.clone()), handle);
        }
        for handle in handles.values() {
            self.verify_resource_binding(handle, &resource)
                .map_err(PrepareError::Revalidation)?;
        }
        Ok(PreparedResourceBindings { resource, handles })
    }

    /// Resolve only the operations in the verified client manifest, with
    /// required operations first. A required failure returns no handles.
    /// An optional refusal is recorded as a gap, never as a fallback grant.
    pub fn prepare_bindings(&self) -> Result<PreparedBindings, PrepareError> {
        let plan = self.plan().map_err(PrepareError::App)?;
        if plan.state == PlanState::Blocked {
            return Err(PrepareError::BlockedPlan);
        }
        let mut requirements: Vec<_> = self.manifest.requirements.iter().collect();
        requirements.sort_by_key(|requirement| (!requirement.required, &requirement.capability));
        let mut handles = BTreeMap::new();
        for requirement in requirements {
            for operation in &requirement.operations {
                match self.bind(BindRequest {
                    capability: &requirement.capability,
                    operation,
                }) {
                    Ok(handle) => {
                        handles.insert((requirement.capability.clone(), operation.clone()), handle);
                    }
                    Err(reason) if requirement.required => {
                        return Err(PrepareError::Required {
                            capability: requirement.capability.clone(),
                            operation: operation.clone(),
                            reason,
                        });
                    }
                    Err(BindingError::Denied | BindingError::Unqualified) => {}
                    Err(reason) => return Err(PrepareError::Revalidation(reason)),
                }
            }
        }
        let existing: Vec<_> = handles.values().collect();
        let coverage = self
            .coverage(&existing)
            .map_err(PrepareError::Revalidation)?;
        if coverage.plan_state == PlanState::Blocked || !coverage.missing_required.is_empty() {
            return Err(PrepareError::Incomplete);
        }
        Ok(PreparedBindings { handles, coverage })
    }

    pub fn coverage(&self, bindings: &[&Binding]) -> Result<BindingCoverage, BindingError> {
        self.runtime.bindings.coverage(
            &self.runtime.clients,
            &self.runtime.catalogues,
            self.context(),
            bindings,
            Some(self.runtime.authority),
        )
    }

    fn with_queue<R>(&mut self, call: impl FnOnce(&mut NativeQueue, &Access<'_>) -> R) -> R {
        self.runtime
            .with_task_access(self.manifest, self.evidence, None, call)
    }

    pub fn submit(
        &mut self,
        binding: Binding,
        idempotency: NonZeroU64,
        input: CheckedAdd,
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        self.with_queue(|queue, access| queue.submit(access, binding, idempotency, input, deadline))
    }

    pub fn observe(&mut self, ticket: &Ticket) -> Result<(TaskState, Option<u64>), TaskError> {
        self.with_queue(|queue, access| queue.observe(access, ticket))
    }

    pub fn snapshot(&mut self, ticket: &Ticket) -> Result<TaskSnapshot, TaskError> {
        self.with_queue(|queue, access| queue.snapshot(access, ticket))
    }

    pub fn progress(&mut self, ticket: &Ticket) -> Result<Vec<TaskEvent>, TaskError> {
        self.with_queue(|queue, access| queue.progress(access, ticket).map(<[TaskEvent]>::to_vec))
    }

    /// Poll only newly observed native events for this ticket. This history
    /// does not survive a restart and does not grant access to any result.
    pub fn progress_since(
        &mut self,
        ticket: &Ticket,
        after_revision: u64,
    ) -> Result<TaskProgress, TaskError> {
        self.with_queue(|queue, access| queue.progress_since(access, ticket, after_revision))
    }

    /// Submit the built-in native operation for the explicitly resolved
    /// resource. An app-wide binding cannot be used here.
    pub fn submit_for_resource(
        &mut self,
        resource: &ResourceScope,
        binding: Binding,
        idempotency: NonZeroU64,
        input: CheckedAdd,
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        self.runtime.with_task_access(
            self.manifest,
            self.evidence,
            Some(resource),
            |queue, access| queue.submit(access, binding, idempotency, input, deadline),
        )
    }

    /// Obtain only a finished scoped read through fresh app and grant checks.
    pub fn read_snapshot_result(
        &mut self,
        resource: &ResourceScope,
        ticket: &Ticket,
    ) -> Result<Option<Arc<[u8]>>, TaskError> {
        self.read_snapshot_output(resource, ticket)
            .map(|value| value.map(|result| result.bytes))
    }

    /// Read the same authorized scoped bytes and integrity metadata as
    /// one result, not a separate digest from a different observation.
    pub fn read_snapshot_output(
        &mut self,
        resource: &ResourceScope,
        ticket: &Ticket,
    ) -> Result<Option<NativeSnapshotResult>, TaskError> {
        self.runtime.with_task_access(
            self.manifest,
            self.evidence,
            Some(resource),
            |queue, access| queue.snapshot_output(access, ticket),
        )
    }

    pub fn snapshot_for_resource(
        &mut self,
        resource: &ResourceScope,
        ticket: &Ticket,
    ) -> Result<TaskSnapshot, TaskError> {
        self.runtime.with_task_access(
            self.manifest,
            self.evidence,
            Some(resource),
            |queue, access| queue.snapshot(access, ticket),
        )
    }

    pub fn progress_since_for_resource(
        &mut self,
        resource: &ResourceScope,
        ticket: &Ticket,
        after_revision: u64,
    ) -> Result<TaskProgress, TaskError> {
        self.runtime.with_task_access(
            self.manifest,
            self.evidence,
            Some(resource),
            |queue, access| queue.progress_since(access, ticket, after_revision),
        )
    }

    pub fn cancel_for_resource(
        &mut self,
        resource: &ResourceScope,
        ticket: &Ticket,
    ) -> Result<(), TaskError> {
        self.runtime.with_task_access(
            self.manifest,
            self.evidence,
            Some(resource),
            |queue, access| queue.cancel(access, ticket),
        )
    }

    pub fn cancel(&mut self, ticket: &Ticket) -> Result<(), TaskError> {
        self.with_queue(|queue, access| queue.cancel(access, ticket))
    }
}
