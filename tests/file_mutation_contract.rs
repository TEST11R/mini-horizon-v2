//! Inert non-Terminal exercise of the existing V2 binding API. Nothing is
//! executed, persisted or copied. The fixture adapter's pair check is not
//! a new V2 capability, production authorization, or durable dispatch proof.
use mini_horizon_v2::{
    bindings::{
        BindRequest, Binding, BindingError, OperationAuthority, ProviderState, ResourceScope, Scope,
    },
    bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp},
    contracts::{
        AppResourceId, CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
        ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
    },
    local_runtime::{LocalClient, LocalRuntime},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    num::{NonZeroU32, NonZeroU64, NonZeroUsize},
};

const CAPABILITY: &str = "lab.archive.objects";
const PROVIDER: &str = "lab.archive.fixture-provider";
const READ: &str = "read";
const WRITE: &str = "write";
const COPY_SOURCE: &str = "copy-source";
const COPY_DESTINATION: &str = "copy-destination";
const DELETE: &str = "delete";
const OPS: [&str; 5] = [READ, WRITE, COPY_SOURCE, COPY_DESTINATION, DELETE];
const OWNER: &[u8] = b"archive owner lab proof";
const OTHER: &[u8] = b"second archive lab proof";

fn tenant() -> TenantId {
    TenantId::new("lab.archive-tenant").unwrap()
}

fn publisher() -> PublisherId {
    PublisherId::new("lab.archive-publisher").unwrap()
}

fn actor(evidence: &[u8]) -> Result<ClientId, BootstrapError> {
    let id = match evidence {
        OWNER => "lab.archive",
        OTHER => "lab.other-archive",
        _ => return Err(BootstrapError::Denied),
    };
    Ok(ClientId::new(id).unwrap())
}

fn version() -> Version {
    Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    }
}

fn resource(id: &str, generation: u64) -> ResourceScope {
    ResourceScope {
        id: AppResourceId::new(id).unwrap(),
        generation: NonZeroU64::new(generation).unwrap(),
    }
}

fn op(value: &str) -> OperationId {
    OperationId::new(value).unwrap()
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CopyIntent {
    app: ClientId,
    source: ResourceScope,
    destination: ResourceScope,
    bytes: NonZeroUsize,
}

type GrantKey = (ClientId, OperationId, AppResourceId, NonZeroU64);

#[derive(Default)]
struct FixtureAuthority {
    grants: RefCell<BTreeMap<GrantKey, NonZeroU64>>,
    approved_copy: RefCell<Option<CopyIntent>>,
    enabled_provider_generation: Cell<Option<NonZeroU64>>,
}

impl FixtureAuthority {
    fn key(app: &ClientId, operation: OperationId, target: &ResourceScope) -> GrantKey {
        (app.clone(), operation, target.id.clone(), target.generation)
    }

    fn allow(&self, app: &ClientId, operation: &str, target: &ResourceScope) {
        self.grants
            .borrow_mut()
            .insert(Self::key(app, op(operation), target), NonZeroU64::MIN);
    }

    fn revoke(&self, app: &ClientId, operation: &str, target: &ResourceScope) {
        self.grants
            .borrow_mut()
            .remove(&Self::key(app, op(operation), target));
    }

    // This is the fixture's additional adapter-owned policy. Two valid
    // per-resource bindings alone do not authorize a pair or its payload.
    fn approve_exact_copy(&self, intent: &CopyIntent) -> Result<(), BindingError> {
        if self.approved_copy.borrow().as_ref() == Some(intent) {
            Ok(())
        } else {
            Err(BindingError::Denied)
        }
    }
}

impl AppVerifier for FixtureAuthority {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        let app = VerifiedApp {
            tenant: tenant(),
            client: actor(evidence)?,
            publisher: publisher(),
        };
        if manifest.client.id != app.client || manifest.client.publisher != app.publisher {
            return Err(BootstrapError::Denied);
        }
        Ok(app)
    }
}

