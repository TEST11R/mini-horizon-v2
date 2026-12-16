//! Recovery planning only. A plan is not durable state or execution authority.
//! An eventual canonical SSDB adapter must compare-and-commit each change
//! under its native receipt rules and revalidate destination authority.

use crate::contracts::{ClientId, TenantId};
use std::collections::{BTreeMap, btree_map::Entry};
use std::num::NonZeroU64;

const MAX_ROWS: usize = 1024;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct TaskKey {
    pub tenant: TenantId,
    pub client: ClientId,
    pub task: NonZeroU64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordedState {
    Queued,
    Reserved,
    Dispatched,
    Terminal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoveredRow {
    pub key: TaskKey,
    pub row_revision: NonZeroU64,
    pub last_attempt: NonZeroU64,
    pub state: RecordedState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryAction {
    /// Keep terminal custody; recovery does not authorize result disclosure.
    RetainTerminal,
    /// Persisted queued work must not have dispatched. Fence the old
    /// generation before reconsidering it under fresh authorization.
    FenceBeforeRequeue { next_attempt: NonZeroU64 },
    /// Dispatch may have caused an effect. Reconcile through exact receipt and
    /// destination evidence. Do not rerun from timeout, restore or crash alone.
    ReconcileUnknownOutcome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlannedRow {
    pub recovered_revision: NonZeroU64,
    pub recovered_epoch: NonZeroU64,
    pub current_epoch: NonZeroU64,
    pub action: RecoveryAction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryError {
    EpochRegressed,
    DuplicateRow,
    ScopeMismatch,
    LimitReached,
    AttemptExhausted,
}

pub fn plan_scope(
    tenant: &TenantId,
    client: &ClientId,
    recovered_epoch: NonZeroU64,
    current_epoch: NonZeroU64,
    rows: impl IntoIterator<Item = RecoveredRow>,
) -> Result<BTreeMap<TaskKey, PlannedRow>, RecoveryError> {
    if current_epoch < recovered_epoch {
        return Err(RecoveryError::EpochRegressed);
    }
    let mut plan = BTreeMap::new();
    for row in rows {
        if plan.len() >= MAX_ROWS {
            return Err(RecoveryError::LimitReached);
        }
        if &row.key.tenant != tenant || &row.key.client != client {
            return Err(RecoveryError::ScopeMismatch);
        }
        let action = match row.state {
            RecordedState::Terminal => RecoveryAction::RetainTerminal,
            RecordedState::Reserved | RecordedState::Dispatched => {
                RecoveryAction::ReconcileUnknownOutcome
            }
            RecordedState::Queued => {
                let next_attempt = row
                    .last_attempt
                    .get()
                    .checked_add(1)
                    .and_then(NonZeroU64::new)
                    .ok_or(RecoveryError::AttemptExhausted)?;
                RecoveryAction::FenceBeforeRequeue { next_attempt }
            }
        };
        match plan.entry(row.key) {
            Entry::Occupied(_) => return Err(RecoveryError::DuplicateRow),
            Entry::Vacant(slot) => {
                slot.insert(PlannedRow {
                    recovered_revision: row.row_revision,
                    recovered_epoch,
                    current_epoch,
                    action,
                });
            }
        }
    }
    Ok(plan)
}
