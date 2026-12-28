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

// Trusted browser-session custody is owned by the platform, not a Terminal
// request or a second listener. Pending authorization codes are one shot;
// application clients receive an opaque pin only.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

const MAX_PENDING: usize = 128;
const MAX_SESSIONS: usize = 512;
const PENDING_TTL: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct LoginConfig {
    pub issuer: String,
    pub client_id: String,
    pub redirect: String,
    pub audience: String,
    pub tenant: String,
    pub router: String,
}

/// Browser redirect parameters only. The verifier and access credential never
/// leave platform custody. No password collection or authentication endpoint.
pub struct LoginStart {
    pub state: String,
    pub nonce: String,
    pub challenge: String,
}

struct PendingLogin {
    state_hash: [u8; 32],
    nonce: String,
    verifier: Zeroizing<String>,
    principal: Principal,
    started: Instant,
    now: u64,
}
struct LoginState {
    pending: BTreeMap<[u8; 32], PendingLogin>,
    active: BTreeMap<[u8; 32], ([u8; 32], AuthSessionBinding)>,
    revision: u64,
    last_now: u64,
}
pub struct NativeLoginCustody {
    authority: Arc<Mutex<Authority>>,
    config: LoginConfig,
    state: Mutex<LoginState>,
}

fn random_value() -> Option<[u8; 32]> {
    let mut value = [0; 32];
    getrandom::getrandom(&mut value).ok()?;
    (value != [0; 32]).then_some(value)
}

fn exact_https(value: &str) -> bool {
    value.starts_with("https://")
        && (9..=256).contains(&value.len())
        && !value.contains(['#', '@', '\\'])
        && !value
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
}

impl NativeLoginCustody {
    pub fn new(authority: Arc<Mutex<Authority>>, config: LoginConfig) -> Option<Arc<Self>> {
        if !exact_https(&config.issuer)
            || !exact_https(&config.redirect)
            || !exact_https(&config.audience)
            || Identifier::parse(&config.tenant).is_err()
            || Identifier::parse(&config.router).is_err()
            || Identifier::parse(&config.client_id).is_err()
        {
            return None;
        }
        Some(Arc::new(Self {
            authority,
            config,
            state: Mutex::new(LoginState {
                pending: BTreeMap::new(),
                active: BTreeMap::new(),
                revision: 0,
                last_now: 0,
            }),
        }))
    }

    /// Browser identity and Ship/Pilot are supplied by existing trusted
    /// platform custody. Never populate them from arbitrary app input.
    pub fn begin(&self, browser: [u8; 32], principal: Principal, now: u64) -> Option<LoginStart> {
        if browser == [0; 32]
            || now == 0
            || principal.expires <= now
            || principal.tenant != self.config.tenant
            || principal.router != self.config.router
            || principal.caller().is_err()
        {
            return None;
        }
        let state = URL_SAFE_NO_PAD.encode(random_value()?);
        let nonce = URL_SAFE_NO_PAD.encode(random_value()?);
        let mut verifier_bytes = random_value()?;
        let verifier = Zeroizing::new(URL_SAFE_NO_PAD.encode(verifier_bytes));
        verifier_bytes.zeroize();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut custody = self.state.lock().ok()?;
        if now < custody.last_now {
            return None;
        }
        custody.last_now = now;
        custody
            .pending
            .retain(|_, p| p.started.elapsed() < PENDING_TTL && p.principal.expires > now);
        custody.active.retain(|_, (_, b)| b.principal.expires > now);
        if custody.pending.contains_key(&browser)
            || custody.pending.len() >= MAX_PENDING
            || custody.active.len() >= MAX_SESSIONS
        {
            return None;
        }
        custody.pending.insert(
            browser,
            PendingLogin {
                state_hash: Sha256::digest(state.as_bytes()).into(),
                nonce: nonce.clone(),
                verifier,
                principal,
                started: Instant::now(),
                now,
            },
        );
        Some(LoginStart {
            state,
            nonce,
            challenge,
        })
    }

