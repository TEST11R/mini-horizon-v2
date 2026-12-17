//! Disposable file-backed fixture. Does not dial SSDB or run external work.
#[allow(dead_code)]
#[path = "v2_support/contracts.rs"]
mod contracts;
#[allow(dead_code)]
#[path = "v2_support/recovery.rs"]
mod recovery;

use contracts::{ClientId, TenantId};
use recovery::{
    CommittedReceipt, CurrentDispatchRow, DispatchIdentity, FenceConfirmationError,
    IndependentClosure, QueuedFenceError, QueuedFenceReceipt, QueuedFenceWrite, RecordedState,
    RecoveredRow, TaskKey, TerminalConfirmationError, TerminalUpdateReceipt, TerminalUpdateWrite,
    confirm_queued_fence, confirm_terminal_update, guard_terminal_update, plan_scope,
};
use ssdb_storage::{
    Error, Flat, FlatKey, Identity, Mutation, RequestId, RestoreSource, RestoreTarget, Scope,
    commit_once, provision, restore,
};
use std::num::NonZeroU64;
use tempfile::TempDir;

fn number(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap()
}

#[test]
fn restored_native_store_rejects_stale_guarded_terminal_publication() {
    let temp = TempDir::new().unwrap();
    let original = temp.path().join("original");
    let restored = temp.path().join("restored");
    let identity = Identity {
        building: [19; 16],
        flat: [27; 16],
    };
    let initial = Scope::initial(identity);
    let rotated = Scope {
        identity,
        epoch: number(2),
    };
    let old = FlatKey::generate().unwrap();
    let new = FlatKey::generate().unwrap();
    provision(&original, identity, &old).unwrap();
    let key = b"synthetic-task";
    assert_eq!(
        commit_once(
            &original,
            initial,
            &old,
            RequestId([2; 16]),
            &[Mutation::Put {
                key,
                value: b"dispatched",
            }]
        )
        .unwrap(),
        1
    );
    restore(
        RestoreSource {
            path: &original,
            scope: initial,
            generation: 1,
            key: &old,
        },
        RestoreTarget {
            path: &restored,
            epoch: rotated.epoch,
            key: &new,
        },
    )
    .unwrap();
    assert!(matches!(
        Flat::open_scoped(&restored, rotated, &old),
        Err(Error::Integrity)
    ));
    let read = Flat::open_scoped(&restored, rotated, &new).unwrap();
    let row = read.get(key).unwrap().unwrap();
    let revision = number(row.version());
    assert_eq!(row.value(), b"dispatched");
    read.abort();

    // Receipt/closure are synthetic in this fixture; SSDB row/version/CAS is real.
    let exact = DispatchIdentity {
        scope: TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.app").unwrap(),
            task: number(4),
        },
        attempt: number(2),
        dispatch_digest: [31; 32],
    };
    let current = CurrentDispatchRow {
        dispatch: exact.clone(),
        epoch: rotated.epoch,
        row_revision: revision,
        state: RecordedState::Dispatched,
    };
    let receipt = CommittedReceipt {
        dispatch: exact.clone(),
        row_revision: revision,
        epoch: rotated.epoch,
    };
    let closure = IndependentClosure {
        dispatch: exact.clone(),
    };
    let guard = guard_terminal_update(&exact, &current, Some(&receipt), Some(&closure)).unwrap();
    let (_, epoch, expected_version) = guard.condition();
    assert_eq!(epoch, rotated.epoch);

    // A newer writer wins after the planner's guarded read, before publication.
    assert_eq!(
        commit_once(
            &restored,
            rotated,
            &new,
            RequestId([3; 16]),
            &[Mutation::Put {
                key,
                value: b"replacement",
            }]
        )
        .unwrap(),
        2
    );
    assert!(matches!(
        commit_once(
            &restored,
            rotated,
            &new,
            RequestId([4; 16]),
            &[Mutation::CompareAndSet {
                key,
                expected_version: Some(expected_version.get()),
                value: b"terminal",
            }]
        ),
        Err(Error::Conflict)
    ));

    let check = Flat::open_scoped(&restored, rotated, &new).unwrap();
    assert_eq!(check.get(key).unwrap().unwrap().value(), b"replacement");
    assert_eq!(check.generation(), 2);
    check.abort();
    let untouched = Flat::open_scoped(&original, initial, &old).unwrap();
    assert_eq!(untouched.get(key).unwrap().unwrap().value(), b"dispatched");
    assert_eq!(untouched.generation(), 1);
}

