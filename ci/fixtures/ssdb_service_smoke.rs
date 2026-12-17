//! Opt-in canonical client/service probe. Builds against the pinned upstream
//! workspace and uses isolated temporary state, never a production service.
use libssdb::client::Change;
use libssdb::client::{
    Endpoint, Error, Outcome, Profile, Scalar, ScalarRef, Session, decode_scalars,
};
use ssdb_reception::deploy;
use std::num::NonZeroU64;

use ed25519_dalek::{Signer, SigningKey};
use mini_horizon_v2::contracts::{
    CapabilityId, ClientId, InstallationId, NativeHostId, OperationId, PackageId, ProviderId,
    PublisherId, PublisherKeyId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::provider_package::{
    PackageManifest, PublisherTrust, Quarantine,
    launch::{
        LaunchApproval, LaunchAudit, LaunchAuditFailure, LaunchAuthority, LaunchError,
        LaunchRefusal, LaunchScope, with_authorized_image,
    },
    supervised_health::{PackageContext, ProbeSupervisor},
    verify,
};
use mini_horizon_v2::provider_wire::unix::{Health, linux_peer::ExpectedPeer};
use mini_horizon_v2::recovery::{
    FenceConfirmationError, QueuedFenceError, QueuedFenceReceipt, QueuedFenceWrite, RecordedState,
    RecoveredRow, TaskKey, confirm_queued_fence, plan_scope,
};
use sha2::{Digest, Sha256};
use std::num::{NonZeroU32, NonZeroU128, NonZeroUsize};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
#[path = "v2_support/isolation.rs"]
mod isolation;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct Shutdown<'a>(&'a AtomicBool);
impl Drop for Shutdown<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn await_socket(socket: &Path, exit: &Receiver<String>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        if let Ok(reason) = exit.try_recv() {
            panic!("private fixture exited before opening its socket: {reason}");
        }
        assert!(
            Instant::now() < deadline,
            "private fixture socket did not open"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn with_service<T>(deployment: &Path, apps: &[&str], check: impl FnOnce() -> T) -> T {
    let shutdown = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let stop = Shutdown(&shutdown);
        let (sender, exit) = sync_channel(1);
        let flag = &shutdown;
        let server = scope.spawn(move || {
            let outcome = deploy::serve(deployment, flag);
            let reason = outcome
                .as_ref()
                .err()
                .map_or_else(|| "stopped".to_owned(), ToString::to_string);
            let _ = sender.send(reason);
            outcome
        });
        for app in apps {
            await_socket(&deployment.join("apps").join(app).join("nsoe.sock"), &exit);
        }
        let result = check();
        drop(stop);
        server.join().unwrap().unwrap();
        result
    })
}

fn read_queued_fixture(session: &Session, request: [u8; 16], key: &TaskKey) -> RecoveredRow {
    let Outcome::Data { version, bytes } = session.read(request, key.task.get(), &[0, 1]).unwrap()
    else {
        panic!("queued task fixture was missing");
    };
    let values = decode_scalars(&bytes).unwrap();
    let [Scalar::Text(state), Scalar::Integer(attempt)] = values.as_slice() else {
        panic!("unexpected task fixture row shape");
    };
    assert_eq!(state, "queued");
    RecoveredRow {
        key: key.clone(),
        row_revision: NonZeroU64::new(version).unwrap(),
        last_attempt: NonZeroU64::new((*attempt).try_into().unwrap()).unwrap(),
        state: RecordedState::Queued,
    }
}

const FENCE_WITNESS_ROW: u64 = 9;

fn fence_witness_text(write: &QueuedFenceWrite) -> String {
    let (task, epoch, revision, _) = write.proposal.condition();
    format!(
        "fence:{}/{}/{}/{}/{}/{:02x?}",
        task.tenant.as_str(),
        task.client.as_str(),
        task.task,
        epoch,
        revision,
        write.request_id
    )
}

fn read_fence_receipt(
    session: &Session,
    request: [u8; 16],
    write: &QueuedFenceWrite,
) -> QueuedFenceReceipt {
    let Outcome::Data { version, bytes } =
        session.read(request, FENCE_WITNESS_ROW, &[0, 1]).unwrap()
    else {
        panic!("the atomic fence write did not publish its witness");
    };
    assert_eq!(
        decode_scalars(&bytes).unwrap(),
        vec![
            Scalar::Text(fence_witness_text(write).into()),
            Scalar::Integer(i64::try_from(write.proposal.fence().get()).unwrap()),
        ]
    );
    QueuedFenceReceipt {
        write: write.clone(),
        written_revision: NonZeroU64::new(version).unwrap(),
    }
}

