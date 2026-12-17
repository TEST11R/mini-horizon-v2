//! A bounded, single-driver, in-memory native queue. No shell, dynamic code,
//! durable claims, or remote fallback. A host must drive queued handles.

use crate::bindings::{
    AppContext, Binding, BindingError, BindingManager, OperationAuthority, ResourceScope,
};
use crate::bootstrap::{ApplicationClients, VerifiedApp};
use crate::contracts::{ClientId, ProviderId, TenantId};
use crate::native_host::{HostUsage, NativeHost, Reservation, ReservationError, ResourceRequest};
use crate::registry::Catalogues;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PER_CLIENT_LIMIT: usize = 32;
const PER_TENANT_LIMIT: usize = 64;
const MAX_LIFETIME: Duration = Duration::from_secs(60);
const MAX_SNAPSHOT_SLICE: usize = 64 * 1024;
const MAX_SNAPSHOT_PREVIEW: usize = 32 * 1024;
const MAX_BUFFERED_SNAPSHOT_BYTES: usize = 4 * 1024 * 1024;

pub struct Access<'a> {
    pub bindings: &'a BindingManager,
    pub clients: &'a ApplicationClients,
    pub catalogues: &'a Catalogues,
    pub app: AppContext<'a>,
    pub authority: Option<&'a dyn OperationAuthority>,
    /// The actual operation target, if the driver or app adapter supplied
    /// one. Never infer it from an incoming binding or task ticket.
    pub resource: Option<&'a ResourceScope>,
}

impl Access<'_> {
    fn check(&self, binding: &Binding) -> Result<(), TaskError> {
        let app = AppContext {
            manifest: self.app.manifest,
            evidence: self.app.evidence,
            verifier: self.app.verifier,
        };
        let decision = match self.resource {
            Some(resource) => self.bindings.revalidate_resource(
                self.clients,
                self.catalogues,
                app,
                binding,
                resource,
                self.authority,
            ),
            None => self.bindings.revalidate(
                self.clients,
                self.catalogues,
                app,
                binding,
                self.authority,
            ),
        };
        decision.map_err(TaskError::Binding)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskState {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Expired,
}

/// Bounded local progress history. It is not a cross-process event stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskEvent {
    Queued,
    Started,
    Terminal(TaskState),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskError {
    Binding(BindingError),
    Native(ReservationError),
    Unsupported,
    Full,
    Conflict,
    Missing,
    StaleAttempt,
    Deadline,
}

/// A monotonic per-task snapshot, not an event replay or durable cursor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TaskSnapshot {
    pub revision: u64,
    pub state: TaskState,
    pub result: Option<u64>,
}

/// In-memory events after a caller's last observed revision. The revision
/// is meaningful only for the same runtime and opaque ticket.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskProgress {
    pub revision: u64,
    pub events: Vec<TaskEvent>,
}

/// The opaque claim from a successful start. This queue never retries a
/// logical task, so that runtime's monotonic task ID uniquely fences its
/// only attempt. No caller can supply a completion value.
pub struct TaskAttempt(Ticket);

pub enum Start {
    Started(TaskAttempt),
    Unchanged(TaskState),
}

pub struct Ticket {
    id: u64,
    runtime: Arc<()>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CheckedAdd {
    pub left: u64,
    pub right: u64,
}

/// A window in an immutable snapshot already captured by the trusted
/// embedding. The queue never opens a path, socket or provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapshotRead {
    pub offset: usize,
    pub length: NonZeroUsize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotReadMode {
    Exact,
    /// Slice an already complete immutable snapshot.
    Preview,
    /// The trusted host already captured the requested window. It did
    /// not assert a complete snapshot or prove source EOF to this queue.
    CapturedPreview,
    /// File identity checked by the trusted source under an exact pinned
    /// read, not discovered or authenticated by this queue.
    CapturedExact {
        file_identity: [u8; 32],
    },
}

/// Integrity metadata for this authorized local result; not a signature,
/// provenance assertion, replay permission, or new operation grant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SnapshotResultReceipt {
    pub resource: ResourceScope,
    pub offset: usize,
    pub length: usize,
    pub requested_length: usize,
    pub mode: SnapshotReadMode,
    pub end_of_snapshot: bool,
    pub sha256: [u8; 32],
    pub task_revision: u64,
}

