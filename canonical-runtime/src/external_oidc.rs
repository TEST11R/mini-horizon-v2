//! Verify the canonical Auth code redemption and current signed ID token over
//! the same provisioned HTTPS client. No new issuer or local authorization.
use crate::auth_login::LoginConfig;
use crate::external_auth::{ExternalAuthClient, elapsed_now};
use amf_contracts::Identifier;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, time::Instant};
use zeroize::{Zeroize, Zeroizing};

#[derive(Serialize)]
struct CodeRequest<'a> {
    grant_type: &'static str,
    client_id: &'a str,
    code: &'a str,
    redirect_uri: &'a str,
    code_verifier: &'a str,
    resource: [&'a str; 1],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    token_type: String,
    scopes: Vec<String>,
    principal_id: String,
    #[serde(rename = "switch")]
    _switch: serde_json::Value,
    dpop_jkt: Option<String>,
    id_token: Option<String>,
    #[serde(default)]
    resources: Vec<String>,
    actor_id: Option<String>,
    #[serde(default, rename = "amr")]
    _amr: Vec<String>,
    #[serde(default)]
    authorization_details: Vec<serde_json::Value>,
}
impl Drop for TokenReply {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
        self.id_token.zeroize();
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeySet {
    keys: Vec<Jwk>,
    arcum_active_eddsa_kid: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Jwk {
    kty: String,
    crv: String,
    #[serde(rename = "use")]
    usage: String,
    alg: String,
    kid: String,
    x: String,
    y: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JwtHeader {
    alg: String,
    typ: String,
    kid: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Claims {
    iss: String,
    sub: String,
    aud: String,
    iat: u64,
    exp: u64,
    nonce: String,
    #[serde(default, rename = "amr")]
    _amr: Vec<String>,
}

fn valid_kid(kid: &str) -> bool {
    (1..=64).contains(&kid.len())
        && kid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == 45 || b == 95)
}

fn decode(segment: &str, max: usize) -> Option<Zeroizing<Vec<u8>>> {
    if segment.is_empty() || segment.len() > max {
        return None;
    }
    let raw = Zeroizing::new(URL_SAFE_NO_PAD.decode(segment).ok()?);
    (URL_SAFE_NO_PAD.encode(raw.as_slice()) == segment).then_some(raw)
}

fn verify_id(
    jwks: &[u8],
    jwt: &str,
    config: &LoginConfig,
    subject: &str,
    nonce: &str,
    now: u64,
) -> Option<u64> {
    if jwt.len() > 8192 || Identifier::parse(subject).is_err() {
        return None;
    }
    let mut parts = jwt.split(char::from(46));
    let (head, body, sig) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let header: JwtHeader = serde_json::from_slice(&decode(head, 1024)?).ok()?;
    if header.typ != "JWT" || !valid_kid(&header.kid) {
        return None;
    }
    let set: KeySet = serde_json::from_slice(jwks).ok()?;
    if set.keys.is_empty() || set.keys.len() > 64 || !valid_kid(&set.arcum_active_eddsa_kid) {
        return None;
    }
    let mut seen = BTreeSet::new();
    if set
        .keys
        .iter()
        .any(|key| !valid_kid(&key.kid) || !seen.insert(key.kid.as_str()))
    {
        return None;
    }
    let key = set.keys.iter().find(|key| key.kid == header.kid)?;
    if key.alg != header.alg || key.usage != "sig" {
        return None;
    }
    let signature = decode(sig, 128)?;
    let input = format!("{head}.{body}");
    let x: [u8; 32] = decode(&key.x, 64)?.as_slice().try_into().ok()?;
    match header.alg.as_str() {
        "EdDSA"
            if header.kid == set.arcum_active_eddsa_kid
                && key.kty == "OKP"
                && key.crv == "Ed25519"
                && key.y.is_none() =>
        {
            let public = VerifyingKey::from_bytes(&x).ok()?;
            public
                .verify_strict(input.as_bytes(), &Signature::from_slice(&signature).ok()?)
                .ok()?;
        }
        "ES256" if header.kid == "arcum-p256" && key.kty == "EC" && key.crv == "P-256" => {
            use p256::ecdsa::signature::Verifier;
            let y: [u8; 32] = decode(key.y.as_deref()?, 64)?.as_slice().try_into().ok()?;
            let mut point = [0u8; 65];
            point[0] = 4;
            point[1..33].copy_from_slice(&x);
            point[33..].copy_from_slice(&y);
            let public = p256::ecdsa::VerifyingKey::from_sec1_bytes(&point).ok()?;
            public
                .verify(
                    input.as_bytes(),
                    &p256::ecdsa::Signature::from_slice(&signature).ok()?,
                )
                .ok()?;
        }
        _ => return None,
    }
    let claims: Claims = serde_json::from_slice(&decode(body, 8192)?).ok()?;
    (claims.iss == config.issuer
        && claims.aud == config.client_id
        && claims.sub == subject
        && claims.nonce == nonce
        && claims.iat <= now
        && claims.exp > now)
        .then_some(claims.exp)
}

impl ExternalAuthClient {
    pub(crate) fn redeem_login(
        &self,
        config: &LoginConfig,
        code: &str,
        nonce: &str,
        verifier: &str,
        now: u64,
    ) -> Option<(Zeroizing<String>, String, u64, u64)> {
        if config.issuer != self.issuer {
            return None;
        }
        let started = Instant::now();
        let raw = self.post_json(
            "/v1/oauth/token",
            &CodeRequest {
                grant_type: "authorization_code",
                client_id: &config.client_id,
                code,
                redirect_uri: &config.redirect,
                code_verifier: verifier,
                resource: [&config.audience],
            },
            None,
        )?;
        let mut pair: TokenReply = serde_json::from_slice(&raw).ok()?;
        let access = Zeroizing::new(std::mem::take(&mut pair.access_token));
        let id = pair.id_token.take().map(Zeroizing::new);
        let subject = pair.principal_id.clone();
        let result = (|| {
            if pair.token_type != "Bearer"
                || pair.actor_id.is_some()
                || pair.dpop_jkt.is_some()
                || pair.resources != [config.audience.clone()]
                || !pair.scopes.iter().any(|s| s == "openid")
                || !pair.authorization_details.is_empty()
                || pair.expires_in == 0
                || Identifier::parse(&subject).is_err()
                || !(16..=512).contains(&access.len())
            {
                return None;
            }
            let jwt = id.as_ref()?;
            let jwks = self.jwks()?;
            let after = elapsed_now(started, now)?;
            let id_expiry = verify_id(&jwks, jwt.as_str(), config, &subject, nonce, after)?;
            Some((after, id_expiry))
        })();
        if let Some((after, id_expiry)) = result {
            Some((access, subject, after, id_expiry))
        } else {
            // No local session is retained. Revoke the returned bearer once;
            // an uncertain logout is never retried or treated as successful.
            let _ = self.logout_access(access.as_str(), &config.audience);
            None
        }
    }

    pub(crate) fn logout_access(&self, access: &str, audience: &str) -> bool {
        let Some(raw) = self.post_json(
            "/v1/oauth/logout",
            &serde_json::json!({}),
            Some((access, audience)),
        ) else {
            return false;
        };
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Logout {
            status: String,
        }
        serde_json::from_slice::<Logout>(&raw).is_ok_and(|r| r.status == "revoked")
    }
}
