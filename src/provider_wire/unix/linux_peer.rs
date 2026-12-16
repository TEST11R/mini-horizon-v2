//! Verify the kernel-reported credentials of an already accepted connection.
//! The caller must own the supervisor and connection. This credential pin does
//! not verify confinement, executable identity, or custody after FD transfer.

use super::{Health, HealthChannel, ProbeError};
use rustix::net::sockopt::socket_peercred;
use std::io;
use std::num::NonZeroU32;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// The supervisor, not an incoming package, supplies these identities. Use a
/// fresh accepted stream for each replacement process; do not reuse a pair
/// created before spawning a child.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExpectedPeer {
    pub pid: NonZeroU32,
    pub uid: NonZeroU32,
    pub gid: NonZeroU32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeerError {
    CredentialUnavailable,
    Mismatch,
    Io(io::ErrorKind),
}

pub struct PeerHealthChannel(HealthChannel);

impl PeerHealthChannel {
    pub fn from_accepted_socket(
        stream: UnixStream,
        expected: ExpectedPeer,
    ) -> Result<Self, PeerError> {
        let peer = socket_peercred(&stream).map_err(|_| PeerError::CredentialUnavailable)?;
        if u32::try_from(peer.pid.as_raw_nonzero().get()).ok() != Some(expected.pid.get())
            || peer.uid.as_raw() != expected.uid.get()
            || peer.gid.as_raw() != expected.gid.get()
        {
            return Err(PeerError::Mismatch);
        }
        HealthChannel::from_connected_socket(stream)
            .map(Self)
            .map_err(|e| PeerError::Io(e.kind()))
    }

    /// A health response remains advisory. It is not launch or call authority.
    pub fn probe(&mut self, timeout: Duration) -> Result<Health, ProbeError> {
        self.0.probe(timeout)
    }

    pub(crate) fn probe_until(&mut self, deadline: Instant) -> Result<Health, ProbeError> {
        self.0.probe_until(deadline)
    }
}
