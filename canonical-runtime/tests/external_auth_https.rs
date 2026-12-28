#![cfg(feature = "external-auth")]

use mini_horizon_canonical_runtime::{
    auth_session::{AuthSessionBinding, CurrentAuthSessions, SESSION_ACTION},
    external_auth::ExternalAuthIdentity,
    gateway::{Identity, Principal},
};
use rustls::pki_types::PrivatePkcs8KeyDer;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const PIN: [u8; 32] = [42; 32];
const NOW: u64 = 1_800_000_000;
const AUD: &str = "https://terminal-lab.invalid/identity";
const TEST_ACCESS: &str = "synthetic-lab-only-access";

struct Custody {
    binding: AuthSessionBinding,
    reads: AtomicUsize,
    vanish: bool,
}
impl CurrentAuthSessions for Custody {
    fn current(&self, _: &[u8; 32]) -> Option<AuthSessionBinding> {
        let n = self.reads.fetch_add(1, Ordering::SeqCst);
        (!self.vanish || n == 0).then(|| self.binding.clone())
    }
}
fn principal() -> Principal {
    Principal {
        tenant: "root".into(),
        router: "terminal".into(),
        ship: "ship-a".into(),
        pilot: "pilot-a".into(),
        expires: NOW + 60,
    }
}
fn custody(vanish: bool) -> Arc<Custody> {
    Arc::new(Custody {
        binding: AuthSessionBinding::new(
            PIN,
            1,
            principal(),
            "auth-subject".into(),
            Zeroizing::new(TEST_ACCESS.into()),
        )
        .unwrap(),
        reads: AtomicUsize::new(0),
        vanish,
    })
}

fn decision(effect: &str) -> serde_json::Value {
    serde_json::json!({
        "decision": {"id":"d1","effect":effect,"reason":"policy","policy_version":"p1",
            "action":SESSION_ACTION,"resource":principal().caller().unwrap(),
            "tenant":"root","obligations":[],"cache_ms":5000},
        "expires_at_unix":NOW+120
    })
}

// This fixture binds only disposable loopback, not a deployed listener.
// It uses a fresh certificate and serves exactly ONE bounded TLS request.
fn fixture(status: &str, body: Vec<u8>) -> (String, Vec<u8>, thread::JoinHandle<bool>) {
    fixture_for_name(status, body, "127.0.0.1")
}

fn fixture_for_name(
    status: &str,
    body: Vec<u8>,
    name: &str,
) -> (String, Vec<u8>, thread::JoinHandle<bool>) {
    let certified = rcgen::generate_simple_self_signed(vec![name.into()]).unwrap();
    let der = certified.cert.der().to_vec();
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
    let addr = listener.local_addr().unwrap();
    let status = status.to_string();
    let job = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(_) => return false,
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let conn = rustls::ServerConnection::new(Arc::new(config)).unwrap();
        let mut tls = rustls::StreamOwned::new(conn, stream);
        let mut reader = BufReader::new(&mut tls);
        let mut first = String::new();
        if reader.read_line(&mut first).is_err() {
            return false;
        }
        if first.trim_end() != "POST /v1/authorize/current-membership HTTP/1.1" {
            return false;
        }
        // The TLS fixture independently verifies negotiated hybrid exchange.
        if reader
            .get_ref()
            .conn
            .negotiated_key_exchange_group()
            .map(|g| g.name())
            != Some(rustls::NamedGroup::X25519MLKEM768)
        {
            return false;
        }
        let mut length = None;
        let mut resource = false;
        let mut bearer = false;
        let mut total = first.len();
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => return false,
                Ok(n) => total += n,
            }
            if total > 8192 {
                return false;
            }
            if line == "\r\n" {
                break;
            }
            let Some((key, value)) = line.split_once(':') else {
                return false;
            };
            match key.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse::<usize>().ok(),
                "resource" => resource = value.trim() == AUD,
                "authorization" => bearer = value.trim() == format!("Bearer {TEST_ACCESS}"),
                _ => {}
            }
        }
        let Some(n) = length.filter(|n| *n <= 4096) else {
            return false;
        };
        let mut request = vec![0; n];
        if reader.read_exact(&mut request).is_err() {
            return false;
        }
        let Ok(request) = serde_json::from_slice::<serde_json::Value>(&request) else {
            return false;
        };
        if !bearer
            || !resource
            || request
                != serde_json::json!({
                    "tenant":"root","subject":"auth-subject","audience":AUD,
                    "action":SESSION_ACTION,"resource":principal().caller().unwrap()
                })
        {
            return false;
        }
        drop(reader);
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nLocation: https://127.0.0.1:1/never\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = tls
            .write_all(reply.as_bytes())
            .and_then(|_| tls.write_all(&body))
            .and_then(|_| tls.flush());
        true
    });
    (format!("https://{addr}"), der, job)
}