pub struct NativeSnapshotResult {
    pub receipt: SnapshotResultReceipt,
    pub bytes: Arc<[u8]>,
}

pub(crate) struct CapturedWindow<'a> {
    pub read: SnapshotRead,
    pub bytes: &'a [u8],
    pub pin: Option<([u8; 32], [u8; 32])>,
}

#[derive(Eq, PartialEq)]
struct SnapshotIdentity {
    read: SnapshotRead,
    mode: SnapshotReadMode,
    end_of_snapshot: bool,
    length: usize,
    digest: [u8; 32],
}

#[derive(Eq, PartialEq)]
enum TaskWork<Bytes> {
    Add(CheckedAdd),
    // Retired or expired work can keep its task record without its bytes.
    DiscardedSnapshot,
    Snapshot {
        read: SnapshotRead,
        mode: SnapshotReadMode,
        end_of_snapshot: bool,
        bytes: Bytes,
    },
}

impl<Bytes: AsRef<[u8]>> TaskWork<Bytes> {
    fn retained_bytes(&self) -> usize {
        match self {
            Self::Add(_) | Self::DiscardedSnapshot => 0,
            Self::Snapshot { bytes, .. } => bytes.as_ref().len(),
        }
    }

    fn borrowed(&self) -> TaskWork<&[u8]> {
        match self {
            Self::Add(input) => TaskWork::Add(*input),
            Self::DiscardedSnapshot => TaskWork::DiscardedSnapshot,
            Self::Snapshot {
                read,
                mode,
                end_of_snapshot,
                bytes,
            } => TaskWork::Snapshot {
                read: *read,
                mode: *mode,
                end_of_snapshot: *end_of_snapshot,
                bytes: bytes.as_ref(),
            },
        }
    }

    fn snapshot_identity(&self) -> Option<SnapshotIdentity> {
        let Self::Snapshot {
            read,
            mode,
            end_of_snapshot,
            bytes,
        } = self
        else {
            return None;
        };
        let bytes = bytes.as_ref();
        Some(SnapshotIdentity {
            read: *read,
            mode: *mode,
            end_of_snapshot: *end_of_snapshot,
            length: bytes.len(),
            digest: Sha256::digest(bytes).into(),
        })
    }

    fn resources(&self) -> ResourceRequest {
        ResourceRequest {
            cpu: NonZeroUsize::MIN,
            memory_bytes: self.retained_bytes() as u64,
            storage_bytes: 0,
        }
    }
}

impl TaskWork<&[u8]> {
    fn into_owned(self) -> TaskWork<Arc<[u8]>> {
        match self {
            Self::Add(input) => TaskWork::Add(input),
            Self::DiscardedSnapshot => TaskWork::DiscardedSnapshot,
            Self::Snapshot {
                read,
                mode,
                end_of_snapshot,
                bytes,
            } => TaskWork::Snapshot {
                read,
                mode,
                end_of_snapshot,
                bytes: Arc::from(bytes),
            },
        }
    }
}

struct Task {
    binding: Binding,
    input: TaskWork<Arc<[u8]>>,
    deadline: Instant,
    state: TaskState,
    result: Option<u64>,
    snapshot_digest: Option<[u8; 32]>,
    // Private retry fingerprint only; no retained bytes or result receipt.
    redacted_snapshot_identity: Option<SnapshotIdentity>,
    events: Vec<TaskEvent>,
    reservation: Option<Reservation>,
}

impl Task {
    /// A result is live only through the same exclusive deadline used
    /// by native snapshot reads. Progress metadata is retained separately.
    fn visible_result(&self, now: Instant) -> Option<u64> {
        self.result.filter(|_| retained(self.deadline, now))
    }

    fn discard_snapshot(&mut self) {
        if matches!(self.input, TaskWork::Snapshot { .. }) {
            self.input = TaskWork::DiscardedSnapshot;
            self.snapshot_digest = None;
        }
    }

