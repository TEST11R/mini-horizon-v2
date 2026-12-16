//! Verify a detached, isolated-provider package without opening a file or
//! activating a process. This format is not an Arcum Auth credential or grant.

use crate::contracts::{
    CapabilityId, OperationId, PackageId, ProviderId, PublisherId, PublisherKeyId,
    SupportedVersions, Version,
};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::sync::Arc;

const FORMAT: u16 = 1;
const DOMAIN: &[u8] = b"mini-horizon/isolated-provider-package\0";
pub const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;
const MAX_OPERATIONS: usize = 64;
pub const MAX_MANIFEST_BYTES: usize = 10 * 1024;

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
    signature: [u8; 64],
}

impl<'a> VerifiedPackage<'a> {
    pub fn manifest(&self) -> &PackageManifest {
        &self.manifest
    }

    pub fn artifact(&self) -> &'a [u8] {
        self.artifact
    }

    /// Copy the verified bytes to an anonymous, immutable non-executable
    /// descriptor for a trusted isolation backend. This conveys custody only.
    /// A backend still needs current trust, stage and launch authority.
    #[cfg(target_os = "linux")]
    pub fn seal_artifact(&self) -> std::io::Result<std::fs::File> {
        use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
        use std::io::{Seek, Write};

        let fd = memfd_create(
            "mini-horizon-provider",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING | MemfdFlags::NOEXEC_SEAL,
        )?;
        let mut file = std::fs::File::from(fd);
        file.write_all(self.artifact)?;
        fcntl_add_seals(
            &file,
            SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL,
        )?;
        file.rewind()?;
        Ok(file)
    }
}

impl PackageManifest {
    /// Parse exactly one canonical detached manifest. No path or archive is
    /// opened and the parsed descriptor conveys no publisher trust.
    pub fn decode(bytes: &[u8]) -> Result<Self, PackageError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(PackageError::InvalidManifest);
        }
        let rest = bytes
            .strip_prefix(DOMAIN)
            .ok_or(PackageError::InvalidManifest)?;
        let mut input = ManifestReader(rest);
        let format = u16::from_be_bytes(input.fixed()?);
        if format != FORMAT {
            return Err(PackageError::InvalidManifest);
        }
        let package = PackageId::new(input.id()?).map_err(|_| PackageError::InvalidManifest)?;
        let publisher = PublisherId::new(input.id()?).map_err(|_| PackageError::InvalidManifest)?;
        let key = PublisherKeyId::new(input.id()?).map_err(|_| PackageError::InvalidManifest)?;
        let provider = ProviderId::new(input.id()?).map_err(|_| PackageError::InvalidManifest)?;
        let capability =
            CapabilityId::new(input.id()?).map_err(|_| PackageError::InvalidManifest)?;
        let package_version = Version {
            major: input.major()?,
            minor: input.u32()?,
            patch: input.u32()?,
        };
        let core_compatibility = SupportedVersions::new(input.major()?, input.u32()?, input.u32()?)
            .map_err(|_| PackageError::InvalidManifest)?;
        let [count] = input.fixed()?;
        if count == 0 || usize::from(count) > MAX_OPERATIONS {
            return Err(PackageError::InvalidManifest);
        }
        let mut operations = BTreeSet::new();
        for _ in 0..count {
            let op = OperationId::new(input.id()?).map_err(|_| PackageError::InvalidManifest)?;
            if operations.last().is_some_and(|previous| previous >= &op) {
                return Err(PackageError::InvalidManifest);
            }
            operations.insert(op);
        }
        let manifest = Self {
            format,
            package,
            publisher,
            key,
            package_version,
            provider,
            capability,
            operations,
            core_compatibility,
            artifact_bytes: input.u32()?,
            sha256: input.fixed()?,
        };
        if !input.0.is_empty() || manifest.signing_bytes()? != bytes {
            return Err(PackageError::InvalidManifest);
        }
        Ok(manifest)
    }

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

struct ManifestReader<'a>(&'a [u8]);

