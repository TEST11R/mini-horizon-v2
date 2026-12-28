#![cfg(feature = "external-auth")]

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signer, SigningKey};
use mini_horizon_canonical_runtime::{
    auth_login::{LoginConfig, LoginCustody},
    auth_session::{CurrentAuthSessions, SESSION_ACTION},
    external_destination::{
        DESTINATION_READ_ACTION, DESTINATION_WRITE_ACTION, destination_policy_resource,
    },
    gateway::{Identity, Principal},
};
use mini_horizon_v2::amf_adapter::{AmfCataloguePin, AmfEffect, CanonicalInvocationScope};
use rustls::pki_types::PrivatePkcs8KeyDer;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const NOW: u64 = 1_800_000_000;
const AUD: &str = "https://terminal-lab.invalid/api";
const CALLBACK: &str = "https://terminal-lab.invalid/callback";
const ACCESS: &str = "synthetic-lab-only-bearer";
const CODE: &str = "synthetic-one-use-code";
const CLIENT: &str = "terminal-client";
const SUBJECT: &str = "prn-synthetic";

fn principal() -> Principal {
    Principal {
        tenant: "root".into(),
        router: "terminal".into(),
        ship: "ship-a".into(),
        pilot: "pilot-a".into(),
        expires: NOW + 90,
    }
}

fn destination_scope() -> (AmfCataloguePin, CanonicalInvocationScope) {
    (
        AmfCataloguePin {
            tenant: "root".into(),
            app_router: "terminal".into(),
            generation: 7,
            policy_revision: 7,
            digest: "a".repeat(64),
            expires_at_unix: NOW + 60,
        },
        CanonicalInvocationScope {
            tenant: "root".into(),
            caller: principal().caller().unwrap(),
            service: "ai.local-inference".into(),
            operation: "ai.infer".into(),
            argument_digest: "b".repeat(64),
            expires_at_unix: NOW + 15,
            nonce: [9; 16],
            policy_revision: 7,
        },
    )
}

