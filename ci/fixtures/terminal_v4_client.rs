//! Lab-only composition with the pinned Terminal V4 infrastructure crate.
include!("local_runtime.rs");

use mini_horizon_v2::bindings::ResourceScope;
use mini_horizon_v2::contracts::AppResourceId;

use arcum_infra::v1::{self, Capabilities, DeviceScope};
use arcum_infra::{Compatibility, RuntimePath, RuntimeUnavailable};
use mini_horizon_v2::bootstrap::{Plan, PlanState, Selection};
use mini_horizon_v2::local_runtime::LocalClient;
use std::num::NonZeroU128;

struct LabCapabilities<'a, 'run, 'trust, 'app> {
    client: &'a LocalClient<'run, 'trust, 'app>,
    device: DeviceScope,
}

impl Capabilities for LabCapabilities<'_, '_, '_, '_> {
    type Catalog = Plan;
    type Error = BootstrapError;

    fn capabilities(&self, scope: DeviceScope) -> Result<Plan, BootstrapError> {
        if scope != self.device {
            return Err(BootstrapError::Denied);
        }
        self.client.plan()
    }
}

#[test]
fn terminal_contract_keeps_discovery_read_only() {
    let authority = FixtureAuthority::enabled();
    let (mut runtime, manifest, _) = setup(&authority);
    let client = runtime.client(&manifest, b"app-one").unwrap();
    let device = DeviceScope {
        ship: NonZeroU128::MIN,
        resource: NonZeroU128::MIN,
        device: NonZeroU128::MIN,
        generation: NonZeroU64::MIN,
    };
    let adapter = LabCapabilities {
        client: &client,
        device,
    };
    let capability = &manifest.requirements[0].capability;
    let plan = adapter.capabilities(device).unwrap();
    assert_eq!(plan.state, PlanState::NeedsBindings);
    assert!(matches!(
        plan.selections.get(capability),
        Some(Selection::Candidate { .. })
    ));

    for foreign in [
        DeviceScope {
            ship: NonZeroU128::new(2).unwrap(),
            ..device
        },
        DeviceScope {
            resource: NonZeroU128::new(2).unwrap(),
            ..device
        },
        DeviceScope {
            device: NonZeroU128::new(2).unwrap(),
            ..device
        },
        DeviceScope {
            generation: NonZeroU64::new(2).unwrap(),
            ..device
        },
    ] {
        assert!(matches!(
            adapter.capabilities(foreign),
            Err(BootstrapError::Denied)
        ));
    }

    authority.enabled.set(false);
    assert!(adapter.capabilities(device).is_ok());
    assert!(matches!(
        client.prepare_bindings(),
        Err(PrepareError::Required {
            reason: BindingError::Denied,
            ..
        })
    ));
    assert!(matches!(
        Compatibility::select(RuntimePath::MiniHorizon, v1::VERSION, adapter),
        Err(RuntimeUnavailable::MiniHorizonUnqualified)
    ));
}

fn fixture_resource(scope: DeviceScope) -> ResourceScope {
    ResourceScope {
        // Only a lab identifier. Production must resolve this exact
        // device through canonical enrollment and current Ship authority.
        id: AppResourceId::new(&format!(
            "lab.ship-{:x}.resource-{:x}.device-{:x}",
            scope.ship, scope.resource, scope.device
        ))
        .unwrap(),
        generation: scope.generation,
    }
}

struct TerminalLabAuthority {
    verifier: FixtureAuthority,
    current: Cell<DeviceScope>,
}

impl AppVerifier for TerminalLabAuthority {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        self.verifier.verify(evidence, manifest)
    }
}

impl OperationAuthority for TerminalLabAuthority {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }

    fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if self.verifier.enabled.get()
            && scope.client.as_str() == "fixture.one"
            && scope.resource.as_ref() == Some(&fixture_resource(self.current.get()))
            && scope.operation.as_str() == "checked-add"
        {
            Ok(NonZeroU64::MIN)
        } else {
            Err(BindingError::Denied)
        }
    }
}