#[test]
fn guarded_terminal_write_replays_only_its_receipt_after_native_reopen() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("flat");
    let identity = Identity {
        building: [41; 16],
        flat: [43; 16],
    };
    let scope = Scope::initial(identity);
    let key = FlatKey::generate().unwrap();
    provision(&path, identity, &key).unwrap();
    let row_key = b"task";
    assert_eq!(
        commit_once(
            &path,
            scope,
            &key,
            RequestId([11; 16]),
            &[Mutation::Put {
                key: row_key,
                value: b"dispatched",
            }]
        )
        .unwrap(),
        1
    );
    let initial = Flat::open_scoped(&path, scope, &key).unwrap();
    let version = number(initial.get(row_key).unwrap().unwrap().version());
    initial.abort();

    let exact = DispatchIdentity {
        scope: TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.app").unwrap(),
            task: number(4),
        },
        attempt: number(2),
        dispatch_digest: [17; 32],
    };
    let current = CurrentDispatchRow {
        dispatch: exact.clone(),
        epoch: scope.epoch,
        row_revision: version,
        state: RecordedState::Dispatched,
    };
    // This fixture supplies closure evidence; the real native store handles
    // atomic storage and idempotency, not the external effect itself.
    let receipt = CommittedReceipt {
        dispatch: exact.clone(),
        row_revision: version,
        epoch: scope.epoch,
    };
    let closure = IndependentClosure {
        dispatch: exact.clone(),
    };
    let terminal = guard_terminal_update(&exact, &current, Some(&receipt), Some(&closure)).unwrap();
    let (_, epoch, revision) = terminal.condition();
    assert_eq!(epoch, scope.epoch);
    let request = RequestId([12; 16]);
    let write = TerminalUpdateWrite {
        proposal: terminal,
        request_id: request.0,
    };
    let mutation = [Mutation::CompareAndSet {
        key: row_key,
        expected_version: Some(revision.get()),
        value: b"terminal",
    }];
    let committed = commit_once(&path, scope, &key, request, &mutation).unwrap();
    assert_eq!(committed, 2);
    assert_eq!(ssdb_storage::recover_scoped(&path, scope, &key).unwrap(), 2);
    let exact_replay = commit_once(&path, scope, &key, request, &mutation).unwrap();
    assert_eq!(exact_replay, committed);

    let altered = [Mutation::CompareAndSet {
        key: row_key,
        expected_version: Some(revision.get()),
        value: b"changed",
    }];
    assert!(matches!(
        commit_once(&path, scope, &key, request, &altered),
        Err(Error::RequestConflict)
    ));
    // The pinned native Flat contract binds commit_once to the exact
    // mutation, and this single-row CAS writes its committed generation
    // as the row revision. The enrolled wire API still lacks this proof.
    let native_receipt = TerminalUpdateReceipt {
        write: write.clone(),
        written_revision: number(exact_replay),
    };
    let observed = || {
        let reopened = Flat::open_scoped(&path, scope, &key).unwrap();
        let row = reopened.get(row_key).unwrap().unwrap();
        assert_eq!(row.value(), b"terminal");
        let observation = CurrentDispatchRow {
            dispatch: exact.clone(),
            epoch: scope.epoch,
            row_revision: number(row.version()),
            state: RecordedState::Terminal,
        };
        reopened.abort();
        observation
    };
    assert_eq!(
        confirm_terminal_update(&write, Some(&native_receipt), &observed(), [14; 16])
            .unwrap()
            .condition(),
        (&exact, scope.epoch, number(2))
    );
    assert_eq!(
        commit_once(
            &path,
            scope,
            &key,
            RequestId([13; 16]),
            &[Mutation::Put {
                key: row_key,
                value: b"terminal"
            }],
        )
        .unwrap(),
        3
    );
    assert_eq!(
        confirm_terminal_update(&write, Some(&native_receipt), &observed(), [15; 16]),
        Err(TerminalConfirmationError::RowChanged)
    );
}

