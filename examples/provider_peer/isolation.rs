//! Shared Linux lab launcher for the checked-in inert fixture.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use std::fs::File;
use std::io::{self, Read};
use std::num::NonZeroU32;
use std::os::fd::OwnedFd;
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

pub struct IsolatedChild {
    launcher: ChildGuard,
    pid: NonZeroU32,
    process: OwnedFd,
}

impl IsolatedChild {
    pub fn pid(&self) -> NonZeroU32 {
        self.pid
    }

    pub fn exited(&self) -> bool {
        self.wait_for_exit(Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        })
    }

    fn wait_for_exit(&self, timeout: Timespec) -> bool {
        let mut events = [PollFd::new(&self.process, PollFlags::IN)];
        poll(&mut events, Some(&timeout)).unwrap();
        events[0].revents().contains(PollFlags::IN)
    }

    // Only the live SSDB fixture exercises abrupt launcher failure.
    #[allow(dead_code)]
    pub fn abort_launcher(&mut self) -> bool {
        self.launcher.0.kill().unwrap();
        !self.launcher.0.wait().unwrap().success()
            && self.wait_for_exit(Timespec {
                tv_sec: 2,
                tv_nsec: 0,
            })
    }

    pub fn wait_for_success(&mut self) -> bool {
        self.launcher.0.wait().unwrap().success() && self.exited()
    }
}

pub fn isolated_fixture(socket: &Path, image: File, marker: &Path) -> IsolatedChild {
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
    // The lab child keeps the socket open until the supervisor closes it.
    // Open its specific process handle while it is still alive.
    let process = pidfd_open(
        Pid::from_raw(i32::try_from(pid.get()).unwrap()).unwrap(),
        PidfdFlags::empty(),
    )
    .unwrap();
    let child = IsolatedChild {
        launcher: child,
        pid,
        process,
    };
    assert!(!child.exited(), "sandbox child exited before attachment");
    child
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
