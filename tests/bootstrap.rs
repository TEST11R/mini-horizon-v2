use mini_horizon_v2::bootstrap::{
    AppVerifier, ApplicationClients, BootstrapError, ClientState, Manifest, PlanState, Requirement,
    Selection, VerifiedApp,
};
use mini_horizon_v2::contracts::{
    CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
    ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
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
        operations: [OperationId::new("read").unwrap()].into(),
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
            dependencies: Default::default(),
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
fn saturated_tenant_keeps_retirement_fences_and_admits_replacements() {
    use mini_horizon_v2::registry::RegistryError;
    use std::num::NonZeroU64;

    let (base_verifier, base) = fixture();
    let tenant = base_verifier.0.tenant.clone();
    let peer = TenantId::new("tenant.two").unwrap();
    let mut catalogues = Catalogues::default();
    let mut apps = ApplicationClients::default();
    let make = |scope: &TenantId, index| {
        let mut manifest = base.clone();
        manifest.client.id = ClientId::new(&format!("fixture.app{index}")).unwrap();
        let verifier = TestVerifier(VerifiedApp {
            tenant: scope.clone(),
            client: manifest.client.id.clone(),
            publisher: manifest.client.publisher.clone(),
        });
        (verifier, manifest)
    };
    let (first, original) = make(&tenant, 0);
    let admitted = apps
        .enroll(&mut catalogues, Some(&first), b"fixture", original.clone())
        .unwrap();
    for index in 1..256 {
        let (verifier, manifest) = make(&tenant, index);
        apps.enroll(&mut catalogues, Some(&verifier), b"fixture", manifest)
            .unwrap();
    }
    let (overflow, new_manifest) = make(&tenant, 256);
    assert_eq!(
        apps.enroll(
            &mut catalogues,
            Some(&overflow),
            b"not-proof",
            new_manifest.clone()
        ),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        apps.enroll(
            &mut catalogues,
            Some(&overflow),
            b"fixture",
            new_manifest.clone()
        ),
        Err(BootstrapError::Registry(RegistryError::LimitReached))
    );
    assert_eq!(
        apps.registration(&catalogues, Some(&overflow), b"fixture", &new_manifest),
        Err(BootstrapError::Denied)
    );

    let retired = apps
        .retire_with_receipt(
            &mut catalogues,
            Some(&first),
            b"fixture",
            &original,
            admitted.deployment_revision,
        )
        .unwrap();
    assert_eq!(retired.fence_revision, NonZeroU64::new(2).unwrap());
    assert_eq!(
        apps.enroll(&mut catalogues, Some(&first), b"fixture", original.clone()),
        Err(BootstrapError::Registry(RegistryError::Duplicate))
    );
    assert_eq!(
        apps.enroll(&mut catalogues, Some(&overflow), b"fixture", new_manifest),
        Err(BootstrapError::Registry(RegistryError::LimitReached))
    );
    let peer_app = TestVerifier(VerifiedApp {
        tenant: peer.clone(),
        ..first.0.clone()
    });
    let other = apps
        .enroll(
            &mut catalogues,
            Some(&peer_app),
            b"fixture",
            original.clone(),
        )
        .unwrap();
    assert_eq!(other.identity.tenant, peer);
    assert_eq!(other.deployment_revision, NonZeroU64::MIN);
    let mut replacement = original.clone();
    replacement.client.manifest_version.minor += 1;
    let replaced = apps
        .replace_with_receipt(
            &mut catalogues,
            Some(&first),
            b"fixture",
            replacement.clone(),
            retired.fence_revision,
        )
        .unwrap();
    assert_eq!(replaced.deployment_revision, NonZeroU64::new(3).unwrap());
    assert_eq!(
        apps.registration(&catalogues, Some(&first), b"fixture", &original),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        apps.registration(&catalogues, Some(&first), b"fixture", &replacement),
        Ok(replaced)
    );
    assert_eq!(
        apps.registration(&catalogues, Some(&peer_app), b"fixture", &original),
        Ok(other)
    );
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
fn malformed_bootstrap_never_reaches_the_external_verifier() {
    use mini_horizon_v2::bootstrap::MAX_APP_EVIDENCE_BYTES;
    use std::cell::Cell;
    use std::num::NonZeroU64;

    struct CountedVerifier(TestVerifier, Cell<usize>);
    impl AppVerifier for CountedVerifier {
        fn verify(&self, proof: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
            self.1.set(self.1.get() + 1);
            self.0.verify(proof, manifest)
        }
    }

    let (fixture_verifier, manifest) = fixture();
    let verifier = CountedVerifier(fixture_verifier, Cell::new(0));
    let mut catalogue = Catalogues::default();
    let mut apps = ApplicationClients::default();
    let mut duplicates = manifest.clone();
    duplicates
        .requirements
        .push(duplicates.requirements[0].clone());
    let mut no_operations = manifest.clone();
    no_operations.requirements[0].operations.clear();
    let mut many_requirements = manifest.clone();
    many_requirements.requirements = (0..65)
        .map(|i| requirement(&format!("fixture.cap-{i}"), true))
        .collect();

    for invalid in [duplicates.clone(), no_operations, many_requirements] {
        assert_eq!(
            apps.register(&mut catalogue, Some(&verifier), b"fixture", invalid),
            Err(BootstrapError::InvalidManifest)
        );
    }
    let oversize = vec![0; MAX_APP_EVIDENCE_BYTES + 1];
    for proof in [oversize.as_slice(), &[]] {
        assert_eq!(
            apps.register(&mut catalogue, Some(&verifier), proof, manifest.clone()),
            Err(BootstrapError::Denied)
        );
    }
    assert_eq!(verifier.1.get(), 0);
    assert!(
        catalogue
            .client(&verifier.0.0.tenant, &manifest.client.id)
            .is_none()
    );

    // Equality with the limit still reaches the verifier, which does
    // not authorize this invalid proof. A valid proof then registers.
    assert_eq!(
        apps.register(
            &mut catalogue,
            Some(&verifier),
            &oversize[..MAX_APP_EVIDENCE_BYTES],
            manifest.clone(),
        ),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        apps.register(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            manifest.clone()
        ),
        Ok(ClientState::Registered)
    );
    assert_eq!(verifier.1.get(), 2);
    assert_eq!(
        apps.replace(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            duplicates.clone(),
            NonZeroU64::MIN
        ),
        Err(BootstrapError::InvalidManifest)
    );
    assert_eq!(
        apps.plan(&catalogue, Some(&verifier), b"fixture", &duplicates),
        Err(BootstrapError::InvalidManifest)
    );
    assert_eq!(verifier.1.get(), 2);
    assert!(
        apps.plan(&catalogue, Some(&verifier), b"fixture", &manifest)
            .is_ok()
    );
    assert_eq!(verifier.1.get(), 3);
}

#[test]
fn enrollment_receipt_does_not_resubmit_single_use_proof() {
    use std::cell::Cell;
    use std::num::NonZeroU64;

    struct SingleUseProof<'a>(&'a TestVerifier, Cell<bool>);
    impl AppVerifier for SingleUseProof<'_> {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            if self.1.replace(true) {
                return Err(BootstrapError::Denied);
            }
            self.0.verify(evidence, manifest)
        }
    }

    let (verifier, manifest) = fixture();
    let proof = SingleUseProof(&verifier, Cell::new(false));
    let mut catalogue = Catalogues::default();
    let mut apps = ApplicationClients::default();
    let receipt = apps
        .enroll(&mut catalogue, Some(&proof), b"fixture", manifest.clone())
        .unwrap();
    assert!(proof.1.get());
    assert_eq!(receipt.identity, verifier.0);
    assert_eq!(receipt.manifest_version, manifest.client.manifest_version);
    assert_eq!(receipt.deployment_revision, NonZeroU64::MIN);
    assert_eq!(
        apps.registration(&catalogue, Some(&proof), b"fixture", &manifest),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        apps.registration(&catalogue, Some(&verifier), b"fixture", &manifest),
        Ok(receipt)
    );
}