#[test]
fn queued_fence_persists_without_dispatch_and_old_proposal_cannot_win_twice() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("queued-flat");
    let identity = Identity {
        building: [51; 16],
        flat: [53; 16],
    };
    let scope = Scope::initial(identity);
    let key = FlatKey::generate().unwrap();
    provision(&path, identity, &key).unwrap();
    let row_key = b"queued-task";
    // Lab-only row bytes: a queued marker followed by a one-byte attempt.
    let seed = [b'Q', 9];
    assert_eq!(
        commit_once(
            &path,
            scope,
            &key,
            RequestId([21; 16]),
            &[Mutation::Put {
                key: row_key,
                value: &seed,
            }]
        )
        .unwrap(),
        1
    );
    let task = TaskKey {
        tenant: TenantId::new("fixture.tenant").unwrap(),
        client: ClientId::new("fixture.app").unwrap(),
        task: number(5),
    };
    let read_row = || {
        let flat = Flat::open_scoped(&path, scope, &key).unwrap();
        let row = flat.get(row_key).unwrap().unwrap();
        let [b'Q', attempt] = row.value() else {
            panic!("row is no longer queued")
        };
        let snapshot = RecoveredRow {
            key: task.clone(),
            row_revision: number(row.version()),
            last_attempt: number(u64::from(*attempt)),
            state: RecordedState::Queued,
        };
        flat.abort();
        snapshot
    };
    let before = read_row();
    let plan = plan_scope(
        &task.tenant,
        &task.client,
        scope.epoch,
        scope.epoch,
        [before.clone()],
    )
    .unwrap();
    let proposal = plan.guard_queued_fence(scope.epoch, &read_row()).unwrap();
    let (exact, epoch, revision, old_attempt) = proposal.condition();
    assert_eq!(
        (exact, epoch, revision, old_attempt),
        (&task, scope.epoch, before.row_revision, number(9))
    );
    let next = [b'Q', u8::try_from(proposal.fence().get()).unwrap()];
    let writes = [Mutation::CompareAndSet {
        key: row_key,
        expected_version: Some(revision.get()),
        value: &next,
    }];
    let write = QueuedFenceWrite {
        proposal,
        request_id: [22; 16],
    };
    let native_id = RequestId(write.request_id);
    assert_eq!(
        commit_once(&path, scope, &key, native_id, &writes).unwrap(),
        2
    );
    assert_eq!(ssdb_storage::recover_scoped(&path, scope, &key).unwrap(), 2);
    assert_eq!(
        commit_once(&path, scope, &key, RequestId([22; 16]), &writes).unwrap(),
        2
    );
    assert!(matches!(
        commit_once(&path, scope, &key, RequestId([23; 16]), &writes),
        Err(Error::Conflict)
    ));
    let after = read_row();
    assert_eq!(after.state, RecordedState::Queued);
    assert_eq!(after.last_attempt, number(10));
    assert_eq!(
        plan.guard_queued_fence(scope.epoch, &after),
        Err(QueuedFenceError::RowChanged)
    );
    let committed = commit_once(&path, scope, &key, native_id, &writes).unwrap();
    let receipt = QueuedFenceReceipt {
        write: write.clone(),
        written_revision: number(committed),
    };
    assert_eq!(
        confirm_queued_fence(&write, Some(&receipt), scope.epoch, &after, [25; 16])
            .unwrap()
            .current_condition(),
        (&task, scope.epoch, number(2), number(10))
    );

    // A later write with identical payload still changes the exact row revision.
    assert_eq!(
        commit_once(
            &path,
            scope,
            &key,
            RequestId([24; 16]),
            &[Mutation::Put {
                key: row_key,
                value: &next,
            }]
        )
        .unwrap(),
        3
    );
    assert_eq!(
        commit_once(&path, scope, &key, native_id, &writes).unwrap(),
        2
    );
    assert_eq!(
        confirm_queued_fence(&write, Some(&receipt), scope.epoch, &read_row(), [26; 16]),
        Err(FenceConfirmationError::RowChanged)
    );

    // A byte-exact historical receipt surviving restore is not current proof.
    let restored = temp.path().join("fence-restored");
    let restored_key = FlatKey::generate().unwrap();
    let restored_scope = Scope {
        epoch: number(2),
        ..scope
    };
    restore(
        RestoreSource {
            path: &path,
            scope,
            generation: 3,
            key: &key,
        },
        RestoreTarget {
            path: &restored,
            epoch: restored_scope.epoch,
            key: &restored_key,
        },
    )
    .unwrap();
    assert_eq!(
        commit_once(&restored, restored_scope, &restored_key, native_id, &writes).unwrap(),
        2
    );
    let reopened = Flat::open_scoped(&restored, restored_scope, &restored_key).unwrap();
    let record = reopened.get(row_key).unwrap().unwrap();
    assert_eq!(record.value(), &next);
    let restored_row = RecoveredRow {
        row_revision: number(record.version()),
        ..after
    };
    reopened.abort();
    assert_eq!(
        confirm_queued_fence(
            &write,
            Some(&receipt),
            restored_scope.epoch,
            &restored_row,
            [27; 16]
        ),
        Err(FenceConfirmationError::EpochChanged)
    );
}