#[test]
fn enrolled_client_updates_only_its_own_disposable_scope() {
    let root = TempDir::new().unwrap();
    let deployment = root.path().join("db");
    deploy::init(&deployment).unwrap();
    deploy::upgrade(&deployment).unwrap();
    let a = deploy::enroll_with_policy(
        &deployment,
        "fixturea",
        Profile::Private,
        &deploy::ResourcePolicy {
            // The fresh-epoch task needs separate insert and read requests.
            wake_maximum: 18,
            ..deploy::ResourcePolicy::default()
        },
    )
    .unwrap();
    let b = deploy::enroll(&deployment, "fixtureb", Profile::Private).unwrap();

    let task = TaskKey {
        tenant: TenantId::new("fixture-tenant").unwrap(),
        client: ClientId::new("fixture-client").unwrap(),
        task: NonZeroU64::new(8).unwrap(),
    };
    let (old_revision, updated_revision, queued_before_restore) =
        with_service(&deployment, &["fixturea", "fixtureb"], || {
            let a = Session::open(&a).unwrap();
            let b = Session::open(&b).unwrap();
            a.insert([1; 16], 7, &[ScalarRef::Text("old"), ScalarRef::Integer(1)])
                .unwrap();
            let Outcome::Data { version, bytes } = a.read([2; 16], 7, &[0, 1]).unwrap() else {
                panic!("enrolled fixture row was missing")
            };
            assert_eq!(
                decode_scalars(&bytes).unwrap(),
                vec![Scalar::Text("old".into()), Scalar::Integer(1)]
            );
            assert!(matches!(
                b.read([3; 16], 7, &[0]).unwrap(),
                Outcome::Missing
            ));

            a.update(
                [4; 16],
                7,
                version,
                &[ScalarRef::Text("new"), ScalarRef::Integer(2)],
            )
            .unwrap();
            assert!(
                a.update(
                    [5; 16],
                    7,
                    version,
                    &[ScalarRef::Text("stale"), ScalarRef::Integer(3)]
                )
                .is_err()
            );
            let Outcome::Data {
                bytes,
                version: updated_revision,
            } = a.read([6; 16], 7, &[0, 1]).unwrap()
            else {
                panic!("updated fixture row was missing")
            };
            assert_eq!(
                decode_scalars(&bytes).unwrap(),
                vec![Scalar::Text("new".into()), Scalar::Integer(2)]
            );
            assert!(matches!(
                b.read([7; 16], 7, &[0]).unwrap(),
                Outcome::Missing
            ));

            a.insert(
                [13; 16],
                task.task.get(),
                &[ScalarRef::Text("queued"), ScalarRef::Integer(1)],
            )
            .unwrap();
            (
                version,
                updated_revision,
                read_queued_fixture(&a, [14; 16], &task),
            )
        });
    let backup = root.path().join("fixturea.bak");
    deploy::backup(&deployment, "fixturea", &backup).unwrap();
    deploy::restore(&deployment, "fixturea", &backup, "fixturecopy").unwrap();
    let restored = deploy::reconnect(&deployment, "fixturecopy", "fixturerestored").unwrap();
    let original = Endpoint::read(&a).unwrap();
    let fresh = Endpoint::read(&restored).unwrap();
    assert_eq!(
        (fresh.building, fresh.flat, fresh.table),
        (original.building, original.flat, original.table)
    );
    assert!(fresh.epoch > original.epoch);
    assert_ne!(fresh.principal, original.principal);
    assert_ne!(fresh.read_delegation, original.read_delegation);
    assert_ne!(fresh.write_delegation, original.write_delegation);

    let original_epoch = NonZeroU64::new(original.epoch).unwrap();
    let restored_epoch = NonZeroU64::new(fresh.epoch).unwrap();
    let stale_path = root.path().join("stale-connection");
    let mut stale = original;
    stale.socket = fresh.socket;
    stale.write(&stale_path).unwrap();

    let apps = ["fixturerestored", "fixtureb"];
    let fresh_task = TaskKey {
        task: NonZeroU64::new(10).unwrap(),
        ..task.clone()
    };
    // NSOE batches are encoded in ascending row-ID order.
    assert!(FENCE_WITNESS_ROW < fresh_task.task.get());
    let (write, first_observation) = with_service(&deployment, &apps, || {
        let stale = Session::open(&stale_path).unwrap();
        let refusal = stale.read([8; 16], 7, &[0, 1]);
        assert!(matches!(refusal, Err(Error::Rejected)), "{refusal:?}");
        let neighbor = Session::open(&b).unwrap();
        assert!(matches!(
            neighbor.read([9; 16], 7, &[0]).unwrap(),
            Outcome::Missing
        ));

        let session = Session::open(&restored).unwrap();
        let Outcome::Data { version, bytes } = session.read([10; 16], 7, &[0, 1]).unwrap() else {
            panic!("reconnected fixture row was missing");
        };
        assert_eq!(version, updated_revision);
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![Scalar::Text("new".into()), Scalar::Integer(2)]
        );
        let refusal = session.update(
            [11; 16],
            7,
            old_revision,
            &[ScalarRef::Text("stale"), ScalarRef::Integer(3)],
        );
        assert!(matches!(refusal, Err(Error::Rejected)), "{refusal:?}");
        assert!(matches!(
            session.read([12; 16], 7, &[0, 1]).unwrap(),
            Outcome::Data { version, bytes: after } if version == updated_revision && after == bytes
        ));

        let historical = plan_scope(
            &task.tenant,
            &task.client,
            original_epoch,
            restored_epoch,
            [queued_before_restore],
        )
        .unwrap();
        let restored_row = read_queued_fixture(&session, [15; 16], &task);
        assert_eq!(
            historical.guard_queued_fence(restored_epoch, &restored_row),
            Err(QueuedFenceError::UnsafeState)
        );

        // The receipt experiment below uses work actually created in the
        // newly enrolled epoch, not a restored historical queue row.
        let task = &fresh_task;
        session
            .insert(
                [28; 16],
                task.task.get(),
                &[ScalarRef::Text("queued"), ScalarRef::Integer(1)],
            )
            .unwrap();
        let current = read_queued_fixture(&session, [29; 16], task);
        let plan = plan_scope(
            &task.tenant,
            &task.client,
            restored_epoch,
            restored_epoch,
            [current.clone()],
        )
        .unwrap();
        assert!(matches!(
            plan.guard_queued_fence(original_epoch, &current),
            Err(QueuedFenceError::EpochChanged)
        ));
        let proposal = plan.guard_queued_fence(restored_epoch, &current).unwrap();
        let (scope, epoch, revision, _) = proposal.condition();
        assert_eq!((scope, epoch), (task, restored_epoch));
        let new_attempt = i64::try_from(proposal.fence().get()).unwrap();
        let write = QueuedFenceWrite {
            proposal,
            request_id: [16; 16],
        };
        let witness = fence_witness_text(&write);
        let commit_generation = session
            .commit(
                write.request_id,
                &[
                    Change::Insert {
                        row: FENCE_WITNESS_ROW,
                        values: &[ScalarRef::Text(&witness), ScalarRef::Integer(new_attempt)],
                    },
                    Change::Update {
                        row: task.task.get(),
                        version: revision.get(),
                        values: &[ScalarRef::Text("queued"), ScalarRef::Integer(new_attempt)],
                    },
                ],
            )
            .unwrap();
        assert_ne!(commit_generation, 0);
        let receipt = read_fence_receipt(&session, [21; 16], &write);
        let read_id = [17; 16];
        let observed = read_queued_fixture(&session, read_id, task);
        assert_eq!(observed.last_attempt, write.proposal.fence());
        assert!(observed.row_revision > revision);
        assert!(matches!(
            plan.guard_queued_fence(restored_epoch, &observed),
            Err(QueuedFenceError::RowChanged)
        ));
        // Update returns a commit generation; an exact mutation receipt
        // carrying its row revision is still required for confirmation.
        assert_eq!(
            confirm_queued_fence(&write, None, restored_epoch, &observed, read_id),
            Err(FenceConfirmationError::MissingReceipt)
        );
        assert_eq!(
            confirm_queued_fence(&write, Some(&receipt), restored_epoch, &observed, read_id)
                .unwrap()
                .current_condition(),
            (
                task,
                restored_epoch,
                observed.row_revision,
                observed.last_attempt
            )
        );
        (write, observed)
    });

    let task = fresh_task;
    with_service(&deployment, &["fixturerestored"], || {
        let session = Session::open(&restored).unwrap();
        let receipt = read_fence_receipt(&session, [22; 16], &write);
        let reopened = read_queued_fixture(&session, [18; 16], &task);
        assert_eq!(reopened, first_observation);
        assert!(
            confirm_queued_fence(&write, Some(&receipt), restored_epoch, &reopened, [18; 16])
                .is_ok()
        );
        let collision = session.commit(
            [23; 16],
            &[
                Change::Insert {
                    row: FENCE_WITNESS_ROW,
                    values: &[
                        ScalarRef::Text("conflicting witness"),
                        ScalarRef::Integer(99),
                    ],
                },
                Change::Update {
                    row: task.task.get(),
                    version: reopened.row_revision.get(),
                    values: &[ScalarRef::Text("queued"), ScalarRef::Integer(99)],
                },
            ],
        );
        assert!(matches!(collision, Err(Error::Rejected)), "{collision:?}");
        assert_eq!(read_queued_fixture(&session, [24; 16], &task), reopened);
        let attempt = i64::try_from(reopened.last_attempt.get()).unwrap();
        // The ordinary enrolled write grant also permits updating the
        // witness. Exercise that limitation as disposable fault injection.
        let witness = fence_witness_text(&write);
        session
            .update(
                [25; 16],
                FENCE_WITNESS_ROW,
                receipt.written_revision.get(),
                &[ScalarRef::Text(&witness), ScalarRef::Integer(attempt)],
            )
            .unwrap();
        let rewritten_receipt = read_fence_receipt(&session, [26; 16], &write);
        assert!(rewritten_receipt.written_revision > receipt.written_revision);
        let unchanged = read_queued_fixture(&session, [27; 16], &task);
        assert_eq!(unchanged, reopened);
        assert_eq!(
            confirm_queued_fence(
                &write,
                Some(&rewritten_receipt),
                restored_epoch,
                &unchanged,
                [27; 16]
            ),
            Err(FenceConfirmationError::RowChanged)
        );

        session
            .update(
                [19; 16],
                task.task.get(),
                reopened.row_revision.get(),
                &[ScalarRef::Text("queued"), ScalarRef::Integer(attempt)],
            )
            .unwrap();
        let read_id = [20; 16];
        let later = read_queued_fixture(&session, read_id, &task);
        assert_eq!(later.last_attempt, first_observation.last_attempt);
        assert!(later.row_revision > first_observation.row_revision);

        assert_eq!(
            confirm_queued_fence(
                &write,
                Some(&rewritten_receipt),
                restored_epoch,
                &later,
                read_id
            ),
            Err(FenceConfirmationError::RowChanged)
        );
        // An identical queued value at a newer revision cannot prove which
        // request wrote it. A client response only supplies commit generation.
        assert_eq!(
            confirm_queued_fence(&write, None, restored_epoch, &later, read_id),
            Err(FenceConfirmationError::MissingReceipt)
        );
        assert_eq!(
            confirm_queued_fence(&write, Some(&receipt), restored_epoch, &later, read_id),
            Err(FenceConfirmationError::RowChanged)
        );
    });
}

