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