#[test]
fn actual_historical_backup_does_not_admit_post_checkpoint_task_again() {
    use recovery::RecoveryAction;
    use ssdb_storage::{BackupKey, export_backup, restore_backup};
    use std::io::Cursor;

    let temp = TempDir::new().unwrap();
    let original = temp.path().join("task-original");
    let restored = temp.path().join("task-restored");
    let identity = Identity {
        building: [57; 16],
        flat: [59; 16],
    };
    let old_scope = Scope::initial(identity);
    let new_scope = Scope {
        epoch: number(2),
        ..old_scope
    };
    let source_key = FlatKey::generate().unwrap();
    let target_key = FlatKey::generate().unwrap();
    let manifest_key = BackupKey::generate().unwrap();
    let row_key = b"durable-queued-task";
    let marker_key = b"inert-post-checkpoint-marker";
    let queued = [b'Q', 4];
    let finished = [b'T', 4];

    provision(&original, identity, &source_key).unwrap();
    let checkpoint_generation = commit_once(
        &original,
        old_scope,
        &source_key,
        RequestId([31; 16]),
        &[Mutation::Put {
            key: row_key,
            value: &queued,
        }],
    )
    .unwrap();
    let checkpoint = Flat::open_scoped(&original, old_scope, &source_key).unwrap();
    let queued_revision = number(checkpoint.get(row_key).unwrap().unwrap().version());
    checkpoint.abort();
    let mut backup = Vec::new();
    export_backup(
        RestoreSource {
            path: &original,
            scope: old_scope,
            generation: checkpoint_generation,
            key: &source_key,
        },
        &manifest_key,
        &mut backup,
    )
    .unwrap();

    let committed = commit_once(
        &original,
        old_scope,
        &source_key,
        RequestId([32; 16]),
        &[
            Mutation::CompareAndSet {
                key: row_key,
                expected_version: Some(queued_revision.get()),
                value: &finished,
            },
            Mutation::Put {
                key: marker_key,
                value: b"disposable metadata only",
            },
        ],
    )
    .unwrap();
    assert!(committed > checkpoint_generation);

    restore_backup(
        Cursor::new(&backup),
        old_scope,
        checkpoint_generation,
        &source_key,
        &manifest_key,
        RestoreTarget {
            path: &restored,
            epoch: new_scope.epoch,
            key: &target_key,
        },
    )
    .unwrap();

    let image = Flat::open_scoped(&restored, new_scope, &target_key).unwrap();
    assert_eq!(image.generation(), checkpoint_generation);
    assert!(image.get(marker_key).unwrap().is_none());
    let restored_record = image.get(row_key).unwrap().unwrap();
    assert_eq!(restored_record.value(), &queued);
    assert_eq!(restored_record.version(), queued_revision.get());
    let current = RecoveredRow {
        key: TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.app").unwrap(),
            task: number(19),
        },
        row_revision: number(restored_record.version()),
        last_attempt: number(4),
        state: RecordedState::Queued,
    };
    image.abort();
    let plan = plan_scope(
        &current.key.tenant,
        &current.key.client,
        old_scope.epoch,
        new_scope.epoch,
        [current.clone()],
    )
    .unwrap();
    assert_eq!(
        plan.rows()[&current.key].action,
        RecoveryAction::ReconcileUnknownOutcome
    );
    assert_eq!(
        plan.guard_queued_fence(new_scope.epoch, &current),
        Err(QueuedFenceError::UnsafeState)
    );

    // Never resubmit a request on the restored copy. Check the original
    // completion and the restored checkpoint independently and read-only.
    let original_image = Flat::open_scoped(&original, old_scope, &source_key).unwrap();
    assert_eq!(original_image.generation(), committed);
    assert_eq!(
        original_image.get(row_key).unwrap().unwrap().value(),
        &finished
    );
    assert!(original_image.get(marker_key).unwrap().is_some());
    original_image.abort();
    let unchanged = Flat::open_scoped(&restored, new_scope, &target_key).unwrap();
    assert_eq!(unchanged.generation(), checkpoint_generation);
    assert_eq!(unchanged.get(row_key).unwrap().unwrap().value(), &queued);
}

