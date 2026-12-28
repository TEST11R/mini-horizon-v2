//! Process-local discovery checks. No data plane, relay or AMF grant.
use crate::{Destination, NodeFabric, Proposal};
use anp_core::{
    control::{
        AdvertCandidate, LoopbackPeers, SuiteAllowList, discovery_destination, verify_discovery,
    },
    envelope::{EnvelopeError, SignerEnrollment, SignerSet},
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
    custody: Option<Custody>,
    installed: Option<Vec<(ObjectId, u64)>>,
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
                || request.scope.service() != "discovery"
                || request.scope.operation() != "inspect"
                || request.scope.destination() != discovery_destination(endpoint)
                || topology.configured.lookup(endpoint).is_err()
                || !ids.insert(request.capability_id)
                || !targets.insert(endpoint)
            {
                return Err(EnvelopeError::AdmissionDenied);
            }
        }
        Ok(Self {
            installed: None,
            custody: None,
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
        if let Some(c) = &self.custody {
            c.live(index)?;
        }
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
        if let Some(pins) = &self.installed {
            let (signer, floor) = pins[i];
            if proof.signer() != signer {
                return Err(EnvelopeError::PinMismatch);
            }
            if proof.sequence() <= floor {
                return Err(EnvelopeError::Replay);
            }
        }
        let seq = proof.sequence();
        self.admitted.admit(
            &self.signers,
            proof,
            &self.policy,
            auth,
            &self.bindings[i].1,
            clock,
        )?;
        if let Some(c) = &mut self.custody {
            c.commit(i, Some(seq))?;
        }
        Ok(())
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
        if let Some(c) = &self.custody
            && c.live(i)? != peer.sequence
        {
            return Err(EnvelopeError::Replay);
        }
        Ok(Observation {
            proposal,
            sequence: peer.sequence,
            signer: peer.signer,
        })
    }
    pub fn revoke_signer(&mut self, id: ObjectId) -> Result<(), EnvelopeError> {
        if let Some(c) = &mut self.custody {
            let i = self
                .installed
                .as_ref()
                .and_then(|p| p.iter().position(|v| v.0 == id))
                .ok_or(EnvelopeError::AdmissionDenied)?;
            c.commit(i, None)?;
        }
        self.signers.revoke(id)
    }
    pub fn revoke_capability(&mut self, id: ObjectId) -> Result<(), LocalError> {
        if let Some(c) = &mut self.custody {
            let i = self
                .bindings
                .iter()
                .position(|v| v.1.capability_id == id)
                .ok_or(LocalError::Denied)?;
            c.commit(i, None).map_err(|_| LocalError::Denied)?;
        }
        self.policy.revoke_grant(id)
    }
}

/// Trusted installer input. Load from independently authenticated operator
/// custody, never from the advertisement. Use zero only at first enrollment.
/// The host must retain the last accepted sequence and revocations across
/// restart. This adapter does not provide a persistent store.
pub struct InstalledPeer {
    pub role: Destination,
    pub request: AccessRequest,
    pub enrollment: SignerEnrollment,
    pub last_sequence: u64,
}

/// Strict single-identity profile for hosts using the canonical exporter pin
/// for both discovery and transport. Delegated signers require separate review.
/// No network access, enrollment, capability issuance or readiness transition.
pub struct PeerInstallation {
    pub topology: NodeFabric,
    pub peers: Vec<InstalledPeer>,
}

