use mini_horizon_v2::contracts::{ClientId, TenantId};
use mini_horizon_v2::recovery::{
    RecordedState, RecoveredRow, RecoveryAction, RecoveryError, TaskKey, plan_scope,
};
use std::num::NonZeroU64;

fn n(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).unwrap()
}
fn sample(task: u64, state: RecordedState) -> RecoveredRow {
    RecoveredRow {
        key: TaskKey {
            tenant: TenantId::new("tenant.a").unwrap(),
            client: ClientId::new("app.a").unwrap(),
            task: n(task),
        },
        row_revision: n(3),
        last_attempt: n(9),
        state,
    }
}

#[test]
fn restore_plan_fences_reservations_and_never_retries_unknown_effects() {
    let queued = sample(1, RecordedState::Queued);
    let reserved = sample(2, RecordedState::Reserved);
    let sent = sample(3, RecordedState::Dispatched);
    let finished = sample(4, RecordedState::Terminal);
    let tenant = &queued.key.tenant;
    let client = &queued.key.client;
    let plan = plan_scope(
        tenant,
        client,
        n(2),
        n(3),
        [
            sent.clone(),
            finished.clone(),
            reserved.clone(),
            queued.clone(),
        ],
    )
    .unwrap();
    assert_eq!(
        plan.keys().map(|key| key.task.get()).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert_eq!(
        plan[&queued.key].action,
        RecoveryAction::FenceBeforeRequeue {
            next_attempt: n(10)
        }
    );
    assert_eq!(
        plan[&reserved.key].action,
        RecoveryAction::ReconcileUnknownOutcome
    );
    assert_eq!(
        plan[&sent.key].action,
        RecoveryAction::ReconcileUnknownOutcome
    );
    assert_eq!(plan[&finished.key].action, RecoveryAction::RetainTerminal);
    assert_eq!(plan[&finished.key].recovered_revision, n(3));
    assert_eq!(plan[&finished.key].recovered_epoch, n(2));
    assert_eq!(plan[&finished.key].current_epoch, n(3));
}

#[test]
fn mixed_scope_duplicates_epoch_rollback_and_attempt_overflow_fail_closed() {
    let row = sample(1, RecordedState::Reserved);
    let tenant = &row.key.tenant;
    let client = &row.key.client;
    assert_eq!(
        plan_scope(tenant, client, n(9), n(8), [row.clone()]),
        Err(RecoveryError::EpochRegressed)
    );
    assert_eq!(
        plan_scope(tenant, client, n(1), n(1), [row.clone(), row.clone()]),
        Err(RecoveryError::DuplicateRow)
    );
    let mut foreign = sample(2, RecordedState::Queued);
    foreign.key.client = ClientId::new("app.b").unwrap();
    assert_eq!(
        plan_scope(tenant, client, n(1), n(1), [row.clone(), foreign]),
        Err(RecoveryError::ScopeMismatch)
    );
    let mut foreign_tenant = sample(2, RecordedState::Queued);
    foreign_tenant.key.tenant = TenantId::new("tenant.b").unwrap();
    assert_eq!(
        plan_scope(tenant, client, n(1), n(1), [row.clone(), foreign_tenant]),
        Err(RecoveryError::ScopeMismatch)
    );
    let mut exhausted = sample(3, RecordedState::Queued);
    exhausted.last_attempt = n(u64::MAX);
    assert_eq!(
        plan_scope(tenant, client, n(1), n(1), [exhausted]),
        Err(RecoveryError::AttemptExhausted)
    );
    assert_eq!(
        plan_scope(
            tenant,
            client,
            n(1),
            n(1),
            (1..=1025).map(|i| sample(i, RecordedState::Queued))
        ),
        Err(RecoveryError::LimitReached)
    );
}

#[test]
fn receipt_and_independent_closure_are_required_for_exact_dispatch() {
    use mini_horizon_v2::recovery::{
        CommittedReceipt, DispatchIdentity, EvidenceMismatch, IndependentClosure, ReceiptDecision,
        reconcile_dispatch,
    };
    let exact = DispatchIdentity {
        scope: sample(1, RecordedState::Dispatched).key,
        attempt: n(2),
        dispatch_digest: [17; 32],
    };
    let receipt = CommittedReceipt {
        dispatch: exact.clone(),
        row_revision: n(4),
        epoch: n(6),
    };
    let closure = IndependentClosure {
        dispatch: exact.clone(),
    };
    assert_eq!(
        reconcile_dispatch(&exact, n(6), None, None),
        Ok(ReceiptDecision::AwaitReceiptAndClosure)
    );
    assert_eq!(
        reconcile_dispatch(&exact, n(6), Some(&receipt), None),
        Ok(ReceiptDecision::AwaitIndependentClosure)
    );
    assert_eq!(
        reconcile_dispatch(&exact, n(6), None, Some(&closure)),
        Ok(ReceiptDecision::AwaitCommittedReceipt)
    );
    assert_eq!(
        reconcile_dispatch(&exact, n(6), Some(&receipt), Some(&closure)),
        Ok(ReceiptDecision::TerminalMetadataOnly {
            epoch: n(6),
            expected_revision: n(4)
        })
    );
    assert_eq!(
        reconcile_dispatch(&exact, n(7), Some(&receipt), Some(&closure)),
        Err(EvidenceMismatch::Epoch)
    );
    let mut stale = closure.clone();
    stale.dispatch.attempt = n(1);
    assert_eq!(
        reconcile_dispatch(&exact, n(6), Some(&receipt), Some(&stale)),
        Err(EvidenceMismatch::Dispatch)
    );
    stale.dispatch = exact.clone();
    stale.dispatch.dispatch_digest[0] ^= 1;
    assert_eq!(
        reconcile_dispatch(&exact, n(6), None, Some(&stale)),
        Err(EvidenceMismatch::Dispatch)
    );
    let mut wrong = receipt.clone();
    wrong.dispatch.scope.client = ClientId::new("app.b").unwrap();
    assert_eq!(
        reconcile_dispatch(&exact, n(6), Some(&wrong), Some(&closure)),
        Err(EvidenceMismatch::Dispatch)
    );
}

#[test]
fn exact_evidence_cannot_overwrite_a_changed_current_row() {
    use mini_horizon_v2::recovery::{
        CommittedReceipt, CurrentDispatchRow, DispatchIdentity, IndependentClosure,
        TerminalGuardError, guard_terminal_update,
    };
    let exact = DispatchIdentity {
        scope: sample(1, RecordedState::Dispatched).key,
        attempt: n(4),
        dispatch_digest: [23; 32],
    };
    let mut current = CurrentDispatchRow {
        dispatch: exact.clone(),
        epoch: n(3),
        row_revision: n(7),
        state: RecordedState::Dispatched,
    };
    let receipt = CommittedReceipt {
        dispatch: exact.clone(),
        row_revision: n(7),
        epoch: n(3),
    };
    let closure = IndependentClosure {
        dispatch: exact.clone(),
    };
    assert_eq!(
        guard_terminal_update(&exact, &current, Some(&receipt), None),
        Err(TerminalGuardError::MissingEvidence)
    );
    assert_eq!(
        guard_terminal_update(&exact, &current, Some(&receipt), Some(&closure))
            .unwrap()
            .condition(),
        (&exact, n(3), n(7))
    );
    current.row_revision = n(8);
    assert_eq!(
        guard_terminal_update(&exact, &current, Some(&receipt), Some(&closure)),
        Err(TerminalGuardError::RowChanged)
    );
    current.state = RecordedState::Terminal;
    assert_eq!(
        guard_terminal_update(&exact, &current, Some(&receipt), Some(&closure)),
        Err(TerminalGuardError::RetiredAttempt)
    );
    current.state = RecordedState::Dispatched;
    current.dispatch.attempt = n(5);
    assert_eq!(
        guard_terminal_update(&exact, &current, Some(&receipt), Some(&closure)),
        Err(TerminalGuardError::RetiredAttempt)
    );
}