#[test]
fn competing_guarded_native_writes_commit_only_one_exact_receipt() {
    use std::sync::Barrier;

    let temp = TempDir::new().unwrap();
    let path = temp.path().join("competing");
    let identity = Identity {
        building: [61; 16],
        flat: [63; 16],
    };
    let scope = Scope::initial(identity);
    let key = FlatKey::generate().unwrap();
    provision(&path, identity, &key).unwrap();
    let row_key = b"competing-task";
    assert_eq!(
        commit_once(
            &path,
            scope,
            &key,
            RequestId([70; 16]),
            &[Mutation::Put {
                key: row_key,
                value: b"dispatched",
            }],
        )
        .unwrap(),
        1
    );

    let receipt_observation = Flat::open_scoped(&path, scope, &key).unwrap();
    let original_revision = number(receipt_observation.get(row_key).unwrap().unwrap().version());
    receipt_observation.abort();
    let dispatch = DispatchIdentity {
        scope: TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.app").unwrap(),
            task: number(8),
        },
        attempt: number(2),
        dispatch_digest: [73; 32],
    };
    let basis = CurrentDispatchRow {
        dispatch: dispatch.clone(),
        epoch: scope.epoch,
        row_revision: original_revision,
        state: RecordedState::Dispatched,
    };
    let intent_receipt = CommittedReceipt {
        dispatch: dispatch.clone(),
        row_revision: original_revision,
        epoch: scope.epoch,
    };
    let closure = IndependentClosure {
        dispatch: dispatch.clone(),
    };
    let proposal =
        guard_terminal_update(&dispatch, &basis, Some(&intent_receipt), Some(&closure)).unwrap();
    let (_, epoch, expected) = proposal.condition();
    assert_eq!(epoch, scope.epoch);

    let candidates = [
        (RequestId([71; 16]), b"terminal-a".as_slice()),
        (RequestId([72; 16]), b"terminal-b".as_slice()),
    ];
    let try_exact = |(request, value)| {
        commit_once(
            &path,
            scope,
            &key,
            request,
            &[Mutation::CompareAndSet {
                key: row_key,
                expected_version: Some(expected.get()),
                value,
            }],
        )
    };
    let gate = Barrier::new(2);
    let results = std::thread::scope(|threads| {
        let a = threads.spawn(|| {
            gate.wait();
            try_exact(candidates[0])
        });
        let b = threads.spawn(|| {
            gate.wait();
            try_exact(candidates[1])
        });
        [a.join().unwrap(), b.join().unwrap()]
    });

    // The contender can observe a held native lock or, if it arrives after
    // publication, the stale row revision. It cannot observe a second commit.
    assert_eq!(results.iter().filter(|r| matches!(r, Ok(2))).count(), 1);
    let winning_index = results.iter().position(|r| matches!(r, Ok(2))).unwrap();
    let losing_index = 1 - winning_index;
    assert!(
        matches!(results[losing_index], Err(Error::Busy | Error::Conflict)),
        "unexpected second writer outcome: {:?}",
        results[losing_index]
    );

    let winner = candidates[winning_index];
    let loser = candidates[losing_index];
    assert_eq!(ssdb_storage::recover_scoped(&path, scope, &key).unwrap(), 2);
    assert_eq!(try_exact(winner).unwrap(), 2);
    assert!(matches!(try_exact(loser), Err(Error::Conflict)));
    assert!(matches!(
        try_exact((winner.0, loser.1)),
        Err(Error::RequestConflict)
    ));

    let fresh = Flat::open_scoped(&path, scope, &key).unwrap();
    let row = fresh.get(row_key).unwrap().unwrap();
    assert_eq!(row.value(), winner.1);
    assert_eq!(fresh.generation(), 2);
    let observed = CurrentDispatchRow {
        dispatch: dispatch.clone(),
        epoch: scope.epoch,
        row_revision: number(row.version()),
        state: RecordedState::Terminal,
    };
    fresh.abort();

    let winning_write = TerminalUpdateWrite {
        proposal: proposal.clone(),
        request_id: winner.0.0,
    };
    let losing_write = TerminalUpdateWrite {
        proposal,
        request_id: loser.0.0,
    };
    let winning_receipt = TerminalUpdateReceipt {
        write: winning_write.clone(),
        written_revision: number(2),
    };
    assert_eq!(
        confirm_terminal_update(&winning_write, Some(&winning_receipt), &observed, [75; 16])
            .unwrap()
            .condition(),
        (&dispatch, scope.epoch, number(2))
    );
    assert_eq!(
        confirm_terminal_update(&losing_write, Some(&winning_receipt), &observed, [75; 16]),
        Err(TerminalConfirmationError::WrongWrite)
    );
}

