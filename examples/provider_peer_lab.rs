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
    use std::process::{Child, Command};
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
