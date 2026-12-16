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
        last_row: id(2),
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

    desk.revoke_stream_membership(writer.id).unwrap();
    assert!(matches!(
        send(&prove(Operation::OrderedAppend(&append), writer), &append),
        Err(Error::Forbidden)
    ));
    desk.revoke_stream_membership(reader.id).unwrap();
    assert!(matches!(read_witness(), Err(Error::Forbidden)));
    assert_eq!(
        ssdb_storage::recover_scoped(&path, TARGET, &key).unwrap(),
        written
    );
}
