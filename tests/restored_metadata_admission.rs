//! Unmounted caller-side review model. No decoder, verifier, or producer is
//! supplied: production must authenticate both current observations and the
//! restored record's original binding independently. Tests alone mint inputs.

use mini_horizon_v2::contracts::AppResourceId;
use mini_horizon_v2::recovery::{RecoveredRow, RecoveryAction, TaskKey, plan_scope};
use std::num::{NonZeroU64, NonZeroU128};

#[derive(Clone, Debug, Eq, PartialEq)]
struct ExactBinding {
    ship: NonZeroU128, // stand-in for an authoritative, non-nil Ship ID
    task: TaskKey,     // includes exactly one tenant and app
    deployment_revision: NonZeroU64,
    resource: AppResourceId,
    resource_generation: NonZeroU64,
    attempt: NonZeroU64,
}

/// Represents separately verified, current *metadata inspection* authority
/// only, not a FileRead grant or authorization to publish native state.
#[derive(Clone)]
struct VerifiedCurrentView {
    binding: ExactBinding,
    storage_lineage: NonZeroU128,
    storage_epoch: NonZeroU64,
    authority_fence: NonZeroU64,
    observed_at: NonZeroU64,
    valid_before: NonZeroU64,
    observation_id: NonZeroU128,
}

/// Provenance must cover the original stored scope and exact row together.
/// A restored snapshot's signature/epoch alone cannot create this witness.
#[derive(Clone)]
struct VerifiedRestoredRecord {
    original_binding: ExactBinding,
    storage_lineage: NonZeroU128,
    original_epoch: NonZeroU64,
    read_epoch: NonZeroU64,
    row: RecoveredRow,
}

#[derive(Debug, Eq, PartialEq)]
enum AdmissionRefusal {
    MissingEvidence,
    ViewChanged,
    NotCurrent,
    ScopeMismatch,
    IneligibleCustody,
    Plan,
}

/// Local custody flag only, neither a result nor evidence of operation
/// closure, success, or nonexecution. Contains no archival data or grant.
#[derive(Debug, Eq, PartialEq)]
struct RetainedTerminalMetadata;

