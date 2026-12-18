//! Verify the kernel-reported credentials of an already accepted connection.
//! The caller must own the supervisor and connection. This credential pin does
//! not verify confinement, executable identity, or custody after FD transfer.

use super::{Health, HealthChannel, ProbeError};
use crate::native_host::connected_peer::{ConnectedPeerError, check_connected_peer};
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
        check_connected_peer(&stream, expected.uid, expected.gid, Some(expected.pid)).map_err(
            |error| match error {
                ConnectedPeerError::SocketUnavailable
                | ConnectedPeerError::CredentialUnavailable => PeerError::CredentialUnavailable,
                ConnectedPeerError::WrongSocket => PeerError::Io(io::ErrorKind::InvalidInput),
                ConnectedPeerError::NotConnected => PeerError::Io(io::ErrorKind::NotConnected),
                ConnectedPeerError::Mismatch => PeerError::Mismatch,
            },
        )?;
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
