use mini_horizon_v2::provider_wire::{
    HEADER_BYTES, Header, Kind, MAX_BODY_BYTES, ReplyFence, WireError, decode, encode,
};
use std::num::NonZeroU64;
use std::time::{Duration, Instant};

#[test]
fn rejects_invalid_headers_and_lengths_before_body_allocation() {
    let id = NonZeroU64::MIN;
    let valid = encode(Kind::HealthReply, id, b"status").unwrap();
    let frame = decode(&valid).unwrap();
    assert_eq!(frame.header.request_id, id);
    assert_eq!(frame.body, b"status");
    for len in [0, HEADER_BYTES - 1, valid.len() - 1] {
        assert_eq!(decode(&valid[..len]), Err(WireError::Malformed));
    }
    let mut extra = valid.clone();
    extra.push(0);
    assert_eq!(decode(&extra), Err(WireError::Malformed));
    let mut wrong_version = valid.clone();
    wrong_version[4] = 2;
    assert_eq!(decode(&wrong_version), Err(WireError::WrongVersion));
    let mut oversize: [u8; HEADER_BYTES] = valid[..HEADER_BYTES].try_into().unwrap();
    oversize[16..20].copy_from_slice(&((MAX_BODY_BYTES + 1) as u32).to_be_bytes());
    assert_eq!(Header::parse(&oversize), Err(WireError::TooLarge));
    let mut zero_id = valid;
    zero_id[8..16].fill(0);
    assert_eq!(decode(&zero_id), Err(WireError::Malformed));
    assert_eq!(
        encode(Kind::HealthRequest, id, b"unexpected body"),
        Err(WireError::Malformed)
    );
}

#[test]
fn wrong_reply_never_consumes_current_request_or_extends_deadline() {
    let now = Instant::now();
    let deadline = now + Duration::from_secs(1);
    let mut fence = ReplyFence::default();
    let first = fence.begin(now, deadline).unwrap();
    assert_eq!(fence.begin(now, deadline), Err(WireError::Busy));
    let request = encode(Kind::HealthRequest, first, &[]).unwrap();
    let reply = encode(Kind::HealthReply, first, b"ok").unwrap();
    assert_eq!(fence.accept(&request, now), Err(WireError::Unexpected));
    assert_eq!(fence.accept(&reply[..3], now), Err(WireError::Malformed));
    assert_eq!(fence.accept(&reply, deadline), Err(WireError::Expired));
    let second = fence
        .begin(deadline, deadline + Duration::from_secs(1))
        .unwrap();
    assert!(second > first);
    assert_eq!(fence.accept(&reply, deadline), Err(WireError::Unexpected));
    let reply2 = encode(Kind::HealthReply, second, b"ok").unwrap();
    assert_eq!(fence.accept(&reply2, deadline), Ok(()));
    assert_eq!(fence.accept(&reply2, deadline), Err(WireError::Unexpected));
}
