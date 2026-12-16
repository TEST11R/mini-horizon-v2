use mini_horizon_v2::bootstrap::{
    AppVerifier, ApplicationClients, BootstrapError, ClientState, Manifest, PlanState, Requirement,
    Selection, VerifiedApp,
};
use mini_horizon_v2::contracts::{
    CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, ProviderDescriptor, ProviderId,
    PublisherId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::registry::Catalogues;
use std::num::NonZeroU32;

struct TestVerifier(VerifiedApp);

impl AppVerifier for TestVerifier {
    fn verify(&self, evidence: &[u8], _: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        if evidence == b"fixture" {
            Ok(self.0.clone())
        } else {
            Err(BootstrapError::Denied)
        }
    }
}

fn version() -> Version {
    Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    }
}

fn requirement(value: &str, required: bool) -> Requirement {
    Requirement {
        capability: CapabilityId::new(value).unwrap(),
        versions: SupportedVersions::new(NonZeroU32::MIN, 0, 1).unwrap(),
        required,
    }
}

fn fixture() -> (TestVerifier, Manifest) {
    let client = ClientDescriptor {
        id: ClientId::new("arcum.terminal").unwrap(),
        publisher: PublisherId::new("arcum").unwrap(),
        manifest_version: version(),
    };
    let verifier = TestVerifier(VerifiedApp {
        tenant: TenantId::new("tenant.one").unwrap(),
        client: client.id.clone(),
        publisher: client.publisher.clone(),
    });
    (
        verifier,
        Manifest {
            client,
            requirements: vec![requirement("sample.read", true)],
        },
    )
}

fn install(c: &mut Catalogues, tenant: &TenantId, cap: &Requirement) {
    c.register_capability(
        tenant,
        CapabilityDescriptor {
            id: cap.capability.clone(),
            contract_version: version(),
        },
    )
    .unwrap();
    for name in ["sample.z", "sample.a"] {
        c.register_provider(
            tenant,
            ProviderDescriptor {
                id: ProviderId::new(name).unwrap(),
                implementation_version: version(),
                capability: cap.capability.clone(),
                supports: cap.versions,
            },
        )
        .unwrap();
    }
}

#[test]
fn authentication_is_mandatory_and_must_match_exact_client_and_publisher() {
    let (v, manifest) = fixture();
    let mut c = Catalogues::default();
    let mut apps = ApplicationClients::default();
    assert_eq!(
        apps.register(&mut c, None, b"fixture", manifest.clone()),
        Err(BootstrapError::AuthorityUnavailable)
    );
    assert_eq!(
        apps.register(&mut c, Some(&v), b"wrong", manifest.clone()),
        Err(BootstrapError::Denied)
    );
    let mut forged = manifest.clone();
    forged.client.publisher = PublisherId::new("other").unwrap();
    assert_eq!(
        apps.register(&mut c, Some(&v), b"fixture", forged),
        Err(BootstrapError::Denied)
    );
    assert!(c.client(&v.0.tenant, &manifest.client.id).is_none());
}

#[test]
fn duplicate_manifest_requests_are_rejected() {
    let (v, mut manifest) = fixture();
    manifest.requirements.push(manifest.requirements[0].clone());
    assert_eq!(
        ApplicationClients::default().register(
            &mut Catalogues::default(),
            Some(&v),
            b"fixture",
            manifest
        ),
        Err(BootstrapError::InvalidManifest)
    );
}

#[test]
fn planning_is_deterministic_but_never_claims_readiness() {
    let (v, manifest) = fixture();
    let mut c = Catalogues::default();
    let mut apps = ApplicationClients::default();
    assert_eq!(
        apps.register(&mut c, Some(&v), b"fixture", manifest.clone()),
        Ok(ClientState::Registered)
    );
    let other = TenantId::new("tenant.two").unwrap();
    install(&mut c, &other, &manifest.requirements[0]);
    assert_eq!(
        apps.plan(&c, Some(&v), b"fixture", &manifest)
            .unwrap()
            .state,
        PlanState::Blocked
    );
    install(&mut c, &v.0.tenant, &manifest.requirements[0]);
    let plan = apps.plan(&c, Some(&v), b"fixture", &manifest).unwrap();
    assert_eq!(plan.state, PlanState::NeedsBindings);
    assert_eq!(
        plan.selections[&manifest.requirements[0].capability],
        Selection::Candidate {
            provider: ProviderId::new("sample.a").unwrap(),
            contract: version(),
        }
    );
    let mut changed = manifest.clone();
    changed.requirements.clear();
    assert_eq!(
        apps.plan(&c, Some(&v), b"fixture", &changed),
        Err(BootstrapError::Denied)
    );
}

#[test]
fn missing_optional_capability_reports_degradation_without_a_ready_binding() {
    let (v, mut manifest) = fixture();
    manifest
        .requirements
        .push(requirement("sample.optional", false));
    let mut c = Catalogues::default();
    install(&mut c, &v.0.tenant, &manifest.requirements[0]);
    let mut apps = ApplicationClients::default();
    apps.register(&mut c, Some(&v), b"fixture", manifest.clone())
        .unwrap();
    assert_eq!(
        apps.plan(&c, Some(&v), b"fixture", &manifest)
            .unwrap()
            .state,
        PlanState::Degraded
    );
}
