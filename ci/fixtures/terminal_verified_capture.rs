#[cfg(terminal_connector_file_observation)]
mod connector_observation;
use arcum_domain::common_authority::{
    prepare_authority, AuthorityInput, Caller, Connection, Connector, ExecutionPolicy, Grant,
    Issuer, OperatingPolicy, Subject, Target, Tool,
};
use arcum_domain::enrollment::{
    claim, signing_bytes, Ceiling, Claim, ClaimOutcome, Generation, Ticket, TicketState,
};
use arcum_domain::execution_authority::{
    verify_exact_lease, Capability, CurrentAuthority, Lease, Mode,
};
use arcum_domain::inventory::{InventoryResource, ResourceType};
use arcum_domain::organization::Organization;
use arcum_domain::read_wire::{receive_reply, send_reply, Receipt, ResultState, SignedReply};
use arcum_domain::ship::{ShipMembership, ShipMemberships, ShipRole};
use arcum_domain::typed_read::{ReadDispatch, ReadRequest};
use ed25519_dalek::{Signer, SigningKey};
use mini_horizon_v2::bindings::{
    BindRequest, BindingError, OperationAuthority, ProviderState, ResourceScope, Scope,
};
use mini_horizon_v2::bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp};
use mini_horizon_v2::contracts::{
    AppResourceId, CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
    ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::local_runtime::{
    LocalRuntime, NativeCapturedExactSubmission, NativeCapturedWindowSubmission,
};
use mini_horizon_v2::native_host::{HostCapacity, NativeHost};
use mini_horizon_v2::tasks::{
    SnapshotRead, SnapshotReadMode, Start, TaskError, TaskProgress, TaskState,
};
use std::io::Cursor;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::time::{Duration, Instant};
use uuid::Uuid;

struct LabRuntimeAuthority {
    verified: VerifiedApp,
    resource: ResourceScope,
    manifest: Manifest,
    operation: &'static str,
}

impl AppVerifier for LabRuntimeAuthority {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        if evidence == b"stage-only test identity" && manifest == &self.manifest {
            Ok(self.verified.clone())
        } else {
            Err(BootstrapError::Denied)
        }
    }
}
impl OperationAuthority for LabRuntimeAuthority {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }
    fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if scope.client == self.verified.client
            && scope.tenant == self.verified.tenant
            && scope.operation.as_str() == self.operation
            && scope.resource.as_ref() == Some(&self.resource)
        {
            Ok(NonZeroU64::MIN)
        } else {
            Err(BindingError::Denied)
        }
    }
}

// No listener or connector process. A real caller must come from a verified
// product session, load the latest authority independently, and know the
// pre-enrolled device key. Test keys below are disposable fixtures.
fn verify_reply(
    dispatch: &ReadDispatch,
    lease_signature: &[u8; 64],
    dispatch_signature: &[u8; 64],
    reply: &SignedReply,
    current: &CurrentAuthority,
    device_key: &[u8; 32],
    now: u64,
) -> Option<()> {
    verify_exact_lease(&dispatch.lease, lease_signature, current, now).ok()?;
    arcum_domain::verify_execution_outcome(
        &current.issuer_public_key,
        &dispatch.signing_bytes().ok()?,
        dispatch_signature,
    )
    .ok()?;
    reply.verify(dispatch, device_key, now).ok()?;
    if reply.receipt.state != ResultState::Succeeded {
        return None;
    }
    Some(())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FileStatPayload {
    size_bytes: u64,
    #[serde(rename = "mode")]
    _mode: u32,
    #[serde(rename = "modified_unix_seconds")]
    _modified_unix_seconds: i64,
    identity: [u8; 32],
}

// Both signed responses have already been independently verified against current
// authority. Never derive a trusted file identity from an unchecked payload.
fn stat_pin(stat: &ReadDispatch, payload: &[u8], read: &ReadDispatch) -> Option<[u8; 32]> {
    let ReadRequest::FileStat { path: stat_path } = &stat.operation else {
        return None;
    };
    let ReadRequest::FileRead {
        path,
        offset,
        length,
        expected_identity: Some(pin),
    } = &read.operation
    else {
        return None;
    };
    let mut scope = stat.lease.binding.clone();
    // The operations must be separate; all authority fields must otherwise match.
    if scope.job == read.lease.binding.job
        || stat.request == read.request
        || scope.operation_digest == read.lease.binding.operation_digest
        || path != stat_path
    {
        return None;
    }
    scope.job = read.lease.binding.job;
    scope.operation_digest = read.lease.binding.operation_digest;
    if scope != read.lease.binding {
        return None;
    }
    let metadata: FileStatPayload = serde_json::from_slice(payload).ok()?;
    if metadata.identity == [0; 32]
        || metadata.identity != *pin
        || offset.checked_add(u64::from(*length))? > metadata.size_bytes
    {
        return None;
    }
    Some(metadata.identity)
}

fn signed_fixture_reply(
    dispatch: &ReadDispatch,
    bytes: &[u8],
    finished_at: u64,
    device: &SigningKey,
) -> SignedReply {
    let receipt = Receipt::new(dispatch, ResultState::Succeeded, bytes, finished_at).unwrap();
    let reply = SignedReply {
        output: bytes.to_vec(),
        receipt_signature: device.sign(&receipt.signing_bytes()).to_bytes().to_vec(),
        outcome_signature: device
            .sign(&receipt.outcome_signing_bytes())
            .to_bytes()
            .to_vec(),
        receipt,
    };
    let mut memory = Vec::new();
    send_reply(&mut memory, &reply).unwrap();
    receive_reply(&mut Cursor::new(memory)).unwrap()
}

fn verified_window<'a>(
    dispatch: &ReadDispatch,
    lease_signature: &[u8; 64],
    dispatch_signature: &[u8; 64],
    reply: &'a SignedReply,
    current: &CurrentAuthority,
    device_key: &[u8; 32],
    now: u64,
) -> Option<(SnapshotRead, Option<[u8; 32]>, &'a [u8])> {
    verify_reply(
        dispatch,
        lease_signature,
        dispatch_signature,
        reply,
        current,
        device_key,
        now,
    )?;
    let ReadRequest::FileRead {
        offset,
        length,
        expected_identity,
        ..
    } = dispatch.operation
    else {
        return None;
    };
    Some((
        SnapshotRead {
            offset: usize::try_from(offset).ok()?,
            length: NonZeroUsize::new(usize::try_from(length).ok()?)?,
        },
        expected_identity,
        &reply.output,
    ))
}

