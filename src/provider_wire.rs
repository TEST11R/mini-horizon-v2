//! Bounded framing for an isolated provider's private health channel.
//!
//! This codec does not create a connection, authenticate a peer, or authorize
//! execution. The permitted message types deliberately have no effect command.

use std::num::NonZeroU64;
use std::time::{Duration, Instant};

pub const HEADER_BYTES: usize = 20;
pub const MAX_BODY_BYTES: usize = 1024;
const MAGIC: [u8; 4] = *b"MH2P";
const VERSION: u8 = 1;
const MAX_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    HealthRequest = 1,
    HealthReply = 2,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WireError {
    Malformed,
    WrongVersion,
    TooLarge,
    Busy,
    Expired,
    Unexpected,
    Exhausted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Header {
    pub kind: Kind,
    pub request_id: NonZeroU64,
    pub body_bytes: usize,
}

impl Header {
    /// Read and validate exactly the fixed header before allocating any body.
    pub fn parse(bytes: &[u8; HEADER_BYTES]) -> Result<Self, WireError> {
        if bytes[..4] != MAGIC || bytes[6..8] != [0, 0] {
            return Err(WireError::Malformed);
        }
        if bytes[4] != VERSION {
            return Err(WireError::WrongVersion);
        }
        let kind = match bytes[5] {
            1 => Kind::HealthRequest,
            2 => Kind::HealthReply,
            _ => return Err(WireError::Malformed),
        };
        let request_id = NonZeroU64::new(u64::from_be_bytes(
            bytes[8..16].try_into().map_err(|_| WireError::Malformed)?,
        ))
        .ok_or(WireError::Malformed)?;
        let body_bytes =
            u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| WireError::Malformed)?)
                as usize;
        validate_body(kind, body_bytes)?;
        Ok(Self {
            kind,
            request_id,
            body_bytes,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Frame<'a> {
    pub header: Header,
    pub body: &'a [u8],
}

fn validate_body(kind: Kind, len: usize) -> Result<(), WireError> {
    if len > MAX_BODY_BYTES {
        return Err(WireError::TooLarge);
    }
    if kind == Kind::HealthRequest && len != 0 {
        return Err(WireError::Malformed);
    }
    Ok(())
}

pub fn decode(bytes: &[u8]) -> Result<Frame<'_>, WireError> {
    let prefix: &[u8; HEADER_BYTES] = bytes
        .get(..HEADER_BYTES)
        .ok_or(WireError::Malformed)?
        .try_into()
        .map_err(|_| WireError::Malformed)?;
    let header = Header::parse(prefix)?;
    let body = &bytes[HEADER_BYTES..];
    if body.len() != header.body_bytes {
        return Err(WireError::Malformed);
    }
    Ok(Frame { header, body })
}

pub fn encode(kind: Kind, request_id: NonZeroU64, body: &[u8]) -> Result<Vec<u8>, WireError> {
    validate_body(kind, body.len())?;
    let mut out = Vec::with_capacity(HEADER_BYTES + body.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&[VERSION, kind as u8, 0, 0]);
    out.extend_from_slice(&request_id.get().to_be_bytes());
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    Ok(out)
}

/// One fence per authenticated provider session once transport exists.
/// A deadline is absolute and is not advanced by partial bytes or wrong IDs.
#[derive(Default)]
pub struct ReplyFence {
    next: u64,
    pending: Option<(NonZeroU64, Instant)>,
}

impl ReplyFence {
    pub fn begin(&mut self, now: Instant, deadline: Instant) -> Result<NonZeroU64, WireError> {
        if self.pending.is_some_and(|(_, end)| now < end) {
            return Err(WireError::Busy);
        }
        if deadline <= now || deadline.duration_since(now) > MAX_WAIT {
            return Err(WireError::Expired);
        }
        let id = self
            .next
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(WireError::Exhausted)?;
        self.next = id.get();
        self.pending = Some((id, deadline));
        Ok(id)
    }

    pub fn accept(&mut self, bytes: &[u8], now: Instant) -> Result<(), WireError> {
        let (expected, deadline) = self.pending.ok_or(WireError::Unexpected)?;
        if now >= deadline {
            self.pending = None;
            return Err(WireError::Expired);
        }
        let frame = decode(bytes)?;
        if frame.header.kind != Kind::HealthReply || frame.header.request_id != expected {
            return Err(WireError::Unexpected);
        }
        self.pending = None;
        Ok(())
    }
}

/// Transport for a preconnected private Unix socket. Not a provider launcher.
#[cfg(unix)]
pub mod unix;
