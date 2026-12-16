//! Verify a detached, isolated-provider package without opening a file or
//! activating a process. This format is not an Arcum Auth credential or grant.

use crate::contracts::{
    CapabilityId, OperationId, PackageId, ProviderId, PublisherId, PublisherKeyId,
    SupportedVersions, Version,
};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const FORMAT: u16 = 1;
const DOMAIN: &[u8] = b"mini-horizon/isolated-provider-package\0";
pub const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;
const MAX_OPERATIONS: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackageManifest {
    pub format: u16,
    pub package: PackageId,
    pub publisher: PublisherId,
    pub key: PublisherKeyId,
    pub package_version: Version,
    pub provider: ProviderId,
    pub capability: CapabilityId,
    pub operations: BTreeSet<OperationId>,
    pub core_compatibility: SupportedVersions,
    pub artifact_bytes: u32,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageError {
    InvalidManifest,
    IncompatibleCore,
    UntrustedPublisher,
    InvalidSignature,
    InvalidArtifact,
}

/// A trusted embedding supplies package-specific current publisher trust.
/// No key in a manifest can nominate itself. This is not operation authority.
pub trait PublisherTrust {
    fn public_key(&self, manifest: &PackageManifest) -> Option<[u8; 32]>;
}

/// Inert, exact verified bytes. This type grants neither installation nor
/// execution. Later stages must recheck current trust and isolated-host policy.
pub struct VerifiedPackage<'a> {
    manifest: PackageManifest,
    artifact: &'a [u8],
}

impl<'a> VerifiedPackage<'a> {
    pub fn manifest(&self) -> &PackageManifest {
        &self.manifest
    }

    pub fn artifact(&self) -> &'a [u8] {
        self.artifact
    }
}

impl PackageManifest {
    /// Canonical typed v1 signing input. Strings use validated logical IDs
    /// and lengths; set order is canonical. No platform paths or host commands.
    pub fn signing_bytes(&self) -> Result<Vec<u8>, PackageError> {
        if self.format != FORMAT
            || self.operations.is_empty()
            || self.operations.len() > MAX_OPERATIONS
            || self.artifact_bytes == 0
            || self.artifact_bytes as usize > MAX_ARTIFACT_BYTES
        {
            return Err(PackageError::InvalidManifest);
        }
        let mut out = Vec::with_capacity(256);
        out.extend_from_slice(DOMAIN);
        out.extend_from_slice(&self.format.to_be_bytes());
        for id in [
            self.package.as_str(),
            self.publisher.as_str(),
            self.key.as_str(),
            self.provider.as_str(),
            self.capability.as_str(),
        ] {
            push_id(&mut out, id);
        }
        for n in [
            self.package_version.major.get(),
            self.package_version.minor,
            self.package_version.patch,
        ] {
            out.extend_from_slice(&n.to_be_bytes());
        }
        let (major, min, max) = self.core_compatibility.bounds();
        for n in [major.get(), min, max] {
            out.extend_from_slice(&n.to_be_bytes());
        }
        out.push(self.operations.len() as u8);
        for op in &self.operations {
            push_id(&mut out, op.as_str());
        }
        out.extend_from_slice(&self.artifact_bytes.to_be_bytes());
        out.extend_from_slice(&self.sha256);
        Ok(out)
    }
}

fn push_id(out: &mut Vec<u8>, id: &str) {
    // Every ID enters through a bounded (128 byte) logical-ID constructor.
    out.push(id.len() as u8);
    out.extend_from_slice(id.as_bytes());
}

pub fn verify<'a>(
    manifest: PackageManifest,
    signature: &[u8; 64],
    artifact: &'a [u8],
    core_version: Version,
    trust: &dyn PublisherTrust,
) -> Result<VerifiedPackage<'a>, PackageError> {
    let signed = manifest.signing_bytes()?;
    if !manifest.core_compatibility.supports(core_version) {
        return Err(PackageError::IncompatibleCore);
    }
    if artifact.len() != manifest.artifact_bytes as usize {
        return Err(PackageError::InvalidArtifact);
    }
    let selected = trust
        .public_key(&manifest)
        .ok_or(PackageError::UntrustedPublisher)?;
    let key = VerifyingKey::from_bytes(&selected).map_err(|_| PackageError::UntrustedPublisher)?;
    key.verify_strict(&signed, &Signature::from_bytes(signature))
        .map_err(|_| PackageError::InvalidSignature)?;
    let actual: [u8; 32] = Sha256::digest(artifact).into();
    if actual != manifest.sha256 {
        return Err(PackageError::InvalidArtifact);
    }
    Ok(VerifiedPackage { manifest, artifact })
}