#[test]
fn replacement_receipt_matches_exact_new_manifest_with_one_authenticated_proof() {
    use std::cell::Cell;
    use std::num::NonZeroU64;

    struct OneShotReplacement<'a> {
        expected: &'a Manifest,
        verifier: &'a TestVerifier,
        spent: Cell<bool>,
    }
    impl AppVerifier for OneShotReplacement<'_> {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            if self.expected != manifest || self.spent.replace(true) {
                return Err(BootstrapError::Denied);
            }
            self.verifier.verify(evidence, manifest)
        }
    }

    let (verifier, old) = fixture();
    let mut catalogue = Catalogues::default();
    let mut apps = ApplicationClients::default();
    let initial = apps
        .enroll(&mut catalogue, Some(&verifier), b"fixture", old.clone())
        .unwrap();
    let mut replacement = old.clone();
    replacement.requirements[0]
        .operations
        .insert(OperationId::new("inspect").unwrap());
    let proof = OneShotReplacement {
        expected: &replacement,
        verifier: &verifier,
        spent: Cell::new(false),
    };
    let receipt = apps
        .replace_with_receipt(
            &mut catalogue,
            Some(&proof),
            b"fixture",
            replacement.clone(),
            initial.deployment_revision,
        )
        .unwrap();
    assert!(proof.spent.get());
    assert_eq!(receipt.identity, initial.identity);
    assert_eq!(receipt.manifest_version, initial.manifest_version);
    assert_eq!(
        receipt.manifest_fingerprint,
        replacement.fingerprint().unwrap()
    );
    assert_ne!(receipt.manifest_fingerprint, initial.manifest_fingerprint);
    assert_eq!(receipt.deployment_revision, NonZeroU64::new(2).unwrap());
    assert_eq!(
        apps.registration(&catalogue, Some(&proof), b"fixture", &replacement),
        Err(BootstrapError::Denied),
    );
    assert_eq!(
        apps.registration(&catalogue, Some(&verifier), b"fixture", &replacement),
        Ok(receipt.clone()),
    );
    assert!(
        apps.replace_with_receipt(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            old.clone(),
            initial.deployment_revision,
        )
        .is_err()
    );
    assert_eq!(
        apps.registration(&catalogue, Some(&verifier), b"fixture", &old),
        Err(BootstrapError::Denied),
    );
    assert_eq!(
        apps.registration(&catalogue, Some(&verifier), b"fixture", &replacement),
        Ok(receipt),
    );
}

