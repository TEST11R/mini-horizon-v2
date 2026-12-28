use mini_horizon_v2::amf_adapter::{
    AmfAdapter, AmfAdapterError, AmfCatalogueSnapshot, AmfEffect, AmfEffectBoundary,
    AmfEffectDenial, AmfInvocationRequest, AmfOperationDescriptor, AmfProviderProjection,
    AmfServiceDescriptor, AmfWorkflowDefinition, AmfWorkflowStep, CanonicalAmfPort,
    CanonicalGuardDenial, CanonicalInvocationScope, CanonicalWorkflowError, CanonicalWorkflowPlan,
};
use mini_horizon_v2::bindings::{BindingManager, ProviderState};
use mini_horizon_v2::contracts::{
    CapabilityDescriptor, CapabilityId, ProviderDescriptor, ProviderId, SupportedVersions,
    TenantId, Version,
};
use mini_horizon_v2::registry::Catalogues;
use std::collections::BTreeMap;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct FakePort {
    authorize_result: Mutex<Result<(), CanonicalGuardDenial>>,
    authorize_calls: AtomicUsize,
}

impl FakePort {
    fn allow() -> Self {
        Self {
            authorize_result: Mutex::new(Ok(())),
            authorize_calls: AtomicUsize::new(0),
        }
    }

    fn deny(denial: CanonicalGuardDenial) -> Self {
        Self {
            authorize_result: Mutex::new(Err(denial)),
            authorize_calls: AtomicUsize::new(0),
        }
    }
}

impl CanonicalAmfPort for FakePort {
    fn authorize(
        &self,
        _scope: &CanonicalInvocationScope,
        _now_unix: u64,
    ) -> Result<(), CanonicalGuardDenial> {
        self.authorize_calls.fetch_add(1, Ordering::SeqCst);
        *self.authorize_result.lock().unwrap()
    }

    fn revoke(&self, _scope: &CanonicalInvocationScope) -> Result<bool, CanonicalGuardDenial> {
        Ok(true)
    }

    fn plan_workflow(
        &self,
        definition: &AmfWorkflowDefinition,
    ) -> Result<CanonicalWorkflowPlan, CanonicalWorkflowError> {
        let mut steps = definition.steps.iter().collect::<Vec<_>>();
        steps.sort_by(|a, b| a.step_id.cmp(&b.step_id));
        Ok(CanonicalWorkflowPlan {
            tenant: definition.tenant.clone(),
            app_router: definition.app_router.clone(),
            workflow_id: definition.workflow_id.clone(),
            revision: definition.revision,
            trigger_event: definition.trigger_event.clone(),
            topological_order: steps.iter().map(|step| step.step_id.clone()).collect(),
            approval_required_steps: steps
                .iter()
                .filter(|step| step.effect == AmfEffect::Write)
                .map(|step| step.step_id.clone())
                .collect(),
        })
    }
}

struct EffectBoundary {
    allow: bool,
    calls: AtomicUsize,
}

impl EffectBoundary {
    fn allow() -> Self {
        Self {
            allow: true,
            calls: AtomicUsize::new(0),
        }
    }

    fn deny() -> Self {
        Self {
            allow: false,
            calls: AtomicUsize::new(0),
        }
    }
}

impl AmfEffectBoundary for EffectBoundary {
    fn authorize_effect(
        &self,
        _pin: &mini_horizon_v2::amf_adapter::AmfCataloguePin,
        _scope: &CanonicalInvocationScope,
        _effect: AmfEffect,
        _now_unix: u64,
    ) -> Result<(), AmfEffectDenial> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.allow {
            Ok(())
        } else {
            Err(AmfEffectDenial::Denied)
        }
    }
}

fn snapshot(generation: u64, policy_revision: u64) -> AmfCatalogueSnapshot {
    AmfCatalogueSnapshot {
        tenant: "tenant-a".into(),
        app_router: "router-a".into(),
        generation,
        policy_revision,
        observed_at_unix: 10,
        expires_at_unix: 1000,
        services: vec![AmfServiceDescriptor {
            service_id: "svc.echo".into(),
            provider_id: "provider.echo".into(),
            metadata_digest: "a".repeat(64),
            max_payload_bytes: 4096,
            max_result_bytes: 4096,
            operations: vec![
                AmfOperationDescriptor {
                    name: "echo".into(),
                    effect: AmfEffect::Read,
                },
                AmfOperationDescriptor {
                    name: "store".into(),
                    effect: AmfEffect::Write,
                },
            ],
        }],
    }
}

fn request(operation: &str) -> AmfInvocationRequest<'_> {
    AmfInvocationRequest {
        tenant: "tenant-a",
        app_router: "router-a",
        caller: "app.terminal",
        service: "svc.echo",
        operation,
        payload: b"hello",
        expires_at_unix: 900,
        nonce: [7; 16],
        policy_revision: 1,
    }
}

fn adapter_with(port: Arc<dyn CanonicalAmfPort>) -> AmfAdapter {
    let mut adapter = AmfAdapter::with_canonical_port(port, 300);
    adapter.publish_catalogue(snapshot(1, 1), 20).unwrap();
    adapter
}

