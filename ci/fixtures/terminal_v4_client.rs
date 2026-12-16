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
        if scope.client.as_str() == "fixture.one"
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
