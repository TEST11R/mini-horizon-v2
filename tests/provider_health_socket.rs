#![cfg(unix)]

use mini_horizon_v2::provider_wire::unix::{Health, HealthChannel, ProbeError};
use mini_horizon_v2::provider_wire::{HEADER_BYTES, Header, Kind, WireError, encode};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

fn read_id(peer: &mut UnixStream) -> std::num::NonZeroU64 {
    let mut header = [0; HEADER_BYTES];
    peer.read_exact(&mut header).unwrap();
    let prefix = Header::parse(&header).unwrap();
    assert_eq!(prefix.kind, Kind::HealthRequest);
    prefix.request_id
}

#[test]
fn consecutive_health_requests_use_distinct_ids_without_any_execution() {
    let (local, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let worker = thread::spawn(move || {
        let first = read_id(&mut peer);
        peer.write_all(&encode(Kind::HealthReply, first, &[0]).unwrap())
            .unwrap();
        let second = read_id(&mut peer);
        assert!(second > first);
        peer.write_all(&encode(Kind::HealthReply, second, &[1]).unwrap())
            .unwrap();
    });
    let mut channel = HealthChannel::from_connected_socket(local).unwrap();
    assert_eq!(channel.probe(Duration::from_secs(2)), Ok(Health::Unhealthy));
    assert_eq!(channel.probe(Duration::from_secs(2)), Ok(Health::Healthy));
    worker.join().unwrap();
}

#[test]
fn malformed_response_closes_the_channel() {
    let (local, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let worker = thread::spawn(move || {
        let id = read_id(&mut peer);
        peer.write_all(&encode(Kind::HealthReply, id, &[2]).unwrap())
            .unwrap();
    });
    let mut channel = HealthChannel::from_connected_socket(local).unwrap();
    assert_eq!(
        channel.probe(Duration::from_secs(2)),
        Err(ProbeError::Protocol(WireError::Malformed))
    );
    assert_eq!(
        channel.probe(Duration::from_secs(2)),
        Err(ProbeError::Closed)
    );
    worker.join().unwrap();
}

#[test]
fn no_response_returns_deadline_and_closes_instead_of_hanging() {
    let (local, _peer_with_no_response) = UnixStream::pair().unwrap();
    let mut channel = HealthChannel::from_connected_socket(local).unwrap();
    assert_eq!(
        channel.probe(Duration::from_millis(25)),
        Err(ProbeError::Deadline)
    );
    assert_eq!(
        channel.probe(Duration::from_secs(2)),
        Err(ProbeError::Closed)
    );
}
