//! Local pre-spawn boundary for a trusted embedding and its isolation backend.

use super::supervised_health::PackageContext;
use super::{PackageManifest, StageId, StagingError};
use crate::contracts::{NativeHostId, TenantId};
use std::fs::File;
use std::io;
use std::num::NonZeroU64;

#[derive(Debug, Eq, PartialEq)]
pub struct LaunchScope<'a> {
    pub tenant: &'a TenantId,
    pub host: &'a NativeHostId,
    pub installation: &'a StageId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchRefusal {
    Unavailable,
    Denied,
}

/// The trusted embedding makes an explicit decision for the exact local
/// launch. The revision must change on any replacement or revocation.
pub trait LaunchAuthority {
    fn launch_revision(
        &self,
        scope: &LaunchScope<'_>,
        manifest: &PackageManifest,
    ) -> Result<NonZeroU64, LaunchRefusal>;
}

#[derive(Debug)]
pub enum LaunchError {
    Stage(StagingError),
    Authority(LaunchRefusal),
    AuthorityChanged,
    Custody(io::Error),
}

/// Verify current stage custody, check authority on both sides of sealing,
/// and pass the image directly to the trusted local backend. The backend
/// must enforce the host and isolation policy and initiate any launch
/// synchronously. This function has no default backend or authority.
pub fn with_authorized_image<T>(
    package: &PackageContext<'_>,
    scope: &LaunchScope<'_>,
    authority: Option<&dyn LaunchAuthority>,
    use_image: impl FnOnce(File, NonZeroU64) -> T,
) -> Result<T, LaunchError> {
    let authority = authority.ok_or(LaunchError::Authority(LaunchRefusal::Unavailable))?;
    let verified = package
        .quarantine
        .reverify(scope.installation, package.core, package.trust)
        .map_err(LaunchError::Stage)?;
    let revision = authority
        .launch_revision(scope, verified.manifest())
        .map_err(LaunchError::Authority)?;
    let image = verified.seal_artifact().map_err(LaunchError::Custody)?;
    let verified = package
        .quarantine
        .reverify(scope.installation, package.core, package.trust)
        .map_err(LaunchError::Stage)?;
    let current = authority
        .launch_revision(scope, verified.manifest())
        .map_err(LaunchError::Authority)?;
    if revision != current {
        return Err(LaunchError::AuthorityChanged);
    }
    Ok(use_image(image, current))
}
