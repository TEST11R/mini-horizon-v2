//! One common browser PKCE and current-session custody lifecycle.
use crate::auth_session::{AuthSessionBinding, CurrentAuthSessions};
#[cfg(feature = "external-auth")]
use crate::external_auth::{ExternalAuthClient, ExternalAuthIdentity};
use crate::gateway::Principal;
use amf_contracts::Identifier;
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;
#[cfg(feature = "native-auth")]
use {crate::native_auth::NativeAuthIdentity, arcum_core::Authority};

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
enum LoginAuthority {
    #[cfg(feature = "native-auth")]
    Native(Arc<Mutex<Authority>>),
    #[cfg(feature = "external-auth")]
    External(Arc<ExternalAuthClient>),
}

pub struct LoginCustody {
    authority: LoginAuthority,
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

impl LoginCustody {
    #[cfg(feature = "native-auth")]
    pub fn new(authority: Arc<Mutex<Authority>>, config: LoginConfig) -> Option<Arc<Self>> {
        Self::with_authority(LoginAuthority::Native(authority), config)
    }

    #[cfg(feature = "external-auth")]
    pub fn new_external(config: LoginConfig, trust_anchor_der: &[u8]) -> Option<Arc<Self>> {
        let client = ExternalAuthClient::new(&config.issuer, trust_anchor_der)?;
        if client.issuer != config.issuer
            || crate::external_auth::https_uri(&config.redirect).is_none()
            || crate::external_auth::https_uri(&config.audience).is_none()
        {
            return None;
        }
        Self::with_authority(LoginAuthority::External(client), config)
    }

    #[cfg(feature = "external-auth")]
    pub fn external_identity(self: &Arc<Self>) -> Option<ExternalAuthIdentity> {
        match &self.authority {
            LoginAuthority::External(client) => ExternalAuthIdentity::from_client(
                client.clone(),
                self.clone(),
                self.config.tenant.clone(),
                self.config.router.clone(),
                self.config.audience.clone(),
            ),
            #[cfg(feature = "native-auth")]
            LoginAuthority::Native(_) => None,
        }
    }

    /// Separate exact destination grant in canonical Auth under the current
    /// bound session. This is not AMF Guard and cannot issue an execution
    /// permit or grant; the caller must still enforce Guard and destination.
    #[cfg(feature = "external-auth")]
    pub fn authorize_external_destination(
        &self,
        session_pin: &[u8; 32],
        catalogue: &mini_horizon_v2::amf_adapter::AmfCataloguePin,
        scope: &mini_horizon_v2::amf_adapter::CanonicalInvocationScope,
        effect: mini_horizon_v2::amf_adapter::AmfEffect,
        now: u64,
    ) -> Option<()> {
        #[cfg(feature = "native-auth")]
        let client = match &self.authority {
            LoginAuthority::External(client) => client,
            LoginAuthority::Native(_) => return None,
        };
        #[cfg(not(feature = "native-auth"))]
        let LoginAuthority::External(client) = &self.authority;
        let current = self.current(session_pin)?;
        if &current.pin != session_pin
            || current.principal.tenant != self.config.tenant
            || current.principal.router != self.config.router
            || current.principal.caller().ok()? != scope.caller
            || catalogue.tenant != self.config.tenant
            || catalogue.app_router != self.config.router
            || scope.expires_at_unix <= now
            || scope.expires_at_unix > current.principal.expires
        {
            return None;
        }
        let policy =
            crate::external_destination::destination_policy_resource(catalogue, scope, effect)?;
        let (expires, after) = client.verify_action(
            &current,
            &self.config.tenant,
            &self.config.audience,
            policy.action,
            &policy.resource,
            now,
        )?;
        if !current.unchanged(&self.current(session_pin)?)
            || expires < scope.expires_at_unix
            || after >= scope.expires_at_unix
        {
            return None;
        }
        Some(())
    }

