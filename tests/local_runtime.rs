use mini_horizon_v2::bindings::{
    BindRequest, BindingError, OperationAuthority, ProviderState, Scope,
};
use mini_horizon_v2::bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp};
use mini_horizon_v2::contracts::{
    CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
    ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::local_runtime::LocalRuntime;
use mini_horizon_v2::native_host::{HostCapacity, NativeHost};
use mini_horizon_v2::tasks::{CheckedAdd, Start, TaskError, TaskEvent, TaskState};
use std::cell::Cell;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::time::{Duration, Instant};

struct FixtureAuthority(Cell<bool>);
impl AppVerifier for FixtureAuthority {
    fn verify(&self, evidence: &[u8], _: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        let id = match evidence {
            b"app-one" => "fixture.one",
            b"app-two" => "fixture.two",
            _ => return Err(BootstrapError::Denied),
        };
        Ok(VerifiedApp {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: ClientId::new(id).unwrap(),
            publisher: PublisherId::new("fixture.publisher").unwrap(),
        })
    }
}
impl OperationAuthority for FixtureAuthority {
    fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if self.0.get() && scope.operation.as_str() == "checked-add" {
            Ok(NonZeroU64::MIN)
        } else {
            Err(BindingError::Denied)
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
fn manifest(id: &str) -> Manifest {
    Manifest {
        client: ClientDescriptor {
            id: ClientId::new(id).unwrap(),
            publisher: PublisherId::new("fixture.publisher").unwrap(),
            manifest_version: version(),
        },
        requirements: vec![Requirement {
            capability: CapabilityId::new("arcum.host.arithmetic").unwrap(),
            versions: SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap(),
            required: true,
            operations: [OperationId::new("checked-add").unwrap()].into(),
        }],
    }
}

#[test]
fn ordinary_local_composition_serves_scoped_clients_without_a_remote_worker() {
    let auth = FixtureAuthority(Cell::new(true));
    let host = NativeHost::new(
        HostCapacity {
            parallelism: Some(NonZeroUsize::MIN),
            memory_bytes: None,
            storage_bytes: None,
        },
        NonZeroUsize::MIN,
    );
    let mut runtime =
        LocalRuntime::with_native_host(&auth, &auth, host, NonZeroUsize::new(8).unwrap());
    let one = manifest("fixture.one");
    let two = manifest("fixture.two");
    let requirement = &one.requirements[0];
    let operation = requirement.operations.first().unwrap();
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    {
        let (catalogue, bindings) = runtime.configure();
        catalogue
            .register_capability(
                &tenant,
                CapabilityDescriptor {
                    id: requirement.capability.clone(),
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
                    capability: requirement.capability.clone(),
                    supports: requirement.versions,
                },
            )
            .unwrap();
        bindings
            .register(&tenant, &provider, [operation.clone()].into())
            .unwrap();
        bindings
            .observe(&tenant, &provider, NonZeroU64::MIN, true, true)
            .unwrap();
        bindings
            .transition(&tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
            .unwrap();
    }
    runtime.register_client(b"app-one", one.clone()).unwrap();
    runtime.register_client(b"app-two", two.clone()).unwrap();
    assert!(matches!(
        runtime.client(&one, b"app-two"),
        Err(BootstrapError::Denied)
    ));

    let request = || BindRequest {
        capability: &requirement.capability,
        operation,
    };
    let ticket = {
        let mut app = runtime.client(&one, b"app-one").unwrap();
        let bound = app.bind(request()).unwrap();
        assert!(app.coverage(&[&bound]).unwrap().missing_required.is_empty());
        app.submit(
            bound,
            NonZeroU64::MIN,
            CheckedAdd { left: 6, right: 7 },
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap()
    };
    {
        let mut other = runtime.client(&two, b"app-two").unwrap();
        assert_eq!(
            other.observe(&ticket),
            Err(TaskError::Binding(BindingError::Denied))
        );
        assert_eq!(
            other.cancel(&ticket),
            Err(TaskError::Binding(BindingError::Denied))
        );
    }
    assert!(matches!(
        runtime.start_native(&two, b"app-two", &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    let Start::Started(attempt) = runtime.start_native(&one, b"app-one", &ticket).unwrap() else {
        panic!("native host did not reserve the submitted ticket");
    };
    {
        let mut original = runtime.client(&one, b"app-one").unwrap();
        assert_eq!(original.observe(&ticket), Ok((TaskState::Running, None)));
        assert_eq!(
            original.progress(&ticket),
            Ok(vec![TaskEvent::Queued, TaskEvent::Started])
        );
    }
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &attempt),
        Ok(TaskState::Completed)
    );
    let mut original = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        original.observe(&ticket),
        Ok((TaskState::Completed, Some(13)))
    );

    let binding = original.bind(request()).unwrap();
    let second = original
        .submit(
            binding,
            NonZeroU64::new(2).unwrap(),
            CheckedAdd { left: 1, right: 2 },
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    let Start::Started(revoked) = runtime.start_native(&one, b"app-one", &second).unwrap() else {
        panic!("native task did not reserve");
    };
    auth.0.set(false);
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &revoked),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(runtime.abandon_native(&revoked), Ok(()));
    assert_eq!(
        runtime.abandon_native(&revoked),
        Err(TaskError::StaleAttempt)
    );
    auth.0.set(true);
    let mut original = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(original.observe(&second), Ok((TaskState::Cancelled, None)));
    let binding = original.bind(request()).unwrap();
    let fresh = original
        .submit(
            binding,
            NonZeroU64::new(3).unwrap(),
            CheckedAdd { left: 5, right: 5 },
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    let Start::Started(active) = runtime.start_native(&one, b"app-one", &fresh).unwrap() else {
        panic!("new work did not receive the released slot");
    };
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &revoked),
        Err(TaskError::StaleAttempt)
    );
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &active),
        Ok(TaskState::Completed)
    );
}