#[test]
fn ordered_native_witness_binds_dispatch_before_terminal_publication() {
    use ssdb_storage::{
        AppendReceiptScope, Column, ColumnType, TableError, TableTransaction, Value,
    };

    let temp = TempDir::new().unwrap();
    let path = temp.path().join("witness");
    let identity = Identity {
        building: [81; 16],
        flat: [83; 16],
    };
    let scope = Scope::initial(identity);
    let key = FlatKey::generate().unwrap();
    let table = number(1);
    let sequence = number(1);
    let row_key = b"synthetic-dispatch-under-witness";
    provision(&path, identity, &key).unwrap();
    let open_witness = || TableTransaction::open(&path, scope, &key).unwrap();
    let mut schema = open_witness();
    schema
        .create_table(
            table,
            &[Column {
                kind: ColumnType::Bytes,
                nullable: false,
                unique: false,
            }],
        )
        .unwrap();
    assert_eq!(schema.commit().unwrap(), 1);
    assert_eq!(
        commit_once(
            &path,
            scope,
            &key,
            RequestId([85; 16]),
            &[Mutation::Put {
                key: row_key,
                value: b"dispatched",
            }],
        )
        .unwrap(),
        2
    );
    let owner_read = Flat::open_scoped(&path, scope, &key).unwrap();
    let row = owner_read.get(row_key).unwrap().unwrap();
    assert_eq!(row.value(), b"dispatched");
    let dispatch_version = number(row.version());
    owner_read.abort();

    let dispatch = DispatchIdentity {
        scope: TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.app").unwrap(),
            task: number(11),
        },
        attempt: number(2),
        dispatch_digest: [86; 32],
    };
    // Lab representation only. No new product format is defined by this test.
    let mut mark = [0u8; 64];
    mark[..32].copy_from_slice(&dispatch.dispatch_digest);
    mark[32..40].copy_from_slice(&dispatch.scope.task.get().to_be_bytes());
    mark[40..48].copy_from_slice(&dispatch.attempt.get().to_be_bytes());
    mark[48..56].copy_from_slice(&dispatch_version.get().to_be_bytes());
    mark[56..].copy_from_slice(&scope.epoch.get().to_be_bytes());

    let writer = AppendReceiptScope {
        principal: [87; 16],
        delegation: [88; 16],
    };
    let append = |caller, payload: &[u8], allowed| {
        open_witness().commit_scoped_append_once(
            RequestId([89; 16]),
            caller,
            table,
            sequence,
            &[Value::Bytes(payload)],
            || allowed,
        )
    };
    assert!(matches!(
        append(writer, &mark, false),
        Err(TableError::Storage(Error::PublicationDenied))
    ));
    assert!(open_witness().get(table, sequence).unwrap().is_none());
    let admitted = append(writer, &mark, true).unwrap();
    assert_eq!(admitted, 3);
    assert_eq!(append(writer, &mark, true).unwrap(), admitted);
    assert!(matches!(
        append(writer, &mark, false),
        Err(TableError::Storage(Error::PublicationDenied))
    ));
    assert!(matches!(
        append(
            AppendReceiptScope {
                delegation: [90; 16],
                ..writer
            },
            &mark,
            true
        ),
        Err(TableError::Storage(Error::RequestConflict))
    ));
    let mut other_dispatch = mark;
    other_dispatch[0] ^= 1;
    assert!(matches!(
        append(writer, &other_dispatch, true),
        Err(TableError::Storage(Error::RequestConflict))
    ));

    let mut witness = open_witness();
    assert!(witness.ordered_stream(table).unwrap());
    assert!(matches!(
        witness.put(
            table,
            sequence,
            Some(admitted),
            &[Value::Bytes(&other_dispatch)],
        ),
        Err(TableError::Storage(Error::Conflict))
    ));
    assert!(matches!(
        witness.remove(table, sequence, admitted),
        Err(TableError::Storage(Error::Conflict))
    ));
    let saved = witness.get(table, sequence).unwrap().unwrap();
    assert_eq!(saved.values, [Value::Bytes(&mark)]);
    assert_eq!(saved.version, admitted);
    drop(witness);

    let current = CurrentDispatchRow {
        dispatch: dispatch.clone(),
        epoch: scope.epoch,
        row_revision: dispatch_version,
        state: RecordedState::Dispatched,
    };
    let witness_evidence = CommittedReceipt {
        dispatch: dispatch.clone(),
        row_revision: dispatch_version,
        epoch: scope.epoch,
    };
    // Independent closure is supplied by the fixture. The ordered append is
    // not itself evidence that an outside effect completed.
    let closure = IndependentClosure {
        dispatch: dispatch.clone(),
    };
    let proposal =
        guard_terminal_update(&dispatch, &current, Some(&witness_evidence), Some(&closure))
            .unwrap();
    let (_, _, guarded_revision) = proposal.condition();
    let end = commit_once(
        &path,
        scope,
        &key,
        RequestId([91; 16]),
        &[Mutation::CompareAndSet {
            key: row_key,
            expected_version: Some(guarded_revision.get()),
            value: b"terminal",
        }],
    )
    .unwrap();
    assert_eq!(end, 4);
    let terminal = Flat::open_scoped(&path, scope, &key).unwrap();
    let saved = terminal.get(row_key).unwrap().unwrap();
    assert_eq!(saved.value(), b"terminal");
    let observed = CurrentDispatchRow {
        dispatch: dispatch.clone(),
        epoch: scope.epoch,
        row_revision: number(saved.version()),
        state: RecordedState::Terminal,
    };
    terminal.abort();
    let write = TerminalUpdateWrite {
        proposal,
        request_id: [91; 16],
    };
    let written = TerminalUpdateReceipt {
        write: write.clone(),
        written_revision: number(end),
    };
    assert_eq!(
        confirm_terminal_update(&write, Some(&written), &observed, [92; 16])
            .unwrap()
            .condition(),
        (&dispatch, scope.epoch, number(end))
    );
    assert_eq!(append(writer, &mark, true).unwrap(), admitted);
    assert_eq!(
        ssdb_storage::recover_scoped(&path, scope, &key).unwrap(),
        end
    );
}

