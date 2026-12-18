//! Linux supplementary custody for a connected stream held by a trusted supervisor.
//! No path is opened, no data is read, and success is not application identity,
//! liveness, confinement, or operation authorization. Only check a connection
//! established by its intended peer; SO_PEERCRED is a connection-time snapshot,
//! not proof of possession after descriptor transfer.

use rustix::net::sockopt::{socket_domain, socket_peercred, socket_type};
use rustix::net::{AddressFamily, SocketType, getpeername};
use std::num::NonZeroU32;
use std::os::fd::AsFd;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConnectedPeerError {
    SocketUnavailable,
    WrongSocket,
    NotConnected,
    CredentialUnavailable,
    Mismatch,
}

/// Match explicit, non-root pins selected by the trusted supervisor. A known
/// process ID may additionally be pinned; UID/GID are always checked.
pub(crate) fn check_connected_peer(
    socket: &impl AsFd,
    uid: NonZeroU32,
    gid: NonZeroU32,
    pid: Option<NonZeroU32>,
) -> Result<(), ConnectedPeerError> {
    let domain = socket_domain(socket).map_err(|_| ConnectedPeerError::SocketUnavailable)?;
    let kind = socket_type(socket).map_err(|_| ConnectedPeerError::SocketUnavailable)?;
    if domain != AddressFamily::UNIX || kind != SocketType::STREAM {
        return Err(ConnectedPeerError::WrongSocket);
    }
    if !matches!(getpeername(socket), Ok(Some(_))) {
        return Err(ConnectedPeerError::NotConnected);
    }

    let peer = socket_peercred(socket).map_err(|_| ConnectedPeerError::CredentialUnavailable)?;
    if peer.uid.as_raw() != uid.get()
        || peer.gid.as_raw() != gid.get()
        || pid.is_some_and(|expected| {
            u32::try_from(peer.pid.as_raw_nonzero().get()).ok() != Some(expected.get())
        })
    {
        return Err(ConnectedPeerError::Mismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::net::socket;
    use rustix::process::{getegid, geteuid};
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixDatagram, UnixStream};
    use std::time::Duration;

    #[test]
    fn rejects_unconnected_stream_and_nonstream_socket() {
        let stream = socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap();
        assert_eq!(
            check_connected_peer(&stream, NonZeroU32::MIN, NonZeroU32::MIN, None),
            Err(ConnectedPeerError::NotConnected)
        );
        let (datagram, _peer) = UnixDatagram::pair().unwrap();
        assert_eq!(
            check_connected_peer(&datagram, NonZeroU32::MIN, NonZeroU32::MIN, None),
            Err(ConnectedPeerError::WrongSocket)
        );
    }

    #[test]
    fn matches_kernel_pins_without_consuming_data_or_returning_authority() {
        let (mut local, mut peer) = UnixStream::pair().unwrap();
        let (Some(uid), Some(gid)) = (
            NonZeroU32::new(geteuid().as_raw()),
            NonZeroU32::new(getegid().as_raw()),
        ) else {
            // A privileged integration runner can test refusal only.
            assert_eq!(
                check_connected_peer(&local, NonZeroU32::MIN, NonZeroU32::MIN, None),
                Err(ConnectedPeerError::Mismatch)
            );
            return;
        };
        let pid = NonZeroU32::new(std::process::id()).unwrap();
        let different =
            |id: NonZeroU32| NonZeroU32::new(id.get().checked_add(1).unwrap_or(1)).unwrap();
        assert_eq!(
            check_connected_peer(&local, different(uid), gid, Some(pid)),
            Err(ConnectedPeerError::Mismatch)
        );
        assert_eq!(
            check_connected_peer(&local, uid, different(gid), Some(pid)),
            Err(ConnectedPeerError::Mismatch)
        );
        assert_eq!(
            check_connected_peer(&local, uid, gid, Some(different(pid))),
            Err(ConnectedPeerError::Mismatch)
        );
        local
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        peer.write_all(b"data").unwrap();
        assert_eq!(check_connected_peer(&local, uid, gid, None), Ok(()));
        assert_eq!(check_connected_peer(&local, uid, gid, Some(pid)), Ok(()));
        let mut actual = [0_u8; 4];
        local.read_exact(&mut actual).unwrap();
        assert_eq!(&actual, b"data");
    }
}
