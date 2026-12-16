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

const MAX_LAUNCH_STATUS: usize = 4096;

fn launch_time_left(deadline: Instant) -> io::Result<Duration> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "provider launch deadline",
        ))
    } else {
        Ok(remaining)
    }
}

fn read_status_before(
    source: &mut (impl std::os::fd::AsFd + Read),
    deadline: Instant,
) -> io::Result<String> {
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};

    fcntl_setfl(&*source, fcntl_getfl(&*source)? | OFlags::NONBLOCK)?;
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        let left = launch_time_left(deadline)?;
        let timeout = Timespec {
            tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        let mut fds = [PollFd::new(&*source, PollFlags::IN)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "provider launch deadline",
                ));
            }
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
        }
        launch_time_left(deadline)?;
        match source.read(&mut chunk) {
            Ok(0) => {
                return String::from_utf8(bytes)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
            }
            Ok(n) if bytes.len() + n <= MAX_LAUNCH_STATUS => bytes.extend_from_slice(&chunk[..n]),
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "oversized launcher status",
                ));
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(e),
        }
    }
}

pub fn isolated_fixture(
    socket: &Path,
    image: File,
    marker: &Path,
    deadline: Instant,
) -> io::Result<IsolatedChild> {
    launch_time_left(deadline)?;
    // Bubblewrap writes launch metadata to fd 3; stdout and stderr
    // from the confined fixture cannot contribute to that pipe.
    let mut command = Command::new("/bin/sh");
    command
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
        .stdout(Stdio::piped());
    launch_time_left(deadline)?;
    let mut child = ChildGuard(command.spawn()?);
    let mut output = child.0.stdout.take().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "launcher status pipe unavailable",
        )
    })?;
    let status = read_status_before(&mut output, deadline)?;
    let mut ids = status.lines().filter_map(|line| {
        line.trim()
            .strip_prefix("\"child-pid\": ")
            .and_then(|field| field.trim_end_matches(',').parse::<NonZeroU32>().ok())
    });
    let pid = ids.next().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Bubblewrap did not identify a child",
        )
    })?;
    if ids.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ambiguous Bubblewrap child PID",
        ));
    }
    // Pin the still-living lab child; a missed deadline never returns custody.
    launch_time_left(deadline)?;
    let raw =
        i32::try_from(pid.get()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let process = pidfd_open(
        Pid::from_raw(raw)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid child PID"))?,
        PidfdFlags::empty(),
    )?;
    launch_time_left(deadline)?;
    let child = IsolatedChild {
        launcher: child,
        pid,
        process,
    };
    if child.exited() {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "sandbox child exited before attachment",
        ));
    }
    Ok(child)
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

#[cfg(test)]
mod deadline_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn launch_metadata_requires_eof_and_is_bounded() {
        let (mut pipe, mut writer) = UnixStream::pair().unwrap();
        writer.write_all(b"partial").unwrap();
        let now = Instant::now();
        assert_eq!(
            read_status_before(&mut pipe, now + Duration::from_millis(30))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );

        let (mut pipe, mut writer) = UnixStream::pair().unwrap();
        writer.write_all(&[b'x'; MAX_LAUNCH_STATUS + 1]).unwrap();
        drop(writer);
        assert_eq!(
            read_status_before(&mut pipe, Instant::now() + Duration::from_secs(2))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );

        let (mut pipe, mut writer) = UnixStream::pair().unwrap();
        writer.write_all(b"complete").unwrap();
        drop(writer);
        assert_eq!(
            read_status_before(&mut pipe, Instant::now() + Duration::from_secs(2)).unwrap(),
            "complete"
        );
    }

    #[test]
    fn expired_backend_does_not_spawn_a_child() {
        let image = File::open("/dev/null").unwrap();
        let result = isolated_fixture(
            Path::new("/nonexistent-lab-socket"),
            image,
            Path::new("/nonexistent-lab-marker"),
            Instant::now(),
        );
        assert!(matches!(result, Err(ref e) if e.kind() == io::ErrorKind::TimedOut));
    }
}