fn admit_metadata_only(
    before: Option<&VerifiedCurrentView>,
    restored: Option<&VerifiedRestoredRecord>,
    after: Option<&VerifiedCurrentView>,
    now: NonZeroU64,
) -> Result<RetainedTerminalMetadata, AdmissionRefusal> {
    let (Some(before), Some(restored), Some(after)) = (before, restored, after) else {
        return Err(AdmissionRefusal::MissingEvidence);
    };
    // 'before' and 'after' must come from different authenticated reads
    // bracketing the archive observation; numeric timestamps alone cannot
    // verify that they do. The production producer must enforce ordering.
    if before.observation_id == after.observation_id
        || before.binding != after.binding
        || before.storage_lineage != after.storage_lineage
        || before.storage_epoch != after.storage_epoch
        || before.authority_fence != after.authority_fence
    {
        return Err(AdmissionRefusal::ViewChanged);
    }
    if before.observed_at > after.observed_at
        || after.observed_at > now
        || now >= before.valid_before.min(after.valid_before)
        || restored.read_epoch != after.storage_epoch
        || restored.original_epoch >= after.storage_epoch
    {
        return Err(AdmissionRefusal::NotCurrent);
    }
    let exact = &after.binding;
    if restored.original_binding != *exact
        || restored.storage_lineage != after.storage_lineage
        || restored.row.key != exact.task
        || restored.row.last_attempt != exact.attempt
    {
        return Err(AdmissionRefusal::ScopeMismatch);
    }
    let plan = plan_scope(
        &exact.task.tenant,
        &exact.task.client,
        restored.original_epoch,
        after.storage_epoch,
        [restored.row.clone()],
    )
    .map_err(|_| AdmissionRefusal::Plan)?;
    match plan.rows().get(&exact.task).map(|row| row.action) {
        Some(RecoveryAction::RetainTerminal) => Ok(RetainedTerminalMetadata),
        _ => Err(AdmissionRefusal::IneligibleCustody),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mini_horizon_v2::contracts::{ClientId, TenantId};
    use mini_horizon_v2::recovery::RecordedState;

    fn n(value: u64) -> NonZeroU64 {
        NonZeroU64::new(value).unwrap()
    }

    fn id(value: u128) -> NonZeroU128 {
        NonZeroU128::new(value).unwrap()
    }

    fn fixture() -> (
        VerifiedCurrentView,
        VerifiedRestoredRecord,
        VerifiedCurrentView,
    ) {
        let binding = ExactBinding {
            ship: id(1),
            task: TaskKey {
                tenant: TenantId::new("fixture.tenant").unwrap(),
                client: ClientId::new("fixture.client").unwrap(),
                task: n(9),
            },
            deployment_revision: n(5),
            resource: AppResourceId::new("fixture.object").unwrap(),
            resource_generation: n(13),
            attempt: n(3),
        };
        let before = VerifiedCurrentView {
            binding: binding.clone(),
            storage_lineage: id(3),
            storage_epoch: n(4),
            authority_fence: n(12),
            observed_at: n(8),
            valid_before: n(14),
            observation_id: id(6),
        };
        let saved = VerifiedRestoredRecord {
            original_binding: binding.clone(),
            storage_lineage: before.storage_lineage,
            original_epoch: n(3),
            read_epoch: n(4),
            row: RecoveredRow {
                key: binding.task,
                row_revision: n(7),
                last_attempt: n(3),
                state: RecordedState::Terminal,
            },
        };
        let mut after = before.clone();
        after.observation_id = id(7);
        after.observed_at = n(10);
        (before, saved, after)
    }

    #[test]
    fn revalidated_terminal_retention_produces_only_a_zero_size_custody_flag() {
        let (before, saved, after) = fixture();
        let admitted = admit_metadata_only(Some(&before), Some(&saved), Some(&after), n(11));
        assert_eq!(admitted, Ok(RetainedTerminalMetadata));
        assert_eq!(std::mem::size_of::<RetainedTerminalMetadata>(), 0);
    }

    #[test]
    fn every_evidence_source_must_be_present() {
        let (before, saved, after) = fixture();
        for inputs in [
            (None, Some(&saved), Some(&after)),
            (Some(&before), None, Some(&after)),
            (Some(&before), Some(&saved), None),
        ] {
            assert_eq!(
                admit_metadata_only(inputs.0, inputs.1, inputs.2, n(11)),
                Err(AdmissionRefusal::MissingEvidence),
            );
        }
    }

    #[test]
    fn same_view_replay_and_advanced_current_fence_do_not_qualify() {
        let (before, saved, after) = fixture();
        assert_eq!(
            admit_metadata_only(Some(&before), Some(&saved), Some(&before), n(11)),
            Err(AdmissionRefusal::ViewChanged),
        );
        let mut changed = after.clone();
        changed.authority_fence = n(13);
        assert_eq!(
            admit_metadata_only(Some(&before), Some(&saved), Some(&changed), n(11)),
            Err(AdmissionRefusal::ViewChanged),
        );
        changed = after;
        changed.binding.deployment_revision = n(6);
        assert_eq!(
            admit_metadata_only(Some(&before), Some(&saved), Some(&changed), n(11)),
            Err(AdmissionRefusal::ViewChanged),
        );
    }

    #[test]
    fn stale_reads_expired_views_and_nonolder_images_are_refused() {
        let (before, saved, mut after) = fixture();
        for now in [n(9), n(14)] {
            assert_eq!(
                admit_metadata_only(Some(&before), Some(&saved), Some(&after), now),
                Err(AdmissionRefusal::NotCurrent),
            );
        }
        for (seen, origin) in [(3, 3), (4, 4), (4, 5)] {
            let mut changed = saved.clone();
            changed.read_epoch = n(seen);
            changed.original_epoch = n(origin);
            assert_eq!(
                admit_metadata_only(Some(&before), Some(&changed), Some(&after), n(11)),
                Err(AdmissionRefusal::NotCurrent),
            );
        }
        after.observed_at = n(7);
        assert_eq!(
            admit_metadata_only(Some(&before), Some(&saved), Some(&after), n(11)),
            Err(AdmissionRefusal::NotCurrent),
        );
    }

    #[test]
    fn foreign_ship_app_tenant_storage_and_stale_deployment_resource_attempt_refused() {
        type Change = fn(&mut VerifiedRestoredRecord);
        let (before, saved, after) = fixture();
        let changes: &[Change] = &[
            |saved| saved.original_binding.ship = id(2),
            |saved| saved.original_binding.task.client = ClientId::new("other.client").unwrap(),
            |saved| saved.original_binding.task.tenant = TenantId::new("other.tenant").unwrap(),
            |saved| saved.storage_lineage = id(4),
            |saved| saved.original_binding.deployment_revision = n(4),
            |saved| saved.original_binding.resource = AppResourceId::new("other.object").unwrap(),
            |saved| saved.original_binding.resource_generation = n(12),
            |saved| saved.original_binding.attempt = n(2),
            |saved| saved.row.key.task = n(2),
            |saved| saved.row.last_attempt = n(2),
        ];
        for change in changes {
            let mut changed = saved.clone();
            change(&mut changed);
            assert_eq!(
                admit_metadata_only(Some(&before), Some(&changed), Some(&after), n(11)),
                Err(AdmissionRefusal::ScopeMismatch),
            );
        }
    }

    #[test]
    fn uncertain_custody_is_neither_returned_nor_reexecuted() {
        let (before, saved, after) = fixture();
        for state in [
            RecordedState::Queued,
            RecordedState::Reserved,
            RecordedState::Dispatched,
        ] {
            let mut changed = saved.clone();
            changed.row.state = state;
            assert_eq!(
                admit_metadata_only(Some(&before), Some(&changed), Some(&after), n(11)),
                Err(AdmissionRefusal::IneligibleCustody),
            );
        }
    }
}