#[test]
fn terminal_signed_exact_reply_enters_native_custody_only_for_its_current_dispatch() {
    signed_result_enters_native_custody(Some([73; 32]), b"WXYZ");
}

#[test]
fn terminal_signed_short_and_empty_replies_are_previews_without_eof_claim() {
    signed_result_enters_native_custody(None, b"XY");
    signed_result_enters_native_custody(None, b"");
}

#[cfg(terminal_connector_file_observation)]
#[test]
#[ignore = "started only as a disposable fail-stop child by the signed read test"]
fn terminal_nonce_claim_child() {
    let root = std::path::PathBuf::from(
        std::env::var_os("MH_TERMINAL_CRASH_ROOT").expect("private parent-provided journal"),
    );
    let dispatch: ReadDispatch =
        serde_json::from_slice(&std::fs::read(root.join("dispatch.json")).unwrap()).unwrap();
    connector_observation::persist_claim(&root, &dispatch).unwrap();
    // Exit before returning a result; the upstream helper has synced the claim.
    std::process::exit(75);
}

// Model only the enrollment decision. No durable spend transaction is performed.
fn candidate_enrollment(
    device: &SigningKey,
    current: Option<&Generation>,
    ship: Uuid,
    resource: Uuid,
    connector: Uuid,
    n: u128,
) -> Generation {
    let id = |v| Uuid::from_u128(v);
    let test_secret = [72; 32];
    let public_key = device.verifying_key().to_bytes();
    let ceiling = Ceiling {
        read_only: true,
        capabilities: vec![Capability::FilesRead],
    };
    let ticket = Ticket {
        id: id(n),
        ship,
        resource,
        token_hash: arcum_domain::token_hash(&test_secret),
        device_public_key: public_key,
        resource_revision: 5,
        expires: 145,
        policy_revision: 4,
        revision: 1,
        expected_generation: current.map(|g| g.generation),
        ceiling: ceiling.clone(),
        state: TicketState::Open,
    };
    let request = Claim {
        request: id(n + 1),
        generation_id: id(n + 2),
        connector,
        public_key,
        ceiling,
    };
    let signed = device.sign(&signing_bytes(&ticket, &request)).to_bytes();
    let incorrectly_signed = SigningKey::from_bytes(&[100; 32])
        .sign(&signing_bytes(&ticket, &request))
        .to_bytes();
    assert!(claim(
        &ticket,
        current,
        4,
        &test_secret,
        &request,
        &incorrectly_signed,
        98
    )
    .is_err());
    let ClaimOutcome::Commit {
        active,
        retired,
        spent_ticket,
        ..
    } = claim(&ticket, current, 4, &test_secret, &request, &signed, 98).unwrap()
    else {
        panic!("expected the product enrollment decision to propose a commit");
    };
    assert!(matches!(spent_ticket.state, TicketState::Spent(_)));
    assert_eq!(
        retired.as_ref().map(|g| (g.public_key, g.active)),
        current.map(|g| (g.public_key, false))
    );
    assert_eq!(active.public_key, public_key);
    active
}