#[test]
fn retirement_receipt_is_single_use_and_does_not_keep_an_active_registration() {
    use std::cell::Cell;
    use std::num::NonZeroU64;

    struct OneShotRetirement<'a> {
        expected: &'a Manifest,
        verifier: &'a TestVerifier,
        spent: Cell<bool>,
    }
    impl AppVerifier for OneShotRetirement<'_> {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            if self.expected != manifest || self.spent.replace(true) {
                return Err(BootstrapError::Denied);
            }
            self.verifier.verify(evidence, manifest)
        }
    }

    let (verifier, manifest) = fixture();
    let mut catalogue = Catalogues::default();
    let mut apps = ApplicationClients::default();
    let initial = apps
        .enroll(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            manifest.clone(),
        )
        .unwrap();
    let proof = OneShotRetirement {
        expected: &manifest,
        verifier: &verifier,
        spent: Cell::new(false),
    };
    let receipt = apps
        .retire_with_receipt(
            &mut catalogue,
            Some(&proof),
            b"fixture",
            &manifest,
            initial.deployment_revision,
        )
        .unwrap();
    assert!(proof.spent.get());
    assert_eq!(receipt.identity, initial.identity);
    assert_eq!(receipt.manifest_version, initial.manifest_version);
    assert_eq!(receipt.manifest_fingerprint, initial.manifest_fingerprint);
    assert_eq!(receipt.retired_revision, initial.deployment_revision);
    assert_eq!(receipt.fence_revision, NonZeroU64::new(2).unwrap());
    assert_eq!(
        apps.registration(&catalogue, Some(&verifier), b"fixture", &manifest),
        Err(BootstrapError::Denied),
    );
    assert!(
        apps.replace_with_receipt(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            manifest.clone(),
            receipt.retired_revision,
        )
        .is_err()
    );
    let replacement = apps
        .replace_with_receipt(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            manifest,
            receipt.fence_revision,
        )
        .unwrap();
    assert_eq!(replacement.deployment_revision, NonZeroU64::new(3).unwrap());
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
fn app_deployment_plans_only_with_its_tenants_provider_candidates() {
    let (local, manifest) = fixture();
    let foreign = TestVerifier(VerifiedApp {
        tenant: TenantId::new("tenant.two").unwrap(),
        ..local.0.clone()
    });
    let mut catalogue = Catalogues::default();
    let required = &manifest.requirements[0];
    install(&mut catalogue, &local.0.tenant, required);
    install(&mut catalogue, &foreign.0.tenant, required);
    catalogue
        .register_provider(
            &foreign.0.tenant,
            ProviderDescriptor {
                id: ProviderId::new("sample.updated").unwrap(),
                implementation_version: Version {
                    minor: 3,
                    ..version()
                },
                capability: required.capability.clone(),
                supports: required.versions,
            },
        )
        .unwrap();
    let mut apps = ApplicationClients::default();
    apps.enroll(&mut catalogue, Some(&local), b"fixture", manifest.clone())
        .unwrap();
    apps.enroll(&mut catalogue, Some(&foreign), b"fixture", manifest.clone())
        .unwrap();
    let local_view = apps
        .deployment(&catalogue, Some(&local), b"fixture", &manifest)
        .unwrap();
    let foreign_view = apps
        .deployment(&catalogue, Some(&foreign), b"fixture", &manifest)
        .unwrap();
    assert_eq!(local_view.registration.identity, local.0);
    assert_eq!(foreign_view.registration.identity, foreign.0);
    assert_eq!(local_view.plan.state, PlanState::NeedsBindings);
    assert_eq!(foreign_view.plan.state, PlanState::NeedsBindings);
    assert!(matches!(
        local_view.plan.selections.get(&required.capability),
        Some(Selection::Candidate { provider, .. }) if provider.as_str() == "sample.a"
    ));
    assert!(matches!(
        foreign_view.plan.selections.get(&required.capability),
        Some(Selection::Candidate { provider, .. }) if provider.as_str() == "sample.updated"
    ));
    assert_eq!(
        apps.deployment(&catalogue, Some(&foreign), b"wrong-proof", &manifest),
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

mod binding_cases {
    use super::*;
    use mini_horizon_v2::bindings::{
        AppContext, BindRequest, BindingError, BindingManager, OperationAuthority, ProviderState,
        Scope,
    };
    use std::cell::Cell;
    use std::num::NonZeroU64;

    struct Grant(Cell<Option<NonZeroU64>>);
    impl OperationAuthority for Grant {
        fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            if scope.operation.as_str() != "read" {
                return Err(BindingError::Denied);
            }
            self.0.get().ok_or(BindingError::Denied)
        }
    }

    fn context<'a>(v: &'a TestVerifier, m: &'a Manifest) -> AppContext<'a> {
        AppContext {
            manifest: m,
            evidence: b"fixture",
            verifier: Some(v),
        }
    }

    fn request<'a>(m: &'a Manifest, op: &'a OperationId) -> BindRequest<'a> {
        BindRequest {
            capability: &m.requirements[0].capability,
            operation: op,
        }
    }

    #[test]
    fn discovery_and_health_do_not_grant_access() {
        let (v, m) = fixture();
        let mut c = Catalogues::default();
        let mut a = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let provider = ProviderId::new("sample.a").unwrap();
        let op = OperationId::new("read").unwrap();
        let grant = Grant(Cell::new(Some(NonZeroU64::MIN)));
        install(&mut c, &v.0.tenant, &m.requirements[0]);
        a.register(&mut c, Some(&v), b"fixture", m.clone()).unwrap();
        manager
            .register(&v.0.tenant, &provider, [op.clone()].into())
            .unwrap();
        assert_eq!(
            manager.transition(
                &v.0.tenant,
                &provider,
                NonZeroU64::MIN,
                ProviderState::Enabled
            ),
            Err(BindingError::Unqualified)
        );
        manager
            .observe(&v.0.tenant, &provider, NonZeroU64::MIN, true, true)
            .unwrap();
        assert!(matches!(
            manager.bind(&a, &c, context(&v, &m), request(&m, &op), Some(&grant)),
            Err(BindingError::Denied)
        ));
        manager
            .transition(
                &v.0.tenant,
                &provider,
                NonZeroU64::MIN,
                ProviderState::Enabled,
            )
            .unwrap();
        assert!(matches!(
            manager.bind(&a, &c, context(&v, &m), request(&m, &op), None),
            Err(BindingError::AuthorityUnavailable)
        ));
        let write = OperationId::new("write").unwrap();
        assert!(matches!(
            manager.bind(&a, &c, context(&v, &m), request(&m, &write), Some(&grant)),
            Err(BindingError::Denied)
        ));
    }

    #[test]
    fn shared_provider_does_not_share_handles_and_old_generations_fail() {
        let (v, m) = fixture();
        let mut m2 = m.clone();
        m2.client.id = ClientId::new("example.second").unwrap();
        let mut v2 = TestVerifier(v.0.clone());
        v2.0.client = m2.client.id.clone();
        let mut c = Catalogues::default();
        let mut a = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let provider = ProviderId::new("sample.a").unwrap();
        let op = OperationId::new("read").unwrap();
        let grant = Grant(Cell::new(Some(NonZeroU64::MIN)));
        install(&mut c, &v.0.tenant, &m.requirements[0]);
        a.register(&mut c, Some(&v), b"fixture", m.clone()).unwrap();
        a.register(&mut c, Some(&v2), b"fixture", m2.clone())
            .unwrap();
        manager
            .register(&v.0.tenant, &provider, [op.clone()].into())
            .unwrap();
        manager
            .observe(&v.0.tenant, &provider, NonZeroU64::MIN, true, true)
            .unwrap();
        let enabled = manager
            .transition(
                &v.0.tenant,
                &provider,
                NonZeroU64::MIN,
                ProviderState::Enabled,
            )
            .unwrap();
        let handle = manager
            .bind(&a, &c, context(&v, &m), request(&m, &op), Some(&grant))
            .unwrap();
        let handle2 = manager
            .bind(&a, &c, context(&v2, &m2), request(&m2, &op), Some(&grant))
            .unwrap();
        assert_eq!(
            manager.revalidate(&a, &c, context(&v2, &m2), &handle2, Some(&grant)),
            Ok(())
        );
        assert_eq!(
            manager.revalidate(&a, &c, context(&v2, &m2), &handle, Some(&grant)),
            Err(BindingError::Denied)
        );
        grant.0.set(None);
        assert_eq!(
            manager.revalidate(&a, &c, context(&v, &m), &handle, Some(&grant)),
            Err(BindingError::Denied)
        );
        grant.0.set(NonZeroU64::new(2));
        assert_eq!(
            manager.revalidate(&a, &c, context(&v, &m), &handle, Some(&grant)),
            Err(BindingError::Stale)
        );
        assert_eq!(
            BindingManager::default().revalidate(&a, &c, context(&v, &m), &handle, Some(&grant)),
            Err(BindingError::Stale)
        );
        let draining = manager
            .transition(&v.0.tenant, &provider, enabled, ProviderState::Draining)
            .unwrap();
        assert!(matches!(
            manager.bind(&a, &c, context(&v, &m), request(&m, &op), Some(&grant)),
            Err(BindingError::Denied)
        ));
        let disabled = manager
            .transition(&v.0.tenant, &provider, draining, ProviderState::Disabled)
            .unwrap();
        assert_eq!(
            manager.observe(&v.0.tenant, &provider, enabled, true, true),
            Err(BindingError::Stale)
        );
        let replacement = manager
            .replace_disabled(&v.0.tenant, &provider, disabled, [op].into())
            .unwrap();
        assert_eq!(
            manager.transition(&v.0.tenant, &provider, replacement, ProviderState::Enabled),
            Err(BindingError::Unqualified)
        );
        manager
            .observe(&v.0.tenant, &provider, replacement, true, true)
            .unwrap();
        manager
            .transition(&v.0.tenant, &provider, replacement, ProviderState::Enabled)
            .unwrap();
        grant.0.set(Some(NonZeroU64::MIN));
        assert_eq!(
            manager.revalidate(&a, &c, context(&v, &m), &handle, Some(&grant)),
            Err(BindingError::Stale)
        );
    }

    #[test]
    fn native_queue_requires_scoped_access_for_submit_drive_and_result() {
        use mini_horizon_v2::native_host::{HostCapacity, NativeHost};
        use mini_horizon_v2::tasks::{
            Access, CheckedAdd, NativeQueue, Start, TaskError, TaskEvent, TaskState,
        };
        use std::num::NonZeroUsize;
        use std::time::{Duration, Instant};

        let (v, mut m) = fixture();
        let cap = requirement("arcum.host.arithmetic", true);
        let op = OperationId::new("checked-add").unwrap();
        let mut cap = cap;
        cap.operations = [op.clone()].into();
        m.requirements = vec![cap.clone()];
        let mut m2 = m.clone();
        m2.client.id = ClientId::new("unrelated.client").unwrap();
        let mut v2 = TestVerifier(v.0.clone());
        v2.0.client = m2.client.id.clone();
        let mut c = Catalogues::default();
        let mut a = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let provider = ProviderId::new("arcum.host.native").unwrap();
        c.register_capability(
            &v.0.tenant,
            CapabilityDescriptor {
                id: cap.capability.clone(),
                contract_version: version(),
                dependencies: Default::default(),
            },
        )
        .unwrap();
        c.register_provider(
            &v.0.tenant,
            ProviderDescriptor {
                id: provider.clone(),
                implementation_version: version(),
                capability: cap.capability.clone(),
                supports: cap.versions,
            },
        )
        .unwrap();
        a.register(&mut c, Some(&v), b"fixture", m.clone()).unwrap();
        a.register(&mut c, Some(&v2), b"fixture", m2.clone())
            .unwrap();
        manager
            .register(&v.0.tenant, &provider, [op.clone()].into())
            .unwrap();
        manager
            .observe(&v.0.tenant, &provider, NonZeroU64::MIN, true, true)
            .unwrap();
        manager
            .transition(
                &v.0.tenant,
                &provider,
                NonZeroU64::MIN,
                ProviderState::Enabled,
            )
            .unwrap();

        struct BuiltInGrant(Cell<bool>);
        impl OperationAuthority for BuiltInGrant {
            fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
                if self.0.get() && scope.operation.as_str() == "checked-add" {
                    Ok(NonZeroU64::MIN)
                } else {
                    Err(BindingError::Denied)
                }
            }
        }
        let grant = BuiltInGrant(Cell::new(true));
        let bind = || {
            manager
                .bind(&a, &c, context(&v, &m), request(&m, &op), Some(&grant))
                .unwrap()
        };
        let access = Access {
            bindings: &manager,
            clients: &a,
            catalogues: &c,
            app: context(&v, &m),
            authority: Some(&grant),
            resource: None,
        };
        let other = Access {
            bindings: &manager,
            clients: &a,
            catalogues: &c,
            app: context(&v2, &m2),
            authority: Some(&grant),
            resource: None,
        };
        let host = || {
            NativeHost::new(
                HostCapacity {
                    parallelism: Some(NonZeroUsize::MIN),
                    memory_bytes: None,
                    storage_bytes: None,
                },
                NonZeroUsize::MIN,
            )
        };
        let mut q = NativeQueue::new(host(), NonZeroUsize::new(2).unwrap());
        let input = CheckedAdd { left: 2, right: 40 };
        let deadline = Instant::now() + Duration::from_secs(10);
        let key = NonZeroU64::MIN;
        let ticket = q.submit(&access, bind(), key, input, deadline).unwrap();
        let duplicate = q.submit(&access, bind(), key, input, deadline).unwrap();
        assert_eq!(q.observe(&access, &ticket), Ok((TaskState::Queued, None)));
        assert_eq!(q.snapshot(&access, &ticket).unwrap().revision, 1);
        assert_eq!(q.collect_expired(), 0);
        assert_eq!(
            q.observe(&other, &ticket),
            Err(TaskError::Binding(BindingError::Denied))
        );
        assert_eq!(
            NativeQueue::new(host(), NonZeroUsize::MIN).observe(&access, &ticket),
            Err(TaskError::Missing)
        );
        assert!(matches!(
            q.submit(
                &access,
                bind(),
                key,
                CheckedAdd { left: 1, right: 1 },
                deadline
            ),
            Err(TaskError::Conflict)
        ));
        grant.0.set(false);
        assert_eq!(
            q.drive(&access, &ticket),
            Err(TaskError::Binding(BindingError::Denied))
        );
        grant.0.set(true);
        assert_eq!(q.drive(&access, &duplicate), Ok(TaskState::Completed));
        assert_eq!(
            q.observe(&access, &ticket),
            Ok((TaskState::Completed, Some(42)))
        );
        assert_eq!(q.snapshot(&access, &ticket).unwrap().revision, 3);
        assert_eq!(
            q.progress(&access, &ticket).unwrap(),
            [
                TaskEvent::Queued,
                TaskEvent::Started,
                TaskEvent::Terminal(TaskState::Completed)
            ]
        );
        assert_eq!(
            q.progress(&other, &ticket),
            Err(TaskError::Binding(BindingError::Denied))
        );
        assert_eq!(q.collect_expired(), 0);
        grant.0.set(false);
        assert_eq!(
            q.observe(&access, &ticket),
            Err(TaskError::Binding(BindingError::Denied))
        );
        grant.0.set(true);
        let second = q
            .submit(
                &access,
                bind(),
                NonZeroU64::new(2).unwrap(),
                input,
                deadline,
            )
            .unwrap();
        q.cancel(&access, &second).unwrap();
        assert_eq!(q.drive(&access, &second), Ok(TaskState::Cancelled));
        assert_eq!(
            q.observe(&access, &second),
            Ok((TaskState::Cancelled, None))
        );
        assert!(matches!(
            q.submit(
                &access,
                bind(),
                NonZeroU64::new(3).unwrap(),
                input,
                deadline
            ),
            Err(TaskError::Full)
        ));

        // A second ticket is admitted, but its execution cannot reserve the
        // single host slot until cancellation of the first actually frees it.
        let mut racing = NativeQueue::new(host(), NonZeroUsize::new(2).unwrap());
        let first = racing
            .submit(&access, bind(), key, input, deadline)
            .unwrap();
        let second = racing
            .submit(
                &access,
                bind(),
                NonZeroU64::new(2).unwrap(),
                input,
                deadline,
            )
            .unwrap();
        let Start::Started(old_attempt) = racing.start(&access, &first).unwrap() else {
            panic!("first ticket was not started");
        };
        assert_eq!(
            racing.observe(&access, &first),
            Ok((TaskState::Running, None))
        );
        assert!(matches!(
            racing.start(&access, &second),
            Err(TaskError::Native(
                mini_horizon_v2::native_host::ReservationError::Saturated
            ))
        ));
        racing.cancel(&access, &first).unwrap();
        let Start::Started(new_attempt) = racing.start(&access, &second).unwrap() else {
            panic!("cancelled reservation did not release its host slot");
        };
        assert_eq!(
            racing.finish_attempt(&access, &old_attempt),
            Err(TaskError::StaleAttempt)
        );
        assert_eq!(
            racing.observe(&access, &first),
            Ok((TaskState::Cancelled, None))
        );
        assert_eq!(
            racing.finish_attempt(&access, &new_attempt),
            Ok(TaskState::Completed)
        );
        assert_eq!(
            racing.finish_attempt(&access, &new_attempt),
            Err(TaskError::StaleAttempt)
        );
        assert_eq!(
            racing.observe(&access, &second),
            Ok((TaskState::Completed, Some(42)))
        );
    }

    #[test]
    fn picks_eligible_provider_before_requesting_exact_grant_and_never_falls_back_on_denial() {
        use std::cell::RefCell;
        struct ExactAuthority {
            expected: ProviderId,
            permit: Cell<bool>,
            calls: RefCell<Vec<ProviderId>>,
        }
        impl OperationAuthority for ExactAuthority {
            fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
                self.calls.borrow_mut().push(scope.provider.clone());
                if self.permit.get() && scope.provider == self.expected {
                    Ok(NonZeroU64::MIN)
                } else {
                    Err(BindingError::Denied)
                }
            }
        }
        let (v, m) = fixture();
        let mut c = Catalogues::default();
        let mut apps = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let low = ProviderId::new("sample.a").unwrap();
        let high = ProviderId::new("sample.newest").unwrap();
        let op = OperationId::new("read").unwrap();
        install(&mut c, &v.0.tenant, &m.requirements[0]);
        c.register_provider(
            &v.0.tenant,
            ProviderDescriptor {
                id: high.clone(),
                implementation_version: Version {
                    minor: 2,
                    ..version()
                },
                capability: m.requirements[0].capability.clone(),
                supports: m.requirements[0].versions,
            },
        )
        .unwrap();
        apps.register(&mut c, Some(&v), b"fixture", m.clone())
            .unwrap();
        for p in [&low, &high] {
            manager
                .register(&v.0.tenant, p, [op.clone()].into())
                .unwrap();
        }
        manager
            .observe(&v.0.tenant, &low, NonZeroU64::MIN, true, true)
            .unwrap();
        manager
            .transition(&v.0.tenant, &low, NonZeroU64::MIN, ProviderState::Enabled)
            .unwrap();

        let authority = ExactAuthority {
            expected: low.clone(),
            permit: Cell::new(true),
            calls: RefCell::new(Vec::new()),
        };
        assert!(
            manager
                .bind(
                    &apps,
                    &c,
                    context(&v, &m),
                    request(&m, &op),
                    Some(&authority)
                )
                .is_ok()
        );
        assert_eq!(&*authority.calls.borrow(), &[low]);

        manager
            .observe(&v.0.tenant, &high, NonZeroU64::MIN, true, true)
            .unwrap();
        manager
            .transition(&v.0.tenant, &high, NonZeroU64::MIN, ProviderState::Enabled)
            .unwrap();
        authority.calls.borrow_mut().clear();
        assert!(matches!(
            manager.bind(
                &apps,
                &c,
                context(&v, &m),
                request(&m, &op),
                Some(&authority)
            ),
            Err(BindingError::Denied)
        ));
        assert_eq!(&*authority.calls.borrow(), &[high]);
    }

    #[test]
    fn retiring_and_replacing_a_manifest_fences_old_bindings() {
        let (v, m) = fixture();
        let mut c = Catalogues::default();
        let mut a = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let provider = ProviderId::new("sample.a").unwrap();
        let operation = OperationId::new("read").unwrap();
        let grant = Grant(Cell::new(Some(NonZeroU64::MIN)));
        install(&mut c, &v.0.tenant, &m.requirements[0]);
        a.register(&mut c, Some(&v), b"fixture", m.clone()).unwrap();
        manager
            .register(&v.0.tenant, &provider, [operation.clone()].into())
            .unwrap();
        manager
            .observe(&v.0.tenant, &provider, NonZeroU64::MIN, true, true)
            .unwrap();
        manager
            .transition(
                &v.0.tenant,
                &provider,
                NonZeroU64::MIN,
                ProviderState::Enabled,
            )
            .unwrap();
        let binding = manager
            .bind(
                &a,
                &c,
                context(&v, &m),
                request(&m, &operation),
                Some(&grant),
            )
            .unwrap();
        let wrong_revision = NonZeroU64::new(2).unwrap();
        assert!(
            a.retire(&mut c, Some(&v), b"fixture", &m, wrong_revision)
                .is_err()
        );
        assert_eq!(
            manager.revalidate(&a, &c, context(&v, &m), &binding, Some(&grant)),
            Ok(())
        );
        let retired = a
            .retire(&mut c, Some(&v), b"fixture", &m, NonZeroU64::MIN)
            .unwrap();
        assert_eq!(retired, wrong_revision);
        assert_eq!(
            a.plan(&c, Some(&v), b"fixture", &m),
            Err(BootstrapError::Denied)
        );
        assert!(matches!(
            manager.revalidate(&a, &c, context(&v, &m), &binding, Some(&grant)),
            Err(BindingError::Client(BootstrapError::Denied))
        ));
        assert!(a.register(&mut c, Some(&v), b"fixture", m.clone()).is_err());

        let mut forged_manifest = m.clone();
        forged_manifest.client.publisher = PublisherId::new("not-arcum").unwrap();
        let mut forged_identity = TestVerifier(v.0.clone());
        forged_identity.0.publisher = forged_manifest.client.publisher.clone();
        assert_eq!(
            a.replace(
                &mut c,
                Some(&forged_identity),
                b"fixture",
                forged_manifest,
                retired
            ),
            Err(BootstrapError::Denied)
        );

        let current = a
            .replace(&mut c, Some(&v), b"fixture", m.clone(), retired)
            .unwrap();
        assert!(current > retired);
        assert_eq!(
            manager.revalidate(&a, &c, context(&v, &m), &binding, Some(&grant)),
            Err(BindingError::Stale)
        );
        let new = manager
            .bind(
                &a,
                &c,
                context(&v, &m),
                request(&m, &operation),
                Some(&grant),
            )
            .unwrap();
        assert_eq!(
            manager.revalidate(&a, &c, context(&v, &m), &new, Some(&grant)),
            Ok(())
        );
    }

    #[test]
    fn binding_coverage_distinguishes_optional_operations_and_rejects_stale_handles() {
        let (v, mut manifest) = fixture();
        manifest
            .requirements
            .push(requirement("fixture.optional", false));
        let mut catalogue = Catalogues::default();
        let mut apps = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let provider = ProviderId::new("sample.a").unwrap();
        let operation = OperationId::new("read").unwrap();
        install(&mut catalogue, &v.0.tenant, &manifest.requirements[0]);
        apps.register(&mut catalogue, Some(&v), b"fixture", manifest.clone())
            .unwrap();
        manager
            .register(&v.0.tenant, &provider, [operation.clone()].into())
            .unwrap();
        manager
            .observe(&v.0.tenant, &provider, NonZeroU64::MIN, true, true)
            .unwrap();
        manager
            .transition(
                &v.0.tenant,
                &provider,
                NonZeroU64::MIN,
                ProviderState::Enabled,
            )
            .unwrap();
        let grant = Grant(Cell::new(Some(NonZeroU64::MIN)));
        let pending = manager
            .coverage(&apps, &catalogue, context(&v, &manifest), &[], Some(&grant))
            .unwrap();
        assert_eq!(pending.missing_required.len(), 1);
        assert_eq!(pending.missing_optional.len(), 1);
        assert_eq!(pending.plan_state, PlanState::Degraded);
        let binding = manager
            .bind(
                &apps,
                &catalogue,
                context(&v, &manifest),
                request(&manifest, &operation),
                Some(&grant),
            )
            .unwrap();
        let coverage = manager
            .coverage(
                &apps,
                &catalogue,
                context(&v, &manifest),
                &[&binding],
                Some(&grant),
            )
            .unwrap();
        assert!(coverage.missing_required.is_empty());
        assert_eq!(coverage.missing_optional.len(), 1);
        assert_eq!(
            manager.coverage(
                &apps,
                &catalogue,
                context(&v, &manifest),
                &[&binding, &binding],
                Some(&grant)
            ),
            Err(BindingError::Denied)
        );
        grant.0.set(None);
        assert_eq!(
            manager.coverage(
                &apps,
                &catalogue,
                context(&v, &manifest),
                &[&binding],
                Some(&grant)
            ),
            Err(BindingError::Denied)
        );
    }

    #[test]
    fn binding_requires_live_dependencies_and_revalidates_after_dependency_loss() {
        let (v, manifest) = fixture();
        let mut c = Catalogues::default();
        let mut apps = ApplicationClients::default();
        let mut manager = BindingManager::default();
        let op = OperationId::new("read").unwrap();
        let root = &manifest.requirements[0];
        let dependency = requirement("fixture.support", true);
        let grant = Grant(Cell::new(Some(NonZeroU64::MIN)));
        let high = ProviderId::new("fixture.root").unwrap();
        let need = ProviderId::new("fixture.support").unwrap();
        c.register_capability(
            &v.0.tenant,
            CapabilityDescriptor {
                id: root.capability.clone(),
                contract_version: version(),
                dependencies: [(dependency.capability.clone(), dependency.versions)].into(),
            },
        )
        .unwrap();
        c.register_capability(
            &v.0.tenant,
            CapabilityDescriptor {
                id: dependency.capability.clone(),
                contract_version: version(),
                dependencies: Default::default(),
            },
        )
        .unwrap();
        for (p, r) in [(&high, root), (&need, &dependency)] {
            c.register_provider(
                &v.0.tenant,
                ProviderDescriptor {
                    id: p.clone(),
                    implementation_version: version(),
                    capability: r.capability.clone(),
                    supports: r.versions,
                },
            )
            .unwrap();
            manager
                .register(&v.0.tenant, p, [op.clone()].into())
                .unwrap();
        }
        apps.register(&mut c, Some(&v), b"fixture", manifest.clone())
            .unwrap();
        manager
            .observe(&v.0.tenant, &high, NonZeroU64::MIN, true, true)
            .unwrap();
        manager
            .transition(&v.0.tenant, &high, NonZeroU64::MIN, ProviderState::Enabled)
            .unwrap();
        assert!(matches!(
            manager.bind(
                &apps,
                &c,
                context(&v, &manifest),
                request(&manifest, &op),
                Some(&grant)
            ),
            Err(BindingError::Unqualified)
        ));
        manager
            .observe(&v.0.tenant, &need, NonZeroU64::MIN, true, true)
            .unwrap();
        let enabled = manager
            .transition(&v.0.tenant, &need, NonZeroU64::MIN, ProviderState::Enabled)
            .unwrap();
        let root_binding = manager
            .bind(
                &apps,
                &c,
                context(&v, &manifest),
                request(&manifest, &op),
                Some(&grant),
            )
            .unwrap();
        let dep_request = BindRequest {
            capability: &dependency.capability,
            operation: &op,
        };
        assert!(matches!(
            manager.bind(&apps, &c, context(&v, &manifest), dep_request, Some(&grant)),
            Err(BindingError::Denied)
        ));
        manager
            .observe(&v.0.tenant, &need, enabled, false, true)
            .unwrap();
        assert_eq!(
            manager.revalidate(
                &apps,
                &c,
                context(&v, &manifest),
                &root_binding,
                Some(&grant)
            ),
            Err(BindingError::Unqualified)
        );
    }
}