struct AuditTrust {
    manifest: PackageManifest,
    key: [u8; 32],
}

impl PublisherTrust for AuditTrust {
    fn public_key(&self, manifest: &PackageManifest) -> Option<[u8; 32]> {
        (manifest == &self.manifest).then_some(self.key)
    }
}

struct AuditAuthority<'a> {
    scope: &'a LaunchScope<'a>,
    manifest: &'a PackageManifest,
    approval: LaunchApproval,
}

impl LaunchAuthority for AuditAuthority<'_> {
    fn approve_launch(
        &self,
        scope: &LaunchScope<'_>,
        manifest: &PackageManifest,
    ) -> Result<LaunchApproval, LaunchRefusal> {
        if scope != self.scope || manifest != self.manifest {
            return Err(LaunchRefusal::Denied);
        }
        Ok(self.approval.clone())
    }
}

struct LiveAudit<'a> {
    session: &'a Session,
    row: u64,
    request: std::cell::Cell<Option<[u8; 16]>>,
}

impl LaunchAudit for LiveAudit<'_> {
    fn record_intent(
        &self,
        scope: &LaunchScope<'_>,
        manifest: &PackageManifest,
        approval: &LaunchApproval,
    ) -> Result<NonZeroU128, LaunchAuditFailure> {
        let request = self.request.take().ok_or(LaunchAuditFailure::Unconfirmed)?;
        let manifest_bytes = manifest
            .signing_bytes()
            .map_err(|_| LaunchAuditFailure::Unconfirmed)?;
        let intent = format!(
            "intent:{}/{}/{}/{:x}",
            scope.tenant.as_str(),
            scope.host.as_str(),
            approval.installation.as_str(),
            Sha256::digest(manifest_bytes)
        );
        let revision =
            i64::try_from(approval.revision.get()).map_err(|_| LaunchAuditFailure::Unconfirmed)?;
        let generation = self
            .session
            .insert(
                request,
                self.row,
                &[ScalarRef::Text(&intent), ScalarRef::Integer(revision)],
            )
            .map_err(|_| LaunchAuditFailure::Unconfirmed)?;
        if generation == 0 {
            return Err(LaunchAuditFailure::Unconfirmed);
        }
        NonZeroU128::new(self.row.into()).ok_or(LaunchAuditFailure::Unconfirmed)
    }
}

