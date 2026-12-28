#![cfg(feature = "draft-quic")]
use anp_core::{
    control::{
        AdvertCandidate, DiscoveryRecord, SuiteAllowList, discovery_destination, encode_discovery,
    },
    control_lifecycle::Event,
    envelope::{DISCOVERY_RECORD, EnvelopeParts, SignerEnrollment, SignerSet, sign},
    framing::{Frame, FrameType, Suite},
    local::{
        Clock, ObjectId, SCHEMA_VERSION, Validity,
        authorization::{
            AccessRequest, Authentication, Capability, LocalAuthentication, LocalPolicy, Scope,
        },
        keys::{KeyAlgorithm, KeyHandle, KeyProvider},
    },
};
use anp_keys_aws_lc::{AwsLcProofVerifier, VolatileKeyProvider};
use anp_transport_quic::{DraftIdentity, TlsCredentials};
use mini_horizon_anp_adapter::{
    draft_quic::{self, DraftProvisioning},
    peer_control::PeerControl,
    *,
};
use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    KeyUsagePurpose,
};
use rustls::{RootCertStore, pki_types::PrivatePkcs8KeyDer};
use std::{net::SocketAddr, sync::Arc, time::Duration};

struct At(u64);
impl Clock for At {
    fn now(&self) -> ClockReading {
        ClockReading::Trusted(self.0)
    }
}
fn oid(v: u8) -> ObjectId {
    ObjectId::new([v; 16]).unwrap()
}
fn bind() -> SocketAddr {
    ([127, 0, 0, 1], 0).into()
}
struct Identity {
    keys: Arc<VolatileKeyProvider>,
    c: KeyHandle,
    p: KeyHandle,
    draft: Arc<DraftIdentity<VolatileKeyProvider>>,
}
impl Identity {
    fn new() -> Self {
        let mut keys = VolatileKeyProvider::new();
        let c = keys.generate(KeyAlgorithm::Ed25519).unwrap();
        let p = keys.generate(KeyAlgorithm::MlDsa65).unwrap();
        let keys = Arc::new(keys);
        let draft = Arc::new(DraftIdentity::new(keys.clone(), c, p).unwrap());
        Self { keys, c, p, draft }
    }
    fn id(&self) -> EndpointId {
        EndpointId::from_pinned_bytes(self.draft.pin())
    }
}
fn tls() -> (TlsCredentials, TlsCredentials) {
    let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let issuer = CertifiedIssuer::self_signed(ca, KeyPair::generate().unwrap()).unwrap();
    let make = |name: &str, usage| {
        let mut p = CertificateParams::new(vec![name.into()]).unwrap();
        p.extended_key_usages = vec![usage];
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        let key = KeyPair::generate().unwrap();
        let cert = p.signed_by(&key, &issuer).unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(issuer.der().clone()).unwrap();
        TlsCredentials {
            certificate_chain: vec![cert.der().clone()],
            private_key: PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            peer_roots: roots,
        }
    };
    (
        make("localhost", ExtendedKeyUsagePurpose::ServerAuth),
        make("lab-client.invalid", ExtendedKeyUsagePurpose::ClientAuth),
    )
}
fn open(id: u32) -> Frame {
    let mut payload = Vec::new();
    for field in [b"service".as_slice(), b"inspect", b"destination"] {
        payload.extend_from_slice(&(field.len() as u16).to_be_bytes());
        payload.extend_from_slice(field);
    }
    payload.extend_from_slice(&1u32.to_be_bytes());
    payload.push(1);
    Frame::new(FrameType::Open, id, &payload).unwrap()
}
fn directory(
    local: &Identity,
    remote: &Identity,
    master: bool,
    address: SocketAddr,
) -> (
    PeerControl<AwsLcProofVerifier>,
    Destination,
    LocalAuthentication,
) {
    let role = if master {
        Destination::ArcumHorizon
    } else {
        Destination::Node(remote.id())
    };
    let peer = PeerDefinition {
        endpoint: remote.id(),
        candidates: vec![Candidate {
            priority: 1,
            transport: TransportKind::Quic,
            address,
        }],
    };
    let (nodes, central) = if master {
        (vec![], Some(peer))
    } else {
        (vec![peer], None)
    };
    let fabric = NodeFabric::new(local.id(), nodes, central).unwrap();
    let mut signers = SignerSet::new();
    signers
        .enroll(SignerEnrollment {
            id: oid(2),
            endpoint: remote.id(),
            classical: remote.keys.public_key(remote.c).unwrap(),
            post_quantum: remote.keys.public_key(remote.p).unwrap(),
            not_before: 90,
            expires: 180,
        })
        .unwrap();
    let mut policy = LocalPolicy::new();
    policy.trust_local_issuer(local.id(), 1).unwrap();
    let scope = Scope::new("discovery", "inspect", &discovery_destination(remote.id())).unwrap();
    policy.allow_scope(scope.clone()).unwrap();
    policy
        .grant_from_local_operator(
            Capability {
                schema_version: SCHEMA_VERSION,
                id: oid(12),
                issuer: local.id(),
                subject: local.id(),
                audience: remote.id(),
                scope: scope.clone(),
                validity: Validity::new(90, 180).unwrap(),
                policy_epoch: 1,
                extensions: vec![],
            },
            At(100).now(),
        )
        .unwrap();
    let mut peers = PeerControl::new(
        fabric,
        signers,
        AwsLcProofVerifier,
        policy,
        SuiteAllowList::closed_registry(),
        vec![(
            role,
            AccessRequest {
                capability_id: oid(12),
                audience: remote.id(),
                scope,
            },
        )],
    )
    .unwrap();
    let auth = LocalAuthentication::from_authenticated_local_operator(local.id());
    let op = Authentication::LocalOperator(&auth);
    let record = DiscoveryRecord::try_new(
        remote.id(),
        1,
        95,
        150,
        &[Suite::Primary as u16],
        vec![AdvertCandidate {
            priority: 1,
            transport: TransportKind::Quic,
            address,
        }],
    )
    .unwrap();
    let bytes = sign(
        remote.keys.as_ref(),
        remote.c,
        remote.p,
        &EnvelopeParts {
            object_type: DISCOVERY_RECORD,
            signer_key_id: oid(2),
            sequence: 1,
            issued_at: 95,
            expires: 150,
            payload: encode_discovery(&record).unwrap(),
        },
    )
    .unwrap();
    peers.admit(role, &bytes, op, &At(100)).unwrap();
    if master {
        assert!(
            peers
                .observe(Destination::Node(remote.id()), op, &At(100))
                .is_err()
        );
    }
    (peers, role, auth)
}
async fn exercise(local: &Identity, remote: &Identity, master: bool) {
    use draft_quic::{DraftReceiver, ReceiverMode};
    let (server_tls, client_tls) = tls();
    // Independent synthetic discovery advert for the caller, never dialed.
    let (mut inbound, _, operator) =
        directory(remote, local, false, ([127, 0, 0, 1], 32101).into());
    let auth = Authentication::LocalOperator(&operator);
    let mode = if master {
        ReceiverMode::ArcumHorizon
    } else {
        ReceiverMode::Node
    };
    assert!(
        DraftReceiver::bind(
            ReceiverMode::default(),
            &inbound,
            local.id(),
            auth,
            &At(100),
            remote.draft.clone(),
            tls().0
        )
        .is_err()
    );
    assert!(
        DraftReceiver::bind(
            mode,
            &inbound,
            local.id(),
            auth,
            &At(100),
            local.draft.clone(),
            tls().0
        )
        .is_err()
    );
    let server = DraftReceiver::bind(
        mode,
        &inbound,
        local.id(),
        auth,
        &At(100),
        remote.draft.clone(),
        server_tls,
    )
    .unwrap();
    assert!(server.status(&inbound, auth, &At(151)).is_err());
    let status = server.status(&inbound, auth, &At(100)).unwrap();
    assert_eq!(
        (status.mode, status.local, status.peer, status.sequence),
        (mode, remote.id(), local.id(), 1)
    );
    assert!(status.bound.ip().is_loopback());
    let (mut peers, role, client) = directory(local, remote, master, status.bound);
    let op = Authentication::LocalOperator(&client);
    let (done, ready) = tokio::sync::oneshot::channel();
    let responder = async {
        let mut channel = server.accept(&inbound, auth, &At(100)).await.unwrap();
        assert_eq!(
            channel.receive(&inbound, auth, &At(100)).await.unwrap().1,
            Event::OpenRecorded { request_id: 1 }
        );
        channel
            .send(
                &inbound,
                auth,
                &At(100),
                &Frame::new(FrameType::Decision, 1, &[0, 0, 0, 1]).unwrap(),
            )
            .await
            .unwrap();
        ready.await.unwrap();
        inbound.revoke_capability(oid(12)).unwrap();
        assert!(matches!(
            channel.receive(&inbound, auth, &At(100)).await,
            Err(draft_quic::DraftPeerError::Discovery(_))
        ));
        assert!(channel.is_closed());
    };
    let initiator = async {
        let mut channel = draft_quic::connect(
            &peers,
            role,
            op,
            &At(100),
            DraftProvisioning {
                identity: local.draft.clone(),
                tls: client_tls,
                bind: bind(),
                server_name: "localhost".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(channel.target(), remote.id());
        assert_eq!(channel.role(), role);
        assert_eq!(
            channel.send(&peers, op, &At(100), &open(1)).await.unwrap(),
            Event::OpenRecorded { request_id: 1 }
        );
        assert_eq!(
            channel.receive(&peers, op, &At(100)).await.unwrap().1,
            Event::DecisionRecorded {
                request_id: 1,
                allowed: false,
                reason: 1
            }
        );
        done.send(()).unwrap();
        peers.revoke_signer(oid(2)).unwrap();
        assert!(channel.send(&peers, op, &At(100), &open(2)).await.is_err());
        assert!(channel.is_closed());
    };
    tokio::time::timeout(Duration::from_secs(15), async {
        tokio::join!(responder, initiator);
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn direct_nodes_and_distinct_master_are_draft_control_only() {
    let a = Identity::new();
    let b = Identity::new();
    let c = Identity::new();
    exercise(&a, &b, false).await;
    exercise(&b, &a, false).await;
    exercise(&a, &c, true).await;
    assert!(remote_transport().is_err());
}
