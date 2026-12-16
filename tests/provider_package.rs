use ed25519_dalek::{Signer, SigningKey};
use mini_horizon_v2::contracts::{
    CapabilityId, OperationId, PackageId, ProviderId, PublisherId, PublisherKeyId,
    SupportedVersions, Version,
};
use mini_horizon_v2::provider_package::{PackageError, PackageManifest, PublisherTrust, verify};
use sha2::{Digest, Sha256};
use std::num::NonZeroU32;

const ARTIFACT: &[u8] = b"not an executable; cryptographic test fixture";

struct Trust {
    publisher: PublisherId,
    key_id: PublisherKeyId,
    package: PackageId,
    public: [u8; 32],
    revoked: bool,
}
impl PublisherTrust for Trust {
    fn public_key(&self, manifest: &PackageManifest) -> Option<[u8; 32]> {
        (!self.revoked
            && manifest.publisher == self.publisher
            && manifest.key == self.key_id
            && manifest.package == self.package)
            .then_some(self.public)
    }
}

fn v(minor: u32) -> Version {
    Version {
        major: NonZeroU32::MIN,
        minor,
        patch: 0,
    }
}

fn fixture() -> (SigningKey, Trust, PackageManifest) {
    // Fixed, public test vector, not a production signing key.
    let signing = SigningKey::from_bytes(&[7; 32]);
    let manifest = PackageManifest {
        format: 1,
        package: PackageId::new("fixture.package").unwrap(),
        publisher: PublisherId::new("fixture.publisher").unwrap(),
        key: PublisherKeyId::new("fixture.key").unwrap(),
        package_version: v(0),
        provider: ProviderId::new("fixture.provider").unwrap(),
        capability: CapabilityId::new("fixture.arithmetic").unwrap(),
        operations: [OperationId::new("read").unwrap()].into(),
        core_compatibility: SupportedVersions::new(NonZeroU32::MIN, 0, 1).unwrap(),
        artifact_bytes: ARTIFACT.len().try_into().unwrap(),
        sha256: Sha256::digest(ARTIFACT).into(),
    };
    let trust = Trust {
        publisher: manifest.publisher.clone(),
        key_id: manifest.key.clone(),
        package: manifest.package.clone(),
        public: signing.verifying_key().to_bytes(),
        revoked: false,
    };
    (signing, trust, manifest)
}

#[test]
fn verifies_the_exact_inert_artifact_and_manifest() {
    let (key, trust, manifest) = fixture();
    let signature = key.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    let admitted = verify(manifest.clone(), &signature, ARTIFACT, v(0), &trust).unwrap();
    assert_eq!(admitted.manifest(), &manifest);
    assert_eq!(admitted.artifact(), ARTIFACT);
}

#[test]
fn tampered_manifest_or_bytes_fails_closed() {
    let (key, trust, manifest) = fixture();
    let signature = key.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    let mut altered = manifest.clone();
    altered
        .operations
        .insert(OperationId::new("write").unwrap());
    assert!(matches!(
        verify(altered, &signature, ARTIFACT, v(0), &trust),
        Err(PackageError::InvalidSignature)
    ));
    let mut artifact = ARTIFACT.to_vec();
    artifact[0] ^= 1;
    assert!(matches!(
        verify(manifest, &signature, &artifact, v(0), &trust),
        Err(PackageError::InvalidArtifact)
    ));
}

#[test]
fn revoked_unknown_malformed_and_incompatible_packages_are_denied() {
    let (key, mut trust, manifest) = fixture();
    let signature = key.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    assert!(matches!(
        verify(manifest.clone(), &signature, ARTIFACT, v(2), &trust),
        Err(PackageError::IncompatibleCore)
    ));
    let mut foreign = manifest.clone();
    foreign.key = PublisherKeyId::new("foreign.key").unwrap();
    assert!(matches!(
        verify(foreign, &signature, ARTIFACT, v(0), &trust),
        Err(PackageError::UntrustedPublisher)
    ));
    trust.revoked = true;
    assert!(matches!(
        verify(manifest.clone(), &signature, ARTIFACT, v(0), &trust),
        Err(PackageError::UntrustedPublisher)
    ));
    let mut malformed = manifest;
    malformed.format = 2;
    assert!(matches!(
        verify(malformed, &signature, ARTIFACT, v(0), &trust),
        Err(PackageError::InvalidManifest)
    ));
}

