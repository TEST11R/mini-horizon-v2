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
            && matches!(
                scope.operation.as_str(),
                "checked-add" | "read-slice" | "read-preview"
            )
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

// Test-only signing domain. The pinned Terminal trait is real, but a lab
// signing key cannot establish an authenticated product enrollment or grant.
fn signed_lab_enrollment(
    tenant: &TenantId,
    manifest: &Manifest,
) -> Result<Vec<u8>, BootstrapError> {
    let mut bytes = b"mh-v2/terminal-enrollment-fixture/v1\0".to_vec();
    bytes.extend_from_slice(&(tenant.as_str().len() as u16).to_be_bytes());
    bytes.extend_from_slice(tenant.as_str().as_bytes());
    bytes.extend_from_slice(manifest.fingerprint()?.as_bytes());
    Ok(bytes)
}

struct LabPublisherVerifier {
    app: VerifiedApp,
    public_key: ed25519_dalek::VerifyingKey,
}

impl AppVerifier for LabPublisherVerifier {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        let signature =
            ed25519_dalek::Signature::from_slice(evidence).map_err(|_| BootstrapError::Denied)?;
        let signed = signed_lab_enrollment(&self.app.tenant, manifest)?;
        self.public_key
            .verify_strict(&signed, &signature)
            .map_err(|_| BootstrapError::Denied)?;
        Ok(self.app.clone())
    }
}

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
    use ed25519_dalek::{Signer, SigningKey};

    let authority = FixtureAuthority::enabled();
    authority.enabled.set(false);
    let manifest = manifest("fixture.one");
    let signer = SigningKey::from_bytes(&[61; 32]);
    let verifier = LabPublisherVerifier {
        app: VerifiedApp {
            tenant: TenantId::new("fixture.tenant").unwrap(),
            client: manifest.client.id.clone(),
            publisher: manifest.client.publisher.clone(),
        },
        public_key: signer.verifying_key(),
    };
    let signature = signer
        .sign(&signed_lab_enrollment(&verifier.app.tenant, &manifest).unwrap())
        .to_bytes();
    let neighbor = TenantId::new("fixture.neighbor").unwrap();
    let wrong_tenant = signer
        .sign(&signed_lab_enrollment(&neighbor, &manifest).unwrap())
        .to_bytes();
    let mut subtle = manifest.clone();
    subtle.requirements[0]
        .operations
        .insert(OperationId::new("preview").unwrap());
    let mut runtime =
        LocalRuntime::new(&verifier, &authority, NonZeroUsize::MIN, NonZeroUsize::MIN);
    let adapter = LabTerminalEnrollment::new(&mut runtime);

    assert_eq!(
        adapter.enroll(&LabTerminalClaim {
            evidence: b"app-two",
            manifest: &manifest
        }),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        adapter.enroll(&LabTerminalClaim {
            evidence: &wrong_tenant,
            manifest: &manifest
        }),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        adapter.enroll(&LabTerminalClaim {
            evidence: &signature,
            manifest: &subtle
        }),
        Err(BootstrapError::Denied)
    );
    let claim = LabTerminalClaim {
        evidence: &signature,
        manifest: &manifest,
    };
    let receipt = adapter.enroll(&claim).unwrap();
    assert_eq!(receipt.identity.client, manifest.client.id);
    assert_eq!(receipt.identity.publisher, manifest.client.publisher);
    assert_eq!(receipt.manifest_version, manifest.client.manifest_version);
    assert_eq!(
        receipt.manifest_fingerprint,
        manifest.fingerprint().unwrap()
    );
    assert_eq!(receipt.deployment_revision, NonZeroU64::MIN);
    assert!(matches!(
        adapter.enroll(&claim),
        Err(BootstrapError::Registry(_))
    ));
    assert!(matches!(
        Compatibility::select(RuntimePath::MiniHorizon, v1::VERSION, adapter),
        Err(RuntimeUnavailable::MiniHorizonUnqualified)
    ));
    assert!(matches!(
        runtime.client(&subtle, &signature),
        Err(BootstrapError::Denied)
    ));
    let client = runtime.client(&manifest, &signature).unwrap();
    let requirement = &manifest.requirements[0];
    assert!(client
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .is_err());
}

