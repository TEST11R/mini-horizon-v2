//! External canonical Arcum Auth current-membership adapter. It owns no
//! issuer, credentials, policy or execution authority. All decisions are
//! fresh authenticated HTTPS responses and require current local custody.
use crate::auth_session::{AuthSessionBinding, CurrentAuthSessions, SESSION_ACTION};
use crate::gateway::{Identity, Principal};
use amf_contracts::Identifier;
use serde::Deserialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ureq::http::{HeaderValue, Uri, header};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
use zeroize::Zeroizing;

const PATH: &str = "/v1/authorize/current-membership";
const MAX_RESPONSE: u64 = 32 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

pub struct ExternalAuthIdentity {
    agent: ureq::Agent,
    endpoint: String,
    sessions: Arc<dyn CurrentAuthSessions>,
    tenant: String,
    router: String,
    audience: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MembershipResponse {
    decision: Decision,
    expires_at_unix: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    id: String,
    effect: String,
    reason: String,
    policy_version: String,
    action: String,
    resource: String,
    tenant: String,
    obligations: Vec<String>,
    cache_ms: u64,
}

fn https_uri(value: &str) -> Option<Uri> {
    if !(9..=256).contains(&value.len())
        || !value.is_ascii()
        || value.contains(['#', '@', '\\'])
        || value
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return None;
    }
    let uri = value.parse::<Uri>().ok()?;
    (uri.scheme_str() == Some("https") && uri.authority().is_some()).then_some(uri)
}

fn endpoint(issuer: &str) -> Option<String> {
    let uri = https_uri(issuer)?;
    if uri.path() != "/" || uri.query().is_some() {
        return None;
    }
    Some(format!("{}{}", issuer.trim_end_matches('/'), PATH))
}

fn checked_response(
    raw: &[u8],
    tenant: &str,
    resource: &str,
    now: u64,
    custody_expiry: u64,
) -> Option<u64> {
    if raw.len() as u64 > MAX_RESPONSE {
        return None;
    }
    let response: MembershipResponse = serde_json::from_slice(raw).ok()?;
    let decision = response.decision;
    if decision.effect != "allow"
        || decision.tenant != tenant
        || decision.action != SESSION_ACTION
        || decision.resource != resource
        || decision.policy_version.is_empty()
        || decision.id.is_empty()
        || decision.reason.len() > 4096
        || !decision.obligations.is_empty()
        || response.expires_at_unix <= now
    {
        return None;
    }
    // The server may include a cache hint. This client never caches a
    // membership decision or reuses it for another operation.
    let _ = decision.cache_ms;
    let expires = response.expires_at_unix.min(custody_expiry);
    (expires > now).then_some(expires)
}

impl ExternalAuthIdentity {
    /// The exact issuer and trust anchor must be independently provisioned
    /// by the platform owner. No ambient proxies, trust roots or redirects.
    /// The standard TLS stack still checks hostname and validity.
    pub fn new(
        issuer: &str,
        trust_anchor_der: &[u8],
        sessions: Arc<dyn CurrentAuthSessions>,
        tenant: String,
        router: String,
        audience: String,
    ) -> Option<Self> {
        let endpoint = endpoint(issuer)?;
        https_uri(&audience)?;
        if Identifier::parse(&tenant).is_err()
            || Identifier::parse(&router).is_err()
            || !(64..=32768).contains(&trust_anchor_der.len())
        {
            return None;
        }
        let anchor = Certificate::from_der(trust_anchor_der).to_owned();
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .root_certs(RootCerts::new_with_certs(&[anchor]))
            .build();
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .proxy(None)
            .max_redirects(0)
            .max_idle_connections(0)
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_global(Some(TIMEOUT))
            .tls_config(tls)
            .build();
        Some(Self {
            agent: ureq::Agent::new_with_config(config),
            endpoint,
            sessions,
            tenant,
            router,
            audience,
        })
    }