fn signed_result_enters_native_custody(file_identity: Option<[u8; 32]>, output: &[u8]) {
    let id = |n| Uuid::from_u128(n);
    let issuer = SigningKey::from_bytes(&[61; 32]);
    let device = SigningKey::from_bytes(&[62; 32]);
    #[cfg(terminal_connector_file_observation)]
    let actual_file = file_identity.map(|_| {
        let root = std::path::PathBuf::from(
            std::env::var_os("MH_TERMINAL_OBSERVATION_ROOT").expect("private disposable test root"),
        );
        let file = root.join("fixture-only.txt");
        let mut bytes = vec![0; 4096];
        bytes.extend_from_slice(output);
        std::fs::write(&file, bytes).unwrap();
        let stat = connector_observation::observe(&root).unwrap();
        let metadata: FileStatPayload = serde_json::from_slice(&stat).unwrap();
        let result = connector_observation::read_exact(&root, &metadata.identity).unwrap();
        assert_eq!(result, output);
        // Change only the inert fixture; a previously observed pin must become stale.
        std::fs::write(&file, vec![b'X'; 4101]).unwrap();
        assert!(connector_observation::read_exact(&root, &metadata.identity).is_err());
        (metadata.identity, stat, result)
    });
    #[cfg(terminal_connector_file_observation)]
    let file_identity = actual_file.as_ref().map(|f| f.0);
    #[cfg(terminal_connector_file_observation)]
    let output = actual_file.as_ref().map_or(output, |f| f.2.as_slice());
    let operation = ReadRequest::FileRead {
        path: "fixture-only.txt".into(),
        offset: 4096,
        length: 4,
        expected_identity: file_identity,
    };
    let ship = id(1);
    let resource_type = ResourceType {
        id: "fixture-device".into(),
        version: 1,
    };
    let resource = InventoryResource {
        id: id(5),
        ship_id: ship,
        resource_type: resource_type.clone(),
        name: "Fixture only".into(),
        revision: 5,
    };
    let member = |user_id, membership, role, active| ShipMembership {
        id: membership,
        user_id,
        ship_id: ship,
        role,
        active,
        revision: 2,
    };
    let membership_snapshot = |active| {
        ShipMemberships::validate(
            ship,
            4,
            vec![
                member(id(2), id(3), ShipRole::Pilot, active),
                member(id(14), id(15), ShipRole::Pilot, true),
                member(id(16), id(17), ShipRole::Master, true),
            ],
        )
        .unwrap()
    };
    let members = membership_snapshot(true);
    let actor = members.select(id(2)).unwrap();
    let other = members.select(id(14)).unwrap();
    let org = Organization::from_snapshot(
        ship,
        1,
        4,
        std::slice::from_ref(&resource),
        vec![],
        vec![],
        vec![],
    )
    .unwrap();
    let grant = Grant {
        id: id(4),
        ship,
        subject: Subject::Member(id(3)),
        subject_revision: 2,
        target: Target::Resource(resource.id),
        capability: Capability::FilesRead,
        revision: 3,
        policy_revision: 4,
        expires: 160,
        active: true,
    };
    let policy = OperatingPolicy {
        ship,
        mode: Mode::Ready,
        revision: 4,
        changed_by: id(16),
        changed_at: 90,
        reason: id(18),
    };
    let execution = ExecutionPolicy {
        ship,
        resource: resource.id,
        capability: Capability::FilesRead,
        revision: 1,
        policy_revision: 4,
        max_lease_seconds: 30,
        concurrency_limit: 1,
        maintenance_allowed: false,
        active: true,
    };
    let tool = Tool {
        id: id(8),
        resource_type,
        version: 8,
        adapter: id(9),
        adapter_version: 9,
        capability: Capability::FilesRead,
        active: true,
    };
    let enrolled = candidate_enrollment(&device, None, ship, resource.id, id(6), 30);
    let connector = Connector {
        id: enrolled.connector,
        ship: enrolled.ship,
        resource: enrolled.resource,
        generation: enrolled.generation,
        read_only: enrolled.ceiling.read_only,
        capabilities: enrolled.ceiling.capabilities.clone(),
        active: enrolled.active,
        valid_until: 160,
    };
    let connection = Connection {
        id: id(19),
        ship,
        resource: resource.id,
        connector: connector.id,
        generation: enrolled.generation,
        host_identity: [71; 32],
        observed_host_identity: [71; 32],
        allocation: None,
        revision: 1,
        active: true,
    };
    let issuer_record = Issuer {
        id: id(7),
        ship,
        generation: 7,
        public_key: issuer.verifying_key().to_bytes(),
        expires: 160,
        active: true,
    };
    let parameters = operation.canonical_bytes().unwrap();
    let resolve = |members, ctx, grants, connector, connection, now, parameters: &[u8], job| {
        prepare_authority(AuthorityInput {
            members,
            org: &org,
            caller: Caller::Member(ctx),
            resource: &resource,
            rented: false,
            resource_active: true,
            grants,
            grant_id: id(4),
            operating: &policy,
            execution: &execution,
            tool: &tool,
            connector,
            connection,
            issuer: &issuer_record,
            canonical_parameters: parameters,
            job,
            now,
            active_jobs: 0,
        })
    };
    let current = resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        100,
        &parameters,
        id(10),
    )
    .unwrap();
    let binding = current.binding.clone();
    let dispatch = ReadDispatch {
        lease: Lease {
            binding,
            nonce: id(11),
            issued_at: 100,
            expires_at: 130,
        },
        operation,
        request: id(12),
        job_revision: 2,
        claimed_at: 102,
    };
    let lease_signature = issuer.sign(&dispatch.lease.signing_bytes()).to_bytes();
    let dispatch_signature = issuer.sign(&dispatch.signing_bytes().unwrap()).to_bytes();
    assert!(Receipt::new(&dispatch, ResultState::Succeeded, b"oversized", 104).is_err());
    if file_identity.is_some() {
        assert!(Receipt::new(&dispatch, ResultState::Succeeded, b"XYZ", 104).is_err());
    }
    let decoded = signed_fixture_reply(&dispatch, output, 104, &device);
    let verify = |d: &ReadDispatch, response, scope, now| {
        verified_window(
            d,
            &lease_signature,
            &dispatch_signature,
            response,
            scope,
            &enrolled.public_key,
            now,
        )
    };
    let mut changed = dispatch.clone();
    changed.request = id(13);
    assert!(verify(&changed, &decoded, &current, 105).is_none());
    assert!(resolve(
        &members,
        &other,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        105,
        &parameters,
        id(10),
    )
    .is_err());
    let withdrawn = membership_snapshot(false);
    assert!(resolve(
        &withdrawn,
        &actor,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        105,
        &parameters,
        id(10),
    )
    .is_err());
    let mut revoked = grant.clone();
    revoked.active = false;
    assert!(resolve(
        &members,
        &actor,
        std::slice::from_ref(&revoked),
        &connector,
        &connection,
        105,
        &parameters,
        id(10),
    )
    .is_err());
    let replacement_key = SigningKey::from_bytes(&[70; 32]);
    let replacement = candidate_enrollment(
        &replacement_key,
        Some(&enrolled),
        ship,
        resource.id,
        connector.id,
        40,
    );
    assert_ne!(replacement.public_key, enrolled.public_key);
    let mut rotated = connector.clone();
    rotated.generation = replacement.generation;
    assert!(resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &rotated,
        &connection,
        105,
        &parameters,
        id(10),
    )
    .is_err());
    let mut current_connection = connection.clone();
    current_connection.generation = rotated.generation;
    let current_other_device = resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &rotated,
        &current_connection,
        105,
        &parameters,
        id(10),
    )
    .unwrap();
    assert!(decoded
        .verify(&dispatch, &replacement.public_key, 105)
        .is_err());
    assert!(verify(&dispatch, &decoded, &current_other_device, 105).is_none());
    let still_current = resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        105,
        &parameters,
        id(10),
    )
    .unwrap();
    assert!(verify(&dispatch, &decoded, &current, 130).is_none());
    let mut tampered = decoded.clone();
    if let Some(first) = tampered.output.first_mut() {
        *first ^= 1;
    } else {
        tampered.output.push(b'X');
    }
    assert!(verify(&dispatch, &tampered, &current, 105).is_none());
    let (read, signed_read_pin, bytes) = verify(&dispatch, &decoded, &still_current, 105).unwrap();

    #[cfg(terminal_connector_file_observation)]
    if signed_read_pin.is_some() {
        // Exercise the real nonce journal separately from the already captured
        // result. This is one lab generation and its own private directory.
        use std::os::unix::fs::DirBuilderExt;
        let mut journal = std::path::PathBuf::from(
            std::env::var_os("MH_TERMINAL_OBSERVATION_ROOT").expect("private disposable test root"),
        );
        journal.push("read-nonce-journal");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&journal)
            .unwrap();
        connector_observation::persist_claim(&journal, &dispatch).unwrap();
        let receipt = journal.join(dispatch.lease.nonce.to_string());
        let digest =
            arcum_domain::execution_authority::operation_digest(&dispatch.signing_bytes().unwrap());
        assert_eq!(std::fs::read(&receipt).unwrap(), digest);
        // The API reopens the journal each time, not an in-memory replay cache.
        assert!(matches!(
            connector_observation::persist_claim(&journal, &dispatch),
            Err(connector_observation::ReadError::Replay)
        ));
        let mut same_nonce_other_request = dispatch.clone();
        same_nonce_other_request.request = id(50);
        let altered = arcum_domain::execution_authority::operation_digest(
            &same_nonce_other_request.signing_bytes().unwrap(),
        );
        assert_ne!(altered, digest);
        assert!(matches!(
            connector_observation::persist_claim(&journal, &same_nonce_other_request),
            Err(connector_observation::ReadError::Replay)
        ));
        assert_eq!(std::fs::read(&receipt).unwrap(), digest);

        use mini_horizon_v2::recovery::{
            guard_terminal_update, plan_scope, reconcile_dispatch, CurrentDispatchRow,
            DispatchIdentity, ReceiptDecision, RecordedState, RecoveredRow, RecoveryAction,
            TaskKey, TerminalGuardError,
        };
        let fail_stop = journal.join("lost-reply");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&fail_stop)
            .unwrap();
        std::fs::write(
            fail_stop.join("dispatch.json"),
            serde_json::to_vec(&dispatch).unwrap(),
        )
        .unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "terminal_nonce_claim_child"])
            .env("MH_TERMINAL_CRASH_ROOT", &fail_stop)
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(75), "{child:?}");
        assert_eq!(
            std::fs::read(fail_stop.join(dispatch.lease.nonce.to_string())).unwrap(),
            digest,
        );
        assert!(matches!(
            connector_observation::persist_claim(&fail_stop, &dispatch),
            Err(connector_observation::ReadError::Replay)
        ));

        let key = TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.terminal").unwrap(),
            task: NonZeroU64::MIN,
        };
        let exact = DispatchIdentity {
            scope: key.clone(),
            attempt: NonZeroU64::MIN,
            dispatch_digest: digest,
        };
        let revision = NonZeroU64::new(5).unwrap();
        let epoch = NonZeroU64::new(2).unwrap();
        // These are lab planner rows, not a live SSDB or independent closure.
        let current_row = CurrentDispatchRow {
            dispatch: exact.clone(),
            epoch,
            row_revision: revision,
            state: RecordedState::Dispatched,
        };
        let restored = RecoveredRow {
            key: key.clone(),
            row_revision: revision,
            last_attempt: exact.attempt,
            state: RecordedState::Queued,
        };
        let plan =
            plan_scope(&key.tenant, &key.client, NonZeroU64::MIN, epoch, [restored]).unwrap();
        assert_eq!(
            plan.rows()[&key].action,
            RecoveryAction::ReconcileUnknownOutcome
        );

        use mini_horizon_v2::recovery::{plan_scope_with_dispatch_witnesses, QueuedFenceError};
        let queued = RecoveredRow {
            key: key.clone(),
            row_revision: revision,
            last_attempt: exact.attempt,
            state: RecordedState::Queued,
        };
        // Read the actual claim written by the disposable child. The fixture
        // obtained scope/attempt correlation separately from the verified
        // signed read, not from the journal contents.
        let claim_digest: [u8; 32] =
            std::fs::read(fail_stop.join(dispatch.lease.nonce.to_string()))
                .unwrap()
                .try_into()
                .unwrap();
        assert_eq!(claim_digest, exact.dispatch_digest);
        let actual_claim = DispatchIdentity {
            dispatch_digest: claim_digest,
            ..exact.clone()
        };
        let unrelated = RecoveredRow {
            key: TaskKey {
                task: NonZeroU64::new(2).unwrap(),
                ..key.clone()
            },
            ..queued.clone()
        };
        let same_epoch = plan_scope_with_dispatch_witnesses(
            &key.tenant,
            &key.client,
            epoch,
            epoch,
            [queued.clone(), unrelated.clone()],
            Ok([actual_claim]),
        )
        .unwrap();
        assert_eq!(
            same_epoch.rows()[&key].action,
            RecoveryAction::ReconcileUnknownOutcome
        );
        assert_eq!(
            same_epoch.guard_queued_fence(epoch, &queued),
            Err(QueuedFenceError::UnsafeState),
        );
        assert_eq!(
            same_epoch.rows()[&unrelated.key].action,
            RecoveryAction::FenceBeforeRequeue {
                next_attempt: NonZeroU64::new(2).unwrap()
            },
        );
        let no_witness =
            plan_scope(&key.tenant, &key.client, epoch, epoch, [queued.clone()]).unwrap();
        assert!(matches!(
            no_witness.rows()[&key].action,
            RecoveryAction::FenceBeforeRequeue { .. }
        ));

        assert_eq!(
            reconcile_dispatch(&exact, epoch, None, None),
            Ok(ReceiptDecision::AwaitReceiptAndClosure)
        );
        assert_eq!(
            guard_terminal_update(&exact, &current_row, None, None),
            Err(TerminalGuardError::MissingEvidence)
        );

        use arcum_domain::destination_grant::{GrantBinding, GrantReply};
        use mini_horizon_v2::recovery::{CommittedReceipt, EvidenceMismatch, IndependentClosure};
        // The actual Terminal scheduling reply is correct for this dispatch.
        let binding = GrantBinding::from_dispatch(&dispatch).unwrap();
        let queued_bytes = serde_json::to_vec(&GrantReply::Queued(binding)).unwrap();
        let GrantReply::Queued(queued_grant) = serde_json::from_slice(&queued_bytes).unwrap()
        else {
            panic!("expected the exact scheduling acknowledgement");
        };
        assert!(queued_grant.matches(&dispatch));
        assert_eq!(queued_grant.dispatch_digest, exact.dispatch_digest);
        assert!(!queued_grant.matches(&same_nonce_other_request));

        // Even the receipt of a genuine verified signed device reply is
        // only device evidence. This does not make an SSDB commit or imply
        // the independent owner has observed closure.
        let wire = serde_json::to_vec(&GrantReply::Completed(decoded.receipt.clone())).unwrap();
        let GrantReply::Completed(device_receipt) = serde_json::from_slice(&wire).unwrap() else {
            panic!("expected the device receipt");
        };
        assert_eq!(device_receipt, decoded.receipt);
        assert_eq!(device_receipt.dispatch_digest, exact.dispatch_digest);
        assert_eq!(
            reconcile_dispatch(&exact, epoch, None, None),
            Ok(ReceiptDecision::AwaitReceiptAndClosure),
        );
        // The revision and separately observed closure below are synthetic
        // planner inputs, distinct from the Terminal reply above.
        let journal_commit = CommittedReceipt {
            dispatch: exact.clone(),
            row_revision: revision,
            epoch,
        };
        assert_eq!(
            reconcile_dispatch(&exact, epoch, Some(&journal_commit), None),
            Ok(ReceiptDecision::AwaitIndependentClosure),
        );
        assert_eq!(
            guard_terminal_update(&exact, &current_row, Some(&journal_commit), None),
            Err(TerminalGuardError::MissingEvidence),
        );
        let wrong_dispatch = DispatchIdentity {
            dispatch_digest: altered,
            ..exact.clone()
        };
        let wrong_closure = IndependentClosure {
            dispatch: wrong_dispatch,
        };
        assert_eq!(
            reconcile_dispatch(&exact, epoch, Some(&journal_commit), Some(&wrong_closure)),
            Err(EvidenceMismatch::Dispatch),
        );
        let closure = IndependentClosure {
            dispatch: exact.clone(),
        };
        assert_eq!(
            reconcile_dispatch(&exact, epoch, None, Some(&closure)),
            Ok(ReceiptDecision::AwaitCommittedReceipt),
        );
        use mini_horizon_v2::recovery::{
            confirm_queued_fence_with_dispatch_witnesses, FenceConfirmationError,
            QueuedFenceReceipt, QueuedFenceWrite,
        };
        let fence = no_witness.guard_queued_fence(epoch, &queued).unwrap();
        let after_native_write = RecoveredRow {
            last_attempt: fence.fence(),
            row_revision: NonZeroU64::new(7).unwrap(),
            ..queued.clone()
        };
        let write = QueuedFenceWrite {
            proposal: fence,
            request_id: [92; 16],
        };
        let receipt = QueuedFenceReceipt {
            write: write.clone(),
            written_revision: after_native_write.row_revision,
        };
        let read_id = [93; 16];
        assert!(confirm_queued_fence_with_dispatch_witnesses(
            &write,
            Some(&receipt),
            epoch,
            &after_native_write,
            read_id,
            Ok([]),
        )
        .is_ok());
        let witness = DispatchIdentity {
            dispatch_digest: claim_digest,
            ..exact.clone()
        };
        assert_eq!(
            confirm_queued_fence_with_dispatch_witnesses(
                &write,
                Some(&receipt),
                epoch,
                &after_native_write,
                read_id,
                Ok([witness]),
            ),
            Err(FenceConfirmationError::UnresolvedDispatch),
        );

        let proposed =
            guard_terminal_update(&exact, &current_row, Some(&journal_commit), Some(&closure))
                .unwrap();
        assert_eq!(proposed.condition(), (&exact, epoch, revision));
    }

    let verified_pin = if let Some(pin) = signed_read_pin {
        let stat_operation = ReadRequest::FileStat {
            path: "fixture-only.txt".into(),
        };
        let stat_parameters = stat_operation.canonical_bytes().unwrap();
        let stat_scope = resolve(
            &members,
            &actor,
            std::slice::from_ref(&grant),
            &connector,
            &connection,
            104,
            &stat_parameters,
            id(20),
        )
        .unwrap();
        let stat = ReadDispatch {
            lease: Lease {
                binding: stat_scope.binding.clone(),
                nonce: id(21),
                issued_at: 100,
                expires_at: 130,
            },
            operation: stat_operation,
            request: id(22),
            job_revision: 2,
            claimed_at: 101,
        };
        let stat_lease = issuer.sign(&stat.lease.signing_bytes()).to_bytes();
        let stat_signature = issuer.sign(&stat.signing_bytes().unwrap()).to_bytes();
        // Exact connector JSON shape, with fixture metadata; this does not open a file.
        let metadata = |identity: [u8; 32], size_bytes| {
            serde_json::to_vec(&serde_json::json!({
                "size_bytes": size_bytes,
                "mode": 0o600,
                "modified_unix_seconds": 95,
                "identity": identity,
            }))
            .unwrap()
        };
        let verified = |reply: &SignedReply, read: &ReadDispatch| {
            verify_reply(
                &stat,
                &stat_lease,
                &stat_signature,
                reply,
                &stat_scope,
                &enrolled.public_key,
                105,
            )?;
            if reply.receipt.observed_at >= read.claimed_at {
                return None;
            }
            stat_pin(&stat, &reply.output, read)
        };
        #[cfg(not(terminal_connector_file_observation))]
        let observed_stat = metadata(pin, 4100);
        #[cfg(terminal_connector_file_observation)]
        let observed_stat = &actual_file
            .as_ref()
            .expect("actual FileStat for pinned read")
            .1;
        #[cfg(not(terminal_connector_file_observation))]
        let observed_stat = &observed_stat;
        let good_stat = signed_fixture_reply(&stat, observed_stat, 101, &device);
        let wrong_pin = signed_fixture_reply(&stat, &metadata([74; 32], 4100), 101, &device);
        let too_small = signed_fixture_reply(&stat, &metadata(pin, 4099), 101, &device);
        let late_stat = signed_fixture_reply(&stat, &metadata(pin, 4100), 103, &device);
        assert_eq!(verified(&late_stat, &dispatch), None);
        let mut changed_path = dispatch.clone();
        if let ReadRequest::FileRead { path, .. } = &mut changed_path.operation {
            *path = "other.txt".into();
        }
        assert_eq!(verified(&good_stat, &changed_path), None);
        assert_eq!(verified(&wrong_pin, &dispatch), None);
        assert_eq!(verified(&too_small, &dispatch), None);
        let mut tampered_stat = good_stat.clone();
        tampered_stat.output = metadata(pin, 8192);
        assert_eq!(verified(&tampered_stat, &dispatch), None);
        let mut other_generation = dispatch.clone();
        other_generation.lease.binding.connector_generation += 1;
        assert_eq!(verified(&good_stat, &other_generation), None);
        Some(verified(&good_stat, &dispatch).expect("exact signed stat identity for this read"))
    } else {
        None
    };

    let tenant = TenantId::new("fixture.tenant").unwrap();
    let app = ClientId::new("fixture.terminal").unwrap();
    let publisher = PublisherId::new("fixture.publisher").unwrap();
    let capability = CapabilityId::new("arcum.host.snapshot").unwrap();
    let read_operation = if file_identity.is_some() {
        "read-slice"
    } else {
        "read-preview"
    };
    let operation = OperationId::new(read_operation).unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let version = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let versions = SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap();
    let manifest = Manifest {
        client: ClientDescriptor {
            id: app.clone(),
            publisher: publisher.clone(),
            manifest_version: version,
        },
        requirements: vec![Requirement {
            capability: capability.clone(),
            versions,
            required: true,
            operations: [operation.clone()].into(),
        }],
    };
    let resource = ResourceScope {
        id: AppResourceId::new(&format!(
            "fixture.device-{}",
            current.binding.connector.simple()
        ))
        .unwrap(),
        generation: NonZeroU64::new(current.binding.connector_generation).unwrap(),
    };
    let authority = LabRuntimeAuthority {
        verified: VerifiedApp {
            tenant: tenant.clone(),
            client: app,
            publisher,
        },
        resource: resource.clone(),
        manifest: manifest.clone(),
        operation: read_operation,
    };
    let mut runtime = LocalRuntime::with_native_host(
        &authority,
        &authority,
        NativeHost::new(
            HostCapacity {
                parallelism: Some(NonZeroUsize::MIN),
                memory_bytes: Some(1024),
                storage_bytes: None,
            },
            NonZeroUsize::MIN,
        ),
        NonZeroUsize::new(2).unwrap(),
    );
    let (catalogue, bindings) = runtime.configure();
    catalogue
        .register_capability(
            &tenant,
            CapabilityDescriptor {
                id: capability.clone(),
                contract_version: version,
                dependencies: Default::default(),
            },
        )
        .unwrap();
    catalogue
        .register_provider(
            &tenant,
            ProviderDescriptor {
                id: provider.clone(),
                implementation_version: version,
                capability: capability.clone(),
                supports: versions,
            },
        )
        .unwrap();
    bindings
        .register(&tenant, &provider, [operation.clone()].into())
        .unwrap();
    bindings
        .observe(&tenant, &provider, NonZeroU64::MIN, true, true)
        .unwrap();
    let provider_generation = bindings
        .transition(&tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
        .unwrap();
    let request = BindRequest {
        capability: &capability,
        operation: &operation,
    };
    bindings
        .require_resources(
            &tenant,
            &[BindRequest {
                capability: &capability,
                operation: &operation,
            }],
        )
        .unwrap();
    let evidence = b"stage-only test identity";
    // Local catalogue receipt only. No installed Auth association is asserted.
    let pin = runtime.enroll_client(evidence, manifest.clone()).unwrap();
    let mut mismatch = pin.clone();
    mismatch.deployment_revision = NonZeroU64::new(2).unwrap();
    assert_eq!(
        runtime.inspect_pinned_deployment(&manifest, evidence, &mismatch),
        Err(BootstrapError::Denied)
    );
    assert!(matches!(
        runtime.client_for_pinned_deployment(&manifest, evidence, &mismatch),
        Err(BootstrapError::Denied)
    ));
    let deployment = runtime
        .inspect_pinned_deployment(&manifest, evidence, &pin)
        .unwrap();
    assert_eq!(deployment.registration.identity, authority.verified);
    assert_eq!(
        deployment.registration.manifest_fingerprint,
        manifest.fingerprint().unwrap()
    );
    assert_eq!(
        deployment.plan.state,
        mini_horizon_v2::bootstrap::PlanState::NeedsBindings
    );
    // Discovery leaves the actual exact-resource binding and grant check
    // in the normal operation path below.
    let binding = runtime
        .client_for_pinned_deployment(&manifest, evidence, &pin)
        .unwrap()
        .bind_resource(request, resource.clone())
        .unwrap();
    let deadline = Instant::now()
        + if output.is_empty() {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(5)
        };
    if file_identity.is_none() && !output.is_empty() {
        // This is a second local admission of a verified lab capture, not
        // another Terminal request or evidence of remote cancellation.
        let admit = |runtime: &mut LocalRuntime<'_>| {
            let binding = runtime
                .client_for_pinned_deployment(&manifest, evidence, &pin)
                .unwrap()
                .bind_resource(
                    BindRequest {
                        capability: &capability,
                        operation: &operation,
                    },
                    resource.clone(),
                )
                .unwrap();
            runtime
                .submit_native_captured_preview(
                    &manifest,
                    evidence,
                    NativeCapturedWindowSubmission {
                        resource: &resource,
                        binding,
                        idempotency: NonZeroU64::new(2).unwrap(),
                        read,
                        bytes,
                        deadline,
                    },
                )
                .unwrap()
        };
        let cancelled = admit(&mut runtime);
        let Start::Started(attempt) = runtime
            .start_native_for_resource(&manifest, evidence, &resource, &cancelled)
            .unwrap()
        else {
            panic!("the disposable preview must reserve native capacity");
        };
        assert_eq!(
            runtime.native_usage().memory_reserved_bytes,
            bytes.len() as u64
        );
        runtime
            .client_for_pinned_deployment(&manifest, evidence, &pin)
            .unwrap()
            .cancel_for_resource(&resource, &cancelled)
            .unwrap();
        assert_eq!(runtime.native_usage().memory_reserved_bytes, 0);
        assert_eq!(
            runtime.finish_native_for_resource(&manifest, evidence, &resource, &attempt),
            Err(TaskError::StaleAttempt)
        );
        let replay = admit(&mut runtime);
        let mut owner = runtime.client_for_pinned_deployment(&manifest, evidence, &pin).unwrap();
        assert_eq!(
            owner
                .snapshot_for_resource(&resource, &replay)
                .unwrap()
                .state,
            TaskState::Cancelled
        );
        assert!(owner
            .read_snapshot_output(&resource, &replay)
            .unwrap()
            .is_none());
    }
    let window = NativeCapturedWindowSubmission {
        resource: &resource,
        binding,
        idempotency: NonZeroU64::MIN,
        read,
        bytes,
        deadline,
    };
    let (ticket, expected_mode) = match (file_identity, verified_pin) {
        (Some(expected_file_identity), Some(verified_file_identity)) => (
            runtime
                .submit_native_captured_exact(
                    &manifest,
                    evidence,
                    NativeCapturedExactSubmission {
                        window,
                        expected_file_identity,
                        verified_file_identity,
                    },
                )
                .unwrap(),
            SnapshotReadMode::CapturedExact {
                file_identity: expected_file_identity,
            },
        ),
        (None, None) => (
            runtime
                .submit_native_captured_preview(&manifest, evidence, window)
                .unwrap(),
            SnapshotReadMode::CapturedPreview,
        ),
        _ => panic!("capture class must match the signed request"),
    };
    if output.is_empty() {
        assert!(runtime
            .client_for_pinned_deployment(&manifest, evidence, &pin)
            .unwrap()
            .read_snapshot_output(&resource, &ticket)
            .unwrap()
            .is_none());
    }
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, evidence, &resource, &ticket)
        .unwrap()
    else {
        panic!("the preverified capture must enter native custody");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, evidence, &resource, &attempt),
        Ok(TaskState::Completed)
    );
    let result = runtime
        .client_for_pinned_deployment(&manifest, evidence, &pin)
        .unwrap()
        .read_snapshot_output(&resource, &ticket)
        .unwrap()
        .unwrap();
    assert_eq!(result.bytes.as_ref(), output);
    assert_eq!(result.receipt.mode, expected_mode);
    assert_eq!(result.receipt.offset, 4096);
    assert_eq!(result.receipt.requested_length, 4);
    assert_eq!(result.receipt.length, output.len());
    assert!(!result.receipt.end_of_snapshot);
    if let (Some(expected_file_identity), Some(verified_file_identity)) =
        (file_identity, verified_pin)
    {
        // The already verified capture is used for a second local admission
        // only. No new Terminal request or external cancellation occurs.
        let binding = runtime
            .client_for_pinned_deployment(&manifest, evidence, &pin)
            .unwrap()
            .bind_resource(
                BindRequest {
                    capability: &capability,
                    operation: &operation,
                },
                resource.clone(),
            )
            .unwrap();
        let active = runtime
            .submit_native_captured_exact(
                &manifest,
                evidence,
                NativeCapturedExactSubmission {
                    window: NativeCapturedWindowSubmission {
                        resource: &resource,
                        binding,
                        idempotency: NonZeroU64::new(2).unwrap(),
                        read,
                        bytes,
                        deadline,
                    },
                    expected_file_identity,
                    verified_file_identity,
                },
            )
            .unwrap();
        let Start::Started(stale) = runtime
            .start_native_for_resource(&manifest, evidence, &resource, &active)
            .unwrap()
        else {
            panic!("the disposable exact window must hold native capacity");
        };
        let fence = runtime
            .observe_provider_health(&tenant, &provider, provider_generation, true, false)
            .unwrap();
        assert!(fence.disabled_by_observation);
        assert_eq!(fence.native_cleanup.cancelled, 1);
        assert_eq!(runtime.native_usage().active_reservations, 0);
        assert_eq!(
            runtime.finish_native_for_resource(&manifest, evidence, &resource, &stale),
            Err(TaskError::Binding(BindingError::Stale))
        );
        let mut owner = runtime.client_for_pinned_deployment(&manifest, evidence, &pin).unwrap();
        assert!(matches!(
            owner.read_snapshot_output(&resource, &ticket),
            Err(TaskError::Binding(BindingError::Stale))
        ));
        // Withdrawal prevents a fresh delivery; it cannot take back bytes
        // already returned to this caller while the grant was current.
        assert_eq!(result.bytes.as_ref(), output);
    }
    if output.is_empty() {
        let mut owner = runtime.client_for_pinned_deployment(&manifest, evidence, &pin).unwrap();
        let completed = owner.snapshot_for_resource(&resource, &ticket).unwrap();
        assert_eq!(completed.state, TaskState::Completed);
        assert_eq!(completed.revision, result.receipt.task_revision);
        // A successful, signed empty preview is not the same as an absent
        // or expired payload. The cursor describes history, not freshness.
        drop(result);
        while Instant::now() < deadline {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        }
        assert_eq!(
            owner.snapshot_for_resource(&resource, &ticket),
            Ok(completed)
        );
        assert_eq!(
            owner.progress_since_for_resource(&resource, &ticket, completed.revision),
            Ok(TaskProgress {
                revision: completed.revision,
                events: vec![]
            })
        );
        assert!(matches!(
            owner.read_snapshot_output(&resource, &ticket),
            Err(TaskError::Deadline)
        ));
    }
}