impl PeerInstallation {
    pub fn install<V: ProofVerifier>(
        self,
        mut signers: SignerSet,
        verifier: V,
        policy: LocalPolicy,
        suites: SuiteAllowList,
        clock: &impl Clock,
    ) -> Result<PeerControl<V>, EnvelopeError> {
        use anp_core::identity::construction2_endpoint_pin;
        if self.peers.is_empty() {
            return Err(EnvelopeError::AdmissionDenied);
        }
        let now = clock.now();
        let mut bindings = Vec::new();
        let mut pins = Vec::new();
        for peer in self.peers {
            let e = peer.enrollment;
            if peer.last_sequence == u64::MAX
                || peer.request.audience != e.endpoint
                || e.endpoint.as_bytes()
                    != &construction2_endpoint_pin(&e.classical, &e.post_quantum)?
            {
                return Err(EnvelopeError::PinMismatch);
            }
            // Require an existing, live record first. Canonical re-enrollment
            // is idempotent only for identical keys, endpoint and validity.
            signers.require_current(e.id, e.endpoint, now)?;
            pins.push((e.id, peer.last_sequence));
            signers.enroll(e)?;
            bindings.push((peer.role, peer.request));
        }
        let mut control =
            PeerControl::new(self.topology, signers, verifier, policy, suites, bindings)?;
        control.installed = Some(pins);
        Ok(control)
    }
}

/// One pre-enrolled host slot. Implement on the trusted side of the store
/// boundary. The witness is the last committed tag held independently of
/// the restorable row. Missing, ambiguous or unavailable reads must error.
/// Serialize writers, compare BOTH values and durably advance both before
/// success. Torn commits must remain unavailable until operator recovery.
/// Never seed an empty slot from a restore request or a caller's backup.
pub trait HostCheckpoint: Send + Sync {
    fn read(&self) -> Result<(Vec<u8>, [u8; 32]), CustodyUnavailable>;
    fn compare_put(&self, expected: &[u8], replacement: &[u8]) -> Result<(), CustodyUnavailable>;
}

#[derive(Debug)]
pub struct CustodyUnavailable;

use aws_lc_rs::hmac;
const DOMAIN: &[u8] = b"mh-v2/anp/peer-custody/v1\0";
struct Custody {
    port: Box<dyn HostCheckpoint>,
    key: hmac::Key,
    current: Vec<u8>,
    offset: usize,
    failed: bool,
}
fn seal(key: &hmac::Key, body: &mut Vec<u8>) {
    body.extend_from_slice(hmac::sign(key, body).as_ref());
}
impl Custody {
    fn check(&self) -> Result<(), EnvelopeError> {
        if self.failed {
            return Err(EnvelopeError::AdmissionDenied);
        }
        let (row, witness) = self
            .port
            .read()
            .map_err(|_| EnvelopeError::AdmissionDenied)?;
        if row.len() != self.current.len() {
            return Err(EnvelopeError::AdmissionDenied);
        }
        let (body, tag) = row.split_at(row.len() - 32);
        hmac::verify(&self.key, body, tag).map_err(|_| EnvelopeError::AdmissionDenied)?;
        if tag != witness || row != self.current {
            return Err(EnvelopeError::Replay);
        }
        Ok(())
    }
    fn state(&self, i: usize) -> Result<(u64, bool), EnvelopeError> {
        let pos = self.offset + 9 * i;
        let n = u64::from_be_bytes(
            self.current[pos..pos + 8]
                .try_into()
                .map_err(|_| EnvelopeError::Malformed)?,
        );
        match self.current[pos + 8] {
            0 => Ok((n, false)),
            1 => Ok((n, true)),
            _ => Err(EnvelopeError::Malformed),
        }
    }
    fn live(&self, i: usize) -> Result<u64, EnvelopeError> {
        self.check()?;
        let (n, revoked) = self.state(i)?;
        if revoked {
            return Err(EnvelopeError::Revoked);
        }
        Ok(n)
    }
    fn commit(&mut self, i: usize, next: Option<u64>) -> Result<(), EnvelopeError> {
        // No exposure after an uncertain commit, including a failed veto.
        let check = self.check();
        self.failed = true;
        check?;
        let mut row = self.current[..self.current.len() - 32].to_vec();
        let pos = self.offset + 9 * i;
        if let Some(n) = next {
            let (old, revoked) = self.state(i)?;
            if revoked || n <= old {
                return Err(EnvelopeError::Replay);
            }
            row[pos..pos + 8].copy_from_slice(&n.to_be_bytes());
        } else {
            // Either signer or capability revocation permanently vetoes
            // this exact binding, even with old operator inputs on reopen.
            row[pos + 8] = 1;
        }
        seal(&self.key, &mut row);
        if row != self.current {
            self.port
                .compare_put(&self.current, &row)
                .map_err(|_| EnvelopeError::AdmissionDenied)?;
            self.current = row;
        }
        self.failed = false;
        if let Err(e) = self.check() {
            self.failed = true;
            return Err(e);
        }
        Ok(())
    }
}

