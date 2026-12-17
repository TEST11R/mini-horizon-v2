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
    tasks::{CheckedAdd, NativeCleanup, Start, TaskError, TaskState, Ticket},
};
use std::{
    cell::{Cell, RefCell},
    num::{NonZeroU32, NonZeroU64, NonZeroUsize},
    time::{Duration, Instant},
};

struct Authority {
    app: VerifiedApp,
    current: RefCell<Option<RegistrationView>>,
    checks: Cell<usize>,
    unavailable: Cell<bool>,
}

impl AppVerifier for Authority {
    fn verify(&self, evidence: &[u8], _: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        match evidence {
            EVIDENCE => Ok(self.app.clone()),
            OTHER_EVIDENCE => Ok(VerifiedApp {
                client: ClientId::new("lab.other").unwrap(),
                ..self.app.clone()
            }),
            OTHER_PUBLISHER_EVIDENCE => Ok(VerifiedApp {
                publisher: PublisherId::new("lab.other-publisher").unwrap(),
                ..self.app.clone()
            }),
            _ => Err(BootstrapError::Denied),
        }
    }

    fn installed_registration(
        &self,
        identity: &VerifiedApp,
        _: &Manifest,
    ) -> Result<RegistrationView, BootstrapError> {
        self.checks.set(self.checks.get() + 1);
        if self.unavailable.get() {
            return Err(BootstrapError::AuthorityUnavailable);
        }
        self.current
            .borrow()
            .as_ref()
            .filter(|pin| &pin.identity == identity)
            .cloned()
            .ok_or(BootstrapError::Denied)
    }
}

struct NoGrants;

impl OperationAuthority for NoGrants {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }
}

const EVIDENCE: &[u8] = b"verified identity fixture";
const OTHER_EVIDENCE: &[u8] = b"independent app fixture";
const OTHER_PUBLISHER_EVIDENCE: &[u8] = b"other publisher fixture";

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
            capability: CapabilityId::new("arcum.host.arithmetic").unwrap(),
            versions: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
            required: true,
            operations: [OperationId::new("checked-add").unwrap()].into(),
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
        unavailable: Cell::new(false),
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
    assert_eq!(
        runtime.retire_client(&manifest, EVIDENCE, current.deployment_revision),
        Err(BootstrapError::Denied)
    );
    assert!(
        runtime
            .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
            .is_ok()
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
    configure_native(&mut runtime, &manifest, &current.identity.tenant);
    runtime
        .attach_installed_client(EVIDENCE, manifest.clone(), &current)
        .unwrap();
    let client = runtime
        .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
        .unwrap();
    let requirement = &manifest.requirements[0];
    assert!(matches!(
        client.bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        }),
        Err(BindingError::Denied)
    ));
}

fn configure_native(runtime: &mut LocalRuntime<'_>, manifest: &Manifest, tenant: &TenantId) {
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let requirement = &manifest.requirements[0];
    let (cat, bindings) = runtime.configure();
    cat.register_capability(
        tenant,
        CapabilityDescriptor {
            id: requirement.capability.clone(),
            contract_version: manifest.client.manifest_version,
            dependencies: Default::default(),
        },
    )
    .unwrap();
    cat.register_provider(
        tenant,
        ProviderDescriptor {
            id: provider.clone(),
            implementation_version: manifest.client.manifest_version,
            capability: requirement.capability.clone(),
            supports: requirement.versions,
        },
    )
    .unwrap();
    bindings
        .register(tenant, &provider, requirement.operations.clone())
        .unwrap();
    bindings
        .observe(tenant, &provider, NonZeroU64::MIN, true, true)
        .unwrap();
    bindings
        .transition(tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
        .unwrap();
}

struct ConfiguredGrants(Cell<bool>);

impl OperationAuthority for ConfiguredGrants {
    fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if self.0.get()
            && scope.tenant.as_str() == "lab.tenant"
            && matches!(scope.client.as_str(), "lab.terminal" | "lab.other")
            && scope.operation.as_str() == "checked-add"
        {
            Ok(NonZeroU64::MIN)
        } else {
            Err(BindingError::Denied)
        }
    }
}

