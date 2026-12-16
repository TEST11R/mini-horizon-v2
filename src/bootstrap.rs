//! In-memory app registration and planning. A candidate plan is not a binding,
//! an authorization result, or evidence that a provider is ready.

use crate::contracts::{
    CapabilityId, ClientDescriptor, ClientId, OperationId, ProviderId, PublisherId,
    SupportedVersions, TenantId, Version,
};
use crate::registry::{Catalogues, INITIAL_CATALOGUE_REVISION, RegistryError, prefer_provider};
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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub client: ClientDescriptor,
    pub requirements: Vec<Requirement>,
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
    pub deployment_revision: NonZeroU64,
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
        catalogues
            .register_client(&identity.tenant, manifest.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests
            .insert((identity.tenant.clone(), identity.client.clone()), manifest);
        Ok(RegistrationView {
            identity,
            manifest_version,
            deployment_revision: INITIAL_CATALOGUE_REVISION,
        })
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
        self.retire_scoped(catalogues, verifier, evidence, manifest, expected_revision)
            .map(|(_, revision)| revision)
    }

    pub(crate) fn retire_scoped(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
        expected_revision: NonZeroU64,
    ) -> Result<(VerifiedApp, NonZeroU64), BootstrapError> {
        let app = self.current_app(catalogues, verifier, evidence, manifest)?;
        let revision = catalogues
            .update_client(&app.tenant, expected_revision, manifest.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests
            .remove(&(app.tenant.clone(), app.client.clone()));
        Ok((app, revision))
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
        self.replace_scoped(
            catalogues,
            verifier,
            evidence,
            replacement,
            expected_revision,
        )
        .map(|(_, revision)| revision)
    }

    pub(crate) fn replace_scoped(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        replacement: Manifest,
        expected_revision: NonZeroU64,
    ) -> Result<(VerifiedApp, NonZeroU64), BootstrapError> {
        let app = authenticate(verifier, evidence, &replacement)?;
        let current = catalogues
            .client(&app.tenant, &app.client)
            .ok_or(BootstrapError::Denied)?;
        if current.descriptor.publisher != app.publisher
            || replacement.client.manifest_version < current.descriptor.manifest_version
        {
            return Err(BootstrapError::Denied);
        }
        let revision = catalogues
            .update_client(&app.tenant, expected_revision, replacement.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests
            .insert((app.tenant.clone(), app.client.clone()), replacement);
        Ok((app, revision))
    }

    pub(crate) fn current_app(
        &self,
        catalogues: &Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: &Manifest,
    ) -> Result<VerifiedApp, BootstrapError> {
        let app = authenticate(verifier, evidence, manifest)?;
        if self
            .manifests
            .get(&(app.tenant.clone(), app.client.clone()))
            != Some(manifest)
            || !catalogues
                .client(&app.tenant, &app.client)
                .is_some_and(|record| record.descriptor == manifest.client)
        {
            return Err(BootstrapError::Denied);
        }

        Ok(app)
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
        let record = catalogues
            .client(&identity.tenant, &identity.client)
            .ok_or(BootstrapError::Denied)?;
        Ok(RegistrationView {
            identity,
            manifest_version: record.descriptor.manifest_version,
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
