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

// Single writer, synthetic independent witness, no production storage claim.
use mini_horizon_anp_adapter::peer_control::{CustodyUnavailable, HostCheckpoint};
use std::{fs, io::Write, path::PathBuf};
#[derive(Clone)]
struct Files(PathBuf, bool);
impl Files {
    fn write(&self, name: &str, data: &[u8]) {
        let mut f = fs::File::create(self.0.join(name)).unwrap();
        f.write_all(data).unwrap();
        f.sync_all().unwrap();
    }
    fn seed(&self, row: &[u8]) {
        self.write("row", row);
        self.write("witness", &row[row.len() - 32..]);
    }
}
impl HostCheckpoint for Files {
    fn read(&self) -> Result<(Vec<u8>, [u8; 32]), CustodyUnavailable> {
        Ok((
            fs::read(self.0.join("row")).map_err(|_| CustodyUnavailable)?,
            fs::read(self.0.join("witness"))
                .map_err(|_| CustodyUnavailable)?
                .try_into()
                .map_err(|_| CustodyUnavailable)?,
        ))
    }
    fn compare_put(&self, expected: &[u8], replacement: &[u8]) -> Result<(), CustodyUnavailable> {
        let (old, w) = self.read()?;
        if old != expected || w != expected[expected.len() - 32..] {
            return Err(CustodyUnavailable);
        }
        self.write("row", replacement);
        if self.1 {
            return Err(CustodyUnavailable);
        }
        self.write("witness", &replacement[replacement.len() - 32..]);
        Ok(())
    }
}

#[test]
fn durable_restart_preserves_exact_floors_and_vetoes() {
    let local = EndpointId::from_pinned_bytes([8; 48]);
    let auth = LocalAuthentication::from_authenticated_local_operator(local);
    let operator = Authentication::LocalOperator(&auth);

    let n = 2;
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

    let addr = |port| std::net::SocketAddr::from(([127, 0, 0, n], port));
    let peer = PeerDefinition {
        endpoint,
        candidates: vec![Candidate {
            priority: 1,
            transport: TransportKind::Quic,
            address: addr(443),
        }],
    };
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

    let role = Destination::Node(endpoint);
    let at = At(100);
    let prepare = |key: u8, floor: u64, master: bool| {
        let mut signers = SignerSet::new();
        signers.enroll(enrollment.clone()).unwrap();
        let mut policy = LocalPolicy::new();
        policy.trust_local_issuer(local, 1).unwrap();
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

        let (nodes, uplink, role) = if master {
            (vec![], Some(peer.clone()), Destination::ArcumHorizon)
        } else {
            (vec![peer.clone()], None, role)
        };
        PeerInstallation {
            topology: NodeFabric::new(local, nodes, uplink).unwrap(),
            peers: vec![InstalledPeer {
                role,
                request,
                enrollment: enrollment.clone(),
                last_sequence: floor,
            }],
        }
        .prepare_custody(
            signers,
            AwsLcProofVerifier,
            policy,
            SuiteAllowList::closed_registry(),
            &at,
            &[key; 32],
        )
        .unwrap()
    };
    let dir = std::env::temp_dir().join(format!(
        "mh-custody-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let f = Files(dir.clone(), false);
    let open = || prepare(9, 0, false).restore(Box::new(f.clone()));
    assert!(open().is_err());
    let initial = prepare(9, 0, false).enrollment_row().unwrap();
    f.seed(&initial);
    assert!(prepare(8, 0, false).restore(Box::new(f.clone())).is_err());
    assert!(prepare(9, 1, false).restore(Box::new(f.clone())).is_err());
    assert!(prepare(9, 0, true).restore(Box::new(f.clone())).is_err());
    let one = record(1, 443, a, b, n);
    let two = record(2, 443, a, b, n);
    let mut live = open().unwrap();
    live.admit(role, &one, operator, &at).unwrap();
    let first = f.read().unwrap().0;
    let mut restarted = open().unwrap();
    assert!(matches!(
        restarted.admit(role, &one, operator, &at),
        Err(anp_core::envelope::EnvelopeError::Replay)
    ));
    restarted.admit(role, &two, operator, &at).unwrap();
    assert!(live.observe(role, operator, &at).is_err());
    drop(live);
    drop(restarted);
    let second = f.read().unwrap().0;
    f.write("row", &first);
    assert!(open().is_err());
    let mut altered = second.clone();
    let k = altered.len() - 33;
    altered[k] ^= 1;
    f.write("row", &altered);
    assert!(open().is_err());
    f.write("row", &second);
    let three = record(3, 443, a, b, n);
    for signer in [true, false] {
        // Separate simulated stores starting from the same verified checkpoint.
        let branch = dir.join(if signer { "signer" } else { "capability" });
        fs::create_dir(&branch).unwrap();
        let port = Files(branch, false);
        port.seed(&second);
        let reopen = || {
            prepare(9, 0, false)
                .restore(Box::new(port.clone()))
                .unwrap()
        };
        let mut ctrl = reopen();
        if signer {
            ctrl.revoke_signer(oid(n)).unwrap()
        } else {
            ctrl.revoke_capability(oid(n + 10)).unwrap()
        }
        drop(ctrl);
        assert!(matches!(
            reopen().admit(role, &three, operator, &at),
            Err(anp_core::envelope::EnvelopeError::Revoked)
        ));
    }
    let mut torn = prepare(9, 0, false)
        .restore(Box::new(Files(dir.clone(), true)))
        .unwrap();
    assert!(torn.admit(role, &three, operator, &at).is_err());
    assert!(torn.observe(role, operator, &at).is_err());
    assert!(open().is_err());
    fs::remove_dir_all(dir).unwrap();
}