#[test]
fn terminal_contract_requires_current_resource_grant() {
    let current = DeviceScope {
        ship: NonZeroU128::MIN,
        resource: NonZeroU128::MIN,
        device: NonZeroU128::MIN,
        generation: NonZeroU64::MIN,
    };
    let authority = TerminalLabAuthority {
        verifier: FixtureAuthority::enabled(),
        current: Cell::new(current),
    };
    let (mut runtime, manifest, _) = setup(&authority);
    let requirement = &manifest.requirements[0];
    let operation = requirement.operations.first().unwrap();
    runtime
        .configure()
        .1
        .require_resource(
            &TenantId::new("fixture.tenant").unwrap(),
            &requirement.capability,
            operation,
        )
        .unwrap();
    let app = runtime.client(&manifest, b"app-one").unwrap();
    let request = || BindRequest {
        capability: &requirement.capability,
        operation,
    };
    let target = fixture_resource(current);
    let mut prepared = app
        .prepare_resource_bindings(target.clone(), &[request()])
        .unwrap();
    assert_eq!(prepared.resource(), &target);
    let binding = prepared.take(&requirement.capability, operation).unwrap();
    assert_eq!(app.verify_resource_binding(&binding, &target), Ok(()));
    assert!(matches!(app.bind(request()), Err(BindingError::Denied)));

    let second = NonZeroU128::new(2).unwrap();
    for foreign in [
        DeviceScope {
            ship: second,
            ..current
        },
        DeviceScope {
            resource: second,
            ..current
        },
        DeviceScope {
            device: second,
            ..current
        },
        DeviceScope {
            generation: NonZeroU64::new(2).unwrap(),
            ..current
        },
    ] {
        let other = fixture_resource(foreign);
        assert!(matches!(
            app.bind_resource(request(), other.clone()),
            Err(BindingError::Denied)
        ));
        assert_eq!(
            app.verify_resource_binding(&binding, &other),
            Err(BindingError::Denied)
        );
    }
    authority.current.set(DeviceScope {
        generation: NonZeroU64::new(2).unwrap(),
        ..current
    });
    assert_eq!(
        app.verify_resource_binding(&binding, &target),
        Err(BindingError::Denied)
    );
    let adapter = LabCapabilities {
        client: &app,
        device: current,
    };
    assert!(matches!(
        Compatibility::select(RuntimePath::MiniHorizon, v1::VERSION, adapter),
        Err(RuntimeUnavailable::MiniHorizonUnqualified)
    ));
}

// The real pinned Workloads trait covers start/cancel, not progress. The
// lab adapter exercises the additional V2 poll locally and never selects
// the production Mini Horizon provider.
struct LabWorkloadRequest {
    device: DeviceScope,
}

struct LabWorkloadHandle {
    device: DeviceScope,
    ticket: Ticket,
}

struct LabWorkloads<'run, 'trust, 'app> {
    client: std::cell::RefCell<LocalClient<'run, 'trust, 'app>>,
    device: DeviceScope,
    requirement: &'app Requirement,
}

impl LabWorkloads<'_, '_, '_> {
    fn check_device(&self, device: DeviceScope) -> Result<(), TaskError> {
        if device != self.device {
            return Err(TaskError::Binding(BindingError::Denied));
        }
        Ok(())
    }

    fn progress(
        &self,
        handle: &LabWorkloadHandle,
        after_revision: u64,
    ) -> Result<mini_horizon_v2::tasks::TaskProgress, TaskError> {
        self.check_device(handle.device)?;
        self.client.borrow_mut().progress_since_for_resource(
            &fixture_resource(handle.device),
            &handle.ticket,
            after_revision,
        )
    }
}

impl v1::Workloads for LabWorkloads<'_, '_, '_> {
    type AuthorizedWorkload = LabWorkloadRequest;
    type Handle = LabWorkloadHandle;
    type Error = TaskError;

    fn start(&self, authorization: &LabWorkloadRequest) -> Result<LabWorkloadHandle, TaskError> {
        self.check_device(authorization.device)?;
        let mut client = self.client.borrow_mut();
        let resolved = fixture_resource(authorization.device);
        let binding = client
            .bind_resource(
                BindRequest {
                    capability: &self.requirement.capability,
                    operation: self.requirement.operations.first().unwrap(),
                },
                resolved.clone(),
            )
            .map_err(TaskError::Binding)?;
        let ticket = client.submit_for_resource(
            &resolved,
            binding,
            NonZeroU64::MIN,
            CheckedAdd { left: 4, right: 5 },
            Instant::now() + Duration::from_secs(30),
        )?;
        Ok(LabWorkloadHandle {
            device: authorization.device,
            ticket,
        })
    }

    fn cancel(&self, handle: &LabWorkloadHandle) -> Result<(), TaskError> {
        self.check_device(handle.device)?;
        self.client
            .borrow_mut()
            .cancel_for_resource(&fixture_resource(handle.device), &handle.ticket)
    }
}

