//! Native Arcum Auth integration for canonical Terminal session resolution.
//! The platform supplies the existing Auth authority and current login/Ship
//! binding. Neither application requests nor the adapter can issue bindings,
//! grants or identities. This is session admission, not an execution permit.
use crate::gateway::{Identity, Principal};
use amf_contracts::Identifier;
use arcum_core::{Authority, Effect};
use std::sync::{Arc, Mutex};

pub use crate::auth_session::{AuthSessionBinding, CurrentAuthSessions, SESSION_ACTION};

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

    pub(crate) fn verify(&self, binding: &AuthSessionBinding, now: u64) -> Option<u64> {
        let mut auth = self.authority.lock().ok()?;
        // A per-call exact resource, not request-provided routing. This path
        // accepts only ordinary resource-bound access credentials. DPoP/mTLS
        // tokens fail in the canonical Auth core without their actual proof.
        auth.set_presentation(None);
        auth.set_cert_proof(None);
        auth.set_resource(Some(self.audience.clone()));
        let checked = (|| {
            // Canonical current membership combines the former exact
            // self-introspection and authorization checks. Both logical
            // admissions are retained in one atomic current principal CAS.
            // No authority decision is cached in this adapter.
            let resource = binding.principal.caller().ok()?;
            let (decision, expires) = auth
                .authorize_current_membership(
                    binding.access.as_str(),
                    &self.tenant,
                    &binding.auth_subject,
                    &self.audience,
                    SESSION_ACTION,
                    &resource,
                )
                .ok()?;
            if expires <= now {
                return None;
            }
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
        auth.set_cert_proof(None);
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

pub use crate::auth_login::{LoginConfig, LoginCustody as NativeLoginCustody, LoginStart};
