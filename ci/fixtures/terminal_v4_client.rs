//! Lab-only composition with the pinned Terminal V4 infrastructure crate.
include!("local_runtime.rs");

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
