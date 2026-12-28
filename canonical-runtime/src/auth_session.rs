//! Shared trusted session custody; never accepted from application requests.
use crate::gateway::Principal;
use amf_contracts::Identifier;
use zeroize::Zeroizing;

/// Exact current, independently assigned membership policy. This action is
/// not an MCP tool invocation; canonical Guard and destination checks remain
/// mandatory for every actual operation.
pub const SESSION_ACTION: &str = "terminal.session.resolve";

/// Trusted login custody supplies this value; never deserialize it from a
/// client request. Deliberately no Debug or serde implementations.
#[derive(Clone)]
pub struct AuthSessionBinding {
    pub(crate) pin: [u8; 32],
    pub(crate) revision: u64,
    pub(crate) principal: Principal,
    pub(crate) auth_subject: String,
    pub(crate) access: Zeroizing<String>,
}

impl AuthSessionBinding {
    pub fn new(
        pin: [u8; 32],
        revision: u64,
        principal: Principal,
        auth_subject: String,
        access: Zeroizing<String>,
    ) -> Option<Self> {
        if pin == [0; 32]
            || revision == 0
            || principal.expires == 0
            || principal.caller().is_err()
            || Identifier::parse(&auth_subject).is_err()
            || !(16..=4096).contains(&access.len())
            || access
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        {
            return None;
        }
        Some(Self {
            pin,
            revision,
            principal,
            auth_subject,
            access,
        })
    }

    /// Non-authoritative local custody metadata for the trusted platform
    /// owner after login. Never use this to admit an operation; every
    /// operation must resolve current canonical Auth independently.
    pub fn bound_principal(&self) -> &Principal {
        &self.principal
    }

    pub(crate) fn unchanged(&self, other: &Self) -> bool {
        self.pin == other.pin
            && self.revision == other.revision
            && self.principal == other.principal
            && self.auth_subject == other.auth_subject
            && self.access.as_str() == other.access.as_str()
    }
}

/// Existing platform login/Ship custody, not a new issuer. The implementation
/// must return only active current bindings and monotonically change revision
/// when a binding changes. Missing custody means fail closed.
pub trait CurrentAuthSessions: Send + Sync {
    fn current(&self, pin: &[u8; 32]) -> Option<AuthSessionBinding>;
}