#[test]
fn dependency_order_is_deterministic_and_never_creates_app_authority() {
    let (verifier, mut manifest) = fixture();
    let root = requirement("a.root", true);
    let shared = requirement("z.shared", true);
    let second = requirement("b.other", true);
    manifest.requirements = vec![second.clone(), root.clone()];
    let tenant = &verifier.0.tenant;
    let mut c = Catalogues::default();
    let mut apps = ApplicationClients::default();
    apps.register(&mut c, Some(&verifier), b"fixture", manifest.clone())
        .unwrap();
    for (r, provider) in [(&root, "test.root"), (&second, "test.other")] {
        c.register_capability(
            tenant,
            CapabilityDescriptor {
                id: r.capability.clone(),
                contract_version: version(),
                dependencies: [(shared.capability.clone(), shared.versions)].into(),
            },
        )
        .unwrap();
        c.register_provider(
            tenant,
            ProviderDescriptor {
                id: ProviderId::new(provider).unwrap(),
                implementation_version: version(),
                capability: r.capability.clone(),
                supports: r.versions,
            },
        )
        .unwrap();
    }
    let blocked = apps
        .plan(&c, Some(&verifier), b"fixture", &manifest)
        .unwrap();
    assert_eq!(blocked.state, PlanState::Blocked);
    assert_eq!(
        blocked.selections[&root.capability],
        Selection::DependencyUnavailable(shared.capability.clone())
    );
    install(&mut c, tenant, &shared);
    let plan = apps
        .plan(&c, Some(&verifier), b"fixture", &manifest)
        .unwrap();
    assert_eq!(plan.state, PlanState::NeedsBindings);
    assert_eq!(
        plan.startup_order,
        [shared.capability, root.capability, second.capability]
    );
    assert_eq!(plan.selections.len(), 2);
}

