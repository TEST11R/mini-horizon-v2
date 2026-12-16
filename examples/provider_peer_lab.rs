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

    use mini_horizon_v2::provider_wire::unix::Health;
    use mini_horizon_v2::provider_wire::unix::linux_peer::{
        ExpectedPeer, PeerError, PeerHealthChannel,
    };
    use mini_horizon_v2::provider_wire::{HEADER_BYTES, Header, Kind, encode};
    use rustix::process::{getegid, geteuid};
    use std::io::{self, Read, Write};
    use std::num::NonZeroU32;
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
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

    fn isolated_fixture(socket: &std::path::Path) -> (ChildGuard, NonZeroU32) {
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        assert_eq!(args.len(), 2, "expected fixture and marker paths");
        // Bubblewrap writes launch metadata to fd 3; stdout and stderr
        // from the confined fixture cannot contribute to that pipe.
        let child = Command::new("/bin/sh")
            .arg("-c")
            .arg(
                r#"exec /usr/bin/prlimit --as=134217728 --cpu=2 --fsize=1048576 --nofile=32 --core=0 -- \
                /usr/bin/bwrap --unshare-all --unshare-user --disable-userns \
                --die-with-parent --new-session --clearenv --cap-drop ALL --as-pid-1 \
                --size 1048576 --tmpfs / --ro-bind "$1" /provider --ro-bind "$2" /health \
                --chdir / --info-fd 3 -- /provider "$3" 3>&1 1>&2"#,
            )
            .arg("provider-peer-lab")
            .arg(&args[0])
            .arg(socket)
            .arg(&args[1])
            .env_clear()
            .stdin(Stdio::null())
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

        let (mut child, pid) = if std::env::args().nth(1).as_deref() == Some("--isolated-fixture") {
            isolated_fixture(&socket)
        } else {
            let child = Command::new(std::env::current_exe().unwrap())
                .arg("--local-fixture-child")
                .env_clear()
                .env(FIXTURE_SOCKET, &socket)
                .spawn()
                .unwrap();
            let pid = NonZeroU32::new(child.id()).unwrap();
            (ChildGuard(child), pid)
        };
        let expected = ExpectedPeer { pid, uid, gid };
        let deadline = Instant::now() + Duration::from_secs(2);
        let socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("fixture did not connect: {error}"),
            }
        };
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