impl OperationAuthority for FixtureAuthority {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        // A hypothetical app-wide approval must still not be used for any
        // operation configured as resource-only in this fixture.
        Ok(NonZeroU64::MIN)
    }

    fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if scope.tenant != tenant()
            || scope.capability.as_str() != CAPABILITY
            || scope.provider.as_str() != PROVIDER
            || scope.contract != version()
            || Some(scope.provider_generation) != self.enabled_provider_generation.get()
        {
            return Err(BindingError::Denied);
        }
        let target = scope.resource.as_ref().ok_or(BindingError::Denied)?;
        self.grants
            .borrow()
            .get(&Self::key(&scope.client, scope.operation.clone(), target))
            .copied()
            .ok_or(BindingError::Denied)
    }
}

fn setup(auth: &FixtureAuthority) -> (LocalRuntime<'_>, Manifest, Manifest) {
    let mut runtime = LocalRuntime::new(auth, auth, NonZeroUsize::MIN, NonZeroUsize::MIN);
    let tenant = tenant();
    let capability = CapabilityId::new(CAPABILITY).unwrap();
    let provider = ProviderId::new(PROVIDER).unwrap();
    let supports = SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap();
    let operations: BTreeSet<_> = OPS.into_iter().map(op).collect();
    let (catalogue, bindings) = runtime.configure();
    catalogue
        .register_capability(
            &tenant,
            CapabilityDescriptor {
                id: capability.clone(),
                contract_version: version(),
                dependencies: Default::default(),
            },
        )
        .unwrap();
    catalogue
        .register_provider(
            &tenant,
            ProviderDescriptor {
                id: provider.clone(),
                implementation_version: version(),
                capability: capability.clone(),
                supports,
            },
        )
        .unwrap();
    bindings
        .register(&tenant, &provider, operations.clone())
        .unwrap();
    for operation in &operations {
        bindings
            .require_resource(&tenant, &capability, operation)
            .unwrap();
    }
    bindings
        .observe(&tenant, &provider, NonZeroU64::MIN, true, true)
        .unwrap();
    let generation = bindings
        .transition(&tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
        .unwrap();
    auth.enabled_provider_generation.set(Some(generation));
    let manifest = |evidence| Manifest {
        client: ClientDescriptor {
            id: actor(evidence).unwrap(),
            publisher: publisher(),
            manifest_version: version(),
        },
        requirements: vec![Requirement {
            capability: capability.clone(),
            versions: supports,
            required: true,
            operations: operations.clone(),
        }],
    };
    let owner = manifest(OWNER);
    let other = manifest(OTHER);
    runtime.enroll_client(OWNER, owner.clone()).unwrap();
    runtime.enroll_client(OTHER, other.clone()).unwrap();
    (runtime, owner, other)
}

fn bind(
    view: &LocalClient<'_, '_, '_>,
    operation: &str,
    target: &ResourceScope,
) -> Result<Binding, BindingError> {
    view.bind_resource(
        BindRequest {
            capability: &CapabilityId::new(CAPABILITY).unwrap(),
            operation: &op(operation),
        },
        target.clone(),
    )
}

/// Inert admission proof: trusted code chooses the roles and revalidates both
/// grants against the real scopes before its own pair check. It accepts no
/// caller-supplied binding as authorization for a different operation.
/// This sequential fixture performs no atomic dispatch or filesystem work.
fn validate_copy(
    view: &LocalClient<'_, '_, '_>,
    authority: &FixtureAuthority,
    intent: &CopyIntent,
) -> Result<(), BindingError> {
    const FIXTURE_LIMIT: usize = 64 * 1024;
    if view
        .registration()
        .map_err(BindingError::Client)?
        .identity
        .client
        != intent.app
        || intent.source.id == intent.destination.id
        || intent.bytes.get() > FIXTURE_LIMIT
    {
        return Err(BindingError::Denied);
    }
    let source = bind(view, COPY_SOURCE, &intent.source)?;
    let destination = bind(view, COPY_DESTINATION, &intent.destination)?;
    view.verify_resource_binding(&source, &intent.source)?;
    view.verify_resource_binding(&destination, &intent.destination)?;
    authority.approve_exact_copy(intent)
}

fn denied<T>(result: Result<T, BindingError>) {
    assert!(matches!(result, Err(BindingError::Denied)));
}

#[test]
fn registration_and_read_permission_do_not_grant_file_mutations() {
    let auth = FixtureAuthority::default();
    let (mut runtime, archive, _) = setup(&auth);
    let target = resource("lab.object-snapshot", 3);
    let view = runtime.client(&archive, OWNER).unwrap();

    for operation in OPS {
        denied(bind(&view, operation, &target));
        denied(view.bind(BindRequest {
            capability: &CapabilityId::new(CAPABILITY).unwrap(),
            operation: &op(operation),
        }));
    }
    auth.allow(&archive.client.id, READ, &target);
    let read = bind(&view, READ, &target).unwrap();
    for operation in [WRITE, DELETE, COPY_SOURCE, COPY_DESTINATION] {
        denied(bind(&view, operation, &target));
    }
    auth.allow(&archive.client.id, WRITE, &target);
    let write = bind(&view, WRITE, &target).unwrap();
    denied(bind(&view, DELETE, &target));
    auth.revoke(&archive.client.id, WRITE, &target);
    denied(view.verify_resource_binding(&write, &target));
    assert_eq!(view.verify_resource_binding(&read, &target), Ok(()));
    auth.allow(&archive.client.id, DELETE, &target);
    assert!(bind(&view, DELETE, &target).is_ok());
    assert_eq!(view.verify_resource_binding(&read, &target), Ok(()));
}

#[test]
fn bounded_copy_needs_both_exact_resource_roles_and_separate_pair_approval() {
    let auth = FixtureAuthority::default();
    let (mut runtime, archive, other_archive) = setup(&auth);
    let intent = CopyIntent {
        app: archive.client.id.clone(),
        source: resource("lab.archive-source", 4),
        destination: resource("lab.archive-destination", 7),
        bytes: NonZeroUsize::new(4_096).unwrap(),
    };
    let view = runtime.client(&archive, OWNER).unwrap();
    auth.allow(&intent.app, COPY_SOURCE, &intent.source);
    auth.allow(&intent.app, WRITE, &intent.destination);
    auth.approved_copy.replace(Some(intent.clone()));
    denied(validate_copy(&view, &auth, &intent));
    auth.allow(&intent.app, COPY_DESTINATION, &intent.destination);
    auth.approved_copy.replace(None);
    denied(validate_copy(&view, &auth, &intent));
    auth.approved_copy.replace(Some(intent.clone()));
    assert_eq!(validate_copy(&view, &auth, &intent), Ok(()));

    for variant in [
        CopyIntent {
            destination: resource("lab.neighbor-destination", 7),
            ..intent.clone()
        },
        CopyIntent {
            destination: resource(intent.destination.id.as_str(), 8),
            ..intent.clone()
        },
        CopyIntent {
            source: resource(intent.source.id.as_str(), 5),
            ..intent.clone()
        },
        CopyIntent {
            source: intent.destination.clone(),
            destination: intent.source.clone(),
            ..intent.clone()
        },
        CopyIntent {
            bytes: NonZeroUsize::new(8_192).unwrap(),
            ..intent.clone()
        },
    ] {
        auth.allow(&variant.app, COPY_SOURCE, &variant.source);
        auth.allow(&variant.app, COPY_DESTINATION, &variant.destination);
        denied(validate_copy(&view, &auth, &variant));
    }

    let oversized = CopyIntent {
        bytes: NonZeroUsize::new(64 * 1024 + 1).unwrap(),
        ..intent.clone()
    };
    auth.approved_copy.replace(Some(oversized.clone()));
    denied(validate_copy(&view, &auth, &oversized));
    auth.approved_copy.replace(Some(intent.clone()));
    auth.revoke(&intent.app, COPY_DESTINATION, &intent.destination);
    denied(validate_copy(&view, &auth, &intent));

    let other = runtime.client(&other_archive, OTHER).unwrap();
    let relabeled = CopyIntent {
        app: other_archive.client.id.clone(),
        ..intent.clone()
    };
    auth.allow(&relabeled.app, COPY_SOURCE, &relabeled.source);
    auth.allow(&relabeled.app, COPY_DESTINATION, &relabeled.destination);
    denied(validate_copy(&other, &auth, &intent));
    denied(validate_copy(&other, &auth, &relabeled));
}