#[test]
fn cyclic_capability_dependencies_refuse_a_startup_order() {
    let (verifier, mut manifest) = fixture();
    let root = requirement("cycle.a", true);
    let other = requirement("cycle.b", true);
    manifest.requirements = vec![root.clone()];
    let tenant = &verifier.0.tenant;
    let mut c = Catalogues::default();
    let mut apps = ApplicationClients::default();
    apps.register(&mut c, Some(&verifier), b"fixture", manifest.clone())
        .unwrap();
    for (this, dep, provider) in [(&root, &other, "test.a"), (&other, &root, "test.b")] {
        c.register_capability(
            tenant,
            CapabilityDescriptor {
                id: this.capability.clone(),
                contract_version: version(),
                dependencies: [(dep.capability.clone(), dep.versions)].into(),
            },
        )
        .unwrap();
        c.register_provider(
            tenant,
            ProviderDescriptor {
                id: ProviderId::new(provider).unwrap(),
                implementation_version: version(),
                capability: this.capability.clone(),
                supports: this.versions,
            },
        )
        .unwrap();
    }
    let plan = apps
        .plan(&c, Some(&verifier), b"fixture", &manifest)
        .unwrap();
    assert_eq!(plan.state, PlanState::Blocked);
    assert_eq!(
        plan.selections[&root.capability],
        Selection::DependencyCycle(root.capability)
    );
    assert!(plan.startup_order.is_empty());
}