/// A validated but inaccessible installation for first enrollment or restart.
/// This profile fixes peer order. Changes require explicit history migration.
pub struct CustodiedInstallation<V> {
    control: PeerControl<V>,
    key: hmac::Key,
    prefix: Vec<u8>,
}
impl PeerInstallation {
    pub fn prepare_custody<V: ProofVerifier>(
        self,
        signers: SignerSet,
        verifier: V,
        policy: LocalPolicy,
        suites: SuiteAllowList,
        clock: &impl Clock,
        secret: &[u8; 32],
    ) -> Result<CustodiedInstallation<V>, EnvelopeError> {
        if secret == &[0; 32] {
            return Err(EnvelopeError::AdmissionDenied);
        }
        let mut prefix = DOMAIN.to_vec();
        prefix.extend_from_slice(self.topology.local.as_bytes());
        prefix.extend_from_slice(&(self.peers.len() as u64).to_be_bytes());
        for p in &self.peers {
            prefix.push(u8::from(p.role == Destination::ArcumHorizon));
            prefix.extend_from_slice(p.enrollment.endpoint.as_bytes());
            prefix.extend_from_slice(p.enrollment.id.as_bytes());
            prefix.extend_from_slice(p.request.capability_id.as_bytes());
            prefix.extend_from_slice(&p.enrollment.not_before.to_be_bytes());
            prefix.extend_from_slice(&p.enrollment.expires.to_be_bytes());
        }
        let control = self.install(signers, verifier, policy, suites, clock)?;
        Ok(CustodiedInstallation {
            control,
            key: hmac::Key::new(hmac::HMAC_SHA256, secret),
            prefix,
        })
    }
}
impl<V: ProofVerifier> CustodiedInstallation<V> {
    /// Separate operator enrollment only. The independent host must ensure
    /// create-once semantics even when the primary row has been deleted.
    /// Retain the final 32 bytes separately as the initial witness.
    pub fn enrollment_row(&self) -> Result<Vec<u8>, EnvelopeError> {
        let mut body = self.prefix.clone();
        for (_, floor) in self
            .control
            .installed
            .as_ref()
            .ok_or(EnvelopeError::AdmissionDenied)?
        {
            body.extend_from_slice(&floor.to_be_bytes());
            body.push(0);
        }
        seal(&self.key, &mut body);
        Ok(body)
    }
    pub fn restore(
        mut self,
        port: Box<dyn HostCheckpoint>,
    ) -> Result<PeerControl<V>, EnvelopeError> {
        let (current, witness) = port.read().map_err(|_| EnvelopeError::AdmissionDenied)?;
        let pins = self
            .control
            .installed
            .as_mut()
            .ok_or(EnvelopeError::AdmissionDenied)?;
        if current.len() != self.prefix.len() + 9 * pins.len() + 32
            || !current.ends_with(&witness)
            || !current.starts_with(&self.prefix)
        {
            return Err(EnvelopeError::AdmissionDenied);
        }
        let c = Custody {
            port,
            key: self.key,
            current,
            offset: self.prefix.len(),
            failed: false,
        };
        c.check()?;
        for (i, (_, floor)) in pins.iter_mut().enumerate() {
            let (n, _) = c.state(i)?;
            if n < *floor {
                return Err(EnvelopeError::Replay);
            }
            *floor = n;
        }
        self.control.custody = Some(c);
        Ok(self.control)
    }
}
