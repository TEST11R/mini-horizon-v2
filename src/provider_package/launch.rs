//! Local pre-spawn boundary for a trusted embedding and its isolation backend.

use super::supervised_health::PackageContext;
use super::{PackageManifest, StageId, StagingError};
use crate::contracts::{InstallationId, NativeHostId, TenantId};
use std::fs::File;
use std::io;
use std::num::{NonZeroU64, NonZeroU128};
use std::time::Instant;

#[derive(Debug, Eq, PartialEq)]
pub struct LaunchScope<'a> {
    pub tenant: &'a TenantId,
    pub host: &'a NativeHostId,
    pub installation: &'a StageId,
    /// Absolute local handoff deadline supplied by the trusted embedding.
    pub deadline: Instant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchRefusal {
    Unavailable,
    Denied,
}

/// An authenticated decision also supplies the persistent identity bound to
/// the exact stage by the trusted embedding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchApproval {
    pub installation: InstallationId,
    pub revision: NonZeroU64,
}

/// The trusted embedding makes an explicit decision for the exact local
/// launch. The revision must change on any replacement or revocation.
pub trait LaunchAuthority {
    fn approve_launch(
        &self,
        scope: &LaunchScope<'_>,
        manifest: &PackageManifest,
    ) -> Result<LaunchApproval, LaunchRefusal>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchAuditFailure {
    Unavailable,
    Unconfirmed,
}

/// Commit a launch intent and return its durable identity. The record
/// describes the persistent installation and approval before a possible spawn.
/// A sink must report unconfirmed writes without granting a handoff.
pub trait LaunchAudit {
    fn record_intent(
        &self,
        scope: &LaunchScope<'_>,
        manifest: &PackageManifest,
        approval: &LaunchApproval,
    ) -> Result<NonZeroU128, LaunchAuditFailure>;
}

#[derive(Debug)]
pub enum LaunchError {
    Stage(StagingError),
    Authority(LaunchRefusal),
    AuthorityChanged,
    Audit(LaunchAuditFailure),
    Custody(io::Error),
    /// The backend was not called. An already acknowledged audit intent is
    /// retained for reconciliation; it is not a successful launch.
    Deadline {
        intent: Option<NonZeroU128>,
    },
}

fn check_deadline(scope: &LaunchScope<'_>, intent: Option<NonZeroU128>) -> Result<(), LaunchError> {
    if Instant::now() >= scope.deadline {
        Err(LaunchError::Deadline { intent })
    } else {
        Ok(())
    }
}

/// Verify current stage custody and authority, commit a launch intent, and
/// recheck before passing the image to the trusted local backend. The backend
/// must enforce the host and isolation policy and initiate any launch
/// synchronously. It receives the original deadline, which it must recheck
/// at spawn and honor during custody acquisition. No backend is supplied here. Delayed
/// callbacks cannot extend the deadline; they are not preempted here.
pub fn with_authorized_image<T>(
    package: &PackageContext<'_>,
    scope: &LaunchScope<'_>,
    authority: Option<&dyn LaunchAuthority>,
    audit: Option<&dyn LaunchAudit>,
    use_image: impl FnOnce(File, LaunchApproval, NonZeroU128, Instant) -> T,
) -> Result<T, LaunchError> {
    check_deadline(scope, None)?;
    let authority = authority.ok_or(LaunchError::Authority(LaunchRefusal::Unavailable))?;
    let audit = audit.ok_or(LaunchError::Audit(LaunchAuditFailure::Unavailable))?;
    let verified = package
        .quarantine
        .reverify(scope.installation, package.core, package.trust)
        .map_err(LaunchError::Stage)?;
    check_deadline(scope, None)?;
    let approval = authority
        .approve_launch(scope, verified.manifest())
        .map_err(LaunchError::Authority)?;
    check_deadline(scope, None)?;
    let image = verified.seal_artifact().map_err(LaunchError::Custody)?;
    check_deadline(scope, None)?;
    let intent = audit
        .record_intent(scope, verified.manifest(), &approval)
        .map_err(LaunchError::Audit)?;
    check_deadline(scope, Some(intent))?;
    let verified = package
        .quarantine
        .reverify(scope.installation, package.core, package.trust)
        .map_err(LaunchError::Stage)?;
    check_deadline(scope, Some(intent))?;
    let current = authority
        .approve_launch(scope, verified.manifest())
        .map_err(LaunchError::Authority)?;
    if approval != current {
        return Err(LaunchError::AuthorityChanged);
    }
    check_deadline(scope, Some(intent))?;
    Ok(use_image(image, current, intent, scope.deadline))
}