// Simulates the embedding losing the acknowledgement after a real native commit.
struct LoseAuditAcknowledgement<'a>(&'a dyn LaunchAudit);

impl LaunchAudit for LoseAuditAcknowledgement<'_> {
    fn record_intent(
        &self,
        scope: &LaunchScope<'_>,
        manifest: &PackageManifest,
        approval: &LaunchApproval,
    ) -> Result<NonZeroU128, LaunchAuditFailure> {
        self.0.record_intent(scope, manifest, approval)?;
        Err(LaunchAuditFailure::Unconfirmed)
    }
}

#[test]
fn launch_intent_and_outcome_have_separate_durable_rows() {
    exercise_live_audit(None, false);
}

#[test]
#[ignore = "requires the strict Bubblewrap lab"]
fn ssdb_audited_isolated_fixture() {
    let fixture = PathBuf::from(std::env::var_os("MH_V2_ISOLATED_FIXTURE").unwrap());
    exercise_live_audit(Some(&fixture), false);
}

#[test]
#[ignore = "requires the strict Bubblewrap lab"]
fn ssdb_audited_isolated_launcher_loss() {
    let fixture = PathBuf::from(std::env::var_os("MH_V2_ISOLATED_FIXTURE").unwrap());
    exercise_live_audit(Some(&fixture), true);
}