#[test]
fn quarantine_is_bounded_immutable_and_checks_current_trust() {
    use mini_horizon_v2::provider_package::{Quarantine, StagingError};
    use std::num::NonZeroUsize;

    let (key, mut trust, manifest) = fixture();
    let mut bin = Quarantine::new(
        NonZeroUsize::new(ARTIFACT.len()).unwrap(),
        NonZeroUsize::new(1).unwrap(),
    );
    let admit = |m: PackageManifest, t: &Trust| {
        let signed = key.sign(&m.signing_bytes().unwrap()).to_bytes();
        verify(m, &signed, ARTIFACT, v(0), t).unwrap()
    };
    let id = bin.stage(admit(manifest.clone(), &trust)).unwrap();
    assert_eq!(bin.stage(admit(manifest.clone(), &trust)), Ok(id.clone()));

    let mut replacement = manifest.clone();
    replacement
        .operations
        .insert(OperationId::new("changed").unwrap());
    assert_eq!(
        bin.stage(admit(replacement, &trust)),
        Err(StagingError::Conflict)
    );
    let mut next = manifest.clone();
    next.package_version = v(1);
    assert_eq!(
        bin.stage(admit(next.clone(), &trust)),
        Err(StagingError::Full)
    );

    assert_eq!(
        bin.reverify(&id, v(0), &trust).unwrap().artifact(),
        ARTIFACT
    );
    trust.revoked = true;
    assert!(matches!(
        bin.reverify(&id, v(0), &trust),
        Err(StagingError::Verification(PackageError::UntrustedPublisher))
    ));
    bin.remove(&id).unwrap();
    assert!(matches!(
        bin.reverify(&id, v(0), &trust),
        Err(StagingError::Missing)
    ));

    trust.revoked = false;
    assert!(bin.stage(admit(next, &trust)).is_ok());
}

#[test]
fn quarantine_restage_and_separate_quarantine_never_share_stage_handles() {
    use mini_horizon_v2::provider_package::{Quarantine, StagingError};
    use std::num::NonZeroUsize;

    let (signing, trust, manifest) = fixture();
    let signature = signing.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    let admit = || verify(manifest.clone(), &signature, ARTIFACT, v(0), &trust).unwrap();
    let quarantine = || {
        Quarantine::new(
            NonZeroUsize::new(ARTIFACT.len()).unwrap(),
            NonZeroUsize::MIN,
        )
    };
    let mut first = quarantine();
    let mut other = quarantine();

    let old = first.stage(admit()).unwrap();
    let foreign = other.stage(admit()).unwrap();
    assert_ne!(old, foreign);
    assert!(matches!(
        first.reverify(&foreign, v(0), &trust),
        Err(StagingError::Stale)
    ));
    assert_eq!(first.remove(&foreign), Err(StagingError::Stale));

    assert_eq!(first.remove(&old), Ok(()));
    let replaced = first.stage(admit()).unwrap();
    assert_ne!(old, replaced);
    assert_eq!(first.stage(admit()), Ok(replaced.clone()));
    assert!(matches!(
        first.reverify(&old, v(0), &trust),
        Err(StagingError::Stale)
    ));
    assert_eq!(first.remove(&old), Err(StagingError::Stale));
    assert_eq!(
        first.reverify(&replaced, v(0), &trust).unwrap().artifact(),
        ARTIFACT
    );
    assert_eq!(
        other.reverify(&foreign, v(0), &trust).unwrap().artifact(),
        ARTIFACT
    );
}