#[test]
fn terminal_contract_native_workload_progress_obeys_grant_revocation() {
    use arcum_infra::v1::Workloads;

    let device = DeviceScope {
        ship: NonZeroU128::MIN,
        resource: NonZeroU128::MIN,
        device: NonZeroU128::MIN,
        generation: NonZeroU64::MIN,
    };
    let authority = TerminalLabAuthority {
        verifier: FixtureAuthority::enabled(),
        current: Cell::new(device),
    };
    let (mut runtime, manifest, _) = setup(&authority);
    let requirement = &manifest.requirements[0];
    runtime
        .configure()
        .1
        .require_resource(
            &TenantId::new("fixture.tenant").unwrap(),
            &requirement.capability,
            requirement.operations.first().unwrap(),
        )
        .unwrap();
    let handle = {
        let adapter = LabWorkloads {
            client: std::cell::RefCell::new(runtime.client(&manifest, b"app-one").unwrap()),
            device,
            requirement: &manifest.requirements[0],
        };
        let wrong_ship = DeviceScope {
            ship: NonZeroU128::new(2).unwrap(),
            ..device
        };
        assert!(matches!(
            adapter.start(&LabWorkloadRequest { device: wrong_ship }),
            Err(TaskError::Binding(BindingError::Denied))
        ));
        let handle = adapter.start(&LabWorkloadRequest { device }).unwrap();
        assert_eq!(
            adapter.progress(&handle, 0).unwrap().events,
            vec![TaskEvent::Queued]
        );
        handle
    };

    assert!(matches!(
        runtime.start_native(&manifest, b"app-one", &handle.ticket),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    let resolved = fixture_resource(device);
    let neighboring = fixture_resource(DeviceScope {
        device: NonZeroU128::new(2).unwrap(),
        ..device
    });
    assert!(matches!(
        runtime.start_native_for_resource(&manifest, b"app-one", &neighboring, &handle.ticket),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, b"app-one", &resolved, &handle.ticket)
        .unwrap()
    else {
        panic!("inert native test workload did not start");
    };
    let adapter = LabWorkloads {
        client: std::cell::RefCell::new(runtime.client(&manifest, b"app-one").unwrap()),
        device,
        requirement: &manifest.requirements[0],
    };
    let new = adapter.progress(&handle, 1).unwrap();
    assert_eq!(new.revision, 2);
    assert_eq!(new.events, vec![TaskEvent::Started]);

    authority.verifier.enabled.set(false);
    assert_eq!(
        adapter.progress(&handle, new.revision),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(
        adapter.cancel(&handle),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert!(matches!(
        Compatibility::select(RuntimePath::MiniHorizon, v1::VERSION, adapter),
        Err(RuntimeUnavailable::MiniHorizonUnqualified)
    ));
    assert_eq!(runtime.abandon_native(&attempt), Ok(()));
}

// The upstream v1 trait is real; this claim and verifier remain lab
// doubles. A production client must bring authenticated publisher,
// exact manifest and current product enrollment from its own authority.
struct LabTerminalClaim<'a> {
    evidence: &'a [u8],
    manifest: &'a Manifest,
}

struct LabTerminalEnrollment<'run, 'trust> {
    runtime: std::cell::RefCell<&'run mut LocalRuntime<'trust>>,
}

impl<'run, 'trust> LabTerminalEnrollment<'run, 'trust> {
    fn new(runtime: &'run mut LocalRuntime<'trust>) -> Self {
        Self {
            runtime: std::cell::RefCell::new(runtime),
        }
    }
}

impl<'run, 'trust> v1::Enrollment for LabTerminalEnrollment<'run, 'trust> {
    type SignedClaim = LabTerminalClaim<'run>;
    type Receipt = mini_horizon_v2::bootstrap::RegistrationView;
    type Error = BootstrapError;

    fn enroll(&self, claim: &Self::SignedClaim) -> Result<Self::Receipt, Self::Error> {
        self.runtime
            .borrow_mut()
            .enroll_client(claim.evidence, claim.manifest.clone())
    }
}

#[test]
fn terminal_contract_enrollment_receipt_is_exact_and_not_an_operation_grant() {
    use arcum_infra::v1::Enrollment;

    let authority = FixtureAuthority::enabled();
    authority.enabled.set(false);
    let mut runtime =
        LocalRuntime::new(&authority, &authority, NonZeroUsize::MIN, NonZeroUsize::MIN);
    let manifest = manifest("fixture.one");
    let adapter = LabTerminalEnrollment::new(&mut runtime);

    assert_eq!(
        adapter.enroll(&LabTerminalClaim {
            evidence: b"app-two",
            manifest: &manifest
        }),
        Err(BootstrapError::Denied)
    );
    let claim = LabTerminalClaim {
        evidence: b"app-one",
        manifest: &manifest,
    };
    let receipt = adapter.enroll(&claim).unwrap();
    assert_eq!(receipt.identity.client, manifest.client.id);
    assert_eq!(receipt.identity.publisher, manifest.client.publisher);
    assert_eq!(receipt.manifest_version, manifest.client.manifest_version);
    assert_eq!(receipt.deployment_revision, NonZeroU64::MIN);
    assert!(matches!(
        adapter.enroll(&claim),
        Err(BootstrapError::Registry(_))
    ));
    assert!(matches!(
        Compatibility::select(RuntimePath::MiniHorizon, v1::VERSION, adapter),
        Err(RuntimeUnavailable::MiniHorizonUnqualified)
    ));
    let client = runtime.client(&manifest, b"app-one").unwrap();
    let requirement = &manifest.requirements[0];
    assert!(client
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .is_err());
}