#[test]
fn trusted_https_current_membership_and_custody() {
    let (issuer, cert, job) = fixture("200 OK", serde_json::to_vec(&decision("allow")).unwrap());
    let state = custody(false);
    let identity = ExternalAuthIdentity::new(
        &issuer,
        &cert,
        state.clone(),
        "root".into(),
        "terminal".into(),
        AUD.into(),
    )
    .unwrap();
    let resolved = identity
        .resolve(&PIN, NOW)
        .expect("actual TLS response accepted");
    assert_eq!(resolved, principal());
    assert_eq!(state.reads.load(Ordering::SeqCst), 2);
    assert!(job.join().unwrap());
    for (status, effect, vanish) in [
        ("200 OK", "deny", false),
        ("200 OK", "allow", true),
        ("403 Forbidden", "allow", false),
        ("302 Found", "allow", false),
    ] {
        let (issuer, cert, job) = fixture(status, serde_json::to_vec(&decision(effect)).unwrap());
        let state = custody(vanish);
        let identity = ExternalAuthIdentity::new(
            &issuer,
            &cert,
            state,
            "root".into(),
            "terminal".into(),
            AUD.into(),
        )
        .unwrap();
        assert!(identity.resolve(&PIN, NOW).is_none());
        assert!(job.join().unwrap(), "fixture must observe exact request");
    }
    let (issuer, _, job) = fixture("200 OK", serde_json::to_vec(&decision("allow")).unwrap());
    let wrong = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let identity = ExternalAuthIdentity::new(
        &issuer,
        wrong.cert.der().as_ref(),
        custody(false),
        "root".into(),
        "terminal".into(),
        AUD.into(),
    )
    .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());
    assert!(
        !job.join().unwrap(),
        "untrusted TLS must not disclose bearer or request"
    );
}

#[test]
fn authenticated_response_is_bounded_and_wrong_hostname_is_refused() {
    let (issuer, cert, job) = fixture_for_name(
        "200 OK",
        serde_json::to_vec(&decision("allow")).unwrap(),
        "wrong.lab.invalid",
    );
    let identity = ExternalAuthIdentity::new(
        &issuer,
        &cert,
        custody(false),
        "root".into(),
        "terminal".into(),
        AUD.into(),
    )
    .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());
    assert!(
        !job.join().unwrap(),
        "hostname mismatch must not disclose credentials"
    );

    let (issuer, cert, job) = fixture("200 OK", vec![b'x'; 33000]);
    let identity = ExternalAuthIdentity::new(
        &issuer,
        &cert,
        custody(false),
        "root".into(),
        "terminal".into(),
        AUD.into(),
    )
    .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());
    assert!(job.join().unwrap());

    let mut expiring = decision("allow");
    expiring["expires_at_unix"] = serde_json::json!(NOW + 1);
    let (issuer, cert, job) = fixture("200 OK", serde_json::to_vec(&expiring).unwrap());
    let identity = ExternalAuthIdentity::new(
        &issuer,
        &cert,
        custody(false),
        "root".into(),
        "terminal".into(),
        AUD.into(),
    )
    .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());
    assert!(job.join().unwrap());
}
