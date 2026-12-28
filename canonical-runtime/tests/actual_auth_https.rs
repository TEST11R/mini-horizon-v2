#![cfg(feature = "external-auth")]
// Independent, explicitly opt-in canonical Auth process; no mock issuer.
// AI work, NOT RELEASE, not independently reviewed by a human specialist.

use mini_horizon_canonical_runtime::{
    auth_login::{LoginConfig, LoginCustody},
    auth_session::{CurrentAuthSessions, SESSION_ACTION},
    external_destination::destination_policy_resource,
    gateway::{Identity, Principal},
};
use mini_horizon_v2::amf_adapter::{AmfCataloguePin, AmfEffect, CanonicalInvocationScope};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::TcpListener,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};

const AUTH_SHA: &str = "ddffdfaac49504ba8a27614df8a2bcbb0881a8011e8b0bc19831dece9846606b";
const AUD: &str = "https://terminal-lab.invalid/api";
const CALLBACK: &str = "https://terminal-lab.invalid/callback";

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn private_dir(path: &Path) {
    fs::DirBuilder::new().mode(0o700).create(path).unwrap();
}
fn private_file(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    file.write_all(bytes).unwrap();
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn sha(path: &Path) -> String {
    let mut hasher = Sha256::new();
    let mut file = File::open(path).unwrap();
    let mut chunk = [0; 64 * 1024];
    loop {
        let n = file.read(&mut chunk).unwrap();
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    format!("{:x}", hasher.finalize())
}

struct Api {
    issuer: String,
    agent: ureq::Agent,
}
impl Api {
    fn new(issuer: String, der: &[u8]) -> Self {
        let anchor = Certificate::from_der(der).to_owned();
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
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(10)))
            .tls_config(tls)
            .build();
        Self {
            issuer,
            agent: ureq::Agent::new_with_config(config),
        }
    }
    fn health(&self) -> Option<Value> {
        let mut reply = self
            .agent
            .get(format!("{}/health", self.issuer))
            .call()
            .ok()?;
        if reply.status() != 200 {
            return None;
        }
        let bytes = reply
            .body_mut()
            .with_config()
            .limit(32768)
            .read_to_vec()
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }
    fn post(&self, path: &str, body: Value, bearer: Option<&str>) -> Value {
        let mut req = self
            .agent
            .post(format!("{}{path}", self.issuer))
            .header("Content-Type", "application/json");
        if let Some(bearer) = bearer {
            req = req.header("Authorization", format!("Bearer {bearer}"));
        }
        let mut reply = req
            .send(body.to_string())
            .unwrap_or_else(|_| panic!("actual Auth POST refused: {path}"));
        assert_eq!(reply.status(), 200, "actual Auth POST status: {path}");
        let bytes = reply
            .body_mut()
            .with_config()
            .limit(32768)
            .read_to_vec()
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }
    fn revoke_rule(&self, id: &str, bearer: &str) {
        let response = self
            .agent
            .delete(format!("{}/v1/policy/{id}", self.issuer))
            .header("Authorization", format!("Bearer {bearer}"))
            .call();
        assert!(
            response.is_ok_and(|r| r.status() == 200),
            "actual policy deletion refused"
        );
    }
}

