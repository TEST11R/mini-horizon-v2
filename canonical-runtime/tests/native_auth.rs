#![cfg(feature = "native-auth")]
use arcum_core::{Authority, Class, CreatePrincipal, Effect, FileRack, Role, TokenPair};
use mini_horizon_canonical_runtime::{
    gateway::{Identity, Principal},
    native_auth::{AuthSessionBinding, CurrentAuthSessions, NativeAuthIdentity, SESSION_ACTION},
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

const NOW: u64 = 1_800_000_000;
const PIN: [u8; 32] = [42; 32];
const AUD: &str = "https://terminal-lab.invalid/identity";
const REDIRECT: &str = "https://terminal-lab.invalid/callback";
// RFC 7636 example; only a synthetic one-time authorization code uses it.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

#[derive(Default)]
struct Bindings(Mutex<Option<AuthSessionBinding>>);
impl CurrentAuthSessions for Bindings {
    fn current(&self, _pin: &[u8; 32]) -> Option<AuthSessionBinding> {
        // Deliberately return the current binding even for wrong pins; the
        // adapter itself must check the exact value independently.
        self.0.lock().ok()?.clone()
    }
}

struct Vanishes {
    first: AuthSessionBinding,
    reads: AtomicUsize,
}
impl CurrentAuthSessions for Vanishes {
    fn current(&self, _: &[u8; 32]) -> Option<AuthSessionBinding> {
        (self.reads.fetch_add(1, Ordering::SeqCst) == 0).then(|| self.first.clone())
    }
}

fn mint(auth: &mut Authority, login: &str, client: &str, scope: &str, audience: &str) -> TokenPair {
    let resources = vec![audience.to_string()];
    let code = auth
        .authorize_code(
            login,
            client,
            REDIRECT,
            CHALLENGE,
            &[scope.into()],
            true,
            "lab-nonce",
            &resources,
            &[],
        )
        .unwrap();
    auth.redeem_code(
        client,
        None,
        &code.code,
        REDIRECT,
        VERIFIER,
        &resources,
        None,
        &[],
    )
    .unwrap()
}

fn bind(bindings: &Bindings, principal: Principal, subject: &str, token: &str, revision: u64) {
    *bindings.0.lock().unwrap() = Some(
        AuthSessionBinding::new(
            PIN,
            revision,
            principal,
            subject.to_owned(),
            Zeroizing::new(token.to_owned()),
        )
        .unwrap(),
    );
}

#[test]
fn canonical_auth_member_pkce_current_membership_and_revocation() {
    let mut auth =
        Authority::new(Box::new(FileRack::memory()), [71; 32], "auth-lab.invalid").unwrap();
    auth.freeze_at(NOW * 1000);
    let owner = auth
        .bootstrap("lab-owner", "Synthetic-owner-password-72")
        .unwrap();
    let member = auth
        .create_principal(
            &owner.access_token,
            CreatePrincipal {
                class: Class::Human,
                name: "lab-member".into(),
                role: Role::Member,
                password: Some("Synthetic-member-password-72".into()),
                parent_id: None,
                tools: vec![],
            },
        )
        .unwrap();
    let login = auth
        .login("root", "lab-member", "Synthetic-member-password-72")
        .unwrap();
    let client = auth
        .register_client(
            &owner.access_token,
            "terminal-lab",
            &[REDIRECT.into()],
            true,
        )
        .unwrap();
    let token = mint(
        &mut auth,
        &login.access_token,
        &client.client_id,
        "openid",
        AUD,
    );
    let expiring = mint(
        &mut auth,
        &login.access_token,
        &client.client_id,
        "openid",
        AUD,
    );
    let wrong_aud = mint(
        &mut auth,
        &login.access_token,
        &client.client_id,
        "openid",
        "https://different-lab.invalid",
    );
    let wrong_scope = mint(
        &mut auth,
        &login.access_token,
        &client.client_id,
        "profile",
        AUD,
    );
    let principal = Principal {
        tenant: "root".into(),
        router: "terminal-router".into(),
        ship: "ship-test".into(),
        pilot: "pilot-test".into(),
        expires: NOW + 90,
    };
    let resource = principal.caller().unwrap();
    // Auth uses exact id: selectors; a naked ID is not an allow rule.
    let subject_policy = format!("id:{}", member.principal.id);
    let granted = auth
        .add_policy(
            &owner.access_token,
            Effect::Allow,
            &subject_policy,
            SESSION_ACTION,
            &resource,
        )
        .unwrap();
    let authority = Arc::new(Mutex::new(auth));
    let bindings = Arc::new(Bindings::default());
    let identity = NativeAuthIdentity::new(
        authority.clone(),
        bindings.clone(),
        "root".into(),
        "terminal-router".into(),
        AUD.into(),
    )
    .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());

    bind(
        &bindings,
        principal.clone(),
        &member.principal.id,
        &token.access_token,
        1,
    );
    assert!(identity.resolve(&[43; 32], NOW).is_none());
    assert_eq!(identity.resolve(&PIN, NOW), Some(principal.clone()));
    assert!(identity.resolve(&PIN, NOW + 90).is_none());
    let vanishes = Arc::new(Vanishes {
        first: bindings.0.lock().unwrap().as_ref().unwrap().clone(),
        reads: AtomicUsize::new(0),
    });
    let changing = NativeAuthIdentity::new(
        authority.clone(),
        vanishes,
        "root".into(),
        "terminal-router".into(),
        AUD.into(),
    )
    .unwrap();
    assert!(changing.resolve(&PIN, NOW).is_none());
    let mut wrong_tenant = principal.clone();
    wrong_tenant.tenant = "other-tenant".into();
    bind(
        &bindings,
        wrong_tenant,
        &member.principal.id,
        &token.access_token,
        2,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());

    let mut wrong = principal.clone();
    wrong.router = "different-router".into();
    bind(
        &bindings,
        wrong,
        &member.principal.id,
        &token.access_token,
        2,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());
    let mut wrong = principal.clone();
    wrong.ship = "different-ship".into();
    bind(
        &bindings,
        wrong,
        &member.principal.id,
        &token.access_token,
        3,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());
    bind(
        &bindings,
        principal.clone(),
        &owner.principal_id,
        &token.access_token,
        4,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());
    bind(
        &bindings,
        principal.clone(),
        &member.principal.id,
        &wrong_aud.access_token,
        5,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());
    bind(
        &bindings,
        principal.clone(),
        &member.principal.id,
        &wrong_scope.access_token,
        6,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());
    bind(
        &bindings,
        principal.clone(),
        &member.principal.id,
        token.refresh_token.as_ref().unwrap(),
        7,
    );
    assert!(identity.resolve(&PIN, NOW).is_none());

    // Removing current authority, not a cached decision, stops the same session.
    bind(
        &bindings,
        principal.clone(),
        &member.principal.id,
        &token.access_token,
        8,
    );
    authority
        .lock()
        .unwrap()
        .drop_policy(&owner.access_token, &granted.id)
        .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());
    authority
        .lock()
        .unwrap()
        .add_policy(
            &owner.access_token,
            Effect::Allow,
            &subject_policy,
            SESSION_ACTION,
            &resource,
        )
        .unwrap();
    assert_eq!(identity.resolve(&PIN, NOW), Some(principal.clone()));
    authority
        .lock()
        .unwrap()
        .revoke_token(&owner.access_token, &token.access_token)
        .unwrap();
    assert!(identity.resolve(&PIN, NOW).is_none());
    let mut long = principal.clone();
    long.expires = NOW + expiring.expires_in + 100;
    bind(
        &bindings,
        long,
        &member.principal.id,
        &expiring.access_token,
        9,
    );
    assert!(identity.resolve(&PIN, NOW).is_some());
    authority
        .lock()
        .unwrap()
        .advance((expiring.expires_in + 1) * 1000);
    assert!(
        identity
            .resolve(&PIN, NOW + expiring.expires_in + 1)
            .is_none()
    );
    *bindings.0.lock().unwrap() = None;
    assert!(identity.resolve(&PIN, NOW).is_none());
}
