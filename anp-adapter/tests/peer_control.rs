use anp_core::{
    control::{
        AdvertCandidate, DiscoveryRecord, SuiteAllowList, discovery_destination, encode_discovery,
    },
    envelope::{DISCOVERY_RECORD, EnvelopeParts, SignerEnrollment, SignerSet, sign},
    framing::Suite,
    identity::construction2_endpoint_pin,
    local::{
        Clock, ObjectId, SCHEMA_VERSION, Validity,
        authorization::{
            AccessRequest, Authentication, Capability, LocalAuthentication, LocalPolicy, Scope,
        },
        keys::{KeyAlgorithm, KeyProvider},
    },
};
use anp_keys_aws_lc::{AwsLcProofVerifier, VolatileKeyProvider};
use mini_horizon_anp_adapter::{
    peer_control::{InstalledPeer, PeerInstallation},
    *,
};

struct At(u64);
impl Clock for At {
    fn now(&self) -> ClockReading {
        ClockReading::Trusted(self.0)
    }
}
fn oid(n: u8) -> ObjectId {
    ObjectId::new([n; 16]).unwrap()
}

#[test]
fn signed_discovery_remains_control_only() {
    let mut signers = SignerSet::new();
    let mut policy = LocalPolicy::new();
    let local = EndpointId::from_pinned_bytes([8; 48]);
    let auth = LocalAuthentication::from_authenticated_local_operator(local);
    let operator = Authentication::LocalOperator(&auth);
    policy.trust_local_issuer(local, 1).unwrap();
    let mut enroll = |n: u8| {
        let mut keys = VolatileKeyProvider::new();
        let a = keys.generate(KeyAlgorithm::Ed25519).unwrap();
        let b = keys.generate(KeyAlgorithm::MlDsa65).unwrap();
        let classical = keys.public_key(a).unwrap();
        let post_quantum = keys.public_key(b).unwrap();
        let endpoint = EndpointId::from_pinned_bytes(
            construction2_endpoint_pin(&classical, &post_quantum).unwrap(),
        );
        let enrollment = SignerEnrollment {
            id: oid(n),
            endpoint,
            classical,
            post_quantum,
            not_before: 90,
            expires: 180,
        };
        signers.enroll(enrollment.clone()).unwrap();
        let scope = Scope::new("discovery", "inspect", &discovery_destination(endpoint)).unwrap();
        policy.allow_scope(scope.clone()).unwrap();
        let id = oid(n + 10);
        policy
            .grant_from_local_operator(
                Capability {
                    schema_version: SCHEMA_VERSION,
                    id,
                    issuer: local,
                    subject: local,
                    audience: endpoint,
                    scope: scope.clone(),
                    validity: Validity::new(90, 180).unwrap(),
                    policy_epoch: 1,
                    extensions: vec![],
                },
                At(100).now(),
            )
            .unwrap();
        let request = AccessRequest {
            capability_id: id,
            audience: endpoint,
            scope,
        };
        let addr = |port| std::net::SocketAddr::from(([127, 0, 0, n], port));
        let peer = PeerDefinition {
            endpoint,
            candidates: vec![Candidate {
                priority: 1,
                transport: TransportKind::Quic,
                address: addr(443),
            }],
        };
        // A second current signer is valid in the wider registry but
        // excluded by this host's single-identity installation.
        let x = keys.generate(KeyAlgorithm::Ed25519).unwrap();
        let y = keys.generate(KeyAlgorithm::MlDsa65).unwrap();
        signers
            .enroll(SignerEnrollment {
                id: oid(n + 20),
                endpoint,
                classical: keys.public_key(x).unwrap(),
                post_quantum: keys.public_key(y).unwrap(),
                not_before: 90,
                expires: 180,
            })
            .unwrap();
        let record = |seq, port, a, b, id| {
            let r = DiscoveryRecord::try_new(
                endpoint,
                seq,
                95,
                150,
                &[Suite::Primary as u16],
                vec![AdvertCandidate {
                    priority: 1,
                    transport: TransportKind::Quic,
                    address: addr(port),
                }],
            )
            .unwrap();
            sign(
                &keys,
                a,
                b,
                &EnvelopeParts {
                    object_type: DISCOVERY_RECORD,
                    signer_key_id: oid(id),
                    sequence: seq,
                    issued_at: 95,
                    expires: 150,
                    payload: encode_discovery(&r).unwrap(),
                },
            )
            .unwrap()
        };
        (
            peer,
            request,
            enrollment,
            record(1, 443, a, b, n),
            record(2, 443, a, b, n),
            record(3, 444, a, b, n),
            record(2, 443, x, y, n + 20),
        )
    };
    let (peer, p_req, p_key, older, newer, redirect, alias) = enroll(2);
    let (master, m_req, m_key, uplink, _, _, _) = enroll(3);
    let node = Destination::Node(peer.endpoint);
    let wrong_role = Destination::Node(master.endpoint);
    let central = Destination::ArcumHorizon;
    let topology = NodeFabric::new(local, vec![peer], Some(master)).unwrap();
    let mut control = PeerInstallation {
        topology,
        peers: vec![
            InstalledPeer {
                role: node,
                request: p_req,
                enrollment: p_key,
                last_sequence: 1,
            },
            InstalledPeer {
                role: central,
                request: m_req,
                enrollment: m_key,
                last_sequence: 0,
            },
        ],
    }
    .install(
        signers,
        AwsLcProofVerifier,
        policy,
        SuiteAllowList::closed_registry(),
        &At(100),
    )
    .unwrap();
    let at = At(100);
    assert!(matches!(
        control.admit(node, &older, operator, &at),
        Err(anp_core::envelope::EnvelopeError::Replay)
    ));
    assert!(matches!(
        control.admit(node, &alias, operator, &at),
        Err(anp_core::envelope::EnvelopeError::PinMismatch)
    ));
    let mut altered = newer.clone();
    *altered.last_mut().unwrap() ^= 1;
    assert!(control.admit(node, &altered, operator, &at).is_err());
    assert!(control.admit(node, &newer, operator, &At(94)).is_err());
    assert!(control.admit(node, &uplink, operator, &at).is_err());
    assert!(control.admit(wrong_role, &uplink, operator, &at).is_err());
    assert!(
        control
            .admit(node, &newer, Authentication::PendingAnpSession, &at)
            .is_err()
    );
    assert!(control.observe(node, operator, &at).is_err());
    control.admit(node, &newer, operator, &at).unwrap();
    assert!(control.admit(node, &older, operator, &at).is_err());
    assert!(control.admit(node, &redirect, operator, &at).is_err());
    assert_eq!(control.observe(node, operator, &at).unwrap().sequence, 2);
    control.admit(central, &uplink, operator, &at).unwrap();
    assert_eq!(
        control.observe(central, operator, &at).unwrap().signer,
        oid(3)
    );
    assert!(control.observe(node, operator, &At(151)).is_err());
    control.revoke_signer(oid(2)).unwrap();
    assert!(control.observe(node, operator, &at).is_err());
    assert!(control.observe(central, operator, &at).is_ok());
    control.revoke_capability(oid(13)).unwrap();
    assert!(control.observe(central, operator, &at).is_err());
    assert!(remote_transport().is_err());
}