    fn verify(&self, binding: &AuthSessionBinding, now: u64) -> Option<(u64, u64)> {
        let resource = binding.principal.caller().ok()?;
        if !(16..=512).contains(&binding.access.len()) {
            return None;
        }
        let bearer = Zeroizing::new(format!("Bearer {}", binding.access.as_str()));
        let mut auth = HeaderValue::from_str(bearer.as_str()).ok()?;
        auth.set_sensitive(true);
        let started = Instant::now();
        // A single exact non-redirecting request. Any ambiguous error is a
        // denial at this boundary; never retry an admission automatically.
        let request = serde_json::to_vec(&serde_json::json!({
            "tenant": self.tenant,
            "subject": binding.auth_subject,
            "audience": self.audience,
            "action": SESSION_ACTION,
            "resource": resource,
        }))
        .ok()?;
        let mut response = self
            .agent
            .post(&self.endpoint)
            .header(header::AUTHORIZATION, auth)
            .header(header::CONTENT_TYPE, "application/json")
            .header("resource", &self.audience)
            .send(request.as_slice())
            .ok()?;
        if response.status() != 200
            || response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                != Some("application/json")
        {
            return None;
        }
        let raw = Zeroizing::new(
            response
                .body_mut()
                .with_config()
                .limit(MAX_RESPONSE)
                .read_to_vec()
                .ok()?,
        );
        let elapsed = started.elapsed();
        let after = now
            .checked_add(elapsed.as_secs())?
            .checked_add(u64::from(elapsed.subsec_nanos() != 0))?;
        let expires = checked_response(
            &raw,
            &self.tenant,
            &resource,
            after,
            binding.principal.expires,
        )?;
        Some((expires, after))
    }
}

impl Identity for ExternalAuthIdentity {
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
        let (expires, after) = self.verify(&current, now)?;
        if !current.unchanged(&self.sessions.current(pin)?) || expires <= after {
            return None;
        }
        let mut principal = current.principal.clone();
        principal.expires = expires;
        Some(principal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_https_issuer_and_response_contract() {
        assert_eq!(
            endpoint("https://auth.lab.invalid/").as_deref(),
            Some("https://auth.lab.invalid/v1/authorize/current-membership")
        );
        for invalid in [
            "http://auth.lab.invalid",
            "https://auth.lab.invalid/path",
            "https://auth.lab.invalid/?x=1",
            "https://auth.lab.invalid#x",
            "https://x@auth.lab.invalid",
            "https:///",
        ] {
            assert!(endpoint(invalid).is_none());
        }
        let mut payload = serde_json::json!({
            "decision":{"id":"d1","effect":"allow","reason":"policy","policy_version":"p1","action":SESSION_ACTION,"resource":"ship/app/pilot","tenant":"root","obligations":[],"cache_ms":5000},
            "expires_at_unix":120
        });
        let check = |v: &serde_json::Value| {
            checked_response(
                &serde_json::to_vec(v).unwrap(),
                "root",
                "ship/app/pilot",
                100,
                110,
            )
        };
        assert_eq!(check(&payload), Some(110));
        for (field, wrong) in [
            ("effect", "deny"),
            ("tenant", "other"),
            ("resource", "other"),
            ("action", "other"),
            ("policy_version", ""),
        ] {
            let old = std::mem::replace(&mut payload["decision"][field], serde_json::json!(wrong));
            assert_eq!(check(&payload), None);
            payload["decision"][field] = old;
        }
        payload["decision"]["obligations"] = serde_json::json!(["approval"]);
        assert_eq!(check(&payload), None);
        payload["decision"]["obligations"] = serde_json::json!([]);
        payload["expires_at_unix"] = serde_json::json!(100);
        assert_eq!(check(&payload), None);
        payload["expires_at_unix"] = serde_json::json!(120);
        payload["extra"] = serde_json::json!(true);
        assert_eq!(check(&payload), None);
    }
}