    fn finish(&mut self, state: TaskState, result: Option<u64>) {
        if matches!(state, TaskState::Cancelled | TaskState::Failed) {
            self.redacted_snapshot_identity = self.input.snapshot_identity();
            self.discard_snapshot();
        }
        self.state = state;
        self.result = result;
        self.snapshot_digest = None;
        self.events.push(TaskEvent::Terminal(state));
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NativeCleanup {
    pub cancelled: usize,
    /// Still tracked; expiry maintenance can retry reservation release.
    pub pending: usize,
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct SubmissionKey {
    tenant: TenantId,
    client: ClientId,
    client_revision: NonZeroU64,
    request: NonZeroU64,
}

pub struct NativeQueue {
    host: NativeHost,
    runtime: Arc<()>,
    next: u64,
    capacity: usize,
    ids: BTreeMap<SubmissionKey, u64>,
    tasks: BTreeMap<u64, Task>,
}

impl NativeQueue {
    pub fn new(host: NativeHost, capacity: NonZeroUsize) -> Self {
        Self {
            host,
            runtime: Arc::new(()),
            next: 0,
            capacity: capacity.get().min(1024),
            ids: BTreeMap::new(),
            tasks: BTreeMap::new(),
        }
    }

    pub(crate) fn host_usage(&self) -> HostUsage {
        self.host.usage()
    }

    pub fn submit(
        &mut self,
        access: &Access<'_>,
        binding: Binding,
        idempotency: NonZeroU64,
        input: CheckedAdd,
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        access.check(&binding)?;
        self.submit_work(access, binding, idempotency, TaskWork::Add(input), deadline)
    }

    pub(crate) fn submit_snapshot(
        &mut self,
        access: &Access<'_>,
        binding: Binding,
        idempotency: NonZeroU64,
        read: SnapshotRead,
        snapshot: &[u8],
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        access.check(&binding)?;
        let input = Self::snapshot_input(read, snapshot, SnapshotReadMode::Exact)?;
        self.submit_work(access, binding, idempotency, input, deadline)
    }

    pub(crate) fn submit_snapshot_preview(
        &mut self,
        access: &Access<'_>,
        binding: Binding,
        idempotency: NonZeroU64,
        read: SnapshotRead,
        complete_snapshot: &[u8],
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        access.check(&binding)?;
        let input = Self::snapshot_input(read, complete_snapshot, SnapshotReadMode::Preview)?;
        self.submit_work(access, binding, idempotency, input, deadline)
    }

    pub(crate) fn submit_captured_window(
        &mut self,
        access: &Access<'_>,
        binding: Binding,
        idempotency: NonZeroU64,
        capture: CapturedWindow<'_>,
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        access.check(&binding)?;
        let requested = capture.read.length.get();
        if requested > MAX_SNAPSHOT_PREVIEW
            || capture.bytes.len() > requested
            || capture.read.offset.checked_add(requested).is_none()
        {
            return Err(TaskError::Unsupported);
        }
        let mode = match capture.pin {
            None => SnapshotReadMode::CapturedPreview,
            Some((expected, verified)) => {
                if expected == [0; 32] || verified != expected || capture.bytes.len() != requested {
                    return Err(TaskError::Unsupported);
                }
                SnapshotReadMode::CapturedExact {
                    file_identity: verified,
                }
            }
        };
        self.submit_work(
            access,
            binding,
            idempotency,
            TaskWork::Snapshot {
                read: capture.read,
                mode,
                end_of_snapshot: false,
                bytes: capture.bytes,
            },
            deadline,
        )
    }

    fn snapshot_input(
        read: SnapshotRead,
        snapshot: &[u8],
        mode: SnapshotReadMode,
    ) -> Result<TaskWork<&[u8]>, TaskError> {
        let limit = match mode {
            SnapshotReadMode::Exact => MAX_SNAPSHOT_SLICE,
            SnapshotReadMode::Preview => MAX_SNAPSHOT_PREVIEW,
            SnapshotReadMode::CapturedPreview | SnapshotReadMode::CapturedExact { .. } => {
                return Err(TaskError::Unsupported);
            }
        };
        if read.length.get() > limit {
            return Err(TaskError::Unsupported);
        }
        let requested_end = read
            .offset
            .checked_add(read.length.get())
            .ok_or(TaskError::Unsupported)?;
        let end = match mode {
            SnapshotReadMode::Exact => requested_end,
            SnapshotReadMode::Preview => requested_end.min(snapshot.len()),
            SnapshotReadMode::CapturedPreview | SnapshotReadMode::CapturedExact { .. } => {
                return Err(TaskError::Unsupported);
            }
        };
        let slice = snapshot
            .get(read.offset..end)
            .ok_or(TaskError::Unsupported)?;
        Ok(TaskWork::Snapshot {
            read,
            mode,
            end_of_snapshot: end == snapshot.len(),
            bytes: slice,
        })
    }

    fn submit_work(
        &mut self,
        access: &Access<'_>,
        binding: Binding,
        idempotency: NonZeroU64,
        input: TaskWork<&[u8]>,
        deadline: Instant,
    ) -> Result<Ticket, TaskError> {
        let scope = binding.scope();
        let (capability, operation) = match &input {
            TaskWork::Add(_) => ("arcum.host.arithmetic", "checked-add"),
            TaskWork::DiscardedSnapshot => return Err(TaskError::Unsupported),
            TaskWork::Snapshot {
                mode: SnapshotReadMode::Exact | SnapshotReadMode::CapturedExact { .. },
                ..
            } => ("arcum.host.snapshot", "read-slice"),
            TaskWork::Snapshot {
                mode: SnapshotReadMode::Preview | SnapshotReadMode::CapturedPreview,
                ..
            } => ("arcum.host.snapshot", "read-preview"),
        };
        if (matches!(input, TaskWork::Snapshot { .. }) && access.resource.is_none())
            || scope.provider.as_str() != "arcum.host.native"
            || scope.capability.as_str() != capability
            || scope.operation.as_str() != operation
            || scope.contract.major.get() != 1
            || scope.contract.minor != 0
        {
            return Err(TaskError::Unsupported);
        }
        let key = SubmissionKey {
            tenant: scope.tenant.clone(),
            client: scope.client.clone(),
            client_revision: binding.client_revision(),
            request: idempotency,
        };
        if let Some(id) = self.ids.get(&key) {
            let old = self.tasks.get(id).ok_or(TaskError::Missing)?;
            access.check(&old.binding)?;
            if !retained(old.deadline, Instant::now()) {
                return Err(TaskError::Deadline);
            }
            if old.binding.scope() != scope {
                return Err(TaskError::Conflict);
            }
            let same_input = match &old.redacted_snapshot_identity {
                Some(redacted) => input.snapshot_identity().as_ref() == Some(redacted),
                None => old.input.borrowed() == input,
            };
            if !same_input {
                return Err(TaskError::Conflict);
            }
            return Ok(Ticket {
                id: *id,
                runtime: Arc::clone(&self.runtime),
            });
        }
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > MAX_LIFETIME {
            return Err(TaskError::Deadline);
        }
        if self.tasks.len() >= self.capacity
            || self
                .tasks
                .values()
                .filter(|task| task.binding.scope().tenant == scope.tenant)
                .count()
                >= PER_TENANT_LIMIT
            || self
                .tasks
                .values()
                .filter(|task| {
                    let old = task.binding.scope();
                    old.tenant == scope.tenant && old.client == scope.client
                })
                .count()
                >= PER_CLIENT_LIMIT
        {
            return Err(TaskError::Full);
        }
        let bytes = input.retained_bytes();
        if bytes != 0 {
            let budget = self
                .host
                .capacity()
                .memory_bytes
                .ok_or(TaskError::Native(ReservationError::UnknownCapacity))?
                .min(MAX_BUFFERED_SNAPSHOT_BYTES as u64);
            if bytes as u64 > budget {
                return Err(TaskError::Full);
            }
            if !self.snapshot_bytes_fit(bytes, budget) {
                // Only queue-owned data with no active reservation can
                // be dropped here. Keep task history and idempotency.
                for task in self.tasks.values_mut() {
                    if task.reservation.is_none() && !retained(task.deadline, now) {
                        task.discard_snapshot();
                    }
                }
                if !self.snapshot_bytes_fit(bytes, budget) {
                    return Err(TaskError::Full);
                }
                access.check(&binding)?;
                if !retained(deadline, Instant::now()) {
                    return Err(TaskError::Deadline);
                }
            }
        }
        let id = self.next.checked_add(1).ok_or(TaskError::Full)?;
        self.ids.insert(key, id);
        self.tasks.insert(
            id,
            Task {
                binding,
                // Only a new, scoped and capacity-checked task owns a copy.
                input: input.into_owned(),
                deadline,
                state: TaskState::Queued,
                result: None,
                snapshot_digest: None,
                redacted_snapshot_identity: None,
                events: vec![TaskEvent::Queued],
                reservation: None,
            },
        );
        self.next = id;
        Ok(Ticket {
            id,
            runtime: Arc::clone(&self.runtime),
        })
    }

    fn snapshot_bytes_fit(&self, extra: usize, budget: u64) -> bool {
        self.tasks
            .values()
            .map(|task| task.input.retained_bytes())
            .sum::<usize>()
            .checked_add(extra)
            .is_some_and(|requested| requested as u64 <= budget)
    }

    fn verify_ticket(&self, access: &Access<'_>, ticket: &Ticket) -> Result<(), TaskError> {
        if !Arc::ptr_eq(&ticket.runtime, &self.runtime) {
            return Err(TaskError::Missing);
        }
        let task = self.tasks.get(&ticket.id).ok_or(TaskError::Missing)?;
        access.check(&task.binding)
    }

    pub fn observe(
        &self,
        access: &Access<'_>,
        ticket: &Ticket,
    ) -> Result<(TaskState, Option<u64>), TaskError> {
        self.verify_ticket(access, ticket)?;
        let task = self.tasks.get(&ticket.id).ok_or(TaskError::Missing)?;
        Ok((task.state, task.visible_result(Instant::now())))
    }

    pub fn snapshot(
        &self,
        access: &Access<'_>,
        ticket: &Ticket,
    ) -> Result<TaskSnapshot, TaskError> {
        self.verify_ticket(access, ticket)?;
        let task = self.tasks.get(&ticket.id).ok_or(TaskError::Missing)?;
        Ok(TaskSnapshot {
            revision: task.events.len() as u64,
            state: task.state,
            result: task.visible_result(Instant::now()),
        })
    }

    pub(crate) fn snapshot_output(
        &self,
        access: &Access<'_>,
        ticket: &Ticket,
    ) -> Result<Option<NativeSnapshotResult>, TaskError> {
        self.verify_ticket(access, ticket)?;
        let task = self.tasks.get(&ticket.id).ok_or(TaskError::Missing)?;
        let TaskWork::Snapshot {
            read,
            mode,
            end_of_snapshot,
            bytes,
        } = &task.input
        else {
            if matches!(task.input, TaskWork::DiscardedSnapshot) {
                if !retained(task.deadline, Instant::now()) {
                    return Err(TaskError::Deadline);
                }
                if task.redacted_snapshot_identity.is_some() {
                    return Ok(None);
                }
            }
            return Err(TaskError::Unsupported);
        };
        if !retained(task.deadline, Instant::now()) {
            return Err(TaskError::Deadline);
        }
        if task.state != TaskState::Completed {
            return Ok(None);
        }
        let resource = task
            .binding
            .scope()
            .resource
            .clone()
            .ok_or(TaskError::Unsupported)?;
        let sha256 = task.snapshot_digest.ok_or(TaskError::StaleAttempt)?;
        Ok(Some(NativeSnapshotResult {
            receipt: SnapshotResultReceipt {
                resource,
                offset: read.offset,
                length: bytes.len(),
                requested_length: read.length.get(),
                mode: *mode,
                end_of_snapshot: *end_of_snapshot,
                sha256,
                task_revision: task.events.len() as u64,
            },
            bytes: Arc::clone(bytes),
        }))
    }

    pub fn progress(
        &self,
        access: &Access<'_>,
        ticket: &Ticket,
    ) -> Result<&[TaskEvent], TaskError> {
        self.verify_ticket(access, ticket)?;
        let task = self.tasks.get(&ticket.id).ok_or(TaskError::Missing)?;
        Ok(&task.events)
    }

    /// Authorize the ticket before inspecting the requested revision.
    /// A revision ahead of this task's history is a conflict, not an empty replay.
    pub fn progress_since(
        &self,
        access: &Access<'_>,
        ticket: &Ticket,
        after_revision: u64,
    ) -> Result<TaskProgress, TaskError> {
        let history = self.progress(access, ticket)?;
        let offset = usize::try_from(after_revision).map_err(|_| TaskError::Conflict)?;
        let events = history.get(offset..).ok_or(TaskError::Conflict)?;
        Ok(TaskProgress {
            revision: history.len() as u64,
            events: events.to_vec(),
        })
    }

    /// Embedding maintenance. Retain every idempotency record through its
    /// original deadline regardless of whether it completed or was cancelled.
    /// A replay of the original expired submission cannot open a new attempt.
    pub fn collect_expired(&mut self) -> usize {
        self.collect_at(Instant::now())
    }

    fn collect_at(&mut self, now: Instant) -> usize {
        let previous = self.tasks.len();
        let host = &mut self.host;
        self.tasks.retain(|_, task| {
            if retained(task.deadline, now) {
                return true;
            }
            // Drop the idempotency row only if its live reservation, if
            // any, was released. Do not discard bookkeeping on an error.
            task.reservation
                .as_ref()
                .is_some_and(|reserved| host.cancel(reserved).is_err())
        });
        self.ids.retain(|_, id| self.tasks.contains_key(id));
        previous - self.tasks.len()
    }

    pub fn cancel(&mut self, access: &Access<'_>, ticket: &Ticket) -> Result<(), TaskError> {
        self.verify_ticket(access, ticket)?;
        let task = self.tasks.get_mut(&ticket.id).ok_or(TaskError::Missing)?;
        Self::cancel_active(&mut self.host, task)
    }

    /// Release reservations only for the authenticated old deployment.
    /// Keep the tombstones until their original deadlines, even though
    /// the caller's old revision can no longer observe them.
    pub(crate) fn drain_client(
        &mut self,
        app: &VerifiedApp,
        old_revision: NonZeroU64,
    ) -> NativeCleanup {
        self.drain_matching(|binding| {
            let scope = binding.scope();
            scope.tenant == app.tenant
                && scope.client == app.client
                && binding.client_revision() == old_revision
        })
    }

    /// Release only local reservations for this tenant/provider's older
    /// generations; no provider process or external task is stopped here.
    pub(crate) fn drain_replaced_provider(
        &mut self,
        tenant: &TenantId,
        provider: &ProviderId,
        replacement_generation: NonZeroU64,
    ) -> NativeCleanup {
        self.drain_matching(|binding| {
            let scope = binding.scope();
            &scope.tenant == tenant
                && &scope.provider == provider
                && scope.provider_generation < replacement_generation
        })
    }

    fn drain_matching(&mut self, matches_binding: impl Fn(&Binding) -> bool) -> NativeCleanup {
        let mut cleanup = NativeCleanup::default();
        for task in self.tasks.values_mut() {
            if matches_binding(&task.binding) {
                if matches!(task.state, TaskState::Queued | TaskState::Running) {
                    if Self::cancel_active(&mut self.host, task).is_err() {
                        cleanup.pending += 1;
                        continue;
                    }
                    cleanup.cancelled += 1;
                }
                task.discard_snapshot();
            }
        }
        cleanup
    }

    /// Trusted driver cleanup after authority has been withdrawn. The exact
    /// opaque token is required; no data or grant is returned. This is native
    /// bookkeeping and does not prove any external process or effect ended.
    pub(crate) fn abandon_attempt(&mut self, attempt: &TaskAttempt) -> Result<(), TaskError> {
        if !Arc::ptr_eq(&attempt.0.runtime, &self.runtime) {
            return Err(TaskError::StaleAttempt);
        }
        let task = self
            .tasks
            .get_mut(&attempt.0.id)
            .ok_or(TaskError::Missing)?;
        if task.state != TaskState::Running {
            return Err(TaskError::StaleAttempt);
        }
        Self::cancel_active(&mut self.host, task)
    }

    fn cancel_active(host: &mut NativeHost, task: &mut Task) -> Result<(), TaskError> {
        if matches!(task.state, TaskState::Queued | TaskState::Running) {
            if let Some(reservation) = &task.reservation {
                host.cancel(reservation).map_err(TaskError::Native)?;
                task.reservation = None;
            }
            task.finish(TaskState::Cancelled, None);
        }
        Ok(())
    }

    /// Reserve native capacity without publishing a result. The split allows
    /// cancellation to win between start and finish even with one driver.
    pub fn start(&mut self, access: &Access<'_>, ticket: &Ticket) -> Result<Start, TaskError> {
        self.verify_ticket(access, ticket)?;
        let task = self.tasks.get_mut(&ticket.id).ok_or(TaskError::Missing)?;
        if task.state != TaskState::Queued {
            return Ok(Start::Unchanged(task.state));
        }
        let now = Instant::now();
        let deadline = task.deadline;
        if !retained(deadline, now) {
            task.finish(TaskState::Expired, None);
            return Ok(Start::Unchanged(task.state));
        }
        let resources = task.input.resources();
        let reservation = match self.host.reserve_resources(resources, deadline, now) {
            Err(ReservationError::Saturated) => {
                // Reclaim only native bookkeeping for expired built-in
                // attempts. Do not delete idempotency tombstones, affect an
                // external process, or reuse the pre-cleanup deadline check.
                self.reclaim_expired_slots(now)?;
                self.verify_ticket(access, ticket)?;
                match self
                    .host
                    .reserve_resources(resources, deadline, Instant::now())
                {
                    Err(ReservationError::Deadline) => {
                        let task = self.tasks.get_mut(&ticket.id).ok_or(TaskError::Missing)?;
                        task.finish(TaskState::Expired, None);
                        return Ok(Start::Unchanged(task.state));
                    }
                    result => result.map_err(TaskError::Native)?,
                }
            }
            result => result.map_err(TaskError::Native)?,
        };
        let task = self.tasks.get_mut(&ticket.id).ok_or(TaskError::Missing)?;
        task.reservation = Some(reservation);
        task.state = TaskState::Running;
        task.events.push(TaskEvent::Started);
        Ok(Start::Started(TaskAttempt(Ticket {
            id: ticket.id,
            runtime: Arc::clone(&self.runtime),
        })))
    }

    fn reclaim_expired_slots(&mut self, now: Instant) -> Result<(), TaskError> {
        for task in self.tasks.values_mut() {
            if task.state == TaskState::Running
                && release_expired_slot(&mut self.host, &mut task.reservation, task.deadline, now)
                    .map_err(TaskError::Native)?
            {
                task.finish(TaskState::Expired, None);
            }
        }
        Ok(())
    }

    /// Complete only the exact live attempt with fresh scoped authorization.
    /// Built-ins are bounded and have no external side effects here.
    pub fn finish_attempt(
        &mut self,
        access: &Access<'_>,
        attempt: &TaskAttempt,
    ) -> Result<TaskState, TaskError> {
        self.verify_ticket(access, &attempt.0)?;
        let task = self
            .tasks
            .get_mut(&attempt.0.id)
            .ok_or(TaskError::Missing)?;
        if task.state != TaskState::Running {
            return Err(TaskError::StaleAttempt);
        }
        let reservation = task.reservation.as_ref().ok_or(TaskError::StaleAttempt)?;
        // Authority is an embedding callback and can take time. Do not
        // release a successful permit or evaluate input until it returns
        // and the very same reservation still has time left.
        if let Err(error) = access.check(&task.binding) {
            self.host.cancel(reservation).map_err(TaskError::Native)?;
            task.reservation = None;
            task.finish(TaskState::Failed, None);
            return Err(error);
        }
        let snapshot_digest = match &task.input {
            TaskWork::Snapshot { bytes, .. } if retained(task.deadline, Instant::now()) => {
                Some(Sha256::digest(bytes.as_ref()).into())
            }
            _ => None,
        };
        match self.host.complete(reservation, Instant::now()) {
            Ok(()) => task.reservation = None,
            Err(ReservationError::Deadline) => {
                task.reservation = None;
                task.finish(TaskState::Expired, None);
                return Ok(task.state);
            }
            Err(error) => return Err(TaskError::Native(error)),
        }
        let (outcome, result) = match &task.input {
            TaskWork::Add(input) => match input.left.checked_add(input.right) {
                Some(value) => (TaskState::Completed, Some(value)),
                None => (TaskState::Failed, None),
            },
            TaskWork::Snapshot { .. } => (TaskState::Completed, None),
            TaskWork::DiscardedSnapshot => (TaskState::Failed, None),
        };
        task.finish(outcome, result);
        task.snapshot_digest = snapshot_digest;
        Ok(task.state)
    }

    pub fn drive(&mut self, access: &Access<'_>, ticket: &Ticket) -> Result<TaskState, TaskError> {
        match self.start(access, ticket)? {
            Start::Started(attempt) => self.finish_attempt(access, &attempt),
            Start::Unchanged(state) => Ok(state),
        }
    }
}

fn release_expired_slot(
    host: &mut NativeHost,
    reservation: &mut Option<Reservation>,
    deadline: Instant,
    now: Instant,
) -> Result<bool, ReservationError> {
    if retained(deadline, now) {
        return Ok(false);
    }
    let claim = reservation.as_ref().ok_or(ReservationError::StaleAttempt)?;
    host.cancel(claim)?;
    *reservation = None;
    Ok(true)
}

fn retained(deadline: Instant, now: Instant) -> bool {
    now < deadline
}

#[cfg(test)]
mod tests {
    use super::{
        NativeHost, NativeQueue, ReservationError, SnapshotRead, SnapshotReadMode, TaskWork,
        release_expired_slot, retained,
    };
    use crate::native_host::HostCapacity;
    use std::num::NonZeroUsize;
    use std::time::{Duration, Instant};

    #[test]
    fn expired_native_slot_releases_at_the_boundary_and_not_before() {
        let start = Instant::now();
        let deadline = start + Duration::from_nanos(10);
        let next_deadline = deadline + Duration::from_nanos(10);
        let one = NonZeroUsize::MIN;
        let mut host = NativeHost::new(
            HostCapacity {
                parallelism: Some(one),
                memory_bytes: None,
                storage_bytes: None,
            },
            one,
        );
        let mut reservation = Some(host.reserve(one, deadline, start).unwrap());
        assert_eq!(
            release_expired_slot(&mut host, &mut reservation, deadline, start),
            Ok(false)
        );
        assert!(matches!(
            host.reserve(one, next_deadline, start),
            Err(ReservationError::Saturated)
        ));
        assert_eq!(
            release_expired_slot(&mut host, &mut reservation, deadline, deadline),
            Ok(true)
        );
        assert!(reservation.is_none());

        let current = host.reserve(one, next_deadline, deadline).unwrap();
        assert_eq!(
            release_expired_slot(&mut host, &mut reservation, deadline, deadline),
            Err(ReservationError::StaleAttempt)
        );
        assert_eq!(host.usage().active_reservations, 1);
        assert_eq!(host.complete(&current, deadline), Ok(()));
    }

    #[test]
    fn snapshot_admission_borrows_the_exact_window_until_it_owns_the_task() {
        let complete = b"headerPAYLOAD";
        let read = SnapshotRead {
            offset: 6,
            length: NonZeroUsize::new(7).unwrap(),
        };
        let pending = NativeQueue::snapshot_input(read, complete, SnapshotReadMode::Exact).unwrap();
        let TaskWork::Snapshot { bytes, .. } = pending else {
            panic!("fixture has a complete exact slice");
        };
        assert!(std::ptr::eq(bytes, &complete[6..]));
        let owned = pending.into_owned();
        let TaskWork::Snapshot { bytes, .. } = &owned else {
            panic!("the accepted task owns its slice");
        };
        assert_eq!(bytes.as_ref(), &complete[6..]);
        assert!(!std::ptr::eq(bytes.as_ref(), &complete[6..]));
        let replay = NativeQueue::snapshot_input(read, complete, SnapshotReadMode::Exact).unwrap();
        assert!(owned.borrowed() == replay);
        let changed =
            NativeQueue::snapshot_input(read, b"headerCHANGED", SnapshotReadMode::Exact).unwrap();
        assert!(owned.borrowed() != changed);
    }

    #[test]
    fn retention_and_retry_end_at_the_same_exclusive_deadline() {
        let now = Instant::now();
        let one = Duration::from_nanos(1);
        let deadline = now + one;
        assert!(retained(deadline, now));
        assert!(!retained(deadline, deadline));
        assert!(!retained(deadline, deadline + one));
    }
}