#[test]
fn canonical_detached_manifest_is_the_only_accepted_encoding() {
    use mini_horizon_v2::provider_package::MAX_MANIFEST_BYTES;
    let (key, trust, mut manifest) = fixture();
    manifest
        .operations
        .insert(OperationId::new("edit").unwrap());
    let canonical = manifest.signing_bytes().unwrap();
    let roundtrip = PackageManifest::decode(&canonical).unwrap();
    assert_eq!(roundtrip, manifest);
    let signature = key.sign(&canonical).to_bytes();
    assert!(verify(roundtrip, &signature, ARTIFACT, v(0), &trust).is_ok());

    for n in 0..canonical.len() {
        assert_eq!(
            PackageManifest::decode(&canonical[..n]),
            Err(PackageError::InvalidManifest)
        );
    }
    let mut extra = canonical.clone();
    extra.push(0);
    assert_eq!(
        PackageManifest::decode(&extra),
        Err(PackageError::InvalidManifest)
    );
    assert_eq!(
        PackageManifest::decode(&vec![0; MAX_MANIFEST_BYTES + 1]),
        Err(PackageError::InvalidManifest)
    );

    let mut duplicate = canonical.clone();
    let pos = duplicate
        .windows(4)
        .position(|span| span == b"edit")
        .unwrap();
    duplicate[pos..pos + 4].copy_from_slice(b"read");
    assert_eq!(
        PackageManifest::decode(&duplicate),
        Err(PackageError::InvalidManifest)
    );

    let mut unsorted = canonical.clone();
    let pos_read = unsorted
        .windows(4)
        .position(|span| span == b"read")
        .unwrap();
    unsorted[pos_read..pos_read + 4].copy_from_slice(b"edit");
    unsorted[pos..pos + 4].copy_from_slice(b"read");
    assert_eq!(
        PackageManifest::decode(&unsorted),
        Err(PackageError::InvalidManifest)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn health_custody_requires_current_stage_generation_and_trust() {
    use mini_horizon_v2::provider_package::supervised_health::{
        PackageContext, ProbeSupervisor, SupervisionError,
    };
    use mini_horizon_v2::provider_package::{Quarantine, StagingError};
    use mini_horizon_v2::provider_wire::{
        HEADER_BYTES, Header, Kind, encode,
        unix::{Health, linux_peer::ExpectedPeer},
    };
    use rustix::process::{getegid, geteuid};
    use std::io::{Read, Write};
    use std::num::NonZeroUsize;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let (Some(uid), Some(gid)) = (
        NonZeroU32::new(geteuid().as_raw()),
        NonZeroU32::new(getegid().as_raw()),
    ) else {
        return;
    };
    let expected = ExpectedPeer {
        pid: NonZeroU32::new(std::process::id()).unwrap(),
        uid,
        gid,
    };
    let (key, mut trust, manifest) = fixture();
    let signature = key.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    let mut quarantine = Quarantine::new(NonZeroUsize::new(1024).unwrap(), NonZeroUsize::MIN);
    let stage = quarantine
        .stage(verify(manifest.clone(), &signature, ARTIFACT, v(0), &trust).unwrap())
        .unwrap();
    let mut supervisor = ProbeSupervisor::new(&quarantine, NonZeroUsize::MIN);
    let context = PackageContext {
        quarantine: &quarantine,
        core: v(0),
        trust: &trust,
    };

    let stale = supervisor.prepare(&context, &stage, expected).unwrap();
    let fresh = supervisor.prepare(&context, &stage, expected).unwrap();
    let (local, _unused) = UnixStream::pair().unwrap();
    assert!(matches!(
        supervisor.attach(&context, stale, local),
        Err(SupervisionError::Stale)
    ));

    let (local, mut peer) = UnixStream::pair().unwrap();
    let mut channel = supervisor.attach(&context, fresh, local).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let fixture = std::thread::spawn(move || {
        let mut header = [0; HEADER_BYTES];
        peer.read_exact(&mut header).unwrap();
        let packet = Header::parse(&header).unwrap();
        peer.write_all(&encode(Kind::HealthReply, packet.request_id, &[1]).unwrap())
            .unwrap();
    });
    assert_eq!(
        supervisor.probe(&context, &mut channel, Duration::from_secs(2)),
        Ok(Health::Healthy)
    );
    fixture.join().unwrap();
    trust.revoked = true;
    let revoked = PackageContext {
        quarantine: &quarantine,
        core: v(0),
        trust: &trust,
    };
    assert_eq!(
        supervisor.probe(&revoked, &mut channel, Duration::from_secs(2)),
        Err(SupervisionError::Stage(StagingError::Verification(
            PackageError::UntrustedPublisher
        ))),
    );

    trust.revoked = false;
    let context = PackageContext {
        quarantine: &quarantine,
        core: v(0),
        trust: &trust,
    };
    let ticket = supervisor.prepare(&context, &stage, expected).unwrap();
    quarantine.remove(&stage).unwrap();
    let restaged = quarantine
        .stage(verify(manifest, &signature, ARTIFACT, v(0), &trust).unwrap())
        .unwrap();
    assert_ne!(restaged, stage);
    let new_context = PackageContext {
        quarantine: &quarantine,
        core: v(0),
        trust: &trust,
    };
    let (local, _unused) = UnixStream::pair().unwrap();
    assert!(matches!(
        supervisor.attach(&new_context, ticket, local),
        Err(SupervisionError::Stale)
    ));
    assert!(matches!(
        supervisor.prepare(&new_context, &stage, expected),
        Err(SupervisionError::Stage(StagingError::Stale))
    ));
    let current = supervisor
        .prepare(&new_context, &restaged, expected)
        .unwrap();
    assert_eq!(supervisor.withdraw(&stage), Err(SupervisionError::Stale));
    let (local, mut peer) = UnixStream::pair().unwrap();
    let mut channel = supervisor.attach(&new_context, current, local).unwrap();
    assert_eq!(supervisor.withdraw(&restaged), Ok(()));
    assert_eq!(
        supervisor.probe(&new_context, &mut channel, Duration::from_secs(1)),
        Err(SupervisionError::Stale)
    );
    peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn supervised_probe_budgets_both_publisher_checks_in_one_deadline() {
    use mini_horizon_v2::provider_package::Quarantine;
    use mini_horizon_v2::provider_package::supervised_health::{
        PackageContext, ProbeSupervisor, SupervisionError,
    };
    use mini_horizon_v2::provider_wire::{
        HEADER_BYTES, Header, Kind, encode,
        unix::{ProbeError, linux_peer::ExpectedPeer},
    };
    use rustix::process::{getegid, geteuid};
    use std::cell::Cell;
    use std::io::{Read, Write};
    use std::num::NonZeroUsize;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    struct SlowTrust<'a> {
        pinned: &'a Trust,
        slow_on: usize,
        checks: Cell<usize>,
    }
    impl PublisherTrust for SlowTrust<'_> {
        fn public_key(&self, manifest: &PackageManifest) -> Option<[u8; 32]> {
            let check = self.checks.get() + 1;
            self.checks.set(check);
            if check == self.slow_on {
                std::thread::sleep(Duration::from_millis(600));
            }
            self.pinned.public_key(manifest)
        }
    }

    let (Some(uid), Some(gid)) = (
        NonZeroU32::new(geteuid().as_raw()),
        NonZeroU32::new(getegid().as_raw()),
    ) else {
        return;
    };
    let expected = ExpectedPeer {
        pid: NonZeroU32::new(std::process::id()).unwrap(),
        uid,
        gid,
    };
    let (key, trust, manifest) = fixture();
    let signature = key.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    let mut quarantine = Quarantine::new(NonZeroUsize::new(1024).unwrap(), NonZeroUsize::MIN);
    let stage = quarantine
        .stage(verify(manifest, &signature, ARTIFACT, v(0), &trust).unwrap())
        .unwrap();
    let context = PackageContext {
        quarantine: &quarantine,
        core: v(0),
        trust: &trust,
    };
    let mut supervisor = ProbeSupervisor::new(&quarantine, NonZeroUsize::MIN);

    for slow_on in [1, 2] {
        let ticket = supervisor.prepare(&context, &stage, expected).unwrap();
        let (local, mut peer) = UnixStream::pair().unwrap();
        let mut channel = supervisor.attach(&context, ticket, local).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let peer_fixture = std::thread::spawn(move || {
            let mut header = [0; HEADER_BYTES];
            if slow_on == 1 {
                assert_eq!(
                    peer.read(&mut header).unwrap(),
                    0,
                    "expired pre-check sent a request"
                );
                return;
            }
            peer.read_exact(&mut header).unwrap();
            let packet = Header::parse(&header).unwrap();
            peer.write_all(&encode(Kind::HealthReply, packet.request_id, &[1]).unwrap())
                .unwrap();
            assert_eq!(
                peer.read(&mut header).unwrap(),
                0,
                "expired post-check left channel open"
            );
        });
        let delayed = SlowTrust {
            pinned: &trust,
            slow_on,
            checks: Cell::new(0),
        };
        let delayed_context = PackageContext {
            trust: &delayed,
            ..context
        };
        assert_eq!(
            supervisor.probe(&delayed_context, &mut channel, Duration::from_millis(500)),
            Err(SupervisionError::Probe(ProbeError::Deadline)),
        );
        assert_eq!(delayed.checks.get(), slow_on);
        assert_eq!(
            supervisor.probe(&context, &mut channel, Duration::from_secs(1)),
            Err(SupervisionError::Stale),
        );
        peer_fixture.join().unwrap();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn removed_stages_release_only_their_own_supervisor_capacity() {
    use mini_horizon_v2::provider_package::Quarantine;
    use mini_horizon_v2::provider_package::supervised_health::{
        PackageContext, ProbeSupervisor, SupervisionError,
    };
    use mini_horizon_v2::provider_wire::unix::linux_peer::ExpectedPeer;
    use std::num::NonZeroUsize;

    let mk_bin = || {
        Quarantine::new(
            NonZeroUsize::new(1024).unwrap(),
            NonZeroUsize::new(2).unwrap(),
        )
    };
    let (signing, trust, manifest) = fixture();
    let mut own = mk_bin();
    let mut foreign = mk_bin();
    let signed = |version| {
        let mut m = manifest.clone();
        m.package_version = v(version);
        let sig = signing.sign(&m.signing_bytes().unwrap()).to_bytes();
        verify(m, &sig, ARTIFACT, v(0), &trust).unwrap()
    };
    let left = own.stage(signed(0)).unwrap();
    let right = own.stage(signed(1)).unwrap();
    let unrelated = foreign.stage(signed(0)).unwrap();
    let mut supervisor = ProbeSupervisor::new(&own, NonZeroUsize::MIN);
    let expected = ExpectedPeer {
        pid: NonZeroU32::MIN,
        uid: NonZeroU32::MIN,
        gid: NonZeroU32::MIN,
    };
    let package = PackageContext {
        quarantine: &own,
        core: v(0),
        trust: &trust,
    };
    let foreign_context = PackageContext {
        quarantine: &foreign,
        core: v(0),
        trust: &trust,
    };
    assert!(supervisor.prepare(&package, &left, expected).is_ok());
    assert!(matches!(
        supervisor.prepare(&foreign_context, &unrelated, expected),
        Err(SupervisionError::WrongQuarantine)
    ));
    assert_eq!(
        supervisor.reap_removed(&foreign),
        Err(SupervisionError::WrongQuarantine)
    );
    assert_eq!(supervisor.reap_removed(&own), Ok(0));
    assert!(matches!(
        supervisor.prepare(&package, &right, expected),
        Err(SupervisionError::Full)
    ));

    own.remove(&left).unwrap();
    assert!(
        supervisor
            .prepare(
                &PackageContext {
                    quarantine: &own,
                    core: v(0),
                    trust: &trust
                },
                &right,
                expected
            )
            .is_ok()
    );
    assert_eq!(supervisor.withdraw(&left), Err(SupervisionError::Stale));
    assert_eq!(supervisor.reap_removed(&own), Ok(0));
    own.remove(&right).unwrap();
    assert_eq!(supervisor.reap_removed(&own), Ok(1));
    assert_eq!(supervisor.reap_removed(&own), Ok(0));
}

#[cfg(target_os = "linux")]
#[test]
fn expired_launch_keeps_acknowledged_intent_without_handing_off_image() {
    use mini_horizon_v2::contracts::{InstallationId, NativeHostId, TenantId};
    use mini_horizon_v2::provider_package::Quarantine;
    use mini_horizon_v2::provider_package::launch::{
        LaunchApproval, LaunchAudit, LaunchAuditFailure, LaunchAuthority, LaunchError,
        LaunchRefusal, LaunchScope, with_authorized_image,
    };
    use mini_horizon_v2::provider_package::supervised_health::PackageContext;
    use std::cell::Cell;
    use std::num::{NonZeroU64, NonZeroU128, NonZeroUsize};
    use std::time::{Duration, Instant};

    fn delay_until_expired(deadline: Instant) {
        while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait.saturating_add(Duration::from_millis(1)));
        }
    }
    struct Authority {
        calls: Cell<u32>,
        delay_on: u32,
    }
    impl LaunchAuthority for Authority {
        fn approve_launch(
            &self,
            scope: &LaunchScope<'_>,
            _: &PackageManifest,
        ) -> Result<LaunchApproval, LaunchRefusal> {
            let call = self.calls.get() + 1;
            self.calls.set(call);
            if call == self.delay_on {
                delay_until_expired(scope.deadline);
            }
            Ok(LaunchApproval {
                installation: InstallationId::new("fixture.installation").unwrap(),
                revision: NonZeroU64::MIN,
            })
        }
    }
    struct Audit {
        called: Cell<bool>,
        delayed: bool,
    }
    impl LaunchAudit for Audit {
        fn record_intent(
            &self,
            scope: &LaunchScope<'_>,
            _: &PackageManifest,
            _: &LaunchApproval,
        ) -> Result<NonZeroU128, LaunchAuditFailure> {
            self.called.set(true);
            if self.delayed {
                delay_until_expired(scope.deadline);
            }
            Ok(NonZeroU128::MIN)
        }
    }

    let (key, trust, manifest) = fixture();
    let signature = key.sign(&manifest.signing_bytes().unwrap()).to_bytes();
    let mut quarantine = Quarantine::new(NonZeroUsize::new(1024).unwrap(), NonZeroUsize::MIN);
    let stage = quarantine
        .stage(verify(manifest, &signature, ARTIFACT, v(0), &trust).unwrap())
        .unwrap();
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let host = NativeHostId::new("fixture.host").unwrap();
    let package = PackageContext {
        quarantine: &quarantine,
        core: v(0),
        trust: &trust,
    };
    for (start_budget, delay_approval, delay_audit, approval_calls, expected_intent) in [
        (Duration::ZERO, 0, false, 0, None),
        (Duration::from_millis(250), 1, false, 1, None),
        (
            Duration::from_millis(250),
            0,
            true,
            1,
            Some(NonZeroU128::MIN),
        ),
        (
            Duration::from_millis(250),
            2,
            false,
            2,
            Some(NonZeroU128::MIN),
        ),
    ] {
        let scope = LaunchScope {
            tenant: &tenant,
            host: &host,
            installation: &stage,
            deadline: Instant::now() + start_budget,
        };
        let authority = Authority {
            calls: Cell::new(0),
            delay_on: delay_approval,
        };
        let audit = Audit {
            called: Cell::new(false),
            delayed: delay_audit,
        };
        let result = with_authorized_image(
            &package,
            &scope,
            Some(&authority),
            Some(&audit),
            |_, _, _, _| {
                panic!("an expired launch handed off the staged image");
            },
        );
        assert!(
            matches!(result, Err(LaunchError::Deadline { intent }) if intent == expected_intent)
        );
        assert_eq!(authority.calls.get(), approval_calls);
        assert_eq!(audit.called.get(), expected_intent.is_some());
    }
}