fn successor(manifest: &Manifest, pin: &RegistrationView) -> (Manifest, RegistrationView) {
    let mut manifest = manifest.clone();
    manifest.client.manifest_version.patch += 1;
    let mut pin = pin.clone();
    pin.manifest_version = manifest.client.manifest_version;
    pin.manifest_fingerprint = manifest.fingerprint().unwrap();
    pin.deployment_revision = NonZeroU64::new(10).unwrap();
    (manifest, pin)
}

fn submit(
    runtime: &mut LocalRuntime<'_>,
    manifest: &Manifest,
    evidence: &[u8],
    request: u64,
) -> Ticket {
    let mut client = runtime.client(manifest, evidence).unwrap();
    let requirement = &manifest.requirements[0];
    let binding = client
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .unwrap();
    client
        .submit(
            binding,
            NonZeroU64::new(request).unwrap(),
            CheckedAdd {
                left: request,
                right: 41,
            },
            Instant::now() + Duration::from_secs(30),
        )
        .unwrap()
}

#[test]
fn authoritative_cutover_fences_only_old_native_work_and_never_grants_access() {
    let (authority, manifest, current) = fixture();
    let grants = ConfiguredGrants(Cell::new(true));
    let mut runtime = LocalRuntime::new(
        &authority,
        &grants,
        NonZeroUsize::new(2).unwrap(),
        NonZeroUsize::new(12).unwrap(),
    );
    configure_native(&mut runtime, &manifest, &current.identity.tenant);
    runtime
        .attach_installed_client(EVIDENCE, manifest.clone(), &current)
        .unwrap();
    let mut other = manifest.clone();
    other.client.id = ClientId::new("lab.other").unwrap();
    runtime
        .register_client(OTHER_EVIDENCE, other.clone())
        .unwrap();
    let done = submit(&mut runtime, &manifest, EVIDENCE, 1);
    let Start::Started(first) = runtime.start_native(&manifest, EVIDENCE, &done).unwrap() else {
        panic!("expected old app to start");
    };
    assert_eq!(
        runtime.finish_native(&manifest, EVIDENCE, &first),
        Ok(TaskState::Completed)
    );
    let active = submit(&mut runtime, &manifest, EVIDENCE, 2);
    let queued = submit(&mut runtime, &manifest, EVIDENCE, 3);
    let other_ticket = submit(&mut runtime, &other, OTHER_EVIDENCE, 1);
    let Start::Started(old_attempt) = runtime.start_native(&manifest, EVIDENCE, &active).unwrap()
    else {
        panic!("expected old app to hold a slot");
    };
    let Start::Started(other_attempt) = runtime
        .start_native(&other, OTHER_EVIDENCE, &other_ticket)
        .unwrap()
    else {
        panic!("expected other app to hold a slot");
    };
    assert_eq!(runtime.native_usage().active_reservations, 2);

    let (next_manifest, next) = successor(&manifest, &current);
    authority.current.replace(Some(next.clone()));
    grants.0.set(false);
    let (receipt, change) = runtime
        .advance_installed_client(EVIDENCE, next_manifest.clone(), &current, &next)
        .unwrap();
    assert_eq!(receipt, next);
    assert_eq!(change.revision, next.deployment_revision);
    assert_eq!(
        change.native_cleanup,
        NativeCleanup {
            cancelled: 2,
            pending: 0
        }
    );
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert!(matches!(
        runtime.client(&manifest, EVIDENCE),
        Err(BootstrapError::Denied)
    ));
    assert_eq!(
        runtime.abandon_native(&old_attempt),
        Err(TaskError::StaleAttempt)
    );

    let client = runtime.client(&next_manifest, EVIDENCE).unwrap();
    let requirement = &next_manifest.requirements[0];
    assert!(matches!(
        client.bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        }),
        Err(BindingError::Denied)
    ));
    grants.0.set(true);
    let mut client = runtime.client(&next_manifest, EVIDENCE).unwrap();
    for old in [&done, &active, &queued] {
        assert_eq!(
            client.observe(old),
            Err(TaskError::Binding(BindingError::Stale))
        );
    }
    assert_eq!(
        runtime.finish_native(&other, OTHER_EVIDENCE, &other_attempt),
        Ok(TaskState::Completed)
    );
    let fresh = submit(&mut runtime, &next_manifest, EVIDENCE, 1);
    let Start::Started(fresh_attempt) = runtime
        .start_native(&next_manifest, EVIDENCE, &fresh)
        .unwrap()
    else {
        panic!("expected distinct submission under the same request ID");
    };
    assert_eq!(
        runtime.finish_native(&next_manifest, EVIDENCE, &fresh_attempt),
        Ok(TaskState::Completed)
    );
}

