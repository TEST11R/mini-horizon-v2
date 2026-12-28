//! Local routing metadata inside Mini Horizon V2. A route never grants execution.
//! No QUIC adapter, socket, credential issuer or forwarding path is linked here.
#![forbid(unsafe_code)]

#[cfg(feature = "draft-quic")]
pub mod draft_quic;
pub mod peer_control;

pub use anp_core::local::{
    ClockReading, EndpointId, LocalError,
    discovery::{Candidate, PeerDefinition, TransportKind},
};
use anp_core::local::{SCHEMA_VERSION, discovery::ConfiguredPeers};
pub use mh_profile::{NetworkProfile, ProfileError, ProfileOffer};
use std::convert::Infallible;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Destination {
    Local,
    Node(EndpointId),
    ArcumHorizon,
}

/// Operator-configured topology. Master coordination is a separate destination,
/// never a fallback for a missing node or a source of local Guard grants.
pub struct NodeFabric {
    local: EndpointId,
    master: Option<EndpointId>,
    configured: ConfiguredPeers,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub source: EndpointId,
    pub destination: Destination,
    pub target: EndpointId,
    pub candidates: Vec<Candidate>,
}

impl NodeFabric {
    pub fn new(
        local: EndpointId,
        mut peers: Vec<PeerDefinition>,
        master: Option<PeerDefinition>,
    ) -> Result<Self, LocalError> {
        let master_id = master.as_ref().map(|m| m.endpoint);
        peers.extend(master);
        if local.as_bytes() == &[0; 48]
            || peers
                .iter()
                .any(|p| p.endpoint == local || p.endpoint.as_bytes() == &[0; 48])
        {
            return Err(LocalError::InvalidInput);
        }
        let configured = ConfiguredPeers::from_local_config(SCHEMA_VERSION, peers)?;
        Ok(Self {
            local,
            master: master_id,
            configured,
        })
    }

    pub fn propose(
        &self,
        destination: Destination,
        now: ClockReading,
    ) -> Result<Proposal, LocalError> {
        let target = match destination {
            Destination::Local => {
                return Ok(Proposal {
                    source: self.local,
                    destination,
                    target: self.local,
                    candidates: vec![],
                });
            }
            Destination::Node(id) if Some(id) == self.master || id == self.local => {
                return Err(LocalError::Denied);
            }
            Destination::Node(id) => id,
            Destination::ArcumHorizon => self.master.ok_or(LocalError::NotFound)?,
        };
        now.seconds()?;
        let resolved = self.configured.lookup(target)?;
        resolved.validate_for_use(target, now)?;
        Ok(Proposal {
            source: self.local,
            destination,
            target,
            candidates: resolved.peer.candidates,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransportStatus {
    pub upstream: mh_anp::AnpInspection,
    pub binding: mh_anp::AnpBinding,
    pub profile: Result<NetworkProfile, ProfileError>,
    pub identity_frozen: bool,
}

pub fn inspect(offer: ProfileOffer) -> TransportStatus {
    TransportStatus {
        upstream: mh_anp::inspection(),
        binding: mh_anp::binding(),
        profile: mh_profile::negotiate(mh_profile::NegotiationPolicy::production(), offer),
        identity_frozen: anp_core::release_gate::ReleaseGate::IDENTITY_BINDING_FROZEN,
    }
}

/// HOLD is intentional even if an upstream constant changes. A future
/// transport requires separate qualification and a new implementation.
pub fn remote_transport() -> Result<Infallible, mh_anp::DraftError> {
    match mh_anp::binding() {
        mh_anp::AnpBinding::NotWired { .. } => Err(mh_anp::DraftError::TransportClosed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(n: u8) -> EndpointId {
        EndpointId::from_pinned_bytes([n; 48])
    }
    fn peer(n: u8) -> PeerDefinition {
        PeerDefinition {
            endpoint: id(n),
            candidates: vec![Candidate {
                priority: 1,
                transport: TransportKind::Quic,
                address: format!("192.0.2.{n}:443").parse().unwrap(),
            }],
        }
    }
    #[test]
    fn peer_links_are_direct_and_master_is_separate() {
        let now = ClockReading::Trusted(100);
        for (a, b) in [(1, 2), (2, 1)] {
            let f = NodeFabric::new(id(a), vec![peer(b)], Some(peer(3))).unwrap();
            let route = f.propose(Destination::Node(id(b)), now).unwrap();
            assert_eq!((route.source, route.target), (id(a), id(b)));
            assert_eq!(route.candidates, peer(b).candidates);
            assert_eq!(
                f.propose(Destination::ArcumHorizon, now).unwrap().target,
                id(3)
            );
            assert_eq!(
                f.propose(Destination::Node(id(3)), now),
                Err(LocalError::Denied)
            );
            assert_eq!(
                f.propose(Destination::Node(id(4)), now),
                Err(LocalError::NotFound)
            );
            assert_eq!(
                f.propose(Destination::Node(id(b)), ClockReading::Unavailable),
                Err(LocalError::ClockUnavailable)
            );
        }
    }
    #[test]
    fn standalone_has_no_implicit_uplink() {
        let f = NodeFabric::new(id(1), vec![], None).unwrap();
        assert!(
            f.propose(Destination::Local, ClockReading::Unavailable)
                .unwrap()
                .candidates
                .is_empty()
        );
        assert_eq!(
            f.propose(Destination::ArcumHorizon, ClockReading::Trusted(1)),
            Err(LocalError::NotFound)
        );
        assert!(NodeFabric::new(id(1), vec![peer(1)], None).is_err());
        assert!(NodeFabric::new(id(1), vec![peer(2)], Some(peer(2))).is_err());
        let mut invalid = peer(2);
        invalid.candidates.clear();
        assert!(NodeFabric::new(id(1), vec![invalid], None).is_err());
    }
    #[test]
    fn canonical_control_never_opens_a_transport() {
        let status = inspect(ProfileOffer {
            hybrid: true,
            laboratory: true,
        });
        assert_eq!(
            status.upstream.commit,
            "d1d754c1c2b9490b78da8b6db2d8d20629683f0c"
        );
        assert!(!status.upstream.anp_ready_constant);
        assert!(!status.identity_frozen);
        assert_eq!(status.profile, Err(ProfileError::HybridUnwired));
        assert_eq!(
            inspect(ProfileOffer {
                hybrid: false,
                laboratory: true
            })
            .profile,
            Err(ProfileError::DowngradeRejected)
        );
        let stop = mh_anp::exchange_until_unreviewed_proof().unwrap();
        assert!(!stop.transport_opened && !stop.proof_reviewed);
        assert_eq!(
            mh_anp::open_data_plane(),
            Err(mh_anp::DraftError::TransportClosed)
        );
        assert_eq!(remote_transport(), Err(mh_anp::DraftError::TransportClosed));
    }
}