fn exercise_live_audit(provider_fixture: Option<&Path>, abort_launcher: bool) {
    // These two columns and event values belong only to this disposable lab.
    const INTENT_ROW: u64 = 31;
    const OUTCOME_ROW: u64 = 32;
    const UNCERTAIN_ROW: u64 = 33;
    const INTENT_PREFIX: &str = "intent:tenant-a/host-a/install-a";
    let outcome = if abort_launcher {
        "outcome:fixture-launcher-killed-child-exited"
    } else if provider_fixture.is_some() {
        "outcome:fixture-healthy-and-exited"
    } else {
        "outcome:fixture-abandoned-before-spawn"
    };
    const AUTHORITY_REVISION: i64 = 7;

    let root = TempDir::new().unwrap();
    let deployment = root.path().join("db");
    deploy::init(&deployment).unwrap();
    deploy::upgrade(&deployment).unwrap();
    let audit = deploy::enroll_with_policy(
        &deployment,
        "auditwriter",
        Profile::Private,
        &deploy::ResourcePolicy {
            wake_maximum: 10,
            ..deploy::ResourcePolicy::default()
        },
    )
    .unwrap();
    let other = deploy::enroll(&deployment, "auditneighbor", Profile::Private).unwrap();

    let artifact = provider_fixture
        .map(|fixture| std::fs::read(fixture).unwrap())
        .unwrap_or_else(|| b"inert launch audit fixture".to_vec());
    let version = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let key = SigningKey::from_bytes(&[7; 32]);
    let trust = AuditTrust {
        manifest: PackageManifest {
            format: 1,
            package: PackageId::new("lab.audit").unwrap(),
            publisher: PublisherId::new("lab.publisher").unwrap(),
            key: PublisherKeyId::new("lab.key").unwrap(),
            package_version: version,
            provider: ProviderId::new("lab.provider").unwrap(),
            capability: CapabilityId::new("lab.health").unwrap(),
            operations: [OperationId::new("observe").unwrap()].into(),
            core_compatibility: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
            artifact_bytes: artifact.len().try_into().unwrap(),
            sha256: Sha256::digest(&artifact).into(),
        },
        key: key.verifying_key().to_bytes(),
    };
    let expected_intent = format!(
        "{INTENT_PREFIX}/{:x}",
        Sha256::digest(trust.manifest.signing_bytes().unwrap())
    );
    let signature = key
        .sign(&trust.manifest.signing_bytes().unwrap())
        .to_bytes();
    let mut quarantine = Quarantine::new(
        NonZeroUsize::new(artifact.len()).unwrap(),
        NonZeroUsize::MIN,
    );
    let stage = quarantine
        .stage(
            verify(
                trust.manifest.clone(),
                &signature,
                &artifact,
                version,
                &trust,
            )
            .unwrap(),
        )
        .unwrap();
    let package = PackageContext {
        quarantine: &quarantine,
        core: version,
        trust: &trust,
    };
    let tenant = TenantId::new("tenant-a").unwrap();
    let host = NativeHostId::new("host-a").unwrap();
    let scope = LaunchScope {
        tenant: &tenant,
        host: &host,
        installation: &stage,
        deadline: Instant::now() + Duration::from_secs(30),
    };
    let authority = AuditAuthority {
        scope: &scope,
        manifest: &trust.manifest,
        approval: LaunchApproval {
            installation: InstallationId::new("install-a").unwrap(),
            revision: NonZeroU64::new(AUTHORITY_REVISION.try_into().unwrap()).unwrap(),
        },
    };

    with_service(&deployment, &["auditwriter"], || {
        let session = Session::open(&audit).unwrap();
        let adapter = LiveAudit {
            session: &session,
            row: INTENT_ROW,
            request: std::cell::Cell::new(Some([31; 16])),
        };
        let id = with_authorized_image(
            &package,
            &scope,
            Some(&authority),
            Some(&adapter),
            |image, approval, intent, deadline| {
                assert_eq!(approval, authority.approval);
                if provider_fixture.is_some() {
                    let marker = root.path().join("host-marker");
                    std::fs::write(&marker, b"disposable fixture marker").unwrap();
                    let socket = root.path().join("peer.sock");
                    let listener = UnixListener::bind(&socket).unwrap();
                    listener.set_nonblocking(true).unwrap();
                    let mut child =
                        isolation::isolated_fixture(&socket, image, &marker, deadline).unwrap();
                    let expected = ExpectedPeer {
                        pid: child.pid(),
                        uid: NonZeroU32::new(rustix::process::geteuid().as_raw()).unwrap(),
                        gid: NonZeroU32::new(rustix::process::getegid().as_raw()).unwrap(),
                    };
                    let mut supervisor = ProbeSupervisor::new(&quarantine, NonZeroUsize::MIN);
                    let ticket = supervisor.prepare(&package, &stage, expected).unwrap();
                    let mut channel = supervisor
                        .attach(&package, ticket, isolation::accept_fixture(&listener))
                        .unwrap();
                    assert_eq!(
                        supervisor.probe(&package, &mut channel, Duration::from_secs(2)),
                        Ok(Health::Healthy)
                    );
                    assert!(!child.exited(), "health response does not prove exit");
                    if abort_launcher {
                        assert!(
                            child.abort_launcher(),
                            "isolated child survived launcher loss"
                        );
                    } else {
                        drop(channel);
                        assert!(child.wait_for_success());
                    }
                }
                intent
            },
        )
        .unwrap();
        assert_eq!(id.get(), u128::from(INTENT_ROW));
        assert!(matches!(
            with_authorized_image(
                &package,
                &scope,
                Some(&authority),
                Some(&adapter),
                |_, _, _, _| panic!("reused audit attempt handed off")
            ),
            Err(LaunchError::Audit(LaunchAuditFailure::Unconfirmed))
        ));

        let uncertain = LiveAudit {
            session: &session,
            row: UNCERTAIN_ROW,
            request: std::cell::Cell::new(Some([40; 16])),
        };
        assert!(matches!(
            with_authorized_image(
                &package,
                &scope,
                Some(&authority),
                Some(&LoseAuditAcknowledgement(&uncertain)),
                |_, _, _, _| panic!("uncertain audit intent reached backend")
            ),
            Err(LaunchError::Audit(LaunchAuditFailure::Unconfirmed))
        ));
    });

    let intent_version = with_service(&deployment, &["auditwriter", "auditneighbor"], || {
        let session = Session::open(&audit).unwrap();
        // Reconstruct the adapter after restart, with no in-memory marker
        // from the first handoff. A new request cannot claim the same row.
        let retry = LiveAudit {
            session: &session,
            row: INTENT_ROW,
            request: std::cell::Cell::new(Some([39; 16])),
        };
        assert!(matches!(
            with_authorized_image(
                &package,
                &scope,
                Some(&authority),
                Some(&retry),
                |_, _, _, _| panic!("previously committed audit intent handed off again")
            ),
            Err(LaunchError::Audit(LaunchAuditFailure::Unconfirmed))
        ));
        let Outcome::Data { bytes, .. } = session.read([41; 16], UNCERTAIN_ROW, &[0, 1]).unwrap()
        else {
            panic!("the committed intent with a lost acknowledgement was missing");
        };
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![
                Scalar::Text(expected_intent.as_str().into()),
                Scalar::Integer(AUTHORITY_REVISION)
            ]
        );
        let Outcome::Data { version, bytes } = session.read([32; 16], INTENT_ROW, &[0, 1]).unwrap()
        else {
            panic!("launch intent did not survive restart");
        };
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![
                Scalar::Text(expected_intent.as_str().into()),
                Scalar::Integer(AUTHORITY_REVISION)
            ]
        );
        assert!(matches!(
            session.read([33; 16], OUTCOME_ROW, &[0, 1]).unwrap(),
            Outcome::Missing
        ));
        let other = Session::open(&other).unwrap();
        assert!(matches!(
            other.read([34; 16], INTENT_ROW, &[0, 1]).unwrap(),
            Outcome::Missing
        ));

        let duplicate = session.insert(
            [35; 16],
            INTENT_ROW,
            &[ScalarRef::Text("conflicting intent"), ScalarRef::Integer(8)],
        );
        assert!(matches!(duplicate, Err(Error::Rejected)), "{duplicate:?}");
        session
            .insert(
                [36; 16],
                OUTCOME_ROW,
                &[
                    ScalarRef::Text(outcome),
                    ScalarRef::Integer(i64::try_from(INTENT_ROW).unwrap()),
                ],
            )
            .unwrap();
        version
    });

    with_service(&deployment, &["auditwriter"], || {
        let session = Session::open(&audit).unwrap();
        for (id, row, event, number) in [
            (37, INTENT_ROW, expected_intent.as_str(), AUTHORITY_REVISION),
            (38, OUTCOME_ROW, outcome, i64::try_from(INTENT_ROW).unwrap()),
        ] {
            let Outcome::Data { version, bytes } = session.read([id; 16], row, &[0, 1]).unwrap()
            else {
                panic!("durable audit row {row} was missing");
            };
            assert_eq!(
                decode_scalars(&bytes).unwrap(),
                vec![Scalar::Text(event.into()), Scalar::Integer(number)]
            );
            if row == INTENT_ROW {
                assert_eq!(version, intent_version);
            }
        }
    });
}

