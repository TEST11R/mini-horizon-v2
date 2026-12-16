//! Typed health over a socket already owned by the trusted launcher.
//! This module never opens a path, accepts a peer, spawns a process, or
//! promotes the untrusted health result into readiness or execution authority.

use super::{HEADER_BYTES, Header, Kind, MAX_BODY_BYTES, ReplyFence, WireError, encode};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Health {
    Unhealthy,
    Healthy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProbeError {
    Closed,
    InvalidTimeout,
    Deadline,
    Io(io::ErrorKind),
    Protocol(WireError),
}

/// Health-only channel; hand in one independently provisioned socket.
pub struct HealthChannel {
    stream: Option<UnixStream>,
    fence: ReplyFence,
}

impl HealthChannel {
    pub fn from_connected_socket(stream: UnixStream) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        Ok(Self {
            stream: Some(stream),
            fence: ReplyFence::default(),
        })
    }

    /// On a transport/framing error, close instead of attempting to resume
    /// from an unknown frame boundary. A valid unhealthy response is not an
    /// I/O failure, and never counts as qualification.
    pub fn probe(&mut self, timeout: Duration) -> Result<Health, ProbeError> {
        self.probe_until(probe_deadline(timeout)?)
    }

    fn probe_until(&mut self, deadline: Instant) -> Result<Health, ProbeError> {
        let result = self.probe_once(deadline);
        if result.is_err() {
            if let Some(stream) = self.stream.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
        result
    }

    fn probe_once(&mut self, end: Instant) -> Result<Health, ProbeError> {
        let stream = self.stream.as_mut().ok_or(ProbeError::Closed)?;
        let id = self.fence.begin(Instant::now(), end).map_err(|error| {
            if error == WireError::Expired {
                ProbeError::Deadline
            } else {
                ProbeError::Protocol(error)
            }
        })?;
        let request = encode(Kind::HealthRequest, id, &[]).map_err(ProbeError::Protocol)?;
        let mut offset = 0;
        while offset < request.len() {
            stream
                .set_write_timeout(Some(remaining(end)?))
                .map_err(io_error)?;
            match stream.write(&request[offset..]) {
                Ok(0) => return Err(ProbeError::Io(io::ErrorKind::WriteZero)),
                Ok(n) => offset += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(io_error(error)),
            }
        }

        let mut frame = [0_u8; HEADER_BYTES + MAX_BODY_BYTES];
        read_before(stream, &mut frame[..HEADER_BYTES], end)?;
        let prefix = frame[..HEADER_BYTES]
            .try_into()
            .map_err(|_| ProbeError::Protocol(WireError::Malformed))?;
        let header = Header::parse(prefix).map_err(ProbeError::Protocol)?;
        if header.kind != Kind::HealthReply || header.request_id != id {
            return Err(ProbeError::Protocol(WireError::Unexpected));
        }
        if header.body_bytes != 1 {
            return Err(ProbeError::Protocol(WireError::Malformed));
        }
        read_before(stream, &mut frame[HEADER_BYTES..HEADER_BYTES + 1], end)?;
        remaining(end)?;
        self.fence
            .accept(&frame[..HEADER_BYTES + 1], Instant::now())
            .map_err(|error| {
                if error == WireError::Expired {
                    ProbeError::Deadline
                } else {
                    ProbeError::Protocol(error)
                }
            })?;
        match frame[HEADER_BYTES] {
            0 => Ok(Health::Unhealthy),
            1 => Ok(Health::Healthy),
            _ => Err(ProbeError::Protocol(WireError::Malformed)),
        }
    }
}

pub(crate) fn probe_deadline(timeout: Duration) -> Result<Instant, ProbeError> {
    if timeout.is_zero() || timeout > super::MAX_WAIT {
        return Err(ProbeError::InvalidTimeout);
    }
    Instant::now()
        .checked_add(timeout)
        .ok_or(ProbeError::InvalidTimeout)
}

fn remaining(deadline: Instant) -> Result<Duration, ProbeError> {
    let time = deadline.saturating_duration_since(Instant::now());
    if time.is_zero() {
        Err(ProbeError::Deadline)
    } else {
        Ok(time)
    }
}

fn io_error(error: io::Error) -> ProbeError {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => ProbeError::Deadline,
        kind => ProbeError::Io(kind),
    }
}

fn read_before(stream: &mut UnixStream, dst: &mut [u8], end: Instant) -> Result<(), ProbeError> {
    let mut offset = 0;
    while offset < dst.len() {
        stream
            .set_read_timeout(Some(remaining(end)?))
            .map_err(io_error)?;
        match stream.read(&mut dst[offset..]) {
            Ok(0) => return Err(ProbeError::Io(io::ErrorKind::UnexpectedEof)),
            Ok(n) => offset += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
    Ok(())
}

/// Linux connection-time credentials for one previously supervised process.
#[cfg(target_os = "linux")]
pub mod linux_peer;