fn workflow() -> AmfWorkflowDefinition {
    AmfWorkflowDefinition {
        tenant: "tenant-a".into(),
        app_router: "router-a".into(),
        workflow_id: "workflow.daily".into(),
        revision: 1,
        trigger_event: "event.tick".into(),
        steps: vec![AmfWorkflowStep {
            step_id: "step.echo".into(),
            service_id: "svc.echo".into(),
            operation: "echo".into(),
            depends_on: vec![],
            effect: AmfEffect::Read,
            exact_action_approval: false,
            max_attempts: 1,
            timeout_seconds: 30,
            max_input_bytes: 1024,
            max_output_bytes: 1024,
        }],
    }
}

#[test]
fn catalogue_digest_is_stable_under_input_order() {
    let first = snapshot(1, 1);
    let mut second = snapshot(1, 1);
    second.services[0].operations.reverse();
    assert_eq!(first.digest(), second.digest());
}

#[test]
fn catalogue_fences_content_and_requires_policy_revision_to_advance() {
    let mut adapter = AmfAdapter::without_backend();
    let first = snapshot(1, 1);
    let pin = adapter.publish_catalogue(first.clone(), 20).unwrap();

    let mut refreshed = first.clone();
    refreshed.observed_at_unix = 15;
    refreshed.expires_at_unix = 2000;
    let refreshed_pin = adapter.publish_catalogue(refreshed, 21).unwrap();
    assert_eq!(pin.digest, refreshed_pin.digest);

    let mut conflicting = first.clone();
    conflicting.services[0].metadata_digest = "b".repeat(64);
    assert_eq!(
        adapter.publish_catalogue(conflicting, 22),
        Err(AmfAdapterError::CatalogueRevisionConflict)
    );

    assert_eq!(
        adapter.publish_catalogue(snapshot(0, 2), 22),
        Err(AmfAdapterError::InvalidSnapshot)
    );
    assert_eq!(
        adapter.publish_catalogue(snapshot(2, 1), 22),
        Err(AmfAdapterError::PolicyRevisionMismatch)
    );

    let next = adapter.publish_catalogue(snapshot(2, 2), 22).unwrap();
    assert_eq!(next.generation, 2);
    assert_ne!(next.digest, pin.digest);
}