struct LabSnapshotClaim {
    device: DeviceScope,
    offset: usize,
    length: NonZeroUsize,
    preview: bool,
    expected_file_identity: Option<[u8; 32]>,
    idempotency: NonZeroU64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct LabMemberGrant {
    member: NonZeroU64,
    revision: NonZeroU64,
    device: DeviceScope,
}

struct LabSnapshotHandle {
    ticket: Ticket,
    owner: LabMemberGrant,
}

// Trusted fixture capture is supplied by the embedding, never by a caller's
// Workloads claim. Product code would first verify the signed connector reply.
#[derive(Clone, Copy)]
struct LabCapturedWindow {
    owner: LabMemberGrant,
    request: NonZeroU64,
    read: mini_horizon_v2::tasks::SnapshotRead,
    bytes: &'static [u8],
    verified_file_identity: Option<[u8; 32]>,
}

struct LabSnapshotWorkloads<'run, 'trust, 'app> {
    runtime: std::cell::RefCell<&'run mut LocalRuntime<'trust>>,
    manifest: &'app Manifest,
    selected: DeviceScope,
    member: NonZeroU64,
    capture: Option<LabCapturedWindow>,
    member_grant: &'app Cell<Option<LabMemberGrant>>,
    owners: &'app std::cell::RefCell<std::collections::BTreeMap<NonZeroU64, LabMemberGrant>>,
}

impl LabSnapshotWorkloads<'_, '_, '_> {
    fn exact_resource(&self, requested: DeviceScope) -> Result<ResourceScope, TaskError> {
        if requested != self.selected {
            return Err(TaskError::Binding(BindingError::Denied));
        }
        Ok(fixture_resource(requested))
    }

    // Lab stand-in for the existing Terminal member/grant boundary. A
    // real device or app match alone is never the owner of a result.
    fn current_member(&self, device: DeviceScope) -> Result<LabMemberGrant, TaskError> {
        self.member_grant
            .get()
            .filter(|grant| grant.member == self.member && grant.device == device)
            .ok_or(TaskError::Binding(BindingError::Denied))
    }

    fn result_scope(&self, handle: &LabSnapshotHandle) -> Result<ResourceScope, TaskError> {
        if self.current_member(handle.owner.device)? != handle.owner {
            return Err(TaskError::Binding(BindingError::Denied));
        }
        self.exact_resource(handle.owner.device)
    }

    fn read(&self, handle: &LabSnapshotHandle) -> Result<Option<std::sync::Arc<[u8]>>, TaskError> {
        let resource = self.result_scope(handle)?;
        self.runtime
            .borrow_mut()
            .client(self.manifest, b"app-one")
            .map_err(|e| TaskError::Binding(BindingError::Client(e)))?
            .read_snapshot_result(&resource, &handle.ticket)
    }
}

impl v1::Workloads for LabSnapshotWorkloads<'_, '_, '_> {
    type AuthorizedWorkload = LabSnapshotClaim;
    type Handle = LabSnapshotHandle;
    type Error = TaskError;

    fn start(&self, authorization: &LabSnapshotClaim) -> Result<LabSnapshotHandle, TaskError> {
        use mini_horizon_v2::local_runtime::{
            NativeCapturedExactSubmission, NativeCapturedWindowSubmission, NativeSnapshotSubmission,
        };
        use mini_horizon_v2::tasks::SnapshotRead;

        let resource = self.exact_resource(authorization.device)?;
        let owner = self.current_member(authorization.device)?;
        let mut owners = self.owners.borrow_mut();
        if owners
            .get(&authorization.idempotency)
            .is_some_and(|saved| *saved != owner)
        {
            return Err(TaskError::Binding(BindingError::Denied));
        }
        let mut runtime = self.runtime.borrow_mut();
        let requirement = &self.manifest.requirements[0];
        let operation = OperationId::new(if authorization.preview {
            "read-preview"
        } else {
            "read-slice"
        })
        .unwrap();
        let binding = runtime
            .client(self.manifest, b"app-one")
            .map_err(|e| TaskError::Binding(BindingError::Client(e)))?
            .bind_resource(
                BindRequest {
                    capability: &requirement.capability,
                    operation: &operation,
                },
                resource.clone(),
            )
            .map_err(TaskError::Binding)?;
        let read = SnapshotRead {
            offset: authorization.offset,
            length: authorization.length,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        let ticket = if let Some(capture) = self.capture {
            if capture.owner != owner
                || capture.request != authorization.idempotency
                || capture.read != read
            {
                return Err(TaskError::Binding(BindingError::Denied));
            }
            let window = NativeCapturedWindowSubmission {
                resource: &resource,
                binding,
                idempotency: authorization.idempotency,
                read,
                bytes: capture.bytes,
                deadline,
            };
            match (
                authorization.preview,
                authorization.expected_file_identity,
                capture.verified_file_identity,
            ) {
                (true, None, None) => {
                    runtime.submit_native_captured_preview(self.manifest, b"app-one", window)
                }
                (false, Some(expected), Some(verified)) => runtime.submit_native_captured_exact(
                    self.manifest,
                    b"app-one",
                    NativeCapturedExactSubmission {
                        window,
                        expected_file_identity: expected,
                        verified_file_identity: verified,
                    },
                ),
                _ => Err(TaskError::Binding(BindingError::Denied)),
            }
        } else {
            if authorization.expected_file_identity.is_some() {
                return Err(TaskError::Binding(BindingError::Denied));
            }
            let input = NativeSnapshotSubmission {
                resource: &resource,
                binding,
                idempotency: authorization.idempotency,
                read,
                snapshot: b"scope: HELLO!",
                deadline,
            };
            if authorization.preview {
                runtime.submit_native_snapshot_preview(self.manifest, b"app-one", input)
            } else {
                runtime.submit_native_snapshot(self.manifest, b"app-one", input)
            }
        }?;
        owners.entry(authorization.idempotency).or_insert(owner);
        Ok(LabSnapshotHandle { ticket, owner })
    }

    fn cancel(&self, handle: &LabSnapshotHandle) -> Result<(), TaskError> {
        let resource = self.result_scope(handle)?;
        self.runtime
            .borrow_mut()
            .client(self.manifest, b"app-one")
            .map_err(|e| TaskError::Binding(BindingError::Client(e)))?
            .cancel_for_resource(&resource, &handle.ticket)
    }
}

