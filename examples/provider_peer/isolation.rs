//! Shared Linux lab launcher for the checked-in inert fixture.

use std::fs::File;
use std::io::{self, Read};
use std::num::NonZeroU32;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct ChildGuard(pub Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn isolated_fixture(socket: &Path, image: File, marker: &Path) -> (ChildGuard, NonZeroU32) {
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

pub fn accept_fixture(listener: &UnixListener) -> UnixStream {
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