#[test]
fn read_only_reopen_cannot_confirm_lost_terminal_acknowledgement() {
    use recovery::{ReceiptDecision, reconcile_dispatch};
    use ssdb_storage::FlatSnapshot;

    let temp = TempDir::new().unwrap();
    let path = temp.path().join("lost-terminal-ack");
    let identity = Identity {
        building: [101; 16],
        flat: [103; 16],
    };
    let scope = Scope::initial(identity);
    let key = FlatKey::generate().unwrap();
    let row_key = b"lab-terminal-metadata";
    provision(&path, identity, &key).unwrap();
    commit_once(
        &path,
        scope,
        &key,
        RequestId([104; 16]),
        &[Mutation::Put {
            key: row_key,
            value: b"D",
        }],
    )
    .unwrap();
    let dispatch = DispatchIdentity {
        scope: TaskKey {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new("fixture.app").unwrap(),
            task: number(13),
        },
        attempt: number(6),
        dispatch_digest: [105; 32],
    };
    let first = FlatSnapshot::open_scoped(&path, scope, &key).unwrap();
    let prior_revision = number(first.get(row_key).unwrap().unwrap().version());
    let before = CurrentDispatchRow {
        dispatch: dispatch.clone(),
        epoch: scope.epoch,
        row_revision: prior_revision,
        state: RecordedState::Dispatched,
    };
    // Synthetic independent evidence prepares the metadata write only.
    let original_receipt = CommittedReceipt {
        dispatch: dispatch.clone(),
        row_revision: prior_revision,
        epoch: scope.epoch,
    };
    let write = TerminalUpdateWrite {
        proposal: guard_terminal_update(
            &dispatch,
            &before,
            Some(&original_receipt),
            Some(&IndependentClosure {
                dispatch: dispatch.clone(),
            }),
        )
        .unwrap(),
        request_id: [106; 16],
    };
    drop(first);

    // Commit exactly once; the recovery phase receives no write generation or
    // receipt, and does not call any mutation or writer replay to get one.
    commit_once(
        &path,
        scope,
        &key,
        RequestId(write.request_id),
        &[Mutation::CompareAndSet {
            key: row_key,
            expected_version: Some(prior_revision.get()),
            value: b"T",
        }],
    )
    .unwrap();

    let reopened = FlatSnapshot::open_scoped(&path, scope, &key).unwrap();
    let saved = reopened.get(row_key).unwrap().unwrap();
    assert_eq!(saved.value(), b"T"); // marker only; no captured bytes were stored
    let current = CurrentDispatchRow {
        dispatch: dispatch.clone(),
        epoch: scope.epoch,
        row_revision: number(saved.version()),
        state: RecordedState::Terminal,
    };
    assert!(current.row_revision > prior_revision);
    assert_eq!(
        confirm_terminal_update(&write, None, &current, [107; 16]),
        Err(TerminalConfirmationError::MissingReceipt)
    );
    assert_eq!(
        reconcile_dispatch(&dispatch, scope.epoch, Some(&original_receipt), None),
        Ok(ReceiptDecision::AwaitIndependentClosure)
    );
}
