use mini_horizon_v2::{
    bindings::{BindRequest, BindingError, OperationAuthority, ProviderState, Scope},
    bootstrap::{
        AppVerifier, BootstrapError, Manifest, RegistrationView, Requirement, VerifiedApp,
    },
    contracts::{
        CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
        ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
    },
    local_runtime::LocalRuntime,
};
use std::{
    cell::{Cell, RefCell},
    num::{NonZeroU32, NonZeroU64, NonZeroUsize},
};

struct Authority {
    app: VerifiedApp,
    current: RefCell<Option<RegistrationView>>,
    checks: Cell<usize>,
}

impl AppVerifier for Authority {
    fn verify(&self, evidence: &[u8], _: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        if evidence != b"verified identity fixture" {
            return Err(BootstrapError::Denied);
        }
        Ok(self.app.clone())
    }

    fn installed_registration(
        &self,
        identity: &VerifiedApp,
        _: &Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        self.checks.set(self.checks.get() + 1);
        if identity != &self.app {
            return Err(BootstrapError::Denied);
        }
        self.current.borrow().clone().ok_or(BootstrapError::Denied)
    }
}

struct NoGrants;

impl OperationAuthority for NoGrants {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }
}

const EVIDENCE: &[u8] = b"verified identity fixture";

fn fixture() -> (Authority, Manifest, RegistrationView) {
    let app = VerifiedApp {
        tenant: TenantId::new("lab.tenant").unwrap(),
        client: ClientId::new("lab.terminal").unwrap(),
        publisher: PublisherId::new("lab.publisher").unwrap(),
    };
    let ver = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let manifest = Manifest {
        client: ClientDescriptor {
            id: app.client.clone(),
            publisher: app.publisher.clone(),
            manifest_version: ver,
        },
        requirements: vec![Requirement {
            capability: CapabilityId::new("native.capture").unwrap(),
            versions: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
            required: true,
            operations: [OperationId::new("read").unwrap()].into(),
        }],
    };
    let registration = RegistrationView {
        identity: app.clone(),
        manifest_version: ver,
        manifest_fingerprint: manifest.fingerprint().unwrap(),
        deployment_revision: NonZeroU64::new(7).unwrap(),
    };
    let authority = Authority {
        app,
        current: RefCell::new(Some(registration.clone())),
        checks: Cell::new(0),
    };
    (authority, manifest, registration)
}

#[test]
fn malformed_and_stale_installed_receipts_do_not_claim_the_identity() {
    let (authority, manifest, current) = fixture();
    let mut runtime =
        LocalRuntime::new(&authority, &NoGrants, NonZeroUsize::MIN, NonZeroUsize::MIN);
    let mut stale = current.clone();
    stale.deployment_revision = NonZeroU64::new(6).unwrap();
    assert!(
        runtime
            .attach_installed_client(EVIDENCE, manifest.clone(), &stale)
            .is_err()
    );
    assert!(
        runtime
            .attach_installed_client(b"wrong identity", manifest.clone(), &current)
            .is_err()
    );
    let mut changed = manifest.clone();
    changed.client.manifest_version.patch = 1;
    assert!(
        runtime
            .attach_installed_client(EVIDENCE, changed, &current)
            .is_err()
    );
    assert_eq!(
        runtime
            .attach_installed_client(EVIDENCE, manifest.clone(), &current)
            .unwrap(),
        current
    );
    assert!(
        runtime
            .attach_installed_client(EVIDENCE, manifest, &current)
            .is_err()
    );
}

#[test]
fn attached_clients_follow_the_authority_and_cannot_replace_the_local_pin() {
    let (authority, manifest, current) = fixture();
    let mut runtime =
        LocalRuntime::new(&authority, &NoGrants, NonZeroUsize::MIN, NonZeroUsize::MIN);
    runtime
        .attach_installed_client(EVIDENCE, manifest.clone(), &current)
        .unwrap();
    assert!(
        runtime
            .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
            .is_ok()
    );
    assert!(
        runtime
            .replace_client(manifest.clone(), EVIDENCE, current.deployment_revision)
            .is_err()
    );
    let mut advanced = current.clone();
    advanced.deployment_revision = NonZeroU64::new(8).unwrap();
    authority.current.replace(Some(advanced));
    assert!(
        runtime
            .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
            .is_err()
    );
    authority.current.replace(None);
    assert!(
        runtime
            .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
            .is_err()
    );
    assert!(authority.checks.get() >= 4);
}

#[test]
fn installed_registration_does_not_grant_operations() {
    let (authority, manifest, current) = fixture();
    let mut runtime =
        LocalRuntime::new(&authority, &NoGrants, NonZeroUsize::MIN, NonZeroUsize::MIN);
    let provider = ProviderId::new("native.host").unwrap();
    let requirement = &manifest.requirements[0];
    let (cat, bindings) = runtime.configure();
    cat.register_capability(
        &current.identity.tenant,
        CapabilityDescriptor {
            id: requirement.capability.clone(),
            contract_version: manifest.client.manifest_version,
            dependencies: Default::default(),
        },
    )
    .unwrap();
    cat.register_provider(
        &current.identity.tenant,
        ProviderDescriptor {
            id: provider.clone(),
            implementation_version: manifest.client.manifest_version,
            capability: requirement.capability.clone(),
            supports: requirement.versions,
        },
    )
    .unwrap();
    bindings
        .register(
            &current.identity.tenant,
            &provider,
            requirement.operations.clone(),
        )
        .unwrap();
    bindings
        .observe(
            &current.identity.tenant,
            &provider,
            NonZeroU64::MIN,
            true,
            true,
        )
        .unwrap();
    bindings
        .transition(
            &current.identity.tenant,
            &provider,
            NonZeroU64::MIN,
            ProviderState::Enabled,
        )
        .unwrap();
    runtime
        .attach_installed_client(EVIDENCE, manifest.clone(), &current)
        .unwrap();
    let client = runtime
        .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
        .unwrap();
    assert!(matches!(
        client.bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        }),
        Err(BindingError::Denied)
    ));
}