#[test]
fn absent_effect_boundary_and_absent_guard_backend_fail_closed() {
    let port = Arc::new(FakePort::allow());
    let mut adapter = AmfAdapter::without_backend();
    adapter.publish_catalogue(snapshot(1, 1), 20).unwrap();
    assert_eq!(
        adapter
            .authorize(request("echo"), Some(&EffectBoundary::allow()), 30)
            .unwrap_err(),
        AmfAdapterError::BackendUnavailable
    );

    let adapter = adapter_with(port.clone());
    assert_eq!(
        adapter.authorize(request("echo"), None, 30).unwrap_err(),
        AmfAdapterError::EffectBoundaryUnavailable
    );
    assert_eq!(port.authorize_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn canonical_guard_denials_are_never_replaced_by_a_local_allow() {
    let port = Arc::new(FakePort::deny(CanonicalGuardDenial::Revoked));
    let adapter = adapter_with(port.clone());
    let effect = EffectBoundary::allow();
    assert_eq!(
        adapter
            .authorize(request("echo"), Some(&effect), 30)
            .unwrap_err(),
        AmfAdapterError::GuardDenied
    );
    assert_eq!(port.authorize_calls.load(Ordering::SeqCst), 1);

    let deny_effect = EffectBoundary::deny();
    assert_eq!(
        adapter
            .authorize(request("echo"), Some(&deny_effect), 30)
            .unwrap_err(),
        AmfAdapterError::EffectDenied
    );
    assert_eq!(port.authorize_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn catalogue_change_invalidates_previously_authorized_proof() {
    let port = Arc::new(FakePort::allow());
    let mut adapter = adapter_with(port);
    let effect = EffectBoundary::allow();
    let proof = adapter
        .authorize(request("echo"), Some(&effect), 30)
        .unwrap();
    assert_eq!(proof.catalogue_pin().generation, 1);
    adapter.publish_catalogue(snapshot(2, 2), 31).unwrap();
    assert_eq!(
        adapter.revalidate_proof(&proof, Some(&effect), 32),
        Err(AmfAdapterError::StaleCatalogue)
    );
}

#[test]
fn v2_projection_registers_metadata_without_qualifying_the_provider() {
    let mut adapter = AmfAdapter::without_backend();
    adapter.publish_catalogue(snapshot(1, 1), 20).unwrap();
    let tenant = TenantId::new("tenant-a").unwrap();
    let mut catalogues = Catalogues::default();
    let mut bindings = BindingManager::default();

    let projected: Vec<AmfProviderProjection> = adapter
        .project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-a", 30)
        .unwrap();
    assert_eq!(projected.len(), 1);
    assert!(
        catalogues
            .capability(&tenant, &projected[0].capability)
            .is_some()
    );
    assert!(
        catalogues
            .providers_for(&tenant, &projected[0].capability)
            .next()
            .is_some()
    );
    assert!(bindings.contains_provider(&tenant, &projected[0].provider));
    assert!(projected[0].operation_ids.contains_key("echo"));
    assert_eq!(
        bindings.transition(
            &tenant,
            &projected[0].provider,
            NonZeroU64::MIN,
            ProviderState::Enabled
        ),
        Err(mini_horizon_v2::bindings::BindingError::Unqualified)
    );
    assert_eq!(
        adapter.project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-a", 30),
        Err(AmfAdapterError::AlreadyProjected)
    );
}

#[test]
fn projection_collision_is_preflighted_without_partial_catalogue_mutation() {
    let mut adapter = AmfAdapter::without_backend();
    adapter.publish_catalogue(snapshot(1, 1), 20).unwrap();
    let tenant = TenantId::new("tenant-a").unwrap();
    let version = Version {
        major: std::num::NonZeroU32::new(1).unwrap(),
        minor: 0,
        patch: 0,
    };
    let supported = SupportedVersions::new(version.major, 0, 0).unwrap();
    let mut catalogues = Catalogues::default();

    let unrelated = CapabilityId::new("unrelated.capability").unwrap();
    catalogues
        .register_capability(
            &tenant,
            CapabilityDescriptor {
                id: unrelated.clone(),
                contract_version: version,
                dependencies: BTreeMap::new(),
            },
        )
        .unwrap();
    use sha2::{Digest, Sha256};
    let mut scope = b"arcum.amf.projection.v2".to_vec();
    for field in ["tenant-a", "router-a", "svc.echo"] {
        scope.extend_from_slice(&(field.len() as u32).to_be_bytes());
        scope.extend_from_slice(field.as_bytes());
    }
    let service_hash = format!("{:x}", Sha256::digest(scope));
    let colliding_provider =
        ProviderId::new(&format!("arcum.amf.provider.v2.s{service_hash}.r1")).unwrap();
    catalogues
        .register_provider(
            &tenant,
            ProviderDescriptor {
                id: colliding_provider,
                implementation_version: version,
                capability: unrelated,
                supports: supported,
            },
        )
        .unwrap();

    let mut bindings = BindingManager::default();
    assert_eq!(
        adapter.project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-a", 30,),
        Err(AmfAdapterError::AlreadyProjected)
    );
    assert_eq!(
        catalogues
            .providers_for(
                &tenant,
                &CapabilityId::new(&format!("arcum.amf.service.v2.s{service_hash}.r1")).unwrap()
            )
            .count(),
        0
    );
}

#[test]
fn workflow_plan_is_only_a_proposal_until_each_step_passes_guard_and_effect() {
    let port = Arc::new(FakePort::deny(CanonicalGuardDenial::ScopeMismatch));
    let adapter = adapter_with(port.clone());
    let definition = workflow();
    let proposal = adapter
        .plan_workflow("tenant-a", "router-a", &definition, 30)
        .unwrap();
    assert_eq!(proposal.plan().topological_order, vec!["step.echo"]);
    assert_eq!(port.authorize_calls.load(Ordering::SeqCst), 0);

    let effect = EffectBoundary::allow();
    assert_eq!(
        adapter
            .authorize_workflow_step(
                &proposal,
                &definition,
                "step.echo",
                request("echo"),
                Some(&effect),
                31,
            )
            .unwrap_err(),
        AmfAdapterError::GuardDenied
    );
    assert_eq!(port.authorize_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn changed_workflow_definition_cannot_reuse_old_plan_proposal() {
    let port = Arc::new(FakePort::allow());
    let adapter = adapter_with(port.clone());
    let definition = workflow();
    let proposal = adapter
        .plan_workflow("tenant-a", "router-a", &definition, 30)
        .unwrap();

    let mut changed = definition.clone();
    changed.steps[0].operation = "store".into();
    assert_eq!(
        adapter
            .authorize_workflow_step(
                &proposal,
                &changed,
                "step.echo",
                request("store"),
                Some(&EffectBoundary::allow()),
                31,
            )
            .unwrap_err(),
        AmfAdapterError::StaleCatalogue
    );
    assert_eq!(port.authorize_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn equal_service_names_in_distinct_app_routers_project_independently() {
    let first = snapshot(1, 1);
    let mut second = first.clone();
    second.app_router = "router-b".into();
    second.services[0].provider_id = "provider.second".into();
    second.services[0].metadata_digest = "b".repeat(64);
    let tenant = TenantId::new("tenant-a").unwrap();
    let mut adapter = AmfAdapter::without_backend();
    adapter.publish_catalogue(first.clone(), 20).unwrap();
    adapter.publish_catalogue(second.clone(), 20).unwrap();
    let mut catalogues = Catalogues::default();
    let mut bindings = BindingManager::default();
    let a = adapter
        .project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-a", 30)
        .unwrap();
    let b = adapter
        .project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-b", 30)
        .unwrap();
    assert_ne!(a[0].capability, b[0].capability);
    assert_ne!(a[0].provider, b[0].provider);
    assert_eq!(a[0].app_router, "router-a");
    assert_eq!(b[0].app_router, "router-b");
    assert_eq!(
        catalogues
            .providers_for(&tenant, &a[0].capability)
            .next()
            .unwrap()
            .descriptor
            .id,
        a[0].provider
    );
    assert_eq!(
        catalogues
            .providers_for(&tenant, &b[0].capability)
            .next()
            .unwrap()
            .descriptor
            .id,
        b[0].provider
    );
    for projection in [&a[0], &b[0]] {
        assert_eq!(
            bindings.transition(
                &tenant,
                &projection.provider,
                NonZeroU64::MIN,
                ProviderState::Enabled
            ),
            Err(mini_horizon_v2::bindings::BindingError::Unqualified)
        );
    }
    let mut restarted = AmfAdapter::without_backend();
    restarted.publish_catalogue(first, 20).unwrap();
    restarted.publish_catalogue(second, 20).unwrap();
    let mut fresh_catalogues = Catalogues::default();
    let mut fresh_bindings = BindingManager::default();
    assert_eq!(
        a,
        restarted
            .project_into_v2(
                &mut fresh_catalogues,
                &mut fresh_bindings,
                &tenant,
                "router-a",
                30
            )
            .unwrap()
    );
    assert_eq!(
        b,
        restarted
            .project_into_v2(
                &mut fresh_catalogues,
                &mut fresh_bindings,
                &tenant,
                "router-b",
                30
            )
            .unwrap()
    );
}

#[test]
fn scoped_projection_does_not_adopt_legacy_enabled_binding_or_neighbor() {
    use mini_horizon_v2::{bindings::BindingError, contracts::OperationId};
    use sha2::{Digest, Sha256};

    let tenant = TenantId::new("tenant-a").unwrap();
    let old_hash = format!("{:x}", Sha256::digest(b"svc.echo"));
    let old_capability = CapabilityId::new(&format!("arcum.amf.service.s{old_hash}.r1")).unwrap();
    let old_provider = ProviderId::new(&format!("arcum.amf.provider.s{old_hash}.r1")).unwrap();
    let operation = OperationId::new(&format!("amf.op.s{:x}", Sha256::digest(b"echo"))).unwrap();
    let version = Version {
        major: std::num::NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let mut catalogues = Catalogues::default();
    let mut bindings = BindingManager::default();
    // Model previously retained metadata and even a prior enabled provider
    // within a disposable manager. This is not a persistent archive decoder.
    catalogues
        .register_capability(
            &tenant,
            CapabilityDescriptor {
                id: old_capability.clone(),
                contract_version: version,
                dependencies: BTreeMap::new(),
            },
        )
        .unwrap();
    catalogues
        .register_provider(
            &tenant,
            ProviderDescriptor {
                id: old_provider.clone(),
                capability: old_capability.clone(),
                implementation_version: version,
                supports: SupportedVersions::new(version.major, 0, 0).unwrap(),
            },
        )
        .unwrap();
    bindings
        .register(
            &tenant,
            &old_provider,
            [operation.clone()].into_iter().collect(),
        )
        .unwrap();
    bindings
        .observe(&tenant, &old_provider, NonZeroU64::MIN, true, true)
        .unwrap();
    let old_enabled = bindings
        .transition(
            &tenant,
            &old_provider,
            NonZeroU64::MIN,
            ProviderState::Enabled,
        )
        .unwrap();

    let first = snapshot(1, 1);
    let mut second = first.clone();
    second.app_router = "router-b".into();
    let mut adapter = AmfAdapter::without_backend();
    adapter.publish_catalogue(first.clone(), 20).unwrap();
    adapter.publish_catalogue(second.clone(), 20).unwrap();
    let neighbor = adapter
        .project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-b", 30)
        .unwrap();
    let neighbor = &neighbor[0];
    bindings
        .observe(&tenant, &neighbor.provider, NonZeroU64::MIN, true, true)
        .unwrap();
    let neighbor_enabled = bindings
        .transition(
            &tenant,
            &neighbor.provider,
            NonZeroU64::MIN,
            ProviderState::Enabled,
        )
        .unwrap();

    // Only explicit trusted reprojection of router-a creates its new IDs.
    let first_projection = adapter
        .project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-a", 30)
        .unwrap();
    let projected = &first_projection[0];
    assert_ne!(projected.capability, old_capability);
    assert_ne!(projected.provider, old_provider);
    assert_ne!(projected.provider, neighbor.provider);
    assert_eq!(projected.operation_ids["echo"], operation);
    assert_eq!(
        catalogues
            .providers_for(&tenant, &projected.capability)
            .map(|p| &p.descriptor.id)
            .collect::<Vec<_>>(),
        vec![&projected.provider]
    );
    assert_eq!(
        bindings.transition(
            &tenant,
            &projected.provider,
            NonZeroU64::MIN,
            ProviderState::Enabled
        ),
        Err(BindingError::Unqualified)
    );

    // A recreated adapter must not silently adopt an existing projection.
    let mut reopened = AmfAdapter::without_backend();
    reopened.publish_catalogue(first.clone(), 20).unwrap();
    reopened.publish_catalogue(second, 20).unwrap();
    assert_eq!(
        reopened.project_into_v2(&mut catalogues, &mut bindings, &tenant, "router-a", 30),
        Err(AmfAdapterError::AlreadyProjected)
    );
    // The previous legacy and neighbor states were not mutated or copied.
    // Explicit retirement of a legacy effective binding is operator work.
    bindings
        .transition(&tenant, &old_provider, old_enabled, ProviderState::Disabled)
        .unwrap();
    bindings
        .transition(
            &tenant,
            &neighbor.provider,
            neighbor_enabled,
            ProviderState::Disabled,
        )
        .unwrap();

    // Fresh reconstruction has no inherited qualifications or grants.
    let mut fresh = AmfAdapter::without_backend();
    fresh.publish_catalogue(first, 20).unwrap();
    let mut fresh_catalogues = Catalogues::default();
    let mut fresh_bindings = BindingManager::default();
    assert_eq!(
        fresh
            .project_into_v2(
                &mut fresh_catalogues,
                &mut fresh_bindings,
                &tenant,
                "router-a",
                30
            )
            .unwrap(),
        first_projection
    );
    assert!(!fresh_bindings.contains_provider(&tenant, &old_provider));
    assert!(!fresh_bindings.contains_provider(&tenant, &neighbor.provider));
    assert_eq!(
        fresh_bindings.transition(
            &tenant,
            &projected.provider,
            NonZeroU64::MIN,
            ProviderState::Enabled
        ),
        Err(BindingError::Unqualified)
    );
}

// All three application-independent families use one signed descriptor.
// These are public deterministic lab test keys, not real enrollment keys.
mod signed_connectors {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use mini_horizon_v2::amf_adapter::connector::*;
    use mini_horizon_v2::contracts::{PublisherId, PublisherKeyId};

    struct Trust {
        public: [u8; 32],
        revoked: bool,
    }

    impl ConnectorPublisherTrust for Trust {
        fn public_key(&self, m: &ConnectorManifest) -> Option<[u8; 32]> {
            (!self.revoked
                && m.tenant.as_str() == "tenant-a"
                && m.app_router == "router-a"
                && m.publisher.as_str() == "fixture.publisher"
                && m.key.as_str() == "fixture.key")
                .then_some(self.public)
        }
    }

    fn sign(m: ConnectorManifest) -> SignedConnector {
        let key = SigningKey::from_bytes(&[31; 32]);
        let signature = key.sign(&m.signing_bytes().unwrap()).to_bytes();
        SignedConnector {
            manifest: m,
            signature,
        }
    }

    fn setup() -> (
        AmfAdapter,
        Arc<FakePort>,
        Trust,
        Vec<SignedConnector>,
        AmfCatalogueSnapshot,
    ) {
        let guard = Arc::new(FakePort::allow());
        let trust = Trust {
            public: SigningKey::from_bytes(&[31; 32]).verifying_key().to_bytes(),
            revoked: false,
        };
        let connectors = [
            ConnectorFamily::Infrastructure,
            ConnectorFamily::AiProvider,
            ConnectorFamily::Platform,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, family)| {
            sign(ConnectorManifest {
                format: 1,
                family,
                publisher: PublisherId::new("fixture.publisher").unwrap(),
                key: PublisherKeyId::new("fixture.key").unwrap(),
                tenant: TenantId::new("tenant-a").unwrap(),
                app_router: "router-a".into(),
                service_id: format!("svc.{i}"),
                provider_id: format!("provider.{i}"),
                revision: 1,
                generation: 1,
                policy_revision: 1,
                issued_at_unix: 10,
                expires_at_unix: 500,
                max_payload_bytes: 4096,
                max_result_bytes: 4096,
                operations: BTreeMap::from([
                    ("echo".into(), AmfEffect::Read),
                    ("store".into(), AmfEffect::Write),
                ]),
            })
        })
        .collect::<Vec<_>>();
        let mut snap = snapshot(1, 1);
        snap.services = connectors
            .iter()
            .map(|c| {
                let m = &c.manifest;
                AmfServiceDescriptor {
                    service_id: m.service_id.clone(),
                    provider_id: m.provider_id.clone(),
                    metadata_digest: m.metadata_digest().unwrap(),
                    max_payload_bytes: m.max_payload_bytes as usize,
                    max_result_bytes: m.max_result_bytes as usize,
                    operations: m
                        .operations
                        .iter()
                        .map(|(name, effect)| AmfOperationDescriptor {
                            name: name.clone(),
                            effect: *effect,
                        })
                        .collect(),
                }
            })
            .collect();
        let mut adapter = AmfAdapter::with_canonical_port(guard.clone(), 300);
        adapter.publish_catalogue(snap.clone(), 20).unwrap();
        (adapter, guard, trust, connectors, snap)
    }

    fn req<'a>(c: &'a SignedConnector, action: &'a str) -> AmfInvocationRequest<'a> {
        let mut r = request(action);
        r.service = &c.manifest.service_id;
        r.expires_at_unix = 400;
        r
    }

    #[test]
    fn three_families_project_registered_only_and_share_guard() {
        let (mut a, guard, trust, connectors, _) = setup();
        let mut catalogues = Catalogues::default();
        let mut bindings = BindingManager::default();
        let tenant = TenantId::new("tenant-a").unwrap();
        let projected = a
            .project_signed_connectors(
                &mut catalogues,
                &mut bindings,
                (&tenant, "router-a"),
                &connectors,
                &trust,
                20,
            )
            .unwrap();
        assert_eq!(projected.len(), 3);
        assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 0);
        for c in &connectors {
            assert!(matches!(
                a.authorize_connector(c, &trust, req(c, "echo"), None, 20),
                Err(ConnectorError::Adapter(
                    AmfAdapterError::EffectBoundaryUnavailable
                ))
            ));
            assert!(matches!(
                a.authorize_connector(
                    c,
                    &trust,
                    req(c, "store"),
                    Some(&EffectBoundary::deny()),
                    20
                ),
                Err(ConnectorError::Adapter(AmfAdapterError::EffectDenied))
            ));
        }
        assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 0);
        for c in &connectors {
            let ok = a
                .authorize_connector(
                    c,
                    &trust,
                    req(c, "echo"),
                    Some(&EffectBoundary::allow()),
                    20,
                )
                .unwrap();
            assert_eq!(ok.operation(), "echo");
        }
        assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn bad_batch_does_not_mutate_existing_registry() {
        let (mut a, _, trust, connectors, _) = setup();
        let mut catalogues = Catalogues::default();
        let mut bindings = BindingManager::default();
        let tenant = TenantId::new("tenant-a").unwrap();
        let mut bad = connectors.clone();
        bad[2].signature[0] ^= 1;
        assert!(matches!(
            a.project_signed_connectors(
                &mut catalogues,
                &mut bindings,
                (&tenant, "router-a"),
                &bad,
                &trust,
                20
            ),
            Err(ConnectorError::InvalidSignature)
        ));
        bad[2] = bad[0].clone();
        assert!(matches!(
            a.project_signed_connectors(
                &mut catalogues,
                &mut bindings,
                (&tenant, "router-a"),
                &bad,
                &trust,
                20
            ),
            Err(ConnectorError::CatalogueMismatch)
        ));
        assert_eq!(
            a.project_signed_connectors(
                &mut catalogues,
                &mut bindings,
                (&tenant, "router-a"),
                &connectors,
                &trust,
                20
            )
            .unwrap()
            .len(),
            3
        );
    }

    #[test]
    fn substitutions_and_expiry_fail_without_consuming_guard() {
        let (a, guard, mut trust, connectors, _) = setup();
        let c = &connectors[0];
        let effect = EffectBoundary::allow();
        let mut forged = c.clone();
        forged.manifest.family = ConnectorFamily::AiProvider;
        assert!(matches!(
            a.authorize_connector(&forged, &trust, req(c, "echo"), Some(&effect), 20),
            Err(ConnectorError::InvalidSignature)
        ));
        let re_signed = sign(forged.manifest);
        assert!(matches!(
            a.authorize_connector(&re_signed, &trust, req(c, "echo"), Some(&effect), 20),
            Err(ConnectorError::CatalogueMismatch)
        ));
        let mut wrong = req(c, "echo");
        wrong.tenant = "tenant-b";
        assert!(matches!(
            a.authorize_connector(c, &trust, wrong, Some(&effect), 20),
            Err(ConnectorError::CatalogueMismatch)
        ));
        assert!(matches!(
            a.authorize_connector(c, &trust, req(&connectors[1], "echo"), Some(&effect), 20),
            Err(ConnectorError::CatalogueMismatch)
        ));
        let mut late = req(c, "echo");
        late.expires_at_unix = 501;
        assert!(matches!(
            a.authorize_connector(c, &trust, late, Some(&effect), 20),
            Err(ConnectorError::CatalogueMismatch)
        ));
        trust.revoked = true;
        assert!(matches!(
            a.authorize_connector(c, &trust, req(c, "echo"), Some(&effect), 20),
            Err(ConnectorError::UntrustedPublisher)
        ));
        assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn dispatch_rechecks_current_trust_and_catalogue_without_second_guard() {
        let (mut a, guard, mut trust, connectors, mut snap) = setup();
        let c = &connectors[0];
        let effect = EffectBoundary::allow();
        let proof = a
            .authorize_connector(c, &trust, req(c, "echo"), Some(&effect), 20)
            .unwrap();
        assert!(
            a.revalidate_connector_proof(c, &trust, &proof, Some(&effect), 21)
                .is_ok()
        );
        assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 1);
        trust.revoked = true;
        assert!(matches!(
            a.revalidate_connector_proof(c, &trust, &proof, Some(&effect), 21),
            Err(ConnectorError::UntrustedPublisher)
        ));
        trust.revoked = false;
        assert!(matches!(
            a.revalidate_connector_proof(&connectors[1], &trust, &proof, Some(&effect), 21),
            Err(ConnectorError::CatalogueMismatch)
        ));
        snap.generation = 2;
        snap.policy_revision = 2;
        a.publish_catalogue(snap, 21).unwrap();
        assert!(matches!(
            a.revalidate_connector_proof(c, &trust, &proof, Some(&effect), 21),
            Err(ConnectorError::CatalogueMismatch)
        ));
        assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn bounded_canonical_connector_record_roundtrips_every_family() {
        let (_, _, _, connectors, _) = setup();
        for connector in connectors {
            let bytes = connector.encode().unwrap();
            assert_eq!(SignedConnector::decode(&bytes), Ok(connector));
            for n in 0..bytes.len() {
                assert!(SignedConnector::decode(&bytes[..n]).is_err());
            }
            let mut trailing = bytes.clone();
            trailing.push(0);
            assert!(SignedConnector::decode(&trailing).is_err());
            let mut too_large = bytes.clone();
            too_large.resize(MAX_SIGNED_CONNECTOR_BYTES + 1, 0);
            assert!(SignedConnector::decode(&too_large).is_err());
        }
    }

    #[test]
    fn canonical_record_rejects_unknown_tags_duplicate_unsorted_and_oversized_lengths() {
        let (_, _, _, connectors, _) = setup();
        let mut manifest = connectors[0].manifest.clone();
        manifest.operations = BTreeMap::from([
            ("aaaa".into(), AmfEffect::Read),
            ("bbbb".into(), AmfEffect::Write),
        ]);
        let bytes = sign(manifest).encode().unwrap();
        let domain_len = b"arcum.amf.connector.v1\0".len();
        let mut unknown = bytes.clone();
        unknown[domain_len + 2] = 99;
        assert!(SignedConnector::decode(&unknown).is_err());
        let mut version = bytes.clone();
        version[domain_len + 1] = 2;
        assert!(SignedConnector::decode(&version).is_err());
        let mut huge = bytes.clone();
        huge[domain_len + 3..domain_len + 7].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(SignedConnector::decode(&huge).is_err());
        let a = bytes.windows(4).position(|v| v == b"aaaa").unwrap();
        let b = bytes.windows(4).position(|v| v == b"bbbb").unwrap();
        let mut duplicate = bytes.clone();
        duplicate[b..b + 4].copy_from_slice(b"aaaa");
        assert!(SignedConnector::decode(&duplicate).is_err());
        let mut unsorted = bytes.clone();
        unsorted[a..a + 4].copy_from_slice(b"bbbb");
        unsorted[b..b + 4].copy_from_slice(b"aaaa");
        assert!(SignedConnector::decode(&unsorted).is_err());
        let mut effect = bytes;
        effect[a + 4] = 99;
        assert!(SignedConnector::decode(&effect).is_err());
    }
}

mod application_sdk {
    use super::*;
    use mini_horizon_v2::{
        bindings::{Binding, BindingError, OperationAuthority, Scope},
        bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp},
        contracts::{
            ClientAmfCatalogue, ClientAmfError, ClientAmfInvocation, ClientAmfPort,
            ClientAmfProposal, ClientAmfWorkflow, ClientDescriptor, ClientId, PublisherId,
        },
        local_runtime::LocalRuntime,
    };
    use std::{
        cell::Cell,
        num::{NonZeroU32, NonZeroUsize},
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Authority {
        enabled: Cell<bool>,
    }
    impl AppVerifier for Authority {
        fn verify(&self, evidence: &[u8], _: &Manifest) -> Result<VerifiedApp, BootstrapError> {
            let client = match evidence {
                b"one" => "sdk.one",
                b"two" => "sdk.two",
                _ => return Err(BootstrapError::Denied),
            };
            Ok(VerifiedApp {
                tenant: TenantId::new("tenant-a").unwrap(),
                client: ClientId::new(client).unwrap(),
                publisher: PublisherId::new("sdk.publisher").unwrap(),
            })
        }
    }
    impl OperationAuthority for Authority {
        fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            if self.enabled.get() && scope.client.as_str() == "sdk.one" {
                Ok(NonZeroU64::MIN)
            } else {
                Err(BindingError::Denied)
            }
        }
    }
    fn unix() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }
    struct Port<'a> {
        adapter: &'a AmfAdapter,
        effect: EffectBoundary,
        view: ClientAmfCatalogue,
        authority: &'a Authority,
        effects: u32,
        change_after: bool,
        revoke_after: bool,
        substitute_plan: bool,
        change_plan_after: bool,
    }
    impl ClientAmfPort for Port<'_> {
        fn discover(&mut self) -> Result<ClientAmfCatalogue, ClientAmfError> {
            Ok(self.view.clone())
        }
        fn plan(&mut self, r: &ClientAmfWorkflow<'_>) -> Result<ClientAmfProposal, ClientAmfError> {
            let mut definition = AmfWorkflowDefinition {
                tenant: "tenant-a".into(),
                app_router: "router-a".into(),
                workflow_id: r.workflow_id.into(),
                revision: r.revision,
                trigger_event: r.trigger_event.into(),
                steps: r.steps.to_vec(),
            };
            if self.substitute_plan {
                definition.steps[0].timeout_seconds += 1;
            }
            let result = self
                .adapter
                .plan_workflow("tenant-a", "router-a", &definition, unix())
                .map_err(|_| ClientAmfError::Denied);
            if self.change_plan_after {
                self.view.application.client = ClientId::new("sdk.two").unwrap();
            }
            result
        }
        fn invoke(
            &mut self,
            _binding: &Binding,
            r: &ClientAmfInvocation<'_>,
        ) -> Result<Vec<u8>, ClientAmfError> {
            let proof = self
                .adapter
                .authorize(
                    AmfInvocationRequest {
                        tenant: "tenant-a",
                        app_router: "router-a",
                        caller: "sdk.one",
                        service: r.service,
                        operation: r.operation,
                        payload: r.payload,
                        expires_at_unix: r.expires_at_unix,
                        nonce: r.nonce,
                        policy_revision: r.pin.policy_revision,
                    },
                    Some(&self.effect),
                    unix(),
                )
                .map_err(|_| ClientAmfError::Denied)?;
            self.adapter
                .revalidate_proof(&proof, Some(&self.effect), unix())
                .map_err(|_| ClientAmfError::Denied)?;
            self.effects += 1;
            if self.change_after {
                self.view.pin.generation += 1;
            }
            if self.revoke_after {
                self.authority.enabled.set(false);
            }
            Ok(r.payload.to_vec())
        }
    }
    #[test]
    fn verified_app_sdk_projection_plan_invocation_and_withholding() {
        let authority = Authority {
            enabled: Cell::new(true),
        };
        let guard = Arc::new(FakePort::allow());
        let mut adapter = AmfAdapter::with_canonical_port(guard.clone(), 300);
        let at = unix();
        let mut snap = snapshot(1, 1);
        snap.observed_at_unix = at;
        snap.expires_at_unix = at + 120;
        let pin = adapter.publish_catalogue(snap, at).unwrap();
        let tenant = TenantId::new("tenant-a").unwrap();
        let mut runtime = LocalRuntime::new(
            &authority,
            &authority,
            NonZeroUsize::MIN,
            NonZeroUsize::new(8).unwrap(),
        );
        let projections = runtime
            .project_amf(&mut adapter, &tenant, "router-a", at)
            .unwrap();
        let projection = &projections[0];
        let manifest = Manifest {
            client: ClientDescriptor {
                id: ClientId::new("sdk.one").unwrap(),
                publisher: PublisherId::new("sdk.publisher").unwrap(),
                manifest_version: Version {
                    major: NonZeroU32::MIN,
                    minor: 0,
                    patch: 0,
                },
            },
            requirements: vec![Requirement {
                capability: projection.capability.clone(),
                versions: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
                required: true,
                operations: [projection.operation_ids["echo"].clone()].into(),
            }],
        };
        runtime.register_client(b"one", manifest.clone()).unwrap();
        let mut port = Port {
            adapter: &adapter,
            effect: EffectBoundary::allow(),
            view: ClientAmfCatalogue {
                application: authority.verify(b"one", &manifest).unwrap(),
                deployment_revision: NonZeroU64::MIN,
                pin: pin.clone(),
                services: adapter.discover("tenant-a", "router-a", at).unwrap(),
                projections: projections.clone(),
            },
            authority: &authority,
            effects: 0,
            change_after: false,
            revoke_after: false,
            substitute_plan: false,
            change_plan_after: false,
        };
        let request = ClientAmfInvocation {
            pin: &pin,
            service: "svc.echo",
            operation: "echo",
            payload: b"hello",
            expires_at_unix: at + 90,
            nonce: [1; 16],
        };
        {
            let client = runtime.client(&manifest, b"one").unwrap();
            assert_eq!(client.discover_amf(&mut port).unwrap().pin, pin);
            let definition = workflow();
            let proposal = client
                .plan_amf(
                    &mut port,
                    &ClientAmfWorkflow {
                        pin: &pin,
                        workflow_id: &definition.workflow_id,
                        revision: 1,
                        trigger_event: &definition.trigger_event,
                        steps: &definition.steps,
                    },
                )
                .unwrap();
            assert_eq!(proposal.plan().workflow_id, "workflow.daily");
            let requested = ClientAmfWorkflow {
                pin: &pin,
                workflow_id: &definition.workflow_id,
                revision: 1,
                trigger_event: &definition.trigger_event,
                steps: &definition.steps,
            };
            // The substitute has identical public plan fields and step IDs,
            // but a larger timeout. It must not become the requested plan.
            port.substitute_plan = true;
            assert!(matches!(
                client.plan_amf(&mut port, &requested),
                Err(ClientAmfError::Stale)
            ));
            port.substitute_plan = false;
            port.change_plan_after = true;
            assert!(matches!(
                client.plan_amf(&mut port, &requested),
                Err(ClientAmfError::Stale)
            ));
            port.change_plan_after = false;
            port.view.application.client = ClientId::new("sdk.one").unwrap();
            assert_eq!(guard.authorize_calls.load(Ordering::SeqCst), 0);
            assert_eq!(
                client.invoke_amf(&mut port, &request),
                Err(ClientAmfError::Binding)
            );
            assert_eq!(port.effects, 0);
        }
        {
            let (_, bindings) = runtime.configure();
            bindings
                .observe(&tenant, &projection.provider, NonZeroU64::MIN, true, true)
                .unwrap();
            bindings
                .transition(
                    &tenant,
                    &projection.provider,
                    NonZeroU64::MIN,
                    ProviderState::Enabled,
                )
                .unwrap();
        }
        let client = runtime.client(&manifest, b"one").unwrap();
        assert_eq!(client.invoke_amf(&mut port, &request).unwrap(), b"hello");
        assert_eq!(port.effects, 1);
        *guard.authorize_result.lock().unwrap() = Err(CanonicalGuardDenial::Revoked);
        assert_eq!(
            client.invoke_amf(&mut port, &request),
            Err(ClientAmfError::Denied)
        );
        assert_eq!(port.effects, 1);
        *guard.authorize_result.lock().unwrap() = Ok(());
        let mut stale = pin.clone();
        stale.generation += 1;
        assert_eq!(
            client.invoke_amf(
                &mut port,
                &ClientAmfInvocation {
                    pin: &stale,
                    ..request
                }
            ),
            Err(ClientAmfError::Stale)
        );
        assert_eq!(port.effects, 1);
        port.view.application.client = ClientId::new("sdk.two").unwrap();
        assert!(matches!(
            client.discover_amf(&mut port),
            Err(ClientAmfError::Identity)
        ));
        port.view.application.client = ClientId::new("sdk.one").unwrap();
        let authentic = port.view.projections[0].clone();
        port.view.projections[0].capability = CapabilityId::new("unrelated.capability").unwrap();
        assert!(matches!(
            client.discover_amf(&mut port),
            Err(ClientAmfError::Stale)
        ));
        port.view.projections[0] = authentic;
        port.revoke_after = true;
        assert_eq!(
            client.invoke_amf(
                &mut port,
                &ClientAmfInvocation {
                    nonce: [2; 16],
                    ..request
                }
            ),
            Err(ClientAmfError::OutcomeWithheld)
        );
        assert_eq!(port.effects, 2);
        authority.enabled.set(true);
        port.revoke_after = false;
        port.change_after = true;
        assert_eq!(
            client.invoke_amf(
                &mut port,
                &ClientAmfInvocation {
                    nonce: [3; 16],
                    ..request
                }
            ),
            Err(ClientAmfError::OutcomeWithheld)
        );
        assert_eq!(port.effects, 3);
    }
}