#[test]
fn ssdb_commit_generation_is_not_terminal_custody_confirmation() {
    use mini_horizon_v2::recovery::{
        CommittedReceipt, CurrentDispatchRow, DispatchIdentity, IndependentClosure,
        TerminalConfirmationError, TerminalUpdateWrite, confirm_terminal_update,
        guard_terminal_update,
    };

    let root = TempDir::new().unwrap();
    let box_path = root.path().join("db");
    deploy::init(&box_path).unwrap();
    deploy::upgrade(&box_path).unwrap();
    let fixture = deploy::enroll(&box_path, "fixturecustody", Profile::Private).unwrap();
    let epoch = NonZeroU64::new(Endpoint::read(&fixture).unwrap().epoch).unwrap();

    with_service(&box_path, &["fixturecustody"], || {
        let session = Session::open(&fixture).unwrap();
        let exact = DispatchIdentity {
            scope: TaskKey {
                tenant: TenantId::new("fixture-tenant").unwrap(),
                client: ClientId::new("fixture-client").unwrap(),
                task: NonZeroU64::new(8).unwrap(),
            },
            attempt: NonZeroU64::new(4).unwrap(),
            dispatch_digest: [19; 32],
        };
        let row = exact.scope.task.get();
        let digest = format!("{:02x?}", exact.dispatch_digest);
        let dispatched_value = format!("dispatched/{digest}");
        let terminal_value = format!("terminal/{digest}");
        let attempt = i64::try_from(exact.attempt.get()).unwrap();
        session
            .insert(
                [31; 16],
                row,
                &[
                    ScalarRef::Text(&dispatched_value),
                    ScalarRef::Integer(attempt),
                ],
            )
            .unwrap();
        let read = |request, tag: &str, state| {
            let Outcome::Data { version, bytes } = session.read(request, row, &[0, 1]).unwrap()
            else {
                panic!("disposable dispatch row was missing");
            };
            assert_eq!(
                decode_scalars(&bytes).unwrap(),
                vec![Scalar::Text(tag.into()), Scalar::Integer(attempt)]
            );
            CurrentDispatchRow {
                dispatch: exact.clone(),
                epoch,
                row_revision: NonZeroU64::new(version).unwrap(),
                state,
            }
        };

        let before = read([32; 16], &dispatched_value, RecordedState::Dispatched);
        // Stub the prior dispatch and independent closure to isolate what
        // the native SSDB response can prove about this subsequent CAS.
        let prior = CommittedReceipt {
            dispatch: exact.clone(),
            row_revision: before.row_revision,
            epoch,
        };
        let closure = IndependentClosure {
            dispatch: exact.clone(),
        };
        let write = TerminalUpdateWrite {
            proposal: guard_terminal_update(&exact, &before, Some(&prior), Some(&closure)).unwrap(),
            request_id: [33; 16],
        };
        let commit_generation = session
            .commit(
                write.request_id,
                &[Change::Update {
                    row,
                    version: before.row_revision.get(),
                    values: &[
                        ScalarRef::Text(&terminal_value),
                        ScalarRef::Integer(attempt),
                    ],
                }],
            )
            .unwrap();
        assert_ne!(commit_generation, 0);
        let read_id = [34; 16];
        let fresh = read(read_id, &terminal_value, RecordedState::Terminal);
        assert!(fresh.row_revision > before.row_revision);
        // A plausible current row and a successful generic commit response
        // cannot authenticate this exact write. Do not synthesize a receipt.
        assert_eq!(
            confirm_terminal_update(&write, None, &fresh, read_id),
            Err(TerminalConfirmationError::MissingReceipt)
        );
    });
}