#[test]
fn installation_requires_exact_current_custody() {
    let mut keys = VolatileKeyProvider::new();
    let a = keys.generate(KeyAlgorithm::Ed25519).unwrap();
    let b = keys.generate(KeyAlgorithm::MlDsa65).unwrap();
    let classical = keys.public_key(a).unwrap();
    let post_quantum = keys.public_key(b).unwrap();
    let endpoint = EndpointId::from_pinned_bytes(
        construction2_endpoint_pin(&classical, &post_quantum).unwrap(),
    );
    let record = SignerEnrollment {
        id: oid(1),
        endpoint,
        classical,
        post_quantum,
        not_before: 90,
        expires: 180,
    };
    let install = |enrollment: SignerEnrollment, signers: SignerSet, now, role, op| {
        let peer = PeerDefinition {
            endpoint,
            candidates: vec![Candidate {
                priority: 1,
                transport: TransportKind::Quic,
                address: ([127, 0, 0, 1], 443).into(),
            }],
        };
        let topology =
            NodeFabric::new(EndpointId::from_pinned_bytes([8; 48]), vec![], Some(peer)).unwrap();
        let request = AccessRequest {
            capability_id: oid(2),
            audience: endpoint,
            scope: Scope::new("discovery", op, &discovery_destination(endpoint)).unwrap(),
        };
        PeerInstallation {
            topology,
            peers: vec![InstalledPeer {
                role,
                request,
                enrollment,
                last_sequence: 0,
            }],
        }
        .install(
            signers,
            AwsLcProofVerifier,
            LocalPolicy::new(),
            SuiteAllowList::closed_registry(),
            &At(now),
        )
        .is_ok()
    };
    let enrolled = || {
        let mut s = SignerSet::new();
        s.enroll(record.clone()).unwrap();
        s
    };
    let m = Destination::ArcumHorizon;
    assert!(install(record.clone(), enrolled(), 100, m, "inspect"));
    assert!(!install(
        record.clone(),
        SignerSet::new(),
        100,
        m,
        "inspect"
    ));
    let mut revoked = enrolled();
    revoked.revoke(oid(1)).unwrap();
    assert!(!install(record.clone(), revoked, 100, m, "inspect"));
    assert!(!install(record.clone(), enrolled(), 180, m, "inspect"));
    assert!(!install(
        record.clone(),
        enrolled(),
        100,
        Destination::Node(endpoint),
        "inspect"
    ));
    assert!(!install(record.clone(), enrolled(), 100, m, "write"));
    let mut altered = record.clone();
    altered.expires += 1;
    assert!(!install(altered, enrolled(), 100, m, "inspect"));
    let mut swapped = record.clone();
    let other = keys.generate(KeyAlgorithm::Ed25519).unwrap();
    swapped.classical = keys.public_key(other).unwrap();
    let mut incorrect = SignerSet::new();
    incorrect.enroll(swapped.clone()).unwrap();
    assert!(!install(swapped, incorrect, 100, m, "inspect"));
}
