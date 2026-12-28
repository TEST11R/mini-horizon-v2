//! Process-local discovery checks. No data plane, relay or AMF grant.
use crate::{Destination, NodeFabric, Proposal};
use anp_core::{
    control::{
        AdvertCandidate, LoopbackPeers, SuiteAllowList, discovery_destination, verify_discovery,
    },
    envelope::{EnvelopeError, SignerSet},
    local::{
        Clock, LocalError, ObjectId,
        authorization::{AccessRequest, Authentication, LocalPolicy},
        keys::ProofVerifier,
    },
};

/// Trusted configuration. Each role has a distinct, operator-selected
/// discovery capability. No address, authorization or verifier comes from
/// an application payload.
pub struct PeerControl<V> {
    topology: NodeFabric,
    signers: SignerSet,
    verifier: V,
    policy: LocalPolicy,
    suites: SuiteAllowList,
    admitted: LoopbackPeers,
    bindings: Vec<(Destination, AccessRequest)>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Observation {
    pub proposal: Proposal,
    pub sequence: u64,
    pub signer: ObjectId,
}

fn matches(proposal: &Proposal, advert: &[AdvertCandidate]) -> bool {
    proposal.candidates.len() == advert.len()
        && proposal.candidates.iter().zip(advert).all(|(a, b)| {
            a.priority == b.priority && a.address == b.address && a.transport == b.transport
        })
}

impl<V: ProofVerifier> PeerControl<V> {
    #[cfg(feature = "draft-quic")]
    pub(crate) fn has_master(&self) -> bool {
        self.topology.master.is_some()
    }

    pub fn new(
        topology: NodeFabric,
        signers: SignerSet,
        verifier: V,
        policy: LocalPolicy,
        suites: SuiteAllowList,
        bindings: Vec<(Destination, AccessRequest)>,
    ) -> Result<Self, EnvelopeError> {
        let mut ids = std::collections::BTreeSet::new();
        let mut targets = std::collections::BTreeSet::new();
        for (role, request) in &bindings {
            let endpoint = match role {
                Destination::Local => return Err(EnvelopeError::AdmissionDenied),
                Destination::Node(id) if Some(*id) != topology.master && *id != topology.local => {
                    *id
                }
                Destination::ArcumHorizon => topology.master.ok_or(EnvelopeError::NotFound)?,
                _ => return Err(EnvelopeError::AdmissionDenied),
            };
            if request.audience != endpoint
                || request.scope.destination() != discovery_destination(endpoint)
                || topology.configured.lookup(endpoint).is_err()
                || !ids.insert(request.capability_id)
                || !targets.insert(endpoint)
            {
                return Err(EnvelopeError::AdmissionDenied);
            }
        }
        Ok(Self {
            topology,
            signers,
            verifier,
            policy,
            suites,
            bindings,
            admitted: LoopbackPeers::new(),
        })
    }
    fn route(
        &self,
        role: Destination,
        clock: &impl Clock,
    ) -> Result<(Proposal, usize), EnvelopeError> {
        let index = self
            .bindings
            .iter()
            .position(|(target, _)| *target == role)
            .ok_or(EnvelopeError::AdmissionDenied)?;
        let proposal = self
            .topology
            .propose(role, clock.now())
            .map_err(|e| match e {
                LocalError::ClockUnavailable => EnvelopeError::ClockUnavailable,
                _ => EnvelopeError::AdmissionDenied,
            })?;
        Ok((proposal, index))
    }
    /// Caller supplies canonical signed bytes and live operator authentication.
    /// Check exact operator candidates before consuming canonical replay state.
    pub fn admit(
        &mut self,
        role: Destination,
        bytes: &[u8],
        auth: Authentication<'_>,
        clock: &impl Clock,
    ) -> Result<(), EnvelopeError> {
        let (route, i) = self.route(role, clock)?;
        let proof = verify_discovery(
            &self.signers,
            &self.verifier,
            bytes,
            clock.now(),
            &self.suites,
        )?;
        if proof.publisher() != route.target || !matches(&route, proof.candidates()) {
            return Err(EnvelopeError::PinMismatch);
        }
        self.admitted.admit(
            &self.signers,
            proof,
            &self.policy,
            auth,
            &self.bindings[i].1,
            clock,
        )
    }
    /// Always look up the live signer, validity and local capability again.
    pub fn observe(
        &self,
        role: Destination,
        auth: Authentication<'_>,
        clock: &impl Clock,
    ) -> Result<Observation, EnvelopeError> {
        let (proposal, i) = self.route(role, clock)?;
        let peer = self.admitted.lookup(
            &self.signers,
            proposal.target,
            &self.policy,
            auth,
            &self.bindings[i].1,
            clock,
        )?;
        if peer.endpoint != proposal.target || !matches(&proposal, &peer.candidates) {
            return Err(EnvelopeError::PinMismatch);
        }
        Ok(Observation {
            proposal,
            sequence: peer.sequence,
            signer: peer.signer,
        })
    }
    pub fn revoke_signer(&mut self, id: ObjectId) -> Result<(), EnvelopeError> {
        self.signers.revoke(id)
    }
    pub fn revoke_capability(&mut self, id: ObjectId) -> Result<(), LocalError> {
        self.policy.revoke_grant(id)
    }
}