#[test]
fn installed_cutover_does_not_mutate_local_state_on_denied_or_unavailable_evidence() {
    let (authority, manifest, current) = fixture();
    let mut runtime =
        LocalRuntime::new(&authority, &NoGrants, NonZeroUsize::MIN, NonZeroUsize::MIN);
    runtime
        .attach_installed_client(EVIDENCE, manifest.clone(), &current)
        .unwrap();
    let (next_manifest, next) = successor(&manifest, &current);
    let mut wrong_previous = current.clone();
    wrong_previous.deployment_revision = NonZeroU64::MIN;
    assert_eq!(
        runtime.advance_installed_client(EVIDENCE, next_manifest.clone(), &wrong_previous, &next),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        runtime.advance_installed_client(OTHER_EVIDENCE, next_manifest.clone(), &current, &next),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        runtime.advance_installed_client(EVIDENCE, next_manifest.clone(), &current, &next),
        Err(BootstrapError::Denied)
    );
    authority.current.replace(Some(next.clone()));
    authority.unavailable.set(true);
    assert_eq!(
        runtime.advance_installed_client(EVIDENCE, next_manifest.clone(), &current, &next),
        Err(BootstrapError::AuthorityUnavailable)
    );
    authority.unavailable.set(false);
    let mut foreign_manifest = next_manifest.clone();
    let mut foreign = next.clone();
    foreign.identity.publisher = PublisherId::new("lab.other-publisher").unwrap();
    foreign_manifest.client.publisher = foreign.identity.publisher.clone();
    foreign.manifest_fingerprint = foreign_manifest.fingerprint().unwrap();
    let mut forged_predecessor = current.clone();
    forged_predecessor.identity.publisher = foreign.identity.publisher.clone();
    authority.current.replace(Some(foreign.clone()));
    assert_eq!(
        runtime.advance_installed_client(
            OTHER_PUBLISHER_EVIDENCE,
            foreign_manifest,
            &forged_predecessor,
            &foreign
        ),
        Err(BootstrapError::Denied)
    );
    authority.current.replace(Some(next.clone()));
    runtime
        .advance_installed_client(EVIDENCE, next_manifest.clone(), &current, &next)
        .unwrap();
    assert_eq!(
        runtime.advance_installed_client(EVIDENCE, next_manifest, &current, &next),
        Err(BootstrapError::Denied)
    );
    authority.current.replace(Some(current.clone()));
    assert_eq!(
        runtime.advance_installed_client(EVIDENCE, manifest.clone(), &next, &current),
        Err(BootstrapError::Denied)
    );
    let mut downgrade = current.clone();
    downgrade.deployment_revision = NonZeroU64::new(11).unwrap();
    authority.current.replace(Some(downgrade.clone()));
    assert_eq!(
        runtime.advance_installed_client(EVIDENCE, manifest.clone(), &next, &downgrade),
        Err(BootstrapError::Denied)
    );
    assert!(runtime.client(&manifest, EVIDENCE).is_err());
}