#[test]
fn exact_manifest_fingerprint_is_stable_and_fenced_across_same_version_replacement() {
    let (verifier, mut manifest) = fixture();
    manifest
        .requirements
        .push(requirement("optional.read", false));
    let original = manifest.fingerprint().unwrap();
    assert_eq!(manifest.clone().fingerprint().unwrap(), original);
    let mut variations = vec![manifest.clone(); 7];
    variations[0].client.id = ClientId::new("arcum.other").unwrap();
    variations[1].client.publisher = PublisherId::new("other").unwrap();
    variations[2].client.manifest_version.patch = 1;
    variations[3].requirements[0].required = false;
    variations[4].requirements[0].versions = SupportedVersions::new(NonZeroU32::MIN, 0, 2).unwrap();
    variations[5].requirements[0]
        .operations
        .insert(OperationId::new("preview").unwrap());
    variations[6].requirements.swap(0, 1);
    assert!(
        variations
            .iter()
            .all(|value| value.fingerprint().unwrap() != original)
    );
    let mut malformed = manifest.clone();
    malformed
        .requirements
        .push(manifest.requirements[0].clone());
    assert_eq!(
        malformed.fingerprint(),
        Err(BootstrapError::InvalidManifest)
    );

    let mut catalogue = Catalogues::default();
    let mut clients = ApplicationClients::default();
    let enrolled = clients
        .enroll(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            manifest.clone(),
        )
        .unwrap();
    assert_eq!(enrolled.manifest_fingerprint, original);
    assert_eq!(
        clients
            .registration(&catalogue, Some(&verifier), b"fixture", &manifest)
            .unwrap(),
        enrolled
    );
    let replacement = variations.remove(5);
    let next = clients
        .replace(
            &mut catalogue,
            Some(&verifier),
            b"fixture",
            replacement.clone(),
            enrolled.deployment_revision,
        )
        .unwrap();
    assert!(matches!(
        clients.registration(&catalogue, Some(&verifier), b"fixture", &manifest),
        Err(BootstrapError::Denied)
    ));
    let current = clients
        .registration(&catalogue, Some(&verifier), b"fixture", &replacement)
        .unwrap();
    assert_eq!(current.manifest_version, enrolled.manifest_version);
    assert_eq!(current.deployment_revision, next);
    assert_eq!(
        current.manifest_fingerprint,
        replacement.fingerprint().unwrap()
    );
    assert_ne!(current.manifest_fingerprint, enrolled.manifest_fingerprint);
}