#[test]
#[ignore = "requires explicitly supplied independently built canonical Auth binary"]
fn actual_auth_oidc_and_current_destination() {
    let binary =
        PathBuf::from(std::env::var_os("MH_ACTUAL_AUTH_BIN").expect("exact Auth binary required"));
    assert!(binary.is_absolute() && binary.canonicalize().unwrap() == binary);
    assert_eq!(sha(&binary), AUTH_SHA, "unverified Auth binary");
    let mut nonce = [0u8; 16];
    getrandom::getrandom(&mut nonce).unwrap();
    let name: String = nonce.iter().map(|v| format!("{v:02x}")).collect();
    let scratch = Scratch(std::env::temp_dir().join(format!("mh-actual-auth-{name}")));
    private_dir(&scratch.0);
    let data = scratch.0.join("data");
    private_dir(&data);
    let certified = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let cert = scratch.0.join("cert.der");
    let key = scratch.0.join("key.der");
    private_file(&cert, certified.cert.der().as_ref());
    private_file(&key, &certified.key_pair.serialize_der());
    assert_eq!(
        fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let issuer = format!("https://{addr}");
    let native = std::env::var_os("MH_ACTUAL_AUTH_CONNECTION").map(|value| {
        let lab = PathBuf::from(std::env::var_os("MH_ACTUAL_AUTH_RACK_ROOT").unwrap())
            .canonicalize()
            .unwrap();
        assert!(
            lab.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("auth-rack-native.")
        );
        assert_eq!(
            fs::read_to_string(lab.join("fixture-marker")).unwrap(),
            "AUTH_RACK_DISPOSABLE_V1\n"
        );
        let connection = PathBuf::from(value).canonicalize().unwrap();
        assert!(connection.starts_with(lab.join("db")));
        connection
    });
    let mut command = Command::new(&binary);
    command
        .env_clear()
        .env("ARCUM_BIND", addr.to_string())
        .env("ARCUM_DATA", &data)
        .env("ARCUM_ISSUER", &issuer)
        .env("ARCUM_TRUST_DOMAIN", "mh-auth-fixture.invalid")
        .env("ARCUM_HTTPS_CERT_DER", &cert)
        .env("ARCUM_HTTPS_KEY_PKCS8", &key)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(connection) = &native {
        command.env("ARCUM_SSDB_CONNECTION", connection);
    }
    let mut process = Process(command.spawn().unwrap());
    let api = Api::new(issuer.clone(), certified.cert.der().as_ref());
    let wait = Instant::now();
    let health = loop {
        if let Some(health) = api.health() {
            break health;
        }
        assert!(
            process.0.try_wait().unwrap().is_none(),
            "Auth process exited"
        );
        assert!(
            wait.elapsed() < Duration::from_secs(20),
            "Auth health timeout"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(health["bootstrapped"], false);
    assert_eq!(health["storage"] == "ssdb-grid", native.is_some());
    let owner = api.post(
        "/v1/bootstrap",
        json!({"name":"mh-owner","password":"Synthetic-mh-owner-2026"}),
        None,
    );
    let owner_token = owner["access_token"].as_str().unwrap();
    let member = api.post("/v1/principals", json!({"class":"human","name":"mh-member","role":"member","password":"Synthetic-mh-member-2026","tools":[]}), Some(owner_token));
    let subject = member["principal"]["id"].as_str().unwrap();
    let login = api.post(
        "/v1/login",
        json!({"tenant":"root","name":"mh-member","password":"Synthetic-mh-member-2026"}),
        None,
    );
    let user_token = login["access_token"].as_str().unwrap();
    let registered = api.post(
        "/v1/oauth/register",
        json!({"name":"mh-client","redirect_uris":[CALLBACK],"public":true}),
        Some(owner_token),
    );
    let client = registered["client_id"].as_str().unwrap();
    let principal = Principal {
        tenant: "root".into(),
        router: "terminal".into(),
        ship: "ship-lab".into(),
        pilot: "pilot-lab".into(),
        expires: now() + 120,
    };
    let resource = principal.caller().unwrap();
    let membership = api.post("/v1/policy", json!({"effect":"allow","principal":format!("id:{subject}"),"action":SESSION_ACTION,"resource":resource}),Some(owner_token));
    let custody = LoginCustody::new_external(
        LoginConfig {
            issuer,
            client_id: client.into(),
            redirect: CALLBACK.into(),
            audience: AUD.into(),
            tenant: "root".into(),
            router: "terminal".into(),
        },
        certified.cert.der().as_ref(),
    )
    .expect("actual client configuration");
    let login_start = |browser| {
        let start = custody
            .begin(browser, principal.clone(), now())
            .unwrap_or_else(|| {
                panic!(
                    "real login begin refused for synthetic browser {}",
                    browser[0]
                )
            });
        let code = api.post("/v1/oauth/authorize",json!({"client_id":client,"redirect_uri":CALLBACK,"code_challenge":start.challenge,"scope":"openid","consent":true,"nonce":start.nonce,"resource":[AUD]}), Some(user_token));
        let code = code["code"].as_str().unwrap();
        assert!(
            custody
                .finish([88; 32], &start.state, code, now())
                .is_none()
        );
        assert!(
            custody
                .finish(browser, &"x".repeat(43), code, now())
                .is_none()
        );
        let pin = custody
            .finish(browser, &start.state, code, now())
            .expect("real canonical signed login");
        assert!(
            custody.finish(browser, &start.state, code, now()).is_none(),
            "callback replay admitted"
        );
        pin
    };
    let browser = [23; 32];
    let pin = login_start(browser);
    let identity = custody.external_identity().unwrap();
    assert!(custody.current(&pin).is_some());
    assert_eq!(identity.resolve(&pin, now()), Some(principal.clone()));
    let scope = CanonicalInvocationScope {
        tenant: "root".into(),
        caller: principal.caller().unwrap(),
        service: "ai.local-inference".into(),
        operation: "ai.infer".into(),
        argument_digest: "b".repeat(64),
        expires_at_unix: now() + 45,
        nonce: [9; 16],
        policy_revision: 7,
    };
    let catalogue = AmfCataloguePin {
        tenant: "root".into(),
        app_router: "terminal".into(),
        generation: 7,
        policy_revision: 7,
        digest: "a".repeat(64),
        expires_at_unix: scope.expires_at_unix + 20,
    };
    assert!(
        custody
            .authorize_external_destination(&pin, &catalogue, &scope, AmfEffect::Write, now())
            .is_none(),
        "membership alone authorized effect"
    );
    let destination = destination_policy_resource(&catalogue, &scope, AmfEffect::Write).unwrap();
    let rule=api.post("/v1/policy",json!({"effect":"allow","principal":format!("id:{subject}"),"action":destination.action,"resource":destination.resource}),Some(owner_token));
    assert!(
        custody
            .authorize_external_destination(&pin, &catalogue, &scope, AmfEffect::Write, now())
            .is_some()
    );
    assert!(
        custody
            .authorize_external_destination(&pin, &catalogue, &scope, AmfEffect::Read, now())
            .is_none()
    );
    api.revoke_rule(rule["id"].as_str().unwrap(), owner_token);
    assert!(
        custody
            .authorize_external_destination(&pin, &catalogue, &scope, AmfEffect::Write, now())
            .is_none()
    );
    assert!(identity.resolve(&pin, now()).is_some());
    assert!(!custody.logout([88; 32], &pin));
    assert!(custody.logout(browser, &pin));
    assert!(identity.resolve(&pin, now()).is_none());
    // A real second login must not be refused by the rounded future
    // admission bound from the first exchange. Genuine wall rollback is
    // still denied before contacting Auth.
    assert!(
        custody
            .begin([25; 32], principal.clone(), principal.expires - 121)
            .is_none()
    );
    let pin2 = login_start([24; 32]);
    api.revoke_rule(membership["id"].as_str().unwrap(), owner_token);
    assert!(identity.resolve(&pin2, now()).is_none());
    assert!(custody.logout([24; 32], &pin2));
    println!(
        "ACTUAL-MHV2-INDEPENDENT-AUTH-PASS native_ssdb={} issuer and login, exact destination, policy removal, logout",
        native.is_some()
    );
}