struct SigningMaterial {
    active: SigningKey,
    retired: SigningKey,
    ec: p256::ecdsa::SigningKey,
}
impl SigningMaterial {
    fn new() -> Self {
        Self {
            active: SigningKey::from_bytes(&[18; 32]),
            retired: SigningKey::from_bytes(&[19; 32]),
            ec: p256::ecdsa::SigningKey::from_bytes((&[20; 32]).into()).unwrap(),
        }
    }
    fn jwks(&self) -> serde_json::Value {
        let point = self.ec.verifying_key().to_encoded_point(false);
        let ed = |kid: &str, key: &SigningKey| {
            serde_json::json!({
                "kty":"OKP","crv":"Ed25519","use":"sig","alg":"EdDSA","kid":kid,
                "x":URL_SAFE_NO_PAD.encode(key.verifying_key().as_bytes())
            })
        };
        // Place the retired key first: only the explicit current kid may
        // determine admission; array order must not become authority.
        serde_json::json!({"keys":[ed("prior",&self.retired),ed("current",&self.active),
            {"kty":"EC","crv":"P-256","use":"sig","alg":"ES256","kid":"arcum-p256",
             "x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())}],
            "arcum_active_eddsa_kid":"current"})
    }
    fn jwt(&self, issuer: &str, nonce: &str, mode: Mode) -> String {
        let (alg, kid) = match mode {
            Mode::Es => ("ES256", "arcum-p256"),
            Mode::Stale => ("EdDSA", "prior"),
            _ => ("EdDSA", "current"),
        };
        let h = URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&serde_json::json!({"alg":alg,"kid":kid,"typ":"JWT"})).unwrap(),
        );
        let claims = serde_json::json!({
            "iss":if mode==Mode::WrongIssuer {"https://wrong.invalid"} else {issuer},
            "aud":if mode==Mode::WrongAudience {"other-client"} else {CLIENT},
            "sub":if mode==Mode::WrongSubject {"other-subject"} else {SUBJECT},
            "iat":NOW,"exp":if mode==Mode::Expired {NOW} else if mode==Mode::ShortId {NOW+30} else {NOW+120},
            "nonce":if mode==Mode::WrongNonce {"wrong"} else {nonce}
        });
        let b = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        let input = format!("{h}.{b}");
        let sig = match mode {
            Mode::Es => {
                let sig: p256::ecdsa::Signature = self.ec.sign(input.as_bytes());
                sig.to_bytes().to_vec()
            }
            Mode::Stale => self.retired.sign(input.as_bytes()).to_bytes().to_vec(),
            _ => {
                let mut sig = self.active.sign(input.as_bytes()).to_bytes().to_vec();
                if mode == Mode::BadSig {
                    sig[0] ^= 1;
                }
                sig
            }
        };
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig))
    }
}
#[derive(Clone, Copy, Eq, PartialEq)]
enum Mode {
    Ed,
    Es,
    Stale,
    WrongNonce,
    BadSig,
    BoundToken,
    WrongResource,
    WrongIssuer,
    WrongAudience,
    WrongSubject,
    Expired,
    MissingActive,
    DuplicateKey,
    ShortId,
    LogoutUnknown,
    EffectAllow,
    EffectDeny,
    EffectRead,
    Denied,
}
impl Mode {
    fn effect(self) -> Option<AmfEffect> {
        match self {
            Self::EffectAllow | Self::EffectDeny => Some(AmfEffect::Write),
            Self::EffectRead => Some(AmfEffect::Read),
            _ => None,
        }
    }
    fn success(self) -> bool {
        matches!(
            self,
            Self::Ed
                | Self::Es
                | Self::ShortId
                | Self::LogoutUnknown
                | Self::EffectAllow
                | Self::EffectDeny
                | Self::EffectRead
        )
    }
}
struct Request {
    line: String,
    resource: Option<String>,
    authorization: Option<String>,
    body: serde_json::Value,
}
fn read_request(
    tls: &mut rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>,
) -> Request {
    let mut reader = BufReader::new(tls);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(!line.is_empty());
    assert_eq!(
        reader
            .get_ref()
            .conn
            .negotiated_key_exchange_group()
            .map(|g| g.name()),
        Some(rustls::NamedGroup::X25519MLKEM768)
    );
    let mut len = 0usize;
    let mut resource = None;
    let mut authorization = None;
    let mut total = line.len();
    loop {
        let mut header = String::new();
        let n = reader.read_line(&mut header).unwrap();
        assert!(n > 0);
        total += n;
        assert!(total <= 8192);
        if header == "\r\n" {
            break;
        }
        let (k, v) = header.split_once(':').unwrap();
        match k.to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().unwrap(),
            "resource" => {
                assert!(resource.replace(v.trim().to_string()).is_none());
            }
            "authorization" => {
                assert!(authorization.replace(v.trim().to_string()).is_none());
            }
            _ => {}
        }
    }
    assert!(len <= 4096);
    let mut body = vec![0; len];
    reader.read_exact(&mut body).unwrap();
    let body = if len == 0 {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&body).unwrap()
    };
    Request {
        line: line.trim_end().into(),
        resource,
        authorization,
        body,
    }
}
fn reply(
    tls: &mut rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>,
    body: &serde_json::Value,
) {
    let body = serde_json::to_vec(body).unwrap();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    tls.write_all(head.as_bytes()).unwrap();
    tls.write_all(&body).unwrap();
    tls.flush().unwrap();
}
fn verify_bearer(r: &Request) {
    assert!(
        r.authorization.as_deref() == Some(&format!("Bearer {ACCESS}"))
            && r.resource.as_deref() == Some(AUD)
    );
}