#[test]
fn terminal_contract_returns_exact_scoped_native_snapshot_bytes() {
    use arcum_infra::v1::Workloads;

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
    let host = NativeHost::new(
        HostCapacity {
            parallelism: Some(NonZeroUsize::MIN),
            memory_bytes: Some(1024),
            storage_bytes: None,
        },
        NonZeroUsize::MIN,
    );
    // Keep each terminal result available for its separately authorized readback.
    let mut runtime =
        LocalRuntime::with_native_host(&authority, &authority, host, NonZeroUsize::new(7).unwrap());
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let capability = CapabilityId::new("arcum.host.snapshot").unwrap();
    let operation = OperationId::new("read-slice").unwrap();
    let preview = OperationId::new("read-preview").unwrap();
    let supports = SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap();
    let mut manifest = manifest("fixture.one");
    manifest.requirements = vec![Requirement {
        capability: capability.clone(),
        versions: supports,
        required: true,
        operations: [operation.clone(), preview.clone()].into(),
    }];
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
        .register(
            &tenant,
            &provider,
            [operation.clone(), preview.clone()].into(),
        )
        .unwrap();
    bindings
        .observe(&tenant, &provider, NonZeroU64::MIN, true, true)
        .unwrap();
    bindings
        .transition(&tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
        .unwrap();
    bindings
        .require_resources(
            &tenant,
            &[
                BindRequest {
                    capability: &capability,
                    operation: &operation,
                },
                BindRequest {
                    capability: &capability,
                    operation: &preview,
                },
            ],
        )
        .unwrap();
    runtime.enroll_client(b"app-one", manifest.clone()).unwrap();

    let original_grant = LabMemberGrant {
        member: NonZeroU64::MIN,
        revision: NonZeroU64::MIN,
        device: current,
    };
    let member_grant = Cell::new(Some(original_grant));
    let owners = std::cell::RefCell::new(std::collections::BTreeMap::new());
    let exact_claim = LabSnapshotClaim {
        device: current,
        offset: 7,
        length: NonZeroUsize::new(5).unwrap(),
        preview: false,
        expected_file_identity: None,
        idempotency: NonZeroU64::MIN,
    };
    let handle = {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: None,
            member_grant: &member_grant,
            owners: &owners,
        };
        let wrong = DeviceScope {
            device: NonZeroU128::new(2).unwrap(),
            ..current
        };
        assert!(matches!(
            adapter.start(&LabSnapshotClaim {
                device: wrong,
                ..exact_claim
            }),
            Err(TaskError::Binding(BindingError::Denied))
        ));
        let exact = adapter.start(&exact_claim).unwrap();
        assert_eq!(adapter.read(&exact), Ok(None));
        exact
    };
    let resource = fixture_resource(current);
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, b"app-one", &resource, &handle.ticket)
        .unwrap()
    else {
        panic!("native snapshot did not start");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, b"app-one", &resource, &attempt),
        Ok(TaskState::Completed)
    );
    let adapter = LabSnapshotWorkloads {
        runtime: std::cell::RefCell::new(&mut runtime),
        manifest: &manifest,
        selected: current,
        member: original_grant.member,
        capture: None,
        member_grant: &member_grant,
        owners: &owners,
    };
    assert_eq!(adapter.read(&handle).unwrap().unwrap().as_ref(), b"HELLO");
    drop(adapter);
    for (offset, request_id, expected) in [(7, 2, b"HELLO!".as_slice()), (13, 3, b"".as_slice())] {
        let preview = {
            let adapter = LabSnapshotWorkloads {
                runtime: std::cell::RefCell::new(&mut runtime),
                manifest: &manifest,
                selected: current,
                member: original_grant.member,
                capture: None,
                member_grant: &member_grant,
                owners: &owners,
            };
            adapter
                .start(&LabSnapshotClaim {
                    device: current,
                    offset,
                    length: NonZeroUsize::new(32_768).unwrap(),
                    preview: true,
                    expected_file_identity: None,
                    idempotency: NonZeroU64::new(request_id).unwrap(),
                })
                .unwrap()
        };
        let Start::Started(attempt) = runtime
            .start_native_for_resource(&manifest, b"app-one", &resource, &preview.ticket)
            .unwrap()
        else {
            panic!("the preview did not start");
        };
        assert_eq!(
            runtime.finish_native_for_resource(&manifest, b"app-one", &resource, &attempt),
            Ok(TaskState::Completed)
        );
        let output = runtime
            .client(&manifest, b"app-one")
            .unwrap()
            .read_snapshot_output(&resource, &preview.ticket)
            .unwrap()
            .unwrap();
        assert_eq!(output.bytes.as_ref(), expected);
        assert_eq!(output.receipt.requested_length, 32_768);
        assert!(output.receipt.end_of_snapshot);
    }
    let read = mini_horizon_v2::tasks::SnapshotRead {
        offset: 4096,
        length: NonZeroUsize::new(32_768).unwrap(),
    };
    let capture = LabCapturedWindow {
        owner: original_grant,
        request: NonZeroU64::new(6).unwrap(),
        read,
        bytes: b"bounded device bytes",
        verified_file_identity: None,
    };
    let from_device = {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: Some(capture),
            member_grant: &member_grant,
            owners: &owners,
        };
        let claim = LabSnapshotClaim {
            device: current,
            offset: read.offset,
            length: read.length,
            preview: true,
            expected_file_identity: None,
            idempotency: capture.request,
        };
        assert!(matches!(
            adapter.start(&LabSnapshotClaim {
                offset: 4097,
                ..claim
            }),
            Err(TaskError::Binding(BindingError::Denied))
        ));
        adapter.start(&claim).unwrap()
    };
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, b"app-one", &resource, &from_device.ticket)
        .unwrap()
    else {
        panic!("the captured window should enter the exact native task");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, b"app-one", &resource, &attempt),
        Ok(TaskState::Completed)
    );
    let details = runtime
        .client(&manifest, b"app-one")
        .unwrap()
        .read_snapshot_output(&resource, &from_device.ticket)
        .unwrap()
        .unwrap();
    assert_eq!(details.receipt.offset, 4096);
    assert_eq!(
        details.receipt.mode,
        mini_horizon_v2::tasks::SnapshotReadMode::CapturedPreview
    );
    assert!(!details.receipt.end_of_snapshot);
    {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: Some(capture),
            member_grant: &member_grant,
            owners: &owners,
        };
        assert_eq!(
            adapter.read(&from_device).unwrap().unwrap().as_ref(),
            capture.bytes
        );
    }
    let pin = [81; 32];
    let exact_capture = LabCapturedWindow {
        owner: original_grant,
        request: NonZeroU64::new(7).unwrap(),
        read: mini_horizon_v2::tasks::SnapshotRead {
            offset: 4096,
            length: NonZeroUsize::new(4).unwrap(),
        },
        bytes: b"WXYZ",
        verified_file_identity: Some(pin),
    };
    let pinned = {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: Some(exact_capture),
            member_grant: &member_grant,
            owners: &owners,
        };
        let request = LabSnapshotClaim {
            device: current,
            offset: exact_capture.read.offset,
            length: exact_capture.read.length,
            preview: false,
            expected_file_identity: Some(pin),
            idempotency: exact_capture.request,
        };
        assert!(matches!(
            adapter.start(&LabSnapshotClaim {
                expected_file_identity: Some([82; 32]),
                ..request
            }),
            Err(TaskError::Unsupported)
        ));
        adapter.start(&request).unwrap()
    };
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, b"app-one", &resource, &pinned.ticket)
        .unwrap()
    else {
        panic!("an exact verified window must enter native custody");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, b"app-one", &resource, &attempt),
        Ok(TaskState::Completed)
    );
    let pinned_details = runtime
        .client(&manifest, b"app-one")
        .unwrap()
        .read_snapshot_output(&resource, &pinned.ticket)
        .unwrap()
        .unwrap();
    assert_eq!(
        pinned_details.receipt.mode,
        mini_horizon_v2::tasks::SnapshotReadMode::CapturedExact { file_identity: pin }
    );
    assert_eq!(pinned_details.bytes.as_ref(), exact_capture.bytes);
    let cancelled = {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: None,
            member_grant: &member_grant,
            owners: &owners,
        };
        adapter
            .start(&LabSnapshotClaim {
                idempotency: NonZeroU64::new(4).unwrap(),
                ..exact_claim
            })
            .unwrap()
    };
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, b"app-one", &resource, &cancelled.ticket)
        .unwrap()
    else {
        panic!("the lab cancellation must fence a running attempt");
    };
    {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: None,
            member_grant: &member_grant,
            owners: &owners,
        };
        authority.verifier.enabled.set(false);
        assert_eq!(
            adapter.cancel(&cancelled),
            Err(TaskError::Binding(BindingError::Denied))
        );
        authority.verifier.enabled.set(true);
        adapter.cancel(&cancelled).unwrap();
        assert_eq!(adapter.read(&cancelled), Ok(None));
    }
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, b"app-one", &resource, &attempt),
        Err(TaskError::StaleAttempt)
    );
    {
        let adapter = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: None,
            member_grant: &member_grant,
            owners: &owners,
        };
        authority.verifier.enabled.set(false);
        assert_eq!(
            adapter.read(&handle),
            Err(TaskError::Binding(BindingError::Denied))
        );
        authority.verifier.enabled.set(true);
    }
    // The exact same V2 app, fixture credentials, device and native binding
    // do not let a second authenticated Terminal member reuse the first handle.
    let second_member = NonZeroU64::new(2).unwrap();
    {
        let neighbor = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: second_member,
            capture: None,
            member_grant: &member_grant,
            owners: &owners,
        };
        assert_eq!(
            neighbor.read(&handle),
            Err(TaskError::Binding(BindingError::Denied))
        );
        assert!(matches!(
            neighbor.start(&exact_claim),
            Err(TaskError::Binding(BindingError::Denied))
        ));
        member_grant.set(Some(LabMemberGrant {
            member: second_member,
            ..original_grant
        }));
        assert_eq!(
            neighbor.read(&handle),
            Err(TaskError::Binding(BindingError::Denied))
        );
        // A different, now granted member still cannot recover the old
        // app-scoped native ticket by reusing the first member's key.
        assert!(matches!(
            neighbor.start(&exact_claim),
            Err(TaskError::Binding(BindingError::Denied))
        ));
        assert_eq!(
            neighbor.cancel(&handle),
            Err(TaskError::Binding(BindingError::Denied))
        );
    }
    let new_handle = {
        let owner = LabSnapshotWorkloads {
            runtime: std::cell::RefCell::new(&mut runtime),
            manifest: &manifest,
            selected: current,
            member: original_grant.member,
            capture: None,
            member_grant: &member_grant,
            owners: &owners,
        };
        member_grant.set(None);
        assert_eq!(
            owner.read(&handle),
            Err(TaskError::Binding(BindingError::Denied))
        );
        member_grant.set(Some(LabMemberGrant {
            revision: NonZeroU64::new(3).unwrap(),
            ..original_grant
        }));
        assert_eq!(
            owner.read(&handle),
            Err(TaskError::Binding(BindingError::Denied))
        );
        assert!(matches!(
            owner.start(&exact_claim),
            Err(TaskError::Binding(BindingError::Denied))
        ));
        owner
            .start(&LabSnapshotClaim {
                idempotency: NonZeroU64::new(5).unwrap(),
                ..exact_claim
            })
            .unwrap()
    };
    runtime
        .retire_client(&manifest, b"app-one", NonZeroU64::MIN)
        .unwrap();
    let adapter = LabSnapshotWorkloads {
        runtime: std::cell::RefCell::new(&mut runtime),
        manifest: &manifest,
        selected: current,
        member: original_grant.member,
        capture: None,
        member_grant: &member_grant,
        owners: &owners,
    };
    assert!(matches!(
        adapter.read(&new_handle),
        Err(TaskError::Binding(BindingError::Client(_)))
    ));
    assert!(matches!(
        Compatibility::select(RuntimePath::MiniHorizon, v1::VERSION, adapter),
        Err(RuntimeUnavailable::MiniHorizonUnqualified)
    ));
}
