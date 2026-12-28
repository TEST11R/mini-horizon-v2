//! Native Arcum Auth integration for canonical Terminal session resolution.
//! The platform supplies the existing Auth authority and current login/Ship
//! binding. Neither application requests nor the adapter can issue bindings,
//! grants or identities. This is session admission, not an execution permit.
use crate::gateway::{Identity, Principal};
use amf_contracts::Identifier;
use arcum_core::{Authority, Effect};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

/// Exact current, independently assigned membership policy. This action is
/// not an MCP tool invocation; canonical Guard and destination checks remain
/// mandatory for every actual operation.
pub const SESSION_ACTION: &str = "terminal.session.resolve";

/// Trusted login custody supplies this value; never deserialize it from a
/// client request. Deliberately no Debug or serde implementations.
#[derive(Clone)]
pub struct AuthSessionBinding {
    pin: [u8; 32],
    revision: u64,
    principal: Principal,
    auth_subject: String,
    access: Zeroizing<String>,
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

    fn unchanged(&self, other: &Self) -> bool {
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

pub struct NativeAuthIdentity {
    authority: Arc<Mutex<Authority>>,
    sessions: Arc<dyn CurrentAuthSessions>,
    tenant: String,
    router: String,
    audience: String,
}

impl NativeAuthIdentity {
    /// Use the already composed canonical authority. No Auth bootstrapping or
    /// credentials are created here. Caller sets the exact HTTPS audience.
    pub fn new(
        authority: Arc<Mutex<Authority>>,
        sessions: Arc<dyn CurrentAuthSessions>,
        tenant: String,
        router: String,
        audience: String,
    ) -> Option<Self> {
        if Identifier::parse(&tenant).is_err()
            || Identifier::parse(&router).is_err()
            || !audience.starts_with("https://")
            || !(9..=256).contains(&audience.len())
            || audience
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
            || audience.contains(['#', '@', '\\'])
        {
            return None;
        }
        Some(Self {
            authority,
            sessions,
            tenant,
            router,
            audience,
        })
    }

    fn verify(&self, binding: &AuthSessionBinding, now: u64) -> Option<u64> {
        let mut auth = self.authority.lock().ok()?;
        // A per-call exact resource, not request-provided routing. This path
        // accepts only ordinary resource-bound access credentials. DPoP/mTLS
        // tokens fail in the canonical Auth core without their actual proof.
        auth.set_presentation(None);
        auth.set_resource(Some(self.audience.clone()));
        let checked = (|| {
            // Self-introspection first also authenticates this actual access
            // credential, including kind, containment and resource checks.
            let token = binding.access.as_str();
            let info = auth.introspect(token, token).ok()?;
            let expires = info.exp?;
            if !info.active
                || info.tenant.as_deref() != Some(self.tenant.as_str())
                || info.principal_id.as_deref() != Some(binding.auth_subject.as_str())
                || info.act.is_some()
                || expires <= now
                || info.aud.as_deref() != Some(std::slice::from_ref(&self.audience))
                || !info
                    .scope
                    .as_deref()?
                    .split_ascii_whitespace()
                    .any(|s| s == "openid")
            {
                return None;
            }
            let resource = binding.principal.caller().ok()?;
            // Current exact membership policy, independently authored by
            // Auth. Do not cache a decision or use it as a capability grant.
            let decision = auth.authorize(token, SESSION_ACTION, &resource).ok()?;
            if decision.effect != Effect::Allow
                || decision.tenant != self.tenant
                || decision.action != SESSION_ACTION
                || decision.resource != resource
                || decision.policy_version.is_empty()
                || !decision.obligations.is_empty()
            {
                return None;
            }
            Some(expires.min(binding.principal.expires))
        })();
        // Never leave per-request authentication context in shared authority.
        auth.set_resource(None);
        auth.set_presentation(None);
        checked
    }
}

impl Identity for NativeAuthIdentity {
    fn resolve(&self, pin: &[u8; 32], now: u64) -> Option<Principal> {
        if now == 0 || pin == &[0; 32] {
            return None;
        }
        let current = self.sessions.current(pin)?;
        if &current.pin != pin
            || current.principal.tenant != self.tenant
            || current.principal.router != self.router
            || current.principal.expires <= now
        {
            return None;
        }
        let expires = self.verify(&current, now)?;
        // Fail closed if custody changed during the live Auth checks.
        if !current.unchanged(&self.sessions.current(pin)?) || expires <= now {
            return None;
        }
        let mut principal = current.principal.clone();
        principal.expires = expires;
        Some(principal)
    }
}
