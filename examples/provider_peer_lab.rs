#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Linux-only peer credential preflight");
    std::process::exit(2);
}

#[cfg(target_os = "linux")]
fn main() {
    linux::run();
}

#[cfg(target_os = "linux")]
mod linux {

    use ed25519_dalek::{Signer, SigningKey};
    use mini_horizon_v2::contracts::{
        CapabilityId, InstallationId, NativeHostId, OperationId, PackageId, ProviderId,
        PublisherId, PublisherKeyId, SupportedVersions, TenantId, Version,
    };
    use mini_horizon_v2::provider_package::launch::{
        LaunchApproval, LaunchAudit, LaunchAuditFailure, LaunchAuthority, LaunchError,
        LaunchRefusal, LaunchScope, with_authorized_image,
    };
    use mini_horizon_v2::provider_package::supervised_health::{
        PackageContext, ProbeSupervisor, SupervisionError,
    };
    use mini_horizon_v2::provider_package::{
        PackageManifest, PublisherTrust, Quarantine, StageId, verify,
    };
    use mini_horizon_v2::provider_wire::unix::Health;
    use mini_horizon_v2::provider_wire::unix::linux_peer::{
        ExpectedPeer, PeerError, PeerHealthChannel,
    };
    use mini_horizon_v2::provider_wire::{HEADER_BYTES, Header, Kind, encode};
    use rustix::process::{getegid, geteuid};
    use sha2::{Digest, Sha256};
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::num::{NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize};
    use std::os::unix::fs::{DirBuilderExt, FileExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const FIXTURE_SOCKET: &str = "MH_V2_TEST_ONLY_HEALTH_SOCKET";

    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct TestDirectory(PathBuf);
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn peer_fixture_child() {
        let Some(path) = std::env::var_os(FIXTURE_SOCKET) else {
            return;
        };
        let mut stream = UnixStream::connect(path).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut frame = [0; HEADER_BYTES];
        stream.read_exact(&mut frame).unwrap();
        let header = Header::parse(&frame).unwrap();
        assert_eq!(header.kind, Kind::HealthRequest);
        stream
            .write_all(&encode(Kind::HealthReply, header.request_id, &[1]).unwrap())
            .unwrap();
    }

    const CORE: Version = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };

    struct LabPackage {
        manifest: PackageManifest,
        public_key: [u8; 32],
        signature: [u8; 64],
        artifact: Vec<u8>,
    }

    impl PublisherTrust for LabPackage {
        fn public_key(&self, manifest: &PackageManifest) -> Option<[u8; 32]> {
            (manifest == &self.manifest).then_some(self.public_key)
        }
    }

    impl LabPackage {
        fn new(path: &Path) -> Self {
            // Fixed public test vector. Trust is confined to this example.
            let signer = SigningKey::from_bytes(&[7; 32]);
            let artifact = std::fs::read(path).unwrap();
            let manifest = PackageManifest {
                format: 1,
                package: PackageId::new("lab.isolated-peer").unwrap(),
                publisher: PublisherId::new("lab.publisher").unwrap(),
                key: PublisherKeyId::new("lab.key").unwrap(),
                package_version: CORE,
                provider: ProviderId::new("lab.provider").unwrap(),
                capability: CapabilityId::new("lab.health").unwrap(),
                operations: [OperationId::new("observe").unwrap()].into(),
                core_compatibility: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
                artifact_bytes: artifact.len().try_into().unwrap(),
                sha256: Sha256::digest(&artifact).into(),
            };
            Self {
                signature: signer.sign(&manifest.signing_bytes().unwrap()).to_bytes(),
                public_key: signer.verifying_key().to_bytes(),
                manifest,
                artifact,
            }
        }

        fn stage(&self, quarantine: &mut Quarantine) -> StageId {
            quarantine
                .stage(
                    verify(
                        self.manifest.clone(),
                        &self.signature,
                        &self.artifact,
                        CORE,
                        self,
                    )
                    .unwrap(),
                )
                .unwrap()
        }
    }

