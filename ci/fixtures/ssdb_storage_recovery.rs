//! Disposable file-backed fixture. Does not dial SSDB or run external work.
#[allow(dead_code)]
#[path = "v2_support/contracts.rs"]
mod contracts;
#[allow(dead_code)]
#[path = "v2_support/recovery.rs"]
mod recovery;

use contracts::{ClientId, TenantId};
use recovery::{
    CommittedReceipt, CurrentDispatchRow, DispatchIdentity, IndependentClosure, RecordedState,
    TaskKey, guard_terminal_update,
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