    fn with_authority(authority: LoginAuthority, config: LoginConfig) -> Option<Arc<Self>> {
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
        let (access, subject, admitted_now, id_expiry) = match &self.authority {
            #[cfg(feature = "native-auth")]
            LoginAuthority::Native(authority) => {
                let (access, subject, admitted_now) =
                    self.redeem_native(authority, code, &pending, now)?;
                (access, subject, admitted_now, pending.principal.expires)
            }
            #[cfg(feature = "external-auth")]
            LoginAuthority::External(client) => client.redeem_login(
                &self.config,
                code,
                &pending.nonce,
                pending.verifier.as_str(),
                now,
            )?,
        };
        let mut principal = pending.principal;
        principal.expires = principal.expires.min(id_expiry);
        if principal.expires <= admitted_now {
            let _ = self.revoke_access(access.as_str());
            return None;
        }
        let Some(mut binding) = AuthSessionBinding::new(pin, 1, principal, subject, access.clone())
        else {
            let _ = self.revoke_access(access.as_str());
            return None;
        };
        drop(access);
        let checked = match &self.authority {
            #[cfg(feature = "native-auth")]
            LoginAuthority::Native(authority) => NativeAuthIdentity::new(
                authority.clone(),
                self.clone(),
                self.config.tenant.clone(),
                self.config.router.clone(),
                self.config.audience.clone(),
            )
            .and_then(|identity| identity.verify(&binding, admitted_now))
            .map(|expires| (expires, admitted_now)),
            #[cfg(feature = "external-auth")]
            LoginAuthority::External(client) => client.verify_membership(
                &binding,
                &self.config.tenant,
                &self.config.audience,
                admitted_now,
            ),
        };
        let Some((expires, after)) = checked else {
            self.revoke(&binding);
            return None;
        };
        binding.principal.expires = expires;
        let Ok(mut custody) = self.state.lock() else {
            self.revoke(&binding);
            return None;
        };
        if after < custody.last_now
            || expires <= after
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
        // last_now tracks observed caller wall time (recorded before the
        // network exchange), not conservative rounded elapsed-time bounds.
        // Advancing it to after can put it seconds ahead of the actual
        // clock and refuse a legitimate immediate second login. Keep
        // after in the admission/expiry checks above, and preserve the
        // monotonic wall-time floor established by begin/finish.
        custody.revision = revision;
        binding.revision = custody.revision;
        custody.active.insert(pin, (browser, binding));
        Some(pin)
    }

    #[cfg(feature = "native-auth")]
    fn redeem_native(
        &self,
        authority: &Arc<Mutex<Authority>>,
        code: &str,
        pending: &PendingLogin,
        now: u64,
    ) -> Option<(Zeroizing<String>, String, u64)> {
        let mut auth = authority.lock().ok()?;
        auth.set_resource(None);
        auth.set_presentation(None);
        auth.set_cert_proof(None);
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
            Some((access, subject, now))
        } else {
            auth.set_resource(Some(self.config.audience.clone()));
            let _ = auth.logout(access.as_str());
            auth.set_resource(None);
            None
        }
    }

    fn revoke(&self, binding: &AuthSessionBinding) -> bool {
        self.revoke_access(binding.access.as_str())
    }

    fn revoke_access(&self, access: &str) -> bool {
        match &self.authority {
            #[cfg(feature = "native-auth")]
            LoginAuthority::Native(authority) => {
                let Ok(mut auth) = authority.lock() else {
                    return false;
                };
                auth.set_presentation(None);
                auth.set_cert_proof(None);
                auth.set_resource(Some(self.config.audience.clone()));
                let revoked = auth.logout(access).is_ok();
                auth.set_resource(None);
                auth.set_presentation(None);
                auth.set_cert_proof(None);
                revoked
            }
            #[cfg(feature = "external-auth")]
            LoginAuthority::External(client) => client.logout_access(access, &self.config.audience),
        }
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

impl CurrentAuthSessions for LoginCustody {
    fn current(&self, pin: &[u8; 32]) -> Option<AuthSessionBinding> {
        let custody = self.state.lock().ok()?;
        let (_, binding) = custody.active.get(pin)?;
        (binding.principal.expires > custody.last_now).then(|| binding.clone())
    }
}
