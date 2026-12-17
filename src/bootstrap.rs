//! In-memory app registration and planning. A candidate plan is not a binding,
//! an authorization result, or evidence that a provider is ready.

use crate::contracts::{
    CapabilityId, ClientDescriptor, ClientId, OperationId, ProviderId, PublisherId,
    SupportedVersions, TenantId, Version,
};
use crate::registry::{Catalogues, INITIAL_CATALOGUE_REVISION, RegistryError, prefer_provider};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

/// Maximum opaque app proof size accepted before calling the configured verifier.
/// Embeddings must also enforce a request-size bound before buffering a proof.
pub const MAX_APP_EVIDENCE_BYTES: usize = 64 * 1024;
const MAX_REQUIREMENTS: usize = 64;
const MAX_DEPENDENCY_DEPTH: usize = 32;
const MAX_DEPENDENCY_NODES: usize = 128;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedApp {
    pub tenant: TenantId,
    pub client: ClientId,
    pub publisher: PublisherId,
}

/// The embedding must verify the exact manifest and authenticated identity
/// through its trusted adapter. This crate does not supply that adapter.
pub trait AppVerifier {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError>;

    /// Return the current active registration from the installed authority,
    /// for this already verified app and exact manifest. Not a caller pin or
    /// a cached release signature. Unknown or retired deployments must deny.
    fn installed_registration(
        &self,
        _identity: &VerifiedApp,
        _manifest: &Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        Err(BootstrapError::AuthorityUnavailable)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub client: ClientDescriptor,
    pub requirements: Vec<Requirement>,
}

/// Content identifier for an exact V2 client manifest. This is not a
/// signature, caller identity, proof that the issuer enrolled it, or a grant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManifestFingerprint([u8; 32]);

impl ManifestFingerprint {
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Manifest {
    /// Hash the exact manifest accepted by this catalogue. Requirement list
    /// order is significant, matching Manifest equality; operation sets are
    /// ordered by the existing typed identity. Tenant and proof are separate.
    pub fn fingerprint(&self) -> Result<ManifestFingerprint, BootstrapError> {
        validate_manifest(self)?;
        let mut hash = Sha256::new();
        hash.update(b"mini-horizon-v2/client-manifest-fingerprint/v1\0");
        fn identifier(hash: &mut Sha256, id: &str) {
            hash.update((id.len() as u16).to_be_bytes());
            hash.update(id.as_bytes());
        }

        identifier(&mut hash, self.client.id.as_str());
        identifier(&mut hash, self.client.publisher.as_str());
        let version = self.client.manifest_version;
        for part in [version.major.get(), version.minor, version.patch] {
            hash.update(part.to_be_bytes());
        }
        hash.update((self.requirements.len() as u16).to_be_bytes());
        for requirement in &self.requirements {
            identifier(&mut hash, requirement.capability.as_str());
            let (major, min, max) = requirement.versions.bounds();
            for part in [major.get(), min, max] {
                hash.update(part.to_be_bytes());
            }
            hash.update([u8::from(requirement.required)]);
            hash.update((requirement.operations.len() as u16).to_be_bytes());
            for operation in &requirement.operations {
                identifier(&mut hash, operation.as_str());
            }
        }
        Ok(ManifestFingerprint(hash.finalize().into()))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Requirement {
    pub capability: CapabilityId,
    pub versions: SupportedVersions,
    pub required: bool,
    pub operations: BTreeSet<OperationId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BootstrapError {
    AuthorityUnavailable,
    Denied,
    InvalidManifest,
    Registry(RegistryError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientState {
    Registered,
}

/// The current installation in the Application Client Catalogue. This is
/// authenticated app metadata, not a grant or a readiness assertion.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistrationView {
    pub identity: VerifiedApp,
    pub manifest_version: Version,
    pub manifest_fingerprint: ManifestFingerprint,
    pub deployment_revision: NonZeroU64,
}

/// One authenticated catalogue snapshot. The plan lists compatible
/// candidates and never asserts provider readiness or grants an operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeploymentView {
    pub registration: RegistrationView,
    pub plan: Plan,
}

/// Historical metadata from a fenced local deployment, not an active
/// registration, operation grant, or evidence that an external effect ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetirementReceipt {
    pub identity: VerifiedApp,
    pub manifest_version: Version,
    pub manifest_fingerprint: ManifestFingerprint,
    pub retired_revision: NonZeroU64,
    pub fence_revision: NonZeroU64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanState {
    Blocked,
    Degraded,
    NeedsBindings,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Selection {
    Candidate {
        provider: ProviderId,
        contract: Version,
    },
    MissingCapability,
    IncompatibleVersion,
    MissingProvider,
    DependencyUnavailable(CapabilityId),
    DependencyCycle(CapabilityId),
    DependencyLimit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub state: PlanState,
    pub selections: BTreeMap<CapabilityId, Selection>,
    /// Dependencies precede their dependants; this order grants no bindings.
    pub startup_order: Vec<CapabilityId>,
}

#[derive(Default)]
pub struct ApplicationClients {
    manifests: BTreeMap<(TenantId, ClientId), Manifest>,
    installed: BTreeSet<(TenantId, ClientId)>,
}

fn authenticate(
    verifier: Option<&dyn AppVerifier>,
    evidence: &[u8],
    manifest: &Manifest,
) -> Result<VerifiedApp, BootstrapError> {
    let verifier = verifier.ok_or(BootstrapError::AuthorityUnavailable)?;
    if evidence.is_empty() || evidence.len() > MAX_APP_EVIDENCE_BYTES {
        return Err(BootstrapError::Denied);
    }
    // Reject malformed bootstrap requests before invoking the authority
    // adapter. This only checks structure and never confers identity.
    validate_manifest(manifest)?;
    let app = verifier.verify(evidence, manifest)?;
    if app.client != manifest.client.id || app.publisher != manifest.client.publisher {
        return Err(BootstrapError::Denied);
    }
    Ok(app)
}

fn validate_manifest(manifest: &Manifest) -> Result<(), BootstrapError> {
    let mut capabilities = BTreeSet::new();
    if manifest.requirements.len() > MAX_REQUIREMENTS
        || !manifest.requirements.iter().all(|requirement| {
            !requirement.operations.is_empty()
                && requirement.operations.len() <= 32
                && capabilities.insert(&requirement.capability)
        })
    {
        return Err(BootstrapError::InvalidManifest);
    }
    Ok(())
}

fn verify_installed_pin(
    verifier: &dyn AppVerifier,
    identity: &VerifiedApp,
    manifest: &Manifest,
    expected: &RegistrationView,
) -> Result<RegistrationView, BootstrapError> {
    if &expected.identity != identity
        || expected.manifest_version != manifest.client.manifest_version
        || expected.manifest_fingerprint != manifest.fingerprint()?
    {
        return Err(BootstrapError::Denied);
    }
    let current = verifier.installed_registration(identity, manifest)?;
    if &current != expected {
        return Err(BootstrapError::Denied);
    }
    Ok(current)
}

impl ApplicationClients {
    pub fn register(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: Manifest,
    ) -> Result<ClientState, BootstrapError> {
        self.enroll(catalogues, verifier, evidence, manifest)
            .map(|_| ClientState::Registered)
    }

    /// Register and return the exact local catalogue receipt using one
    /// verification. This does not issue a credential or grant.
    pub fn enroll(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        let identity = authenticate(verifier, evidence, &manifest)?;
        let manifest_version = manifest.client.manifest_version;
        let manifest_fingerprint = manifest.fingerprint()?;
        catalogues
            .register_client(&identity.tenant, manifest.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests
            .insert((identity.tenant.clone(), identity.client.clone()), manifest);
        Ok(RegistrationView {
            identity,
            manifest_version,
            manifest_fingerprint,
            deployment_revision: INITIAL_CATALOGUE_REVISION,
        })
    }

    /// Attach a current external registration without issuing a new app
    /// identity, minting a grant, or resetting its deployment generation.
    pub(crate) fn attach_installed(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: &dyn AppVerifier,
        evidence: &[u8],
        manifest: Manifest,
        expected: &RegistrationView,
    ) -> Result<RegistrationView, BootstrapError> {
        let identity = authenticate(Some(verifier), evidence, &manifest)?;
        let current = verify_installed_pin(verifier, &identity, &manifest, expected)?;
        let key = (identity.tenant.clone(), identity.client);
        catalogues
            .insert_client_at(&key.0, manifest.client.clone(), current.deployment_revision)
            .map_err(BootstrapError::Registry)?;
        self.manifests.insert(key.clone(), manifest);
        self.installed.insert(key);
        Ok(current)
    }

    /// Move an externally installed deployment only to the exact newer
    /// registration returned by its authority. The old pin is a local
    /// compare condition, not proof that the predecessor is still active.
    pub(crate) fn advance_installed(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: &dyn AppVerifier,
        evidence: &[u8],
        manifest: Manifest,
        previous: &RegistrationView,
        expected: &RegistrationView,
    ) -> Result<RegistrationView, BootstrapError> {
        let identity = authenticate(Some(verifier), evidence, &manifest)?;
        if identity != previous.identity
            || expected.deployment_revision <= previous.deployment_revision
            || expected.manifest_version < previous.manifest_version
        {
            return Err(BootstrapError::Denied);
        }
        let key = (identity.tenant.clone(), identity.client.clone());
        let old_manifest = self.manifests.get_mut(&key).ok_or(BootstrapError::Denied)?;
        if !self.installed.contains(&key)
            || old_manifest.client.publisher != identity.publisher
            || !catalogues
                .client(&identity.tenant, &identity.client)
                .is_some_and(|record| record.descriptor == old_manifest.client)
            || Self::registration_verified(catalogues, identity.clone(), old_manifest)? != *previous
        {
            return Err(BootstrapError::Denied);
        }
        let current = verify_installed_pin(verifier, &identity, &manifest, expected)?;
        catalogues
            .advance_installed_client(
                &identity.tenant,
                previous.deployment_revision,
                manifest.client.clone(),
                current.deployment_revision,
            )
            .map_err(BootstrapError::Registry)?;
        *old_manifest = manifest;
        Ok(current)
    }

    /// Immediately revoke this exact app's in-memory deployment generation.
    /// Catalogue identity is retained. This does not stop a provider process
    /// or assert any external operation has closed.
    pub fn retire(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
        expected_revision: NonZeroU64,
    ) -> Result<NonZeroU64, BootstrapError> {
        self.retire_with_receipt(catalogues, verifier, evidence, manifest, expected_revision)
            .map(|receipt| receipt.fence_revision)
    }

    /// Acknowledge the exact retired generation using the same authenticated
    /// proof that fenced it. This receipt cannot authorize an operation.
    pub fn retire_with_receipt(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
        expected_revision: NonZeroU64,
    ) -> Result<RetirementReceipt, BootstrapError> {
        let app = self.current_app(catalogues, verifier, evidence, manifest)?;
        if self
            .installed
            .contains(&(app.tenant.clone(), app.client.clone()))
        {
            return Err(BootstrapError::Denied);
        }
        let manifest_fingerprint = manifest.fingerprint()?;
        let fence_revision = catalogues
            .update_client(&app.tenant, expected_revision, manifest.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests
            .remove(&(app.tenant.clone(), app.client.clone()));
        Ok(RetirementReceipt {
            identity: app,
            manifest_version: manifest.client.manifest_version,
            manifest_fingerprint,
            retired_revision: expected_revision,
            fence_revision,
        })
    }

    /// Install a newly verified manifest for the same scoped publisher/client.
    /// An equal manifest version is allowed for an explicit new deployment
    /// generation; an older version or a different publisher is denied.
    pub fn replace(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        replacement: Manifest,
        expected_revision: NonZeroU64,
    ) -> Result<NonZeroU64, BootstrapError> {
        self.replace_with_receipt(
            catalogues,
            verifier,
            evidence,
            replacement,
            expected_revision,
        )
        .map(|receipt| receipt.deployment_revision)
    }

    /// Return the exact replacement registration from this admitted proof.
    /// This does not issue a credential, reauthenticate, or grant an operation.
    pub fn replace_with_receipt(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        replacement: Manifest,
        expected_revision: NonZeroU64,
    ) -> Result<RegistrationView, BootstrapError> {
        let app = authenticate(verifier, evidence, &replacement)?;
        if self
            .installed
            .contains(&(app.tenant.clone(), app.client.clone()))
        {
            // An imported deployment may only be changed by its installer,
            // not by incrementing this runtime's local catalogue.
            return Err(BootstrapError::Denied);
        }
        let current = catalogues
            .client(&app.tenant, &app.client)
            .ok_or(BootstrapError::Denied)?;
        if current.descriptor.publisher != app.publisher
            || replacement.client.manifest_version < current.descriptor.manifest_version
        {
            return Err(BootstrapError::Denied);
        }
        let manifest_version = replacement.client.manifest_version;
        let manifest_fingerprint = replacement.fingerprint()?;
        let deployment_revision = catalogues
            .update_client(&app.tenant, expected_revision, replacement.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests
            .insert((app.tenant.clone(), app.client.clone()), replacement);
        Ok(RegistrationView {
            identity: app,
            manifest_version,
            manifest_fingerprint,
            deployment_revision,
        })
    }

    pub(crate) fn current_app(
        &self,
        catalogues: &Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
    ) -> Result<VerifiedApp, BootstrapError> {
        let app = authenticate(verifier, evidence, manifest)?;
        let key = (app.tenant.clone(), app.client.clone());
        if self.manifests.get(&key) != Some(manifest)
            || !catalogues
                .client(&app.tenant, &app.client)
                .is_some_and(|record| record.descriptor == manifest.client)
        {
            return Err(BootstrapError::Denied);
        }

        self.recheck_installed(catalogues, verifier, &app, manifest)?;
        Ok(app)
    }

    /// Confirm an already authenticated app after a separate authority read.
    /// This does not reuse the caller's proof or qualify atomic Auth/SSDB admission.
    pub(crate) fn recheck_installed(
        &self,
        catalogues: &Catalogues,
        verifier: Option<&dyn AppVerifier>,
        app: &VerifiedApp,
        manifest: &Manifest,
    ) -> Result<(), BootstrapError> {
        if self
            .installed
            .contains(&(app.tenant.clone(), app.client.clone()))
        {
            let trusted = verifier
                .ok_or(BootstrapError::AuthorityUnavailable)?
                .installed_registration(app, manifest)?;
            if trusted != Self::registration_verified(catalogues, app.clone(), manifest)? {
                return Err(BootstrapError::Denied);
            }
        }
        Ok(())
    }

    /// Read only the authenticated caller's exact current registration.
    pub fn registration(
        &self,
        catalogues: &Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        let identity = self.current_app(catalogues, verifier, evidence, manifest)?;
        Self::registration_verified(catalogues, identity, manifest)
    }

    /// Read the exact registration and dependency plan from the same
    /// catalogue snapshot with one authentication. No bindings are issued.
    pub fn deployment(
        &self,
        catalogues: &Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
    ) -> Result<DeploymentView, BootstrapError> {
        let identity = self.current_app(catalogues, verifier, evidence, manifest)?;
        let plan = Self::plan_verified(catalogues, &identity, manifest);
        let registration = Self::registration_verified(catalogues, identity, manifest)?;
        Ok(DeploymentView { registration, plan })
    }

    fn registration_verified(
        catalogues: &Catalogues,
        identity: VerifiedApp,
        manifest: &Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        let record = catalogues
            .client(&identity.tenant, &identity.client)
            .ok_or(BootstrapError::Denied)?;
        Ok(RegistrationView {
            identity,
            manifest_version: record.descriptor.manifest_version,
            manifest_fingerprint: manifest.fingerprint()?,
            deployment_revision: record.revision,
        })
    }

    pub fn plan(
        &self,
        catalogues: &Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
    ) -> Result<Plan, BootstrapError> {
        let app = self.current_app(catalogues, verifier, evidence, manifest)?;
        Ok(Self::plan_verified(catalogues, &app, manifest))
    }

    pub(crate) fn plan_verified(
        catalogues: &Catalogues,
        app: &VerifiedApp,
        manifest: &Manifest,
    ) -> Plan {
        let mut state = PlanState::NeedsBindings;
        let mut selections = BTreeMap::new();
        let mut startup_order = Vec::new();
        let mut planned = BTreeSet::new();
        let mut requirements: Vec<_> = manifest.requirements.iter().collect();
        requirements.sort_by(|a, b| a.capability.cmp(&b.capability));
        for requirement in requirements {
            let mut walk = DependencyWalk {
                catalogues,
                tenant: &app.tenant,
                active: BTreeSet::new(),
                visited: BTreeSet::new(),
                order: Vec::new(),
            };
            let selection = walk.visit(&requirement.capability, requirement.versions, 0);
            if matches!(selection, Selection::Candidate { .. }) {
                for capability in walk.order {
                    if planned.insert(capability.clone()) {
                        startup_order.push(capability);
                    }
                }
            } else if requirement.required {
                state = PlanState::Blocked;
            } else if state != PlanState::Blocked {
                state = PlanState::Degraded;
            }
            selections.insert(requirement.capability.clone(), selection);
        }
        Plan {
            state,
            selections,
            startup_order,
        }
    }
}

struct DependencyWalk<'a> {
    catalogues: &'a Catalogues,
    tenant: &'a TenantId,
    active: BTreeSet<CapabilityId>,
    visited: BTreeSet<CapabilityId>,
    order: Vec<CapabilityId>,
}

impl DependencyWalk<'_> {
    fn visit(&mut self, id: &CapabilityId, versions: SupportedVersions, depth: usize) -> Selection {
        if depth >= MAX_DEPENDENCY_DEPTH {
            return Selection::DependencyLimit;
        }
        if self.active.contains(id) {
            return Selection::DependencyCycle(id.clone());
        }
        let Some(row) = self.catalogues.capability(self.tenant, id) else {
            return Selection::MissingCapability;
        };
        let contract = row.descriptor.contract_version;
        if !versions.supports(contract) {
            return Selection::IncompatibleVersion;
        }
        let Some(provider) = self
            .catalogues
            .providers_for(self.tenant, id)
            .max_by(|a, b| prefer_provider(&a.descriptor, &b.descriptor))
            .map(|r| r.descriptor.id.clone())
        else {
            return Selection::MissingProvider;
        };
        let selected = Selection::Candidate { provider, contract };
        // A shared dependency may be visited via another version constraint;
        // compatibility above must be checked for every incoming edge.
        if self.visited.contains(id) {
            return selected;
        }
        if self.visited.len() + self.active.len() >= MAX_DEPENDENCY_NODES {
            return Selection::DependencyLimit;
        }
        self.active.insert(id.clone());
        for (dependency, constraint) in &row.descriptor.dependencies {
            match self.visit(dependency, *constraint, depth + 1) {
                Selection::Candidate { .. } => {}
                Selection::MissingCapability
                | Selection::IncompatibleVersion
                | Selection::MissingProvider => {
                    return Selection::DependencyUnavailable(dependency.clone());
                }
                reason => return reason,
            }
        }
        self.active.remove(id);
        self.visited.insert(id.clone());
        self.order.push(id.clone());
        selected
    }
}
