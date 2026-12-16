#![cfg(target_os = "linux")]

use mini_horizon_v2::provider_wire::unix::{
    Health,
    linux_peer::{ExpectedPeer, PeerError, PeerHealthChannel},
};
use mini_horizon_v2::provider_wire::{HEADER_BYTES, Header, Kind, encode};
use rustix::process::{getegid, geteuid};
use std::io::{Read, Write};
use std::num::NonZeroU32;
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[test]
fn socketpair_accepts_exact_kernel_credentials_not_caller_supplied_identity() {
    let (Some(uid), Some(gid)) = (
        NonZeroU32::new(geteuid().as_raw()),
        NonZeroU32::new(getegid().as_raw()),
    ) else {
        // Root cannot be represented as the expected peer in production.
        assert!(geteuid().is_root() || getegid().as_raw() == 0);
        return;
    };
    let (local, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let identity = ExpectedPeer {
        pid: NonZeroU32::new(std::process::id()).unwrap(),
        uid,
        gid,
    };
    let wrong = ExpectedPeer {
        uid: NonZeroU32::new(uid.get() ^ (1 << 30)).unwrap(),
        ..identity
    };
    assert!(matches!(
        PeerHealthChannel::from_accepted_socket(local.try_clone().unwrap(), wrong),
        Err(PeerError::Mismatch)
    ));
    let wrong_pid = ExpectedPeer {
        pid: NonZeroU32::new(identity.pid.get() ^ (1 << 30)).unwrap(),
        ..identity
    };
    assert!(matches!(
        PeerHealthChannel::from_accepted_socket(local.try_clone().unwrap(), wrong_pid),
        Err(PeerError::Mismatch)
    ));
    let mut channel = PeerHealthChannel::from_accepted_socket(local, identity).unwrap();
    let fixture = std::thread::spawn(move || {
        let mut buf = [0; HEADER_BYTES];
        peer.read_exact(&mut buf).unwrap();
        let header = Header::parse(&buf).unwrap();
        peer.write_all(&encode(Kind::HealthReply, header.request_id, &[1]).unwrap())
            .unwrap();
    });
    assert_eq!(channel.probe(Duration::from_secs(2)), Ok(Health::Healthy));
    fixture.join().unwrap();
}
