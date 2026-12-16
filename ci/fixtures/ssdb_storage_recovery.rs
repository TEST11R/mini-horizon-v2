//! Disposable file-backed fixture. Does not dial SSDB or run external work.
#[allow(dead_code)]
#[path = "v2_support/contracts.rs"]
mod contracts;
#[allow(dead_code)]
#[path = "v2_support/recovery.rs"]
mod recovery;

use contracts::{ClientId, TenantId};
use recovery::{
    CommittedReceipt, CurrentDispatchRow, DispatchIdentity, IndependentClosure, QueuedFenceError,
    RecordedState, RecoveredRow, TaskKey, guard_terminal_update, plan_scope,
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
    let mutation = [Mutation::CompareAndSet {
        key: row_key,
        expected_version: Some(revision.get()),
        value: b"terminal",
    }];
    assert_eq!(
        commit_once(&path, scope, &key, request, &mutation).unwrap(),
        2
    );
    assert_eq!(ssdb_storage::recover_scoped(&path, scope, &key).unwrap(), 2);
    assert_eq!(
        commit_once(&path, scope, &key, request, &mutation).unwrap(),
        2
    );

    let altered = [Mutation::CompareAndSet {
        key: row_key,
        expected_version: Some(revision.get()),
        value: b"changed",
    }];
    assert!(matches!(
        commit_once(&path, scope, &key, request, &altered),
        Err(Error::RequestConflict)
    ));
    let reopened = Flat::open_scoped(&path, scope, &key).unwrap();
    assert_eq!(reopened.generation(), 2);
    assert_eq!(reopened.get(row_key).unwrap().unwrap().value(), b"terminal");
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
    assert_eq!(
        commit_once(&path, scope, &key, RequestId([22; 16]), &writes).unwrap(),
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
}