#[test]
fn ssdb_activate_precommit_restore_after_completion_cannot_authorize_replay() {
    use mini_horizon_v2::recovery::{
        DispatchIdentity, IndependentClosure, QueuedFenceError, ReceiptDecision, RecoveryAction,
        reconcile_dispatch,
    };

    let root = TempDir::new().unwrap();
    let deployment = root.path().join("db");
    deploy::init(&deployment).unwrap();
    deploy::upgrade(&deployment).unwrap();
    let original = deploy::enroll(&deployment, "restorebase", Profile::Private).unwrap();
    let old_epoch = NonZeroU64::new(Endpoint::read(&original).unwrap().epoch).unwrap();
    let exact = DispatchIdentity {
        scope: TaskKey {
            tenant: TenantId::new("fixture-tenant").unwrap(),
            client: ClientId::new("fixture-client").unwrap(),
            task: NonZeroU64::new(8).unwrap(),
        },
        attempt: NonZeroU64::new(4).unwrap(),
        dispatch_digest: [29; 32],
    };
    let row = exact.scope.task.get();
    let attempt = i64::try_from(exact.attempt.get()).unwrap();
    let queued_tag = format!("queued/{:02x?}", exact.dispatch_digest);
    let finished_tag = format!("terminal/{:02x?}", exact.dispatch_digest);
    let marker_row = 9;
    let before = with_service(&deployment, &["restorebase"], || {
        let s = Session::open(&original).unwrap();
        s.insert(
            [41; 16],
            row,
            &[ScalarRef::Text(&queued_tag), ScalarRef::Integer(attempt)],
        )
        .unwrap();
        let Outcome::Data { bytes, version } = s.read([42; 16], row, &[0, 1]).unwrap() else {
            panic!("original dispatch row missing");
        };
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![Scalar::Text(queued_tag.clone()), Scalar::Integer(attempt)]
        );
        RecoveredRow {
            key: exact.scope.clone(),
            row_revision: NonZeroU64::new(version).unwrap(),
            last_attempt: exact.attempt,
            state: RecordedState::Queued,
        }
    });

    let backup = root.path().join("before-completion.bak");
    deploy::backup(&deployment, "restorebase", &backup).unwrap();
    // Canonical deploy::restore verifies the generation against the source.
    // Prepare the independent image while still at the verified backup point;
    // activation/re-enrollment follows the later source-side commit.
    deploy::restore(&deployment, "restorebase", &backup, "restorecopy").unwrap();
    with_service(&deployment, &["restorebase"], || {
        let s = Session::open(&original).unwrap();
        s.commit(
            [43; 16],
            &[
                Change::Update {
                    row,
                    version: before.row_revision.get(),
                    values: &[ScalarRef::Text(&finished_tag), ScalarRef::Integer(attempt)],
                },
                Change::Insert {
                    row: marker_row,
                    // A disposable marker, not a native authenticated receipt.
                    values: &[ScalarRef::Text("after-backup"), ScalarRef::Integer(attempt)],
                },
            ],
        )
        .unwrap();
        let Outcome::Data { version, bytes } = s.read([44; 16], row, &[0, 1]).unwrap() else {
            panic!("post-backup terminal row missing");
        };
        assert!(version > before.row_revision.get());
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![Scalar::Text(finished_tag), Scalar::Integer(attempt)]
        );
        assert!(matches!(
            s.read([45; 16], marker_row, &[0]).unwrap(),
            Outcome::Data { .. }
        ));
    });

    let stale = deploy::restore(&deployment, "restorebase", &backup, "rejectold");
    assert!(matches!(stale, Err(ref e) if e.to_string().contains("failed verification")));
    assert!(deploy::reconnect(&deployment, "rejectold", "rejectmapped").is_err());
    let mapped = deploy::reconnect(&deployment, "restorecopy", "restoremapped").unwrap();
    let new_epoch = NonZeroU64::new(Endpoint::read(&mapped).unwrap().epoch).unwrap();
    assert!(new_epoch > old_epoch);
    with_service(&deployment, &["restoremapped"], || {
        let s = Session::open(&mapped).unwrap();
        assert!(matches!(
            s.read([46; 16], marker_row, &[0]).unwrap(),
            Outcome::Missing
        ));
        let Outcome::Data { version, bytes } = s.read([47; 16], row, &[0, 1]).unwrap() else {
            panic!("restored dispatch row missing");
        };
        assert_eq!(version, before.row_revision.get());
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![Scalar::Text(queued_tag), Scalar::Integer(attempt)]
        );
        let plan = plan_scope(
            &exact.scope.tenant,
            &exact.scope.client,
            old_epoch,
            new_epoch,
            [before.clone()],
        )
        .unwrap();
        assert_eq!(
            plan.rows()[&exact.scope].action,
            RecoveryAction::ReconcileUnknownOutcome
        );
        assert_eq!(
            plan.guard_queued_fence(new_epoch, &before),
            Err(QueuedFenceError::UnsafeState)
        );

        // A separately known closure is an inert fixture input. Neither
        // it nor the historical image establishes a committed current receipt.
        let closure = IndependentClosure {
            dispatch: exact.clone(),
        };
        assert_eq!(
            reconcile_dispatch(&exact, new_epoch, None, Some(&closure)),
            Ok(ReceiptDecision::AwaitCommittedReceipt)
        );
    });
}