impl<'a> ManifestReader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], PackageError> {
        let (head, tail) = self
            .0
            .split_at_checked(n)
            .ok_or(PackageError::InvalidManifest)?;
        self.0 = tail;
        Ok(head)
    }

    fn fixed<const N: usize>(&mut self) -> Result<[u8; N], PackageError> {
        self.take(N)?
            .try_into()
            .map_err(|_| PackageError::InvalidManifest)
    }

    fn id(&mut self) -> Result<&'a str, PackageError> {
        let [n] = self.fixed()?;
        if n == 0 || n > 128 {
            return Err(PackageError::InvalidManifest);
        }
        std::str::from_utf8(self.take(n.into())?).map_err(|_| PackageError::InvalidManifest)
    }

    fn u32(&mut self) -> Result<u32, PackageError> {
        Ok(u32::from_be_bytes(self.fixed()?))
    }

    fn major(&mut self) -> Result<std::num::NonZeroU32, PackageError> {
        std::num::NonZeroU32::new(self.u32()?).ok_or(PackageError::InvalidManifest)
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
    Ok(VerifiedPackage {
        manifest,
        artifact,
        signature: *signature,
    })
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct StageCoordinate {
    publisher: PublisherId,
    package: PackageId,
    version: Version,
}

/// An opaque handle for one quarantine installation, not just its name and
/// version. Removing and restaging exact bytes does not revive this handle.
#[derive(Clone, Debug)]
pub struct StageId {
    coordinate: StageCoordinate,
    installation: Arc<()>,
}

impl PartialEq for StageId {
    fn eq(&self, other: &Self) -> bool {
        self.coordinate == other.coordinate && Arc::ptr_eq(&self.installation, &other.installation)
    }
}

impl Eq for StageId {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StagingError {
    Full,
    Conflict,
    Missing,
    Stale,
    Verification(PackageError),
}

struct Staged {
    installation: Arc<()>,
    manifest: PackageManifest,
    artifact: Box<[u8]>,
    signature: [u8; 64],
}

/// A bounded in-memory quarantine, not a package installer. No paths are
/// accepted, no file is extracted, and nothing can be enabled or invoked.
pub struct Quarantine {
    #[cfg(target_os = "linux")]
    identity: Arc<()>,
    packages: BTreeMap<StageCoordinate, Staged>,
    used: usize,
    max_bytes: usize,
    max_packages: usize,
}

impl Quarantine {
    pub fn new(max_bytes: NonZeroUsize, max_packages: NonZeroUsize) -> Self {
        Self {
            #[cfg(target_os = "linux")]
            identity: Arc::new(()),
            packages: BTreeMap::new(),
            used: 0,
            max_bytes: max_bytes.get().min(128 * 1024 * 1024),
            max_packages: max_packages.get().min(256),
        }
    }

    pub fn stage(&mut self, verified: VerifiedPackage<'_>) -> Result<StageId, StagingError> {
        let coordinate = StageCoordinate {
            publisher: verified.manifest.publisher.clone(),
            package: verified.manifest.package.clone(),
            version: verified.manifest.package_version,
        };
        if let Some(existing) = self.packages.get(&coordinate) {
            if existing.manifest == verified.manifest
                && existing.artifact.as_ref() == verified.artifact
                && existing.signature == verified.signature
            {
                return Ok(StageId {
                    coordinate,
                    installation: Arc::clone(&existing.installation),
                });
            }
            return Err(StagingError::Conflict);
        }
        let used = self
            .used
            .checked_add(verified.artifact.len())
            .ok_or(StagingError::Full)?;
        if used > self.max_bytes || self.packages.len() >= self.max_packages {
            return Err(StagingError::Full);
        }
        let installation = Arc::new(());
        self.packages.insert(
            coordinate.clone(),
            Staged {
                installation: Arc::clone(&installation),
                manifest: verified.manifest,
                artifact: Box::from(verified.artifact),
                signature: verified.signature,
            },
        );
        self.used = used;
        Ok(StageId {
            coordinate,
            installation,
        })
    }

    fn current(&self, id: &StageId) -> Result<&Staged, StagingError> {
        let item = self
            .packages
            .get(&id.coordinate)
            .ok_or(StagingError::Missing)?;
        if !Arc::ptr_eq(&item.installation, &id.installation) {
            return Err(StagingError::Stale);
        }
        Ok(item)
    }

    pub fn reverify(
        &self,
        id: &StageId,
        core: Version,
        trust: &dyn PublisherTrust,
    ) -> Result<VerifiedPackage<'_>, StagingError> {
        let item = self.current(id)?;
        verify(
            item.manifest.clone(),
            &item.signature,
            &item.artifact,
            core,
            trust,
        )
        .map_err(StagingError::Verification)
    }

    pub fn remove(&mut self, id: &StageId) -> Result<(), StagingError> {
        self.current(id)?;
        let old = self
            .packages
            .remove(&id.coordinate)
            .ok_or(StagingError::Missing)?;
        self.used -= old.artifact.len();
        Ok(())
    }
}

/// Health observation for quarantine candidates, with no activation path.
#[cfg(target_os = "linux")]
pub mod supervised_health;

/// Pre-spawn checks for the trusted local isolation backend.
#[cfg(target_os = "linux")]
pub mod launch;
