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

fn check_deadline(
    scope: &LaunchScope<'_>,
    intent: Option<NonZeroU128>,
    now: Instant,
) -> Result<(), LaunchError> {
    if now >= scope.deadline {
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
    with_handoff_clock(package, scope, authority, audit, use_image, Instant::now)
}

fn with_handoff_clock<T>(
    package: &PackageContext<'_>,
    scope: &LaunchScope<'_>,
    authority: Option<&dyn LaunchAuthority>,
    audit: Option<&dyn LaunchAudit>,
    use_image: impl FnOnce(File, LaunchApproval, NonZeroU128, Instant) -> T,
    now: impl Fn() -> Instant,
) -> Result<T, LaunchError> {
    check_deadline(scope, None, now())?;
    let authority = authority.ok_or(LaunchError::Authority(LaunchRefusal::Unavailable))?;
    let audit = audit.ok_or(LaunchError::Audit(LaunchAuditFailure::Unavailable))?;
    let verified = package
        .quarantine
        .reverify(scope.installation, package.core, package.trust)
        .map_err(LaunchError::Stage)?;
    check_deadline(scope, None, now())?;
    let approval = authority
        .approve_launch(scope, verified.manifest())
        .map_err(LaunchError::Authority)?;
    check_deadline(scope, None, now())?;
    let image = verified.seal_artifact().map_err(LaunchError::Custody)?;
    check_deadline(scope, None, now())?;
    let intent = audit
        .record_intent(scope, verified.manifest(), &approval)
        .map_err(LaunchError::Audit)?;
    check_deadline(scope, Some(intent), now())?;
    let verified = package
        .quarantine
        .reverify(scope.installation, package.core, package.trust)
        .map_err(LaunchError::Stage)?;
    check_deadline(scope, Some(intent), now())?;
    let current = authority
        .approve_launch(scope, verified.manifest())
        .map_err(LaunchError::Authority)?;
    if approval != current {
        return Err(LaunchError::AuthorityChanged);
    }
    check_deadline(scope, Some(intent), now())?;
    Ok(use_image(image, current, intent, scope.deadline))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{
        CapabilityId, OperationId, PackageId, ProviderId, PublisherId, PublisherKeyId,
        SupportedVersions, Version,
    };
    use crate::provider_package::{PublisherTrust, Quarantine, verify};
    use ed25519_dalek::{Signer, SigningKey};
    use sha2::{Digest, Sha256};
    use std::cell::Cell;
    use std::num::{NonZeroU32, NonZeroUsize};
    use std::time::Duration;

    struct Trust([u8; 32]);
    impl PublisherTrust for Trust {
        fn public_key(&self, _: &PackageManifest) -> Option<[u8; 32]> {
            Some(self.0)
        }
    }

    struct Authority<'a> {
        calls: Cell<u32>,
        delay_on: u32,
        clock: &'a Cell<Instant>,
    }
    impl LaunchAuthority for Authority<'_> {
        fn approve_launch(
            &self,
            scope: &LaunchScope<'_>,
            _: &PackageManifest,
        ) -> Result<LaunchApproval, LaunchRefusal> {
            let n = self.calls.get() + 1;
            self.calls.set(n);
            if n == self.delay_on {
                self.clock.set(scope.deadline);
            }
            Ok(LaunchApproval {
                installation: InstallationId::new("fixture.installation").unwrap(),
                revision: NonZeroU64::MIN,
            })
        }
    }

    struct Audit<'a> {
        called: Cell<bool>,
        delayed: bool,
        clock: &'a Cell<Instant>,
    }
    impl LaunchAudit for Audit<'_> {
        fn record_intent(
            &self,
            scope: &LaunchScope<'_>,
            _: &PackageManifest,
            _: &LaunchApproval,
        ) -> Result<NonZeroU128, LaunchAuditFailure> {
            self.called.set(true);
            if self.delayed {
                self.clock.set(scope.deadline);
            }
            Ok(NonZeroU128::MIN)
        }
    }

    #[test]
    fn expired_launch_keeps_acknowledged_intent_without_handing_off_image() {
        let core = Version {
            major: NonZeroU32::MIN,
            minor: 0,
            patch: 0,
        };
        let signing = SigningKey::from_bytes(&[7; 32]);
        let trust = Trust(signing.verifying_key().to_bytes());
        let artifact = b"inert handoff fixture";
        let manifest = PackageManifest {
            format: 1,
            package: PackageId::new("fixture.package").unwrap(),
            publisher: PublisherId::new("fixture.publisher").unwrap(),
            key: PublisherKeyId::new("fixture.key").unwrap(),
            package_version: core,
            provider: ProviderId::new("fixture.provider").unwrap(),
            capability: CapabilityId::new("fixture.capability").unwrap(),
            operations: [OperationId::new("read").unwrap()].into(),
            core_compatibility: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
            artifact_bytes: artifact.len().try_into().unwrap(),
            sha256: Sha256::digest(artifact).into(),
        };
        let signature = signing.sign(&manifest.signing_bytes().unwrap()).to_bytes();
        let mut quarantine = Quarantine::new(NonZeroUsize::new(1024).unwrap(), NonZeroUsize::MIN);
        let stage = quarantine
            .stage(verify(manifest, &signature, artifact, core, &trust).unwrap())
            .unwrap();
        let tenant = TenantId::new("fixture.tenant").unwrap();
        let host = NativeHostId::new("fixture.host").unwrap();
        let package = PackageContext {
            quarantine: &quarantine,
            core,
            trust: &trust,
        };

        // Only the private helper accepts a test clock. Production always
        // uses Instant::now, not time supplied by a provider or application.
        let started = Instant::now();
        let deadline = started + Duration::from_secs(1);
        for (initial, delay_on, delayed, calls, expected) in [
            (deadline, 0, false, 0, None),
            (started, 1, false, 1, None),
            (started, 0, true, 1, Some(NonZeroU128::MIN)),
            (started, 2, false, 2, Some(NonZeroU128::MIN)),
        ] {
            let clock = Cell::new(initial);
            let authority = Authority {
                calls: Cell::new(0),
                delay_on,
                clock: &clock,
            };
            let audit = Audit {
                called: Cell::new(false),
                delayed,
                clock: &clock,
            };
            let scope = LaunchScope {
                tenant: &tenant,
                host: &host,
                installation: &stage,
                deadline,
            };
            let result = with_handoff_clock(
                &package,
                &scope,
                Some(&authority),
                Some(&audit),
                |_, _, _, _| panic!("expired handoff reached the backend"),
                || clock.get(),
            );
            assert!(matches!(result, Err(LaunchError::Deadline { intent }) if intent == expected));
            assert_eq!(authority.calls.get(), calls);
            assert_eq!(audit.called.get(), expected.is_some());
        }
    }
}