#[test]
fn native_candidate_and_local_identity_are_not_installed_authority() {
    use mini_horizon_v2::{
        Placement,
        bindings::ResourceScope,
        bootstrap::{PlanState, Selection},
        contracts::AppResourceId,
        local_runtime::PrepareError,
    };

    // Non-Terminal app. Delegation here models only verified identity; the
    // installed registration and exact resource authority are separate.
    struct IdentityOnly<'a>(&'a Authority);
    impl AppVerifier for IdentityOnly<'_> {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            self.0.verify(evidence, manifest)
        }
    }

    let (mut authority, mut manifest, mut installed) = fixture();
    let client = ClientId::new("lab.other").unwrap();
    manifest.client.id = client.clone();
    authority.app.client = client.clone();
    installed.identity.client = client;
    installed.manifest_fingerprint = manifest.fingerprint().unwrap();
    authority.current.replace(Some(installed.clone()));
    let identity_only = IdentityOnly(&authority);
    let app_wide_only = ConfiguredGrants(Cell::new(true));
    let tenant = &installed.identity.tenant;
    let requirement = &manifest.requirements[0];
    let operation = requirement.operations.first().unwrap();
    let mut runtime = LocalRuntime::new(
        &identity_only,
        &app_wide_only,
        NonZeroUsize::MIN,
        NonZeroUsize::MIN,
    );
    configure_native(&mut runtime, &manifest, tenant);
    let before = runtime.native_usage();
    assert_eq!(Placement::default(), Placement::NativeHost);
    assert_eq!(
        runtime.attach_installed_client(EVIDENCE, manifest.clone(), &installed),
        Err(BootstrapError::AuthorityUnavailable)
    );
    assert!(
        runtime
            .configure()
            .0
            .client(tenant, &installed.identity.client)
            .is_none()
    );
    assert_eq!(runtime.native_usage(), before);

    let local = runtime.enroll_client(EVIDENCE, manifest.clone()).unwrap();
    let diagnostic = runtime
        .inspect_pinned_deployment(&manifest, EVIDENCE, &local)
        .unwrap();
    assert_eq!(diagnostic.plan.state, PlanState::NeedsBindings);
    assert!(matches!(
        diagnostic.plan.selections.get(&requirement.capability),
        Some(Selection::Candidate { provider, .. }) if provider.as_str() == "arcum.host.native"
    ));
    assert_eq!(
        runtime.inspect_pinned_deployment(&manifest, EVIDENCE, &installed),
        Err(BootstrapError::Denied)
    );

    let mut installed_runtime = LocalRuntime::new(
        &authority,
        &app_wide_only,
        NonZeroUsize::MIN,
        NonZeroUsize::MIN,
    );
    configure_native(&mut installed_runtime, &manifest, tenant);
    installed_runtime
        .attach_installed_client(EVIDENCE, manifest.clone(), &installed)
        .unwrap();
    let client = installed_runtime
        .client_for_pinned_deployment(&manifest, EVIDENCE, &installed)
        .unwrap();
    let request = || BindRequest {
        capability: &requirement.capability,
        operation,
    };
    assert!(
        client.bind(request()).is_ok(),
        "app-wide authority is deliberately present"
    );
    let target = ResourceScope {
        id: AppResourceId::new("lab.independent-resource").unwrap(),
        generation: NonZeroU64::MIN,
    };
    assert!(matches!(
        client.prepare_resource_bindings(target, &[request()]),
        Err(PrepareError::Required {
            reason: BindingError::Denied,
            ..
        })
    ));
    assert_eq!(installed_runtime.native_usage().active_reservations, 0);
}