    /// Exact configured callback, one shot, bound to the trusted browser.
    /// A valid state is consumed before exchanging the code; never retry an
    /// ambiguous Auth operation. Wrong state cannot cancel another login.
    pub fn finish(
        self: &Arc<Self>,
        browser: [u8; 32],
        state: &str,
        code: &str,
        now: u64,
    ) -> Option<[u8; 32]> {
        if state.len() != 43
            || !(16..=4096).contains(&code.len())
            || code
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        {
            return None;
        }
        let pin = random_value()?;
        let pending = {
            let mut custody = self.state.lock().ok()?;
            if now < custody.last_now || custody.active.contains_key(&pin) {
                return None;
            }
            custody.last_now = now;
            let candidate = custody.pending.get(&browser)?;
            let received: [u8; 32] = Sha256::digest(state.as_bytes()).into();
            if !bool::from(candidate.state_hash.ct_eq(&received)) {
                return None;
            }
            custody.pending.remove(&browser)?
        };
        if pending.started.elapsed() >= PENDING_TTL
            || now < pending.now
            || now >= pending.principal.expires
        {
            return None;
        }
        let access = {
            let mut auth = self.authority.lock().ok()?;
            auth.set_resource(None);
            auth.set_presentation(None);
            let mut pair = auth
                .redeem_code(
                    &self.config.client_id,
                    None,
                    code,
                    &self.config.redirect,
                    pending.verifier.as_str(),
                    std::slice::from_ref(&self.config.audience),
                    None,
                    &[],
                )
                .ok()?;
            let access = Zeroizing::new(std::mem::take(&mut pair.access_token));
            let id = pair.id_token.take().map(Zeroizing::new);
            let _refresh = pair.refresh_token.take().map(Zeroizing::new);
            let checked = (|| {
                if pair.token_type != "Bearer"
                    || pair.actor_id.is_some()
                    || pair.dpop_jkt.is_some()
                    || pair.resources != [self.config.audience.clone()]
                    || !pair.scopes.iter().any(|s| s == "openid")
                {
                    return None;
                }
                let id = id.as_ref()?;
                if id.len() > 8192
                    || auth
                        .verify_id_token(id.as_str(), &self.config.client_id)
                        .ok()?
                        != pair.principal_id
                {
                    return None;
                }
                // The entire JWT has been signature/issuer/audience verified
                // by Auth. Independently bind exact configured issuer and
                // nonce to this one-shot pending browser transaction.
                let decoded = Zeroizing::new(URL_SAFE_NO_PAD.decode(id.split('.').nth(1)?).ok()?);
                let claims: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
                if claims["iss"].as_str()? != self.config.issuer
                    || claims["nonce"].as_str()? != pending.nonce
                    || claims["sub"].as_str()? != pair.principal_id
                    || claims["exp"].as_u64()? <= now
                {
                    return None;
                }
                Some(pair.principal_id)
            })();
            if let Some(subject) = checked {
                (access, subject)
            } else {
                auth.set_resource(Some(self.config.audience.clone()));
                let _ = auth.logout(access.as_str());
                auth.set_resource(None);
                return None;
            }
        };
        let identity = NativeAuthIdentity::new(
            self.authority.clone(),
            self.clone(),
            self.config.tenant.clone(),
            self.config.router.clone(),
            self.config.audience.clone(),
        )?;
        let Some(mut binding) =
            AuthSessionBinding::new(pin, 1, pending.principal, access.1, access.0.clone())
        else {
            let _ = self.revoke_access(access.0.as_str());
            return None;
        };
        drop(access.0);
        let Some(expires) = identity.verify(&binding, now) else {
            self.revoke(&binding);
            return None;
        };
        binding.principal.expires = expires;
        let Ok(mut custody) = self.state.lock() else {
            self.revoke(&binding);
            return None;
        };
        if now < custody.last_now
            || expires <= now
            || custody.active.len() >= MAX_SESSIONS
            || custody.active.contains_key(&pin)
        {
            drop(custody);
            self.revoke(&binding);
            return None;
        }
        let Some(revision) = custody.revision.checked_add(1) else {
            drop(custody);
            self.revoke(&binding);
            return None;
        };
        custody.revision = revision;
        binding.revision = custody.revision;
        custody.active.insert(pin, (browser, binding));
        Some(pin)
    }

    fn revoke(&self, binding: &AuthSessionBinding) -> bool {
        self.revoke_access(binding.access.as_str())
    }

    fn revoke_access(&self, access: &str) -> bool {
        let Ok(mut auth) = self.authority.lock() else {
            return false;
        };
        auth.set_presentation(None);
        auth.set_resource(Some(self.config.audience.clone()));
        let revoked = auth.logout(access).is_ok();
        auth.set_resource(None);
        auth.set_presentation(None);
        revoked
    }

    /// Remove local custody first, even if canonical logout outcome is unknown.
    /// The browser must own this exact pin. Never automatically retry.
    pub fn logout(&self, browser: [u8; 32], pin: &[u8; 32]) -> bool {
        let binding = {
            let Ok(mut custody) = self.state.lock() else {
                return false;
            };
            if custody
                .active
                .get(pin)
                .is_none_or(|(owner, _)| owner != &browser)
            {
                return false;
            }
            let Some((_, binding)) = custody.active.remove(pin) else {
                return false;
            };
            binding
        };
        self.revoke(&binding)
    }
}

impl CurrentAuthSessions for NativeLoginCustody {
    fn current(&self, pin: &[u8; 32]) -> Option<AuthSessionBinding> {
        let custody = self.state.lock().ok()?;
        let (_, binding) = custody.active.get(pin)?;
        (binding.principal.expires > custody.last_now).then(|| binding.clone())
    }
}