fn run(mode: Mode) {
    let certified = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![certified.cert.der().clone()],
        PrivatePkcs8KeyDer::from(certified.key_pair.serialize_der()).into(),
    )
    .unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let issuer = format!("https://{}", listener.local_addr().unwrap());
    let custody = LoginCustody::new_external(
        LoginConfig {
            issuer: issuer.clone(),
            client_id: CLIENT.into(),
            redirect: CALLBACK.into(),
            audience: AUD.into(),
            tenant: "root".into(),
            router: "terminal".into(),
        },
        certified.cert.der().as_ref(),
    )
    .unwrap();
    let browser = [23; 32];
    let start = custody.begin(browser, principal(), NOW).unwrap();
    let nonce = start.nonce.clone();
    let challenge = start.challenge.clone();
    let expected = if mode.effect().is_some() {
        6
    } else if mode.success() {
        5
    } else if matches!(mode, Mode::BoundToken | Mode::WrongResource) {
        2
    } else if mode == Mode::Denied {
        4
    } else {
        3
    };
    let job = thread::spawn(move || {
        let signer = SigningMaterial::new();
        let config = Arc::new(config);
        let mut count = 0;
        let deadline = Instant::now() + Duration::from_secs(8);
        while count < expected {
            let stream = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => panic!("missing expected login request"),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let conn = rustls::ServerConnection::new(config.clone()).unwrap();
            let mut tls = rustls::StreamOwned::new(conn, stream);
            let req = read_request(&mut tls);
            let response = match req.line.as_str() {
                "POST /v1/oauth/token HTTP/1.1" => {
                    assert_eq!(count, 0);
                    assert!(req.authorization.is_none() && req.resource.is_none());
                    assert_eq!(req.body["grant_type"], "authorization_code");
                    assert_eq!(req.body["client_id"], CLIENT);
                    assert_eq!(req.body["code"], CODE);
                    assert_eq!(req.body["redirect_uri"], CALLBACK);
                    assert_eq!(req.body["resource"], serde_json::json!([AUD]));
                    let verifier = req.body["code_verifier"].as_str().unwrap();
                    assert_eq!(
                        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
                        challenge
                    );
                    let mut body = serde_json::json!({
                        "access_token":ACCESS,"refresh_token":"synthetic-refresh","expires_in":120,
                        "token_type":"Bearer","scopes":["openid"],"principal_id":SUBJECT,"switch":"green",
                        "id_token":signer.jwt(&issuer,&nonce,mode),"resources":[AUD]
                    });
                    if mode == Mode::BoundToken {
                        body["dpop_jkt"] = serde_json::json!("not-an-ordinary-bearer");
                    }
                    if mode == Mode::WrongResource {
                        body["resources"] = serde_json::json!(["https://wrong.invalid"]);
                    }
                    body
                }
                "GET /.well-known/jwks.json HTTP/1.1" => {
                    assert_eq!(count, 1);
                    assert!(req.authorization.is_none() && req.resource.is_none());
                    let mut jwks = signer.jwks();
                    if mode == Mode::MissingActive {
                        jwks.as_object_mut()
                            .unwrap()
                            .remove("arcum_active_eddsa_kid");
                    }
                    if mode == Mode::DuplicateKey {
                        let duplicate = jwks["keys"][1].clone();
                        jwks["keys"].as_array_mut().unwrap().push(duplicate);
                    }
                    jwks
                }
                "POST /v1/authorize/current-membership HTTP/1.1" => {
                    verify_bearer(&req);
                    let (action, resource, effect) = if count == 3 && mode.effect().is_some() {
                        let (catalogue, scope) = destination_scope();
                        let policy =
                            destination_policy_resource(&catalogue, &scope, mode.effect().unwrap())
                                .unwrap();
                        assert_eq!(
                            policy.action,
                            if mode == Mode::EffectRead {
                                DESTINATION_READ_ACTION
                            } else {
                                DESTINATION_WRITE_ACTION
                            }
                        );
                        (
                            policy.action,
                            policy.resource,
                            if mode == Mode::EffectDeny {
                                "deny"
                            } else {
                                "allow"
                            },
                        )
                    } else {
                        assert!(
                            count == 2
                                || (count == 3 && mode.success())
                                || (count == 4 && mode.effect().is_some())
                        );
                        (
                            SESSION_ACTION,
                            principal().caller().unwrap(),
                            if mode == Mode::Denied {
                                "deny"
                            } else {
                                "allow"
                            },
                        )
                    };
                    assert_eq!(
                        req.body,
                        serde_json::json!({"tenant":"root","subject":SUBJECT,"audience":AUD,"action":action,"resource":resource})
                    );
                    serde_json::json!({"decision":{"id":"decision","effect":effect,"reason":"policy","policy_version":"p1","action":action,"resource":resource,"tenant":"root","obligations":[],"cache_ms":0},"expires_at_unix":NOW+120})
                }
                "POST /v1/oauth/logout HTTP/1.1" => {
                    assert_eq!(count, expected - 1);
                    verify_bearer(&req);
                    assert_eq!(req.body, serde_json::json!({}));
                    serde_json::json!({"status":if mode==Mode::LogoutUnknown {"unknown"}else{"revoked"}})
                }
                _ => panic!("unexpected external Auth path"),
            };
            reply(&mut tls, &response);
            count += 1;
        }
        count
    });
    assert!(
        custody
            .finish(browser, &"x".repeat(43), CODE, NOW)
            .is_none()
    );
    assert!(custody.finish([24; 32], &start.state, CODE, NOW).is_none());
    let result = custody.finish(browser, &start.state, CODE, NOW);
    if mode.success() {
        let pin = result.expect("signed current external login");
        // Network admission rounds elapsed time up for expiry checks, not
        // for the observed wall clock floor. A new browser may begin in
        // the same wall second; a real rollback is still refused.
        assert!(custody.begin([25; 32], principal(), NOW).is_some());
        assert!(custody.begin([26; 32], principal(), NOW - 1).is_none());
        assert!(custody.current(&pin).is_some());
        let identity = custody.external_identity().unwrap();
        if let Some(effect) = mode.effect() {
            let (catalogue, scope) = destination_scope();
            let mut wrong = scope.clone();
            wrong.caller = "crossed-caller".into();
            assert!(
                custody
                    .authorize_external_destination(&pin, &catalogue, &wrong, effect, NOW + 3)
                    .is_none()
            );
            let mut wrong = scope.clone();
            wrong.nonce = [0; 16];
            assert!(
                custody
                    .authorize_external_destination(&pin, &catalogue, &wrong, effect, NOW + 3)
                    .is_none()
            );
            assert_eq!(
                custody
                    .authorize_external_destination(&pin, &catalogue, &scope, effect, NOW + 3)
                    .is_some(),
                mode != Mode::EffectDeny
            );
        }

        let mut expected = principal();
        if mode == Mode::ShortId {
            expected.expires = NOW + 30;
        }
        assert_eq!(custody.current(&pin).unwrap().bound_principal(), &expected);
        assert_eq!(identity.resolve(&pin, NOW + 3), Some(expected));
        assert!(!custody.logout([24; 32], &pin));
        assert_eq!(custody.logout(browser, &pin), mode != Mode::LogoutUnknown);
        assert!(identity.resolve(&pin, NOW + 4).is_none());
    } else {
        assert!(result.is_none());
    }
    assert!(
        custody
            .finish(browser, &start.state, CODE, NOW + 5)
            .is_none()
    );
    assert_eq!(job.join().unwrap(), expected);
}

#[test]
fn signed_external_oidc_one_shot_login_and_fail_closed_recovery() {
    for mode in [
        Mode::Ed,
        Mode::Es,
        Mode::Stale,
        Mode::WrongNonce,
        Mode::BadSig,
        Mode::BoundToken,
        Mode::WrongResource,
        Mode::WrongIssuer,
        Mode::WrongAudience,
        Mode::WrongSubject,
        Mode::Expired,
        Mode::MissingActive,
        Mode::DuplicateKey,
        Mode::ShortId,
        Mode::LogoutUnknown,
        Mode::EffectAllow,
        Mode::EffectDeny,
        Mode::EffectRead,
        Mode::Denied,
    ] {
        run(mode);
    }
}