#[test]
fn installed_epoch_advance_during_resource_grant_denies_bind_and_native_admission() {
    use mini_horizon_v2::{bindings::ResourceScope, contracts::AppResourceId};

    struct Grants<'a> {
        authority: &'a Authority,
        advance: Cell<bool>,
    }
    impl OperationAuthority for Grants<'_> {
        fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
            panic!("an exact resource must not fall back to an app-wide grant")
        }

        fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            assert!(scope.resource.is_some());
            if self.advance.replace(false) {
                let mut current = self.authority.current.borrow_mut();
                current.as_mut().unwrap().deployment_revision = NonZeroU64::new(8).unwrap();
            }
            // The operation grant itself is still unchanged.
            Ok(NonZeroU64::MIN)
        }
    }

    for advance_in_bind in [true, false] {
        let (authority, manifest, installed) = fixture();
        let grants = Grants {
            authority: &authority,
            advance: Cell::new(false),
        };
        let tenant = &installed.identity.tenant;
        let requirement = &manifest.requirements[0];
        let operation = requirement.operations.first().unwrap();
        let resource = ResourceScope {
            id: AppResourceId::new("lab.pinned-resource").unwrap(),
            generation: NonZeroU64::MIN,
        };
        let mut runtime =
            LocalRuntime::new(&authority, &grants, NonZeroUsize::MIN, NonZeroUsize::MIN);
        configure_native(&mut runtime, &manifest, tenant);
        runtime
            .configure()
            .1
            .require_resource(tenant, &requirement.capability, operation)
            .unwrap();
        runtime
            .attach_installed_client(EVIDENCE, manifest.clone(), &installed)
            .unwrap();
        let before = runtime.native_usage();
        let mut client = runtime
            .client_for_pinned_deployment(&manifest, EVIDENCE, &installed)
            .unwrap();
        let bind = BindRequest {
            capability: &requirement.capability,
            operation,
        };
        grants.advance.set(advance_in_bind);
        if advance_in_bind {
            assert!(
                matches!(
                    client.bind_resource(bind, resource),
                    Err(BindingError::Client(BootstrapError::Denied))
                ),
                "installed deployment changed within the resource grant callback"
            );
        } else {
            let held = client.bind_resource(bind, resource.clone()).unwrap();
            grants.advance.set(true);
            assert!(
                matches!(
                    client.submit_for_resource(
                        &resource,
                        held,
                        NonZeroU64::MIN,
                        CheckedAdd { left: 1, right: 2 },
                        Instant::now() + Duration::from_secs(5)
                    ),
                    Err(TaskError::Binding(BindingError::Client(
                        BootstrapError::Denied
                    )))
                ),
                "stale installed deployment must not queue work"
            );
        }
        assert!(!grants.advance.get(), "the grant callback must have run");
        assert_eq!(runtime.native_usage(), before);
    }
}

#[test]
fn installed_outage_and_restart_do_not_reuse_old_deployment_or_ticket() {
    let (authority, manifest, old) = fixture();
    let grants = ConfiguredGrants(Cell::new(true));
    let configured = || {
        let mut runtime = LocalRuntime::new(
            &authority,
            &grants,
            NonZeroUsize::MIN,
            NonZeroUsize::new(4).unwrap(),
        );
        configure_native(&mut runtime, &manifest, &old.identity.tenant);
        runtime
    };

    let mut before = configured();
    before
        .attach_installed_client(EVIDENCE, manifest.clone(), &old)
        .unwrap();
    let old_ticket = submit(&mut before, &manifest, EVIDENCE, 1);
    let Start::Started(attempt) = before
        .start_native(&manifest, EVIDENCE, &old_ticket)
        .unwrap()
    else {
        panic!("fixture must start");
    };
    assert_eq!(
        before.finish_native(&manifest, EVIDENCE, &attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(
        before
            .client_for_pinned_deployment(&manifest, EVIDENCE, &old)
            .unwrap()
            .observe(&old_ticket),
        Ok((TaskState::Completed, Some(42)))
    );
    authority.unavailable.set(true);
    assert_eq!(
        before.inspect_pinned_deployment(&manifest, EVIDENCE, &old),
        Err(BootstrapError::AuthorityUnavailable)
    );
    drop(before);

    let mut after = configured();
    assert_eq!(
        after.attach_installed_client(EVIDENCE, manifest.clone(), &old),
        Err(BootstrapError::AuthorityUnavailable)
    );
    assert!(
        after
            .configure()
            .0
            .client(&old.identity.tenant, &old.identity.client)
            .is_none()
    );

    let mut current = old.clone();
    current.deployment_revision = NonZeroU64::new(8).unwrap();
    authority.current.replace(Some(current.clone()));
    authority.unavailable.set(false);
    assert_eq!(
        after.attach_installed_client(EVIDENCE, manifest.clone(), &old),
        Err(BootstrapError::Denied)
    );
    assert!(
        after
            .configure()
            .0
            .client(&old.identity.tenant, &old.identity.client)
            .is_none()
    );
    assert_eq!(
        after.attach_installed_client(EVIDENCE, manifest.clone(), &current),
        Ok(current.clone())
    );

    let fresh_ticket = submit(&mut after, &manifest, EVIDENCE, 1);
    let mut client = after
        .client_for_pinned_deployment(&manifest, EVIDENCE, &current)
        .unwrap();
    assert_eq!(client.observe(&old_ticket), Err(TaskError::Missing));
    assert_eq!(client.observe(&fresh_ticket), Ok((TaskState::Queued, None)));
}