    struct LabLaunchAuthority<'a> {
        scope: &'a LaunchScope<'a>,
        manifest: &'a PackageManifest,
        checks: std::cell::Cell<u64>,
        stable: bool,
        substitute_installation: bool,
    }

    impl LaunchAuthority for LabLaunchAuthority<'_> {
        fn approve_launch(
            &self,
            scope: &LaunchScope<'_>,
            manifest: &PackageManifest,
        ) -> Result<LaunchApproval, LaunchRefusal> {
            if scope != self.scope || manifest != self.manifest {
                return Err(LaunchRefusal::Denied);
            }
            let checks = self.checks.get() + 1;
            self.checks.set(checks);
            let id = if self.substitute_installation && checks == 2 {
                "lab.replacement"
            } else {
                "lab.installation"
            };
            Ok(LaunchApproval {
                installation: InstallationId::new(id).unwrap(),
                revision: if self.stable {
                    NonZeroU64::MIN
                } else {
                    NonZeroU64::new(checks).unwrap()
                },
            })
        }
    }

    // In-memory stand-in used only to exercise the callback contract.
    struct LabAudit<'a> {
        scope: &'a LaunchScope<'a>,
        manifest: &'a PackageManifest,
        submitted: std::cell::Cell<u128>,
        fail: bool,
    }

    impl LaunchAudit for LabAudit<'_> {
        fn record_intent(
            &self,
            scope: &LaunchScope<'_>,
            manifest: &PackageManifest,
            approval: &LaunchApproval,
        ) -> Result<NonZeroU128, LaunchAuditFailure> {
            assert_eq!(scope, self.scope);
            assert_eq!(manifest, self.manifest);
            if self.fail {
                return Err(LaunchAuditFailure::Unconfirmed);
            }
            assert_eq!(approval.revision, NonZeroU64::MIN);
            assert_eq!(approval.installation.as_str(), "lab.installation");
            let next = self.submitted.get() + 1;
            self.submitted.set(next);
            Ok(NonZeroU128::new(next).unwrap())
        }
    }

    fn supervised_fixture(
        listener: &UnixListener,
        socket: &Path,
        uid: NonZeroU32,
        gid: NonZeroU32,
    ) {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        assert_eq!(args.len(), 2, "expected fixture and marker paths");
        let package = LabPackage::new(Path::new(&args[0]));
        let mut quarantine = Quarantine::new(
            NonZeroUsize::new(package.artifact.len()).unwrap(),
            NonZeroUsize::MIN,
        );
        let stage = package.stage(&mut quarantine);
        let tenant = TenantId::new("lab.tenant").unwrap();
        let host = NativeHostId::new("lab.native").unwrap();
        let scope = LaunchScope {
            tenant: &tenant,
            host: &host,
            installation: &stage,
        };
        let context = PackageContext {
            quarantine: &quarantine,
            core: CORE,
            trust: &package,
        };
        let mut audit = LabAudit {
            scope: &scope,
            manifest: &package.manifest,
            submitted: std::cell::Cell::new(0),
            fail: false,
        };
        let mut authority = LabLaunchAuthority {
            scope: &scope,
            manifest: &package.manifest,
            checks: std::cell::Cell::new(0),
            stable: false,
            substitute_installation: false,
        };
        assert!(matches!(
            with_authorized_image(&context, &scope, None, Some(&audit), |_, _, _| panic!(
                "missing authority handed off"
            )),
            Err(LaunchError::Authority(LaunchRefusal::Unavailable))
        ));
        let wrong_host = NativeHostId::new("lab.other-host").unwrap();
        let wrong_scope = LaunchScope {
            host: &wrong_host,
            ..scope
        };
        assert!(matches!(
            with_authorized_image(
                &context,
                &wrong_scope,
                Some(&authority),
                Some(&audit),
                |_, _, _| panic!("wrong host handed off")
            ),
            Err(LaunchError::Authority(LaunchRefusal::Denied))
        ));
        assert!(matches!(
            with_authorized_image(
                &context,
                &scope,
                Some(&authority),
                Some(&audit),
                |_, _, _| panic!("changed approval handed off")
            ),
            Err(LaunchError::AuthorityChanged)
        ));
        assert_eq!(audit.submitted.get(), 1);
        assert!(matches!(
            with_authorized_image(&context, &scope, Some(&authority), None, |_, _, _| panic!(
                "missing audit handed off"
            )),
            Err(LaunchError::Audit(LaunchAuditFailure::Unavailable))
        ));
        audit.fail = true;
        assert!(matches!(
            with_authorized_image(
                &context,
                &scope,
                Some(&authority),
                Some(&audit),
                |_, _, _| panic!("unconfirmed audit handed off")
            ),
            Err(LaunchError::Audit(LaunchAuditFailure::Unconfirmed))
        ));
        assert_eq!(audit.submitted.get(), 1);
        audit.fail = false;
        authority.stable = true;
        authority.checks.set(0);
        authority.substitute_installation = true;
        assert!(matches!(
            with_authorized_image(
                &context,
                &scope,
                Some(&authority),
                Some(&audit),
                |_, _, _| { panic!("substituted installation handed off") },
            ),
            Err(LaunchError::AuthorityChanged)
        ));
        assert_eq!(audit.submitted.get(), 2);
        authority.substitute_installation = false;
        let (mut child, pid) = with_authorized_image(
            &context,
            &scope,
            Some(&authority),
            Some(&audit),
            |image, approval, intent| {
                assert_eq!(intent.get(), 3);
                assert_eq!(approval.revision, NonZeroU64::MIN);
                assert_eq!(approval.installation.as_str(), "lab.installation");
                let verified = quarantine.reverify(&stage, CORE, &package).unwrap();
                assert_eq!(image.metadata().unwrap().permissions().mode() & 0o111, 0);
                assert_eq!(
                    image
                        .set_permissions(std::fs::Permissions::from_mode(0o700))
                        .unwrap_err()
                        .kind(),
                    io::ErrorKind::PermissionDenied
                );
                assert_eq!(
                    image.write_at(b"x", 0).unwrap_err().kind(),
                    io::ErrorKind::PermissionDenied
                );
                assert_eq!(
                    image.set_len(0).unwrap_err().kind(),
                    io::ErrorKind::PermissionDenied
                );
                assert_eq!(
                    image
                        .set_len(verified.artifact().len() as u64 + 1)
                        .unwrap_err()
                        .kind(),
                    io::ErrorKind::PermissionDenied
                );
                let mut original = vec![0; verified.artifact().len()];
                image.read_exact_at(&mut original, 0).unwrap();
                assert_eq!(original, verified.artifact());

                isolated_fixture(socket, image, Path::new(&args[1]))
            },
        )
        .unwrap();
        let mut supervisor = ProbeSupervisor::new(&quarantine, NonZeroUsize::MIN);
        let context = PackageContext {
            quarantine: &quarantine,
            core: CORE,
            trust: &package,
        };
        let expected = ExpectedPeer { pid, uid, gid };
        let wrong = supervisor
            .prepare(
                &context,
                &stage,
                ExpectedPeer {
                    pid: NonZeroU32::new(std::process::id()).unwrap(),
                    ..expected
                },
            )
            .unwrap();
        let socket = accept_fixture(listener);
        assert!(matches!(
            supervisor.attach(&context, wrong, socket.try_clone().unwrap()),
            Err(SupervisionError::Peer(PeerError::Mismatch))
        ));
        let ticket = supervisor.prepare(&context, &stage, expected).unwrap();
        let mut channel = supervisor.attach(&context, ticket, socket).unwrap();
        assert_eq!(
            supervisor.probe(&context, &mut channel, Duration::from_secs(2)),
            Ok(Health::Healthy)
        );

        quarantine.remove(&stage).unwrap();
        let replacement = package.stage(&mut quarantine);
        assert_ne!(replacement, stage);
        let context = PackageContext {
            quarantine: &quarantine,
            core: CORE,
            trust: &package,
        };
        let replacement_scope = LaunchScope {
            installation: &replacement,
            ..scope
        };
        assert!(matches!(
            with_authorized_image(
                &context,
                &replacement_scope,
                Some(&authority),
                Some(&audit),
                |_, _, _| panic!("restaged image handed off")
            ),
            Err(LaunchError::Authority(LaunchRefusal::Denied))
        ));
        assert_eq!(
            supervisor.probe(&context, &mut channel, Duration::from_secs(2)),
            Err(SupervisionError::Stale)
        );
        assert!(child.0.wait().unwrap().success());
    }

    fn isolated_fixture(socket: &Path, image: File, marker: &Path) -> (ChildGuard, NonZeroU32) {
        // Bubblewrap writes launch metadata to fd 3; stdout and stderr
        // from the confined fixture cannot contribute to that pipe.
        let child = Command::new("/bin/sh")
            .arg("-c")
            .arg(
                r#"exec /usr/bin/prlimit --as=134217728 --cpu=2 --fsize=1048576 --nofile=32 --core=0 -- \
                /usr/bin/bwrap --unshare-all --unshare-user --disable-userns \
                --die-with-parent --new-session --clearenv --cap-drop ALL --as-pid-1 \
                --size 1048576 --tmpfs / --perms 0500 --ro-bind-data 0 /provider --ro-bind "$1" /health \
                --chdir / --info-fd 3 -- /provider "$2" 3>&1 1>&2"#,
            )
            .arg("provider-peer-lab")
            .arg(socket)
            .arg(marker)
            .env_clear()
            .stdin(Stdio::from(image))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut child = ChildGuard(child);
        let mut status = String::new();
        child
            .0
            .stdout
            .take()
            .unwrap()
            .take(4096)
            .read_to_string(&mut status)
            .unwrap();
        let mut ids = status.lines().filter_map(|line| {
            line.trim()
                .strip_prefix("\"child-pid\": ")
                .and_then(|field| field.trim_end_matches(',').parse::<NonZeroU32>().ok())
        });
        let pid = ids.next().expect("Bubblewrap did not identify a child");
        assert!(ids.next().is_none(), "ambiguous Bubblewrap child PID");
        (child, pid)
    }

    fn accept_fixture(listener: &UnixListener) -> UnixStream {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match listener.accept() {
                Ok((socket, _)) => return socket,
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("fixture did not connect: {error}"),
            }
        }
    }

    pub fn run() {
        if std::env::args().nth(1).as_deref() == Some("--local-fixture-child") {
            peer_fixture_child();
            return;
        }
        let (Some(uid), Some(gid)) = (
            NonZeroU32::new(geteuid().as_raw()),
            NonZeroU32::new(getegid().as_raw()),
        ) else {
            eprintln!("preflight requires a non-root uid and gid");
            std::process::exit(2);
        };
        let path = std::env::temp_dir().join(format!("mh-v2-peer-{}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let dir = TestDirectory(path);
        let socket = dir.0.join("h.sock");
        let listener = match UnixListener::bind(&socket) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("cannot bind private fixture socket: {error}");
                drop(dir);
                std::process::exit(2);
            }
        };
        listener.set_nonblocking(true).unwrap();

        if std::env::args().nth(1).as_deref() == Some("--isolated-fixture") {
            supervised_fixture(&listener, &socket, uid, gid);
            return;
        }

        let child = Command::new(std::env::current_exe().unwrap())
            .arg("--local-fixture-child")
            .env_clear()
            .env(FIXTURE_SOCKET, &socket)
            .spawn()
            .unwrap();
        let mut child = ChildGuard(child);
        let expected = ExpectedPeer {
            pid: NonZeroU32::new(child.0.id()).unwrap(),
            uid,
            gid,
        };
        let socket = accept_fixture(&listener);
        let wrong_pid = ExpectedPeer {
            pid: NonZeroU32::new(std::process::id()).unwrap(),
            ..expected
        };
        assert!(matches!(
            PeerHealthChannel::from_accepted_socket(socket.try_clone().unwrap(), wrong_pid),
            Err(PeerError::Mismatch)
        ));
        let wrong_uid = ExpectedPeer {
            uid: NonZeroU32::new(uid.get() ^ (1 << 30)).unwrap(),
            ..expected
        };
        assert!(matches!(
            PeerHealthChannel::from_accepted_socket(socket.try_clone().unwrap(), wrong_uid),
            Err(PeerError::Mismatch)
        ));
        let mut channel = PeerHealthChannel::from_accepted_socket(socket, expected).unwrap();
        assert_eq!(channel.probe(Duration::from_secs(2)), Ok(Health::Healthy));
        assert!(child.0.wait().unwrap().success());
    }
}
