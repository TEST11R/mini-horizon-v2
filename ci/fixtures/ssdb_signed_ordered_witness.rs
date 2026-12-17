// Companion to the pinned intake suite; built only in a disposable source copy.
include!("intake.rs");

#[allow(dead_code)]
#[path = "v2_support/contracts.rs"]
mod v2_contracts_source;
mod contracts {
    pub use super::v2_contracts_source::*;
}
#[allow(dead_code)]
#[path = "v2_support/recovery.rs"]
mod v2_recovery;

#[test]
fn v2_signed_ordered_witness_guards_one_exact_terminal_write() {
    use ed25519_dalek::SigningKey;
    use ssdb_authority::rack_policy::RegistryReleaseFence;
    use ssdb_authority::{Authorization, Cancellation, StaffKeyProvider, StaffPool, WakePolicy};
    use ssdb_reception::{
        BuildingId, BuildingPlacement, CityId, ColonyId, FlatId, FlatPlacement, FloorId,
        ReadOffice, TypedPolicy, nsoe,
    };
    use ssdb_storage::{Column, ColumnType, Mutation, TableTransaction, Value, commit_once};
    use std::num::NonZeroUsize;
    use v2_recovery::{
        CommittedReceipt, CurrentDispatchRow, DispatchIdentity, IndependentClosure, RecordedState,
        TaskKey, TerminalUpdateReceipt, TerminalUpdateWrite, confirm_terminal_update,
        guard_terminal_update,
    };
    use zeroize::Zeroizing;

    struct FixtureCustody;
    impl StaffKeyProvider for FixtureCustody {
        fn release(&self, _: &Authorization) -> Result<FlatKey, CustodyError> {
            Ok(FlatKey::from_custody(Zeroizing::new([70; 32])))
        }
    }

    let id = |x| NonZeroU64::new(x).unwrap();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let fence_path = root.join("v2-witness-release.lock");
    std::fs::File::create(&fence_path).unwrap();
    let desk = fixture
        .reception()
        .with_release_fence(RegistryReleaseFence::new(&fence_path));
    let building = BuildingPlacement {
        city: CityId([81; 16]),
        colony: ColonyId([82; 16]),
        building: BuildingId(TARGET.identity.building),
    };
    let floor = FloorId([83; 16]);
    desk.pin_building(building).unwrap();
    desk.pin_flat(FlatPlacement {
        building,
        floor,
        flat: FlatId(TARGET.identity.flat),
    })
    .unwrap();

    let path = root.join("v2-signed-witness");
    let key = FlatKey::from_custody(Zeroizing::new([70; 32]));
    let table = id(1);
    let task_row = b"synthetic-v2-signed-task";
    provision(&path, TARGET.identity, &key).unwrap();
    let mut typed = TableTransaction::open(&path, TARGET, &key).unwrap();
    typed
        .create_table(
            table,
            &[Column {
                kind: ColumnType::Bytes,
                nullable: false,
                unique: false,
            }],
        )
        .unwrap();
    assert_eq!(typed.commit().unwrap(), 1);
    assert_eq!(
        commit_once(
            &path,
            TARGET,
            &key,
            RequestId([201; 16]),
            &[Mutation::Put {
                key: task_row,
                value: b"dispatched"
            }]
        )
        .unwrap(),
        2
    );
    let read_task = |state, expected: &[u8], dispatch: &DispatchIdentity| {
        let flat = Flat::open_scoped(&path, TARGET, &key).unwrap();
        let record = flat.get(task_row).unwrap().unwrap();
        assert_eq!(record.value(), expected);
        CurrentDispatchRow {
            dispatch: dispatch.clone(),
            epoch: TARGET.epoch,
            row_revision: id(record.version()),
            state,
        }
    };
    let dispatch = DispatchIdentity {
        scope: TaskKey {
            tenant: contracts::TenantId::new("fixture.tenant").unwrap(),
            client: contracts::ClientId::new("fixture.app").unwrap(),
            task: id(12),
        },
        attempt: id(2),
        dispatch_digest: [54; 32],
    };
    let current = read_task(RecordedState::Dispatched, b"dispatched", &dispatch);
    let reader = Grant {
        limits: Limits {
            request_bytes: 512,
            output_bytes: 512,
            records: 6,
        },
        ..grant(false)
    };
    let writer = Grant {
        id: [202; 16],
        action: Action::Write,
        ..reader
    };
    let read_policy = TypedPolicy {
        table,
        first_row: id(1),
        last_row: id(4),
        read_columns: 1,
        write_columns: 0,
        remove: false,
        full_row: true,
    };
    desk.set_grant(reader).unwrap();
    desk.set_grant(writer).unwrap();
    desk.set_typed_policy(reader.id, read_policy).unwrap();
    desk.set_typed_policy(
        writer.id,
        TypedPolicy {
            read_columns: 0,
            write_columns: 1,
            full_row: false,
            ..read_policy
        },
    )
    .unwrap();

    let issuer = PermitIssuer::from_custody([34; 16], Zeroizing::new([71; 32]));
    let verifier = PermitVerifier::new([34; 16], issuer.public_key()).unwrap();
    let ledger_key = FlatKey::generate().unwrap();
    let ledger_path = root.join("v2-signed-witness-ledger");
    let ledger = ReplayLedger::new(
        &ledger_path,
        LEDGER,
        &ledger_key,
        TARGET.identity,
        &verifier,
    )
    .unwrap();
    ledger.initialize().unwrap();
    ledger
        .pin_wake_policy(
            &WakePolicy::from_tlv(&[2, 1, 8, 0, 0x60, 0xea, 0, 0, 37, 0, 0, 0]).unwrap(),
        )
        .unwrap();
    let signer = SigningKey::from_bytes(&[116; 32]);
    let pool = StaffPool::new(NonZeroUsize::MIN);
    let office = ReadOffice {
        path: &path,
        scope: TARGET,
        worker: route(1).worker,
        placement_epoch: NonZeroU64::MIN,
        issuer: ssdb_reception::WakeIssuer::Classical(&issuer),
        ledger: &ledger,
        wake_evidence: None,
        provider: &FixtureCustody,
        pool: &pool,
    };
    let target = nsoe::Target {
        building: TARGET.identity.building,
        floor: floor.0,
        flat: TARGET.identity.flat,
        table,
    };

    // This byte representation belongs only to the disposable fixture.
    let mut mark = [0u8; 64];
    mark[..32].copy_from_slice(&dispatch.dispatch_digest);
    mark[32..40].copy_from_slice(&dispatch.scope.task.get().to_be_bytes());
    mark[40..48].copy_from_slice(&dispatch.attempt.get().to_be_bytes());
    mark[48..56].copy_from_slice(&current.row_revision.get().to_be_bytes());
    mark[56..64].copy_from_slice(&TARGET.epoch.get().to_be_bytes());

    let encode_append = |bytes: &[u8]| {
        nsoe::Request {
            id: [203; 16],
            target,
            operation: nsoe::Operation::Insert {
                row: id(1),
                values: vec![Value::Bytes(bytes)],
            },
        }
        .encode()
        .unwrap()
    };
    let append = encode_append(&mark);
    let read = nsoe::Request {
        id: [204; 16],
        target,
        operation: nsoe::Operation::Read {
            row: id(1),
            projection: &[0],
        },
    }
    .encode()
    .unwrap();
    let prove = |op: Operation<'_>, g: Grant| {
        let mut claims = call(&desk, &op);
        claims.delegation = g.id;
        claims.limits = g.limits;
        let now = now_ms();
        fixture.caller.sign(claims, now, now + 5000).unwrap()
    };
    let send = |proof: &[u8], frame: &[u8]| {
        office.append_ordered_local(
            &desk,
            proof,
            frame,
            signer.verifying_key(),
            &Cancellation::default(),
            |_, _| true,
        )
    };
    assert!(matches!(
        send(&prove(Operation::OrderedAppend(&append), writer), &append),
        Err(Error::Forbidden)
    ));
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        2
    );
    desk.grant_stream_membership(writer.id, table).unwrap();
    let mut wrong = mark;
    wrong[0] ^= 1;
    assert!(matches!(
        send(
            &prove(Operation::OrderedAppend(&append), writer),
            &encode_append(&wrong)
        ),
        Err(Error::Binding)
    ));
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        2
    );
    let append_generation =
        send(&prove(Operation::OrderedAppend(&append), writer), &append).unwrap();
    assert_eq!(append_generation, 3);
    let read_witness = || {
        office.read_nsoe(
            &desk,
            &prove(Operation::NsoeRead(&read), reader),
            &read,
            |_, _, _| true,
        )
    };
    assert!(matches!(read_witness(), Err(Error::Forbidden)));
    let closure = IndependentClosure {
        dispatch: dispatch.clone(),
    };
    assert!(guard_terminal_update(&dispatch, &current, None, Some(&closure)).is_err());
    desk.grant_stream_membership(reader.id, table).unwrap();
    let witness = read_witness().unwrap().unwrap();
    assert_eq!(witness.version(), append_generation);
    assert_eq!(
        nsoe::decode_projection(witness.value()).unwrap(),
        [Value::Bytes(&mark)]
    );
    // A valid earlier witness does not reserve the RACK. Change a different
    // record after preflight while keeping the guarded task version intact.
    let first_receipt = CommittedReceipt {
        dispatch: dispatch.clone(),
        row_revision: current.row_revision,
        epoch: current.epoch,
    };
    let first =
        guard_terminal_update(&dispatch, &current, Some(&first_receipt), Some(&closure)).unwrap();
    let (_, _, first_revision) = first.condition();
    let terminal_cas = |revision: NonZeroU64| {
        [Mutation::CompareAndSet {
            key: task_row,
            expected_version: Some(revision.get()),
            value: b"terminal",
        }]
    };
    let stale_request = RequestId([205; 16]);
    assert_eq!(
        ssdb_storage::preflight_write_at_generation(
            &path,
            TARGET.into(),
            &key,
            stale_request,
            append_generation,
            &terminal_cas(first_revision),
        )
        .unwrap(),
        4
    );
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        3
    );
    assert_eq!(
        commit_once(
            &path,
            TARGET,
            &key,
            RequestId([207; 16]),
            &[Mutation::Put {
                key: b"unrelated-local-write",
                value: b"new"
            }],
        )
        .unwrap(),
        4
    );
    assert!(matches!(
        ssdb_storage::commit_once_at_generation(
            &path,
            TARGET.into(),
            &key,
            stale_request,
            append_generation,
            &terminal_cas(first_revision),
        ),
        Err(ssdb_storage::Error::Conflict)
    ));
    let fresh = read_task(RecordedState::Dispatched, b"dispatched", &dispatch);
    assert_eq!(fresh.row_revision, first_revision);
    let reread = read_witness().unwrap().unwrap();
    assert_eq!(reread.version(), append_generation);
    assert_eq!(
        nsoe::decode_projection(reread.value()).unwrap(),
        [Value::Bytes(&mark)]
    );
    let fresh_base = ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap();
    assert_eq!(fresh_base, 4);
    let verified = CommittedReceipt {
        dispatch: dispatch.clone(),
        row_revision: fresh.row_revision,
        epoch: fresh.epoch,
    };
    let proposal =
        guard_terminal_update(&dispatch, &fresh, Some(&verified), Some(&closure)).unwrap();
    let (_, _, expected) = proposal.condition();
    let writer_request = RequestId([208; 16]);
    let written = ssdb_storage::commit_once_at_generation(
        &path,
        TARGET.into(),
        &key,
        writer_request,
        fresh_base,
        &terminal_cas(expected),
    )
    .unwrap();
    assert_eq!(written, 5);
    assert_eq!(
        ssdb_storage::commit_once_at_generation(
            &path,
            TARGET.into(),
            &key,
            writer_request,
            fresh_base,
            &terminal_cas(expected),
        )
        .unwrap(),
        written
    );
    assert!(matches!(
        ssdb_storage::commit_once_at_generation(
            &path,
            TARGET.into(),
            &key,
            writer_request,
            written,
            &terminal_cas(expected),
        ),
        Err(ssdb_storage::Error::RequestConflict)
    ));
    let observed = read_task(RecordedState::Terminal, b"terminal", &dispatch);
    let write = TerminalUpdateWrite {
        proposal,
        request_id: writer_request.0,
    };
    let receipt = TerminalUpdateReceipt {
        write: write.clone(),
        written_revision: id(written),
    };
    assert_eq!(
        confirm_terminal_update(&write, Some(&receipt), &observed, [206; 16])
            .unwrap()
            .condition(),
        (&dispatch, TARGET.epoch, id(written))
    );

    // A separate byte marker records a pre-launch intent, not an external
    // effect. The V2 package backend must not run when the grant changes.
    use mini_horizon_v2::contracts::{
        CapabilityId, InstallationId, NativeHostId, OperationId, PackageId, ProviderId,
        PublisherId, PublisherKeyId, SupportedVersions, TenantId, Version,
    };
    use mini_horizon_v2::provider_package::launch::{
        LaunchApproval, LaunchAudit, LaunchAuditFailure, LaunchAuthority, LaunchError,
        LaunchRefusal, LaunchScope, PostIntentRefusal, with_authorized_image,
    };
    use mini_horizon_v2::provider_package::supervised_health::PackageContext;
    use mini_horizon_v2::provider_package::{PackageManifest, PublisherTrust, Quarantine, verify};
    use std::cell::Cell;
    use std::num::{NonZeroU32, NonZeroU128};
    use std::time::{Duration, Instant};

    struct Publisher([u8; 32]);
    impl PublisherTrust for Publisher {
        fn public_key(&self, _: &PackageManifest) -> Option<[u8; 32]> {
            Some(self.0)
        }
    }
    struct TestLaunchAuthority<'a> {
        scope: &'a LaunchScope<'a>,
        manifest: &'a PackageManifest,
        approval: &'a LaunchApproval,
        current: &'a Cell<bool>,
    }
    impl LaunchAuthority for TestLaunchAuthority<'_> {
        fn approve_launch(
            &self,
            scope: &LaunchScope<'_>,
            manifest: &PackageManifest,
        ) -> Result<LaunchApproval, LaunchRefusal> {
            if scope != self.scope || manifest != self.manifest || !self.current.get() {
                return Err(LaunchRefusal::Denied);
            }
            Ok(self.approval.clone())
        }
    }
    struct FixtureAuditSink<F>(F);
    impl<F> LaunchAudit for FixtureAuditSink<F>
    where
        F: Fn(
            &LaunchScope<'_>,
            &PackageManifest,
            &LaunchApproval,
        ) -> Result<NonZeroU128, LaunchAuditFailure>,
    {
        fn record_intent(
            &self,
            scope: &LaunchScope<'_>,
            manifest: &PackageManifest,
            approval: &LaunchApproval,
        ) -> Result<NonZeroU128, LaunchAuditFailure> {
            (self.0)(scope, manifest, approval)
        }
    }
    use ed25519_dalek::Signer;
    use sha2::{Digest, Sha256};
    let artifact = b"inert signed launch-audit fixture";
    let version = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let manifest = PackageManifest {
        format: 1,
        package: PackageId::new("fixture.package").unwrap(),
        publisher: PublisherId::new("fixture.publisher").unwrap(),
        key: PublisherKeyId::new("fixture.key").unwrap(),
        package_version: version,
        provider: ProviderId::new("fixture.provider").unwrap(),
        capability: CapabilityId::new("fixture.capability").unwrap(),
        operations: [OperationId::new("read").unwrap()].into(),
        core_compatibility: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
        artifact_bytes: artifact.len().try_into().unwrap(),
        sha256: Sha256::digest(artifact).into(),
    };
    let publisher_signer = SigningKey::from_bytes(&[112; 32]);
    let publisher = Publisher(publisher_signer.verifying_key().to_bytes());
    let signature = publisher_signer
        .sign(&manifest.signing_bytes().unwrap())
        .to_bytes();
    let mut quarantine = Quarantine::new(NonZeroUsize::new(1024).unwrap(), NonZeroUsize::MIN);
    let stage = quarantine
        .stage(verify(manifest.clone(), &signature, artifact, version, &publisher).unwrap())
        .unwrap();
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let host = NativeHostId::new("fixture.native").unwrap();
    let scope = LaunchScope {
        tenant: &tenant,
        host: &host,
        installation: &stage,
        deadline: Instant::now() + Duration::from_secs(10),
    };
    let approval = LaunchApproval {
        installation: InstallationId::new("fixture.provider-installation").unwrap(),
        revision: id(7),
    };
    let context = PackageContext {
        quarantine: &quarantine,
        core: version,
        trust: &publisher,
    };
    let current = Cell::new(true);
    let authority = TestLaunchAuthority {
        scope: &scope,
        manifest: &manifest,
        approval: &approval,
        current: &current,
    };
    let intent_request = [210; 16];
    let intent = NonZeroU128::new(u128::from_be_bytes(intent_request)).unwrap();
    // This is a fixture representation, not a new production format.
    let mut launch_marker = Vec::new();
    launch_marker.extend_from_slice(&manifest.sha256);
    launch_marker.extend_from_slice(&approval.revision.get().to_be_bytes());
    launch_marker.extend_from_slice(approval.installation.as_str().as_bytes());
    let intent_append = nsoe::Request {
        id: intent_request,
        target,
        operation: nsoe::Operation::Insert {
            row: id(2),
            values: vec![Value::Bytes(&launch_marker)],
        },
    }
    .encode()
    .unwrap();
    let audit = FixtureAuditSink(
        |passed_scope: &LaunchScope<'_>,
         passed_manifest: &PackageManifest,
         passed_approval: &LaunchApproval| {
            assert_eq!(passed_scope, &scope);
            assert_eq!(passed_manifest, &manifest);
            assert_eq!(passed_approval, &approval);
            let generation = send(
                &prove(Operation::OrderedAppend(&intent_append), writer),
                &intent_append,
            )
            .map_err(|_| LaunchAuditFailure::Unconfirmed)?;
            assert_eq!(generation, 6);
            current.set(false);
            Ok(intent)
        },
    );
    desk.revoke_stream_membership(writer.id).unwrap();
    assert!(matches!(
        with_authorized_image(
            &context,
            &scope,
            Some(&authority),
            Some(&audit),
            |_, _, _, _| panic!("unconfirmed audit handed off the provider")
        ),
        Err(LaunchError::Audit(LaunchAuditFailure::Unconfirmed))
    ));
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        written
    );
    desk.grant_stream_membership(writer.id, table).unwrap();
    let refused = with_authorized_image(
        &context,
        &scope,
        Some(&authority),
        Some(&audit),
        |_, _, _, _| panic!("revoked launch handed off the image"),
    )
    .unwrap_err();
    assert_eq!(refused.acknowledged_intent(), Some(intent));
    assert!(matches!(
        refused,
        LaunchError::RefusedAfterIntent {
            reason: PostIntentRefusal::Authority(LaunchRefusal::Denied),
            ..
        }
    ));
    let read_intent = nsoe::Request {
        id: [211; 16],
        target,
        operation: nsoe::Operation::Read {
            row: id(2),
            projection: &[0],
        },
    }
    .encode()
    .unwrap();
    let saved_intent = office
        .read_nsoe(
            &desk,
            &prove(Operation::NsoeRead(&read_intent), reader),
            &read_intent,
            |_, _, _| true,
        )
        .unwrap()
        .unwrap();
    assert_eq!(saved_intent.version(), 6);
    assert_eq!(
        nsoe::decode_projection(saved_intent.value()).unwrap(),
        [Value::Bytes(&launch_marker)]
    );

    // Use a distinct task and real current-epoch queue record. Neither
    // operation below is an execution or an independent closure result.
    use v2_recovery::{
        FenceConfirmationError, QueuedFenceReceipt, QueuedFenceWrite, RecoveredRow, RecoveryAction,
        RecoveryError, WitnessFenceGuardError, WitnessReadUnavailable,
        confirm_queued_fence_with_dispatch_witnesses, plan_scope,
        plan_scope_with_dispatch_witnesses,
    };
    let queued_key = b"fixture-v2-queued-task";
    let queued_task = TaskKey {
        task: id(13),
        ..dispatch.scope.clone()
    };
    let queue_version = commit_once(
        &path,
        TARGET,
        &key,
        RequestId([215; 16]),
        &[Mutation::Put {
            key: queued_key,
            value: &2u64.to_be_bytes(),
        }],
    )
    .unwrap();
    assert_eq!(queue_version, 7);

    // Export an authenticated, pinned recovery point before the fixture's ordered dispatch evidence arrives. Backup custody is independent.
    use ssdb_storage::{BackupKey, RestoreSource, RestoreTarget, export_backup, restore_backup};
    let backup_key = BackupKey::generate().unwrap();
    let mut backup = Vec::new();
    export_backup(
        RestoreSource {
            path: &path,
            scope: TARGET,
            generation: queue_version,
            key: &key,
        },
        &backup_key,
        &mut backup,
    )
    .unwrap();
    assert!(
        !backup
            .windows(queued_key.len())
            .any(|bytes| bytes == queued_key)
    );

    let read_queued = || {
        let flat = Flat::open_scoped(&path, TARGET, &key).unwrap();
        let value = flat.get(queued_key).unwrap().unwrap();
        RecoveredRow {
            key: queued_task.clone(),
            row_revision: id(value.version()),
            last_attempt: id(u64::from_be_bytes(value.value().try_into().unwrap())),
            state: RecordedState::Queued,
        }
    };
    let initial_queue = read_queued();
    let initial_plan = plan_scope(
        &queued_task.tenant,
        &queued_task.client,
        TARGET.epoch,
        TARGET.epoch,
        [initial_queue.clone()],
    )
    .unwrap();
    let fence = initial_plan
        .guard_queued_fence(TARGET.epoch, &initial_queue)
        .unwrap();
    let next_attempt = fence.fence().get().to_be_bytes();
    let fence_request = RequestId([216; 16]);
    let write_generation = ssdb_storage::commit_once_at_generation(
        &path,
        TARGET.into(),
        &key,
        fence_request,
        queue_version,
        &[Mutation::CompareAndSet {
            key: queued_key,
            expected_version: Some(initial_queue.row_revision.get()),
            value: &next_attempt,
        }],
    )
    .unwrap();
    assert_eq!(write_generation, 8);
    let write = QueuedFenceWrite {
        proposal: fence,
        request_id: fence_request.0,
    };
    let receipt = QueuedFenceReceipt {
        write: write.clone(),
        written_revision: id(write_generation),
    };
    assert!(
        confirm_queued_fence_with_dispatch_witnesses(
            &write,
            Some(&receipt),
            TARGET.epoch,
            &read_queued(),
            [217; 16],
            Ok([]),
        )
        .is_ok()
    );

    // A native write preflight against the confirmed queue row predicts
    // a generation but does not reserve it. This inert marker cannot start work.
    let stale_followup = [Mutation::CompareAndSet {
        key: queued_key,
        expected_version: Some(receipt.written_revision.get()),
        value: &4u64.to_be_bytes(),
    }];
    let stale_followup_id = RequestId([221; 16]);
    assert_eq!(
        ssdb_storage::preflight_write_at_generation(
            &path,
            TARGET.into(),
            &key,
            stale_followup_id,
            write_generation,
            &stale_followup,
        )
        .unwrap(),
        9,
    );
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        write_generation
    );

    // Append the genuinely signed witness after the native fence committed.
    // Payload-to-app/task schema here is fixture-local, not a new wire protocol.
    let mut late_mark = [0u8; 64];
    late_mark[..32].copy_from_slice(&[55u8; 32]);
    late_mark[32..40].copy_from_slice(&queued_task.task.get().to_be_bytes());
    late_mark[40..48].copy_from_slice(&initial_queue.last_attempt.get().to_be_bytes());
    late_mark[48..56].copy_from_slice(&initial_queue.row_revision.get().to_be_bytes());
    late_mark[56..64].copy_from_slice(&TARGET.epoch.get().to_be_bytes());
    let late_append = nsoe::Request {
        id: [218; 16],
        target,
        operation: nsoe::Operation::Insert {
            row: id(3),
            values: vec![Value::Bytes(&late_mark)],
        },
    }
    .encode()
    .unwrap();
    let late_version = send(
        &prove(Operation::OrderedAppend(&late_append), writer),
        &late_append,
    )
    .unwrap();
    assert_eq!(late_version, 9);

    // The exact earlier compare can no longer commit. Row version did not
    // change: it is the actual signed append which advanced the native root.
    assert!(matches!(
        ssdb_storage::commit_once_at_generation(
            &path,
            TARGET.into(),
            &key,
            stale_followup_id,
            write_generation,
            &stale_followup,
        ),
        Err(ssdb_storage::Error::Conflict)
    ));

    let late_read = nsoe::Request {
        id: [219; 16],
        target,
        operation: nsoe::Operation::Read {
            row: id(3),
            projection: &[0],
        },
    }
    .encode()
    .unwrap();
    let read_late = || {
        office.read_nsoe(
            &desk,
            &prove(Operation::NsoeRead(&late_read), reader),
            &late_read,
            |_, _, _| true,
        )
    };
    let observation = read_late().unwrap().unwrap();
    assert_eq!(observation.version(), late_version);
    let decoded_late = nsoe::decode_projection(observation.value()).unwrap();
    let [Value::Bytes(authenticated)] = decoded_late.as_slice() else {
        panic!("expected the exact typed, scope-authorized witness record");
    };
    assert_eq!(*authenticated, late_mark);
    let match_u64 = |bytes: &[u8]| u64::from_be_bytes(bytes.try_into().unwrap());
    assert_eq!(match_u64(&authenticated[32..40]), queued_task.task.get());
    assert_eq!(
        match_u64(&authenticated[40..48]),
        initial_queue.last_attempt.get()
    );
    assert_eq!(
        match_u64(&authenticated[48..56]),
        initial_queue.row_revision.get()
    );
    assert_eq!(match_u64(&authenticated[56..64]), TARGET.epoch.get());
    let late_witness = DispatchIdentity {
        scope: queued_task.clone(),
        attempt: id(match_u64(&authenticated[40..48])),
        dispatch_digest: authenticated[..32].try_into().unwrap(),
    };
    let after_late_witness = read_queued();
    assert_eq!(after_late_witness.row_revision, id(write_generation));
    assert_eq!(after_late_witness.last_attempt, id(3));
    // A planner with only the current queue row must not offer another
    // native CAS once the separately scoped signed witness is observed.
    let before_new_write = plan_scope(
        &queued_task.tenant,
        &queued_task.client,
        TARGET.epoch,
        TARGET.epoch,
        [after_late_witness.clone()],
    )
    .unwrap();
    assert_eq!(
        before_new_write.guard_queued_fence_with_dispatch_witnesses(
            TARGET.epoch,
            &after_late_witness,
            Ok([late_witness.clone()]),
        ),
        Err(WitnessFenceGuardError::UnresolvedDispatch),
    );
    assert_eq!(read_queued(), after_late_witness);
    assert_eq!(
        confirm_queued_fence_with_dispatch_witnesses(
            &write,
            Some(&receipt),
            TARGET.epoch,
            &after_late_witness,
            [220; 16],
            Ok([late_witness.clone()]),
        ),
        Err(FenceConfirmationError::UnresolvedDispatch),
    );
    let reconciled = plan_scope_with_dispatch_witnesses(
        &queued_task.tenant,
        &queued_task.client,
        TARGET.epoch,
        TARGET.epoch,
        [after_late_witness],
        Ok([late_witness]),
    )
    .unwrap();
    assert_eq!(
        reconciled.rows()[&queued_task].action,
        RecoveryAction::ReconcileUnknownOutcome
    );

    // Restore the earlier exact recovery point with a new epoch and key.
    // The restored queue is real and readable, but that stale prefix cannot
    // prove non-dispatch merely because the later signed witness is absent.
    let restored_path = root.join("restore-before-late-dispatch");
    let wrong_path = root.join("restore-wrong-generation");
    let restored_key = FlatKey::generate().unwrap();
    let restored_scope = ssdb_storage::Scope {
        identity: TARGET.identity,
        epoch: TARGET.epoch.saturating_add(1),
    };
    assert!(
        restore_backup(
            backup.as_slice(),
            TARGET,
            late_version,
            &key,
            &backup_key,
            RestoreTarget {
                path: &wrong_path,
                epoch: restored_scope.epoch,
                key: &restored_key
            },
        )
        .is_err()
    );
    assert!(!wrong_path.exists());
    restore_backup(
        backup.as_slice(),
        TARGET,
        queue_version,
        &key,
        &backup_key,
        RestoreTarget {
            path: &restored_path,
            epoch: restored_scope.epoch,
            key: &restored_key,
        },
    )
    .unwrap();
    assert!(Flat::open_scoped(&restored_path, TARGET, &restored_key).is_err());
    assert!(Flat::open_scoped(&restored_path, restored_scope, &key).is_err());
    let restored_flat = Flat::open_scoped(&restored_path, restored_scope, &restored_key).unwrap();
    assert_eq!(restored_flat.generation(), queue_version);
    let restored_row = restored_flat.get(queued_key).unwrap().unwrap();
    assert_eq!(restored_row.version(), queue_version);
    assert_eq!(
        match_u64(restored_row.value()),
        initial_queue.last_attempt.get()
    );
    let from_backup = RecoveredRow {
        key: queued_task.clone(),
        row_revision: id(restored_row.version()),
        last_attempt: id(match_u64(restored_row.value())),
        state: RecordedState::Queued,
    };
    // End the authenticated queue read before opening the table snapshot;
    // SSDB intentionally does not allow concurrent handles in this lane.
    drop(restored_flat);
    let restored_tables =
        TableTransaction::open(&restored_path, restored_scope, &restored_key).unwrap();
    assert!(restored_tables.get(table, id(1)).unwrap().is_some());
    assert!(restored_tables.get(table, id(2)).unwrap().is_some());
    assert!(restored_tables.get(table, id(3)).unwrap().is_none());
    let plan_from_backup = plan_scope_with_dispatch_witnesses(
        &queued_task.tenant,
        &queued_task.client,
        TARGET.epoch,
        restored_scope.epoch,
        [from_backup.clone()],
        Ok([]),
    )
    .unwrap();
    assert_eq!(
        plan_from_backup.rows()[&queued_task].action,
        RecoveryAction::ReconcileUnknownOutcome
    );
    assert_eq!(
        plan_from_backup.guard_queued_fence(restored_scope.epoch, &from_backup),
        Err(v2_recovery::QueuedFenceError::UnsafeState),
    );
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        late_version
    );

    // A second explicit fixture approval has a new revision. The signed
    // audit persists its exact intent before a simulated uncertain backend.
    use mini_horizon_v2::provider_package::launch::with_audited_handoff;
    let revised = LaunchApproval {
        installation: approval.installation.clone(),
        revision: id(8),
    };
    let new_scope = LaunchScope {
        tenant: &tenant,
        host: &host,
        installation: &stage,
        deadline: Instant::now() + Duration::from_secs(8),
    };
    let allowed = Cell::new(true);
    let authority = TestLaunchAuthority {
        scope: &new_scope,
        manifest: &manifest,
        approval: &revised,
        current: &allowed,
    };
    let uncertain_request = [223; 16];
    let uncertain_id = NonZeroU128::new(u128::from_be_bytes(uncertain_request)).unwrap();
    let mut uncertain_mark = Vec::new();
    uncertain_mark.extend_from_slice(&manifest.sha256);
    uncertain_mark.extend_from_slice(&revised.revision.get().to_be_bytes());
    uncertain_mark.extend_from_slice(revised.installation.as_str().as_bytes());
    let uncertain_append = nsoe::Request {
        id: uncertain_request,
        target,
        operation: nsoe::Operation::Insert {
            row: id(4),
            values: vec![Value::Bytes(&uncertain_mark)],
        },
    }
    .encode()
    .unwrap();
    let audit = FixtureAuditSink(
        |passed_scope: &LaunchScope<'_>,
         passed_manifest: &PackageManifest,
         passed: &LaunchApproval| {
            assert_eq!(passed_scope, &new_scope);
            assert_eq!(passed_manifest, &manifest);
            assert_eq!(passed, &revised);
            assert_eq!(
                send(
                    &prove(Operation::OrderedAppend(&uncertain_append), writer),
                    &uncertain_append
                )
                .map_err(|_| LaunchAuditFailure::Unconfirmed)?,
                late_version + 1,
            );
            Ok(uncertain_id)
        },
    );
    let callbacks = Cell::new(0);
    let handoff = with_audited_handoff(
        &context,
        &new_scope,
        Some(&authority),
        Some(&audit),
        |_, actual_approval, actual_intent, original_deadline| {
            assert_eq!(actual_approval, revised);
            assert_eq!(actual_intent, uncertain_id);
            assert_eq!(original_deadline, new_scope.deadline);
            callbacks.set(callbacks.get() + 1);
            Err::<(), _>(std::io::ErrorKind::TimedOut)
        },
    )
    .unwrap();
    assert_eq!(callbacks.get(), 1);
    assert_eq!(handoff.intent, uncertain_id);
    assert_eq!(handoff.outcome, Err(std::io::ErrorKind::TimedOut));
    let uncertain_read = nsoe::Request {
        id: [224; 16],
        target,
        operation: nsoe::Operation::Read {
            row: id(4),
            projection: &[0],
        },
    }
    .encode()
    .unwrap();
    let saved_uncertain = office
        .read_nsoe(
            &desk,
            &prove(Operation::NsoeRead(&uncertain_read), reader),
            &uncertain_read,
            |_, _, _| true,
        )
        .unwrap()
        .unwrap();
    assert_eq!(saved_uncertain.version(), late_version + 1);
    assert_eq!(
        nsoe::decode_projection(saved_uncertain.value()).unwrap(),
        [Value::Bytes(&uncertain_mark)],
    );
    // This is one backend callback and one audit. There is no launched
    // process, no independent closure and no retry on the ambiguous result.

    desk.revoke_stream_membership(writer.id).unwrap();
    assert!(matches!(
        send(&prove(Operation::OrderedAppend(&append), writer), &append),
        Err(Error::Forbidden)
    ));
    desk.revoke_stream_membership(reader.id).unwrap();
    assert!(matches!(read_witness(), Err(Error::Forbidden)));
    let unavailable = match read_late() {
        Err(Error::Forbidden) => Err::<[DispatchIdentity; 0], _>(WitnessReadUnavailable),
        _ => panic!("expected a revoked scoped witness read"),
    };
    let fresh = read_queued();
    assert_eq!(
        before_new_write.guard_queued_fence_with_dispatch_witnesses(
            TARGET.epoch,
            &fresh,
            unavailable.clone(),
        ),
        Err(WitnessFenceGuardError::DispatchWitnessUnavailable),
    );
    assert_eq!(
        confirm_queued_fence_with_dispatch_witnesses(
            &write,
            Some(&receipt),
            TARGET.epoch,
            &fresh,
            [222; 16],
            unavailable.clone(),
        ),
        Err(FenceConfirmationError::DispatchWitnessUnavailable),
    );
    assert_eq!(
        plan_scope_with_dispatch_witnesses(
            &queued_task.tenant,
            &queued_task.client,
            TARGET.epoch,
            TARGET.epoch,
            [fresh],
            unavailable,
        ),
        Err(RecoveryError::DispatchWitnessUnavailable),
    );
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        late_version + 1
    );
}
