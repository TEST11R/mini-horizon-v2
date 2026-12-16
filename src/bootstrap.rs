//! In-memory app registration and planning. A candidate plan is not a binding,
//! an authorization result, or evidence that a provider is ready.

use crate::contracts::{
    CapabilityId, ClientDescriptor, ClientId, OperationId, ProviderId, PublisherId,
    SupportedVersions, TenantId, Version,
};
use crate::registry::{Catalogues, RegistryError};
use std::collections::{BTreeMap, BTreeSet};

const MAX_REQUIREMENTS: usize = 64;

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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub state: PlanState,
    pub selections: BTreeMap<CapabilityId, Selection>,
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
    let app = verifier
        .ok_or(BootstrapError::AuthorityUnavailable)?
        .verify(evidence, manifest)?;
    if app.client != manifest.client.id || app.publisher != manifest.client.publisher {
        return Err(BootstrapError::Denied);
    }
    Ok(app)
}

impl ApplicationClients {
    pub fn register(
        &mut self,
        catalogues: &mut Catalogues,
        verifier: Option<&dyn AppVerifier>,
        evidence: &[u8],
        manifest: Manifest,
    ) -> Result<ClientState, BootstrapError> {
        let app = authenticate(verifier, evidence, &manifest)?;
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
        catalogues
            .register_client(&app.tenant, manifest.client.clone())
            .map_err(BootstrapError::Registry)?;
        self.manifests.insert((app.tenant, app.client), manifest);
        Ok(ClientState::Registered)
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
        for requirement in &manifest.requirements {
            let selection = match catalogues.capability(&app.tenant, &requirement.capability) {
                None => Selection::MissingCapability,
                Some(record) => {
                    let contract = record.descriptor.contract_version;
                    if !requirement.versions.supports(contract) {
                        Selection::IncompatibleVersion
                    } else {
                        catalogues
                            .providers_for(&app.tenant, &requirement.capability)
                            .max_by(|a, b| {
                                a.descriptor
                                    .implementation_version
                                    .cmp(&b.descriptor.implementation_version)
                                    .then_with(|| b.descriptor.id.cmp(&a.descriptor.id))
                            })
                            .map_or(Selection::MissingProvider, |record| Selection::Candidate {
                                provider: record.descriptor.id.clone(),
                                contract,
                            })
                    }
                }
            };
            if !matches!(selection, Selection::Candidate { .. }) {
                if requirement.required {
                    state = PlanState::Blocked;
                } else if state != PlanState::Blocked {
                    state = PlanState::Degraded;
                }
            }
            selections.insert(requirement.capability.clone(), selection);
        }
        Plan { state, selections }
    }
}
