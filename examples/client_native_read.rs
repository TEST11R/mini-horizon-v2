//! In-memory read-only lab. These fixture authorities are not deployable.
use mini_horizon_v2::{
    bindings::{
        BindRequest, BindingError, OperationAuthority, ProviderState, ResourceScope, Scope,
    },
    bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp},
    contracts::{
        AppResourceId, CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
        ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
    },
    local_runtime::{LocalRuntime, NativeSnapshotSubmission},
    native_host::{HostCapacity, NativeHost},
    tasks::{SnapshotRead, Start, TaskError, TaskState},
};
use std::{
    cell::Cell,
    num::{NonZeroU32, NonZeroU64, NonZeroUsize},
    time::{Duration, Instant},
};

const LAB_PROOF: &[u8] = b"in-process example only";

struct LabAuthority {
    app: VerifiedApp,
    resource: ResourceScope,
    grants_live: Cell<bool>,
}

impl AppVerifier for LabAuthority {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        if evidence == LAB_PROOF
            && manifest.client.id == self.app.client
            && manifest.client.publisher == self.app.publisher
        {
            Ok(self.app.clone())
        } else {
            Err(BootstrapError::Denied)
        }
    }
}

impl OperationAuthority for LabAuthority {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }

    fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if self.grants_live.get()
            && scope.tenant == self.app.tenant
            && scope.client == self.app.client
            && scope.capability.as_str() == "arcum.host.snapshot"
            && scope.operation.as_str() == "read-slice"
            && scope.provider.as_str() == "arcum.host.native"
            && scope.resource.as_ref() == Some(&self.resource)
        {
            Ok(NonZeroU64::MIN)
        } else {
            Err(BindingError::Denied)
        }
    }
}

fn main() {
    let authority = LabAuthority {
        app: VerifiedApp {
            tenant: TenantId::new("quickstart.tenant").unwrap(),
            client: ClientId::new("quickstart.reader").unwrap(),
            publisher: PublisherId::new("quickstart.publisher").unwrap(),
        },
        resource: ResourceScope {
            id: AppResourceId::new("quickstart.snapshot").unwrap(),
            generation: NonZeroU64::MIN,
        },
        grants_live: Cell::new(true),
    };
    let cap = CapabilityId::new("arcum.host.snapshot").unwrap();
    let op = OperationId::new("read-slice").unwrap();
    let version = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let supports = SupportedVersions::new(version.major, 0, 0).unwrap();
    let manifest = Manifest {
        client: ClientDescriptor {
            id: authority.app.client.clone(),
            publisher: authority.app.publisher.clone(),
            manifest_version: version,
        },
        requirements: vec![Requirement {
            capability: cap.clone(),
            versions: supports,
            required: true,
            operations: [op.clone()].into(),
        }],
    };
    let host = NativeHost::new(
        HostCapacity {
            parallelism: Some(NonZeroUsize::MIN),
            memory_bytes: Some(1_024),
            storage_bytes: None,
        },
        NonZeroUsize::MIN,
    );
    let mut runtime =
        LocalRuntime::with_native_host(&authority, &authority, host, NonZeroUsize::MIN);

    // Trusted embedding configuration; not accessible from LocalClient.
    let tenant = &authority.app.tenant;
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let request = || BindRequest {
        capability: &cap,
        operation: &op,
    };
    let (catalogue, bindings) = runtime.configure();
    catalogue
        .register_capability(
            tenant,
            CapabilityDescriptor {
                id: cap.clone(),
                contract_version: version,
                dependencies: Default::default(),
            },
        )
        .unwrap();
    catalogue
        .register_provider(
            tenant,
            ProviderDescriptor {
                id: provider.clone(),
                implementation_version: version,
                capability: cap.clone(),
                supports,
            },
        )
        .unwrap();
    bindings
        .register(tenant, &provider, [op.clone()].into())
        .unwrap();
    bindings.require_resource(tenant, &cap, &op).unwrap();
    bindings
        .observe(tenant, &provider, NonZeroU64::MIN, true, true)
        .unwrap();
    bindings
        .transition(tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
        .unwrap();

    // Local lab registration only. This does not issue an OAuth credential.
    let registration = runtime.enroll_client(LAB_PROOF, manifest.clone()).unwrap();
    let resource = &authority.resource;
    let binding = runtime
        .client_for_pinned_deployment(&manifest, LAB_PROOF, &registration)
        .unwrap()
        .bind_resource(request(), resource.clone())
        .unwrap();

    // The trusted driver already has the bytes. No app path is opened.
    let ticket = runtime
        .submit_native_snapshot(
            &manifest,
            LAB_PROOF,
            NativeSnapshotSubmission {
                resource,
                binding,
                idempotency: NonZeroU64::MIN,
                read: SnapshotRead {
                    offset: 7,
                    length: NonZeroUsize::new(6).unwrap(),
                },
                snapshot: b"header-abcdef-tail",
                deadline: Instant::now() + Duration::from_secs(10),
            },
        )
        .unwrap();
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, LAB_PROOF, resource, &ticket)
        .unwrap()
    else {
        panic!("expected the new native task to start");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, LAB_PROOF, resource, &attempt),
        Ok(TaskState::Completed)
    );

    let mut client = runtime
        .client_for_pinned_deployment(&manifest, LAB_PROOF, &registration)
        .unwrap();
    let output = client
        .read_snapshot_output(resource, &ticket)
        .unwrap()
        .unwrap();
    assert_eq!(output.bytes.as_ref(), b"abcdef");
    assert_eq!(output.receipt.resource, *resource);
    let neighbor = ResourceScope {
        id: AppResourceId::new("quickstart.neighbor").unwrap(),
        generation: resource.generation,
    };
    assert_eq!(
        client.read_snapshot_result(&neighbor, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    authority.grants_live.set(false);
    assert_eq!(
        client.read_snapshot_result(resource, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    println!("Read six lab bytes; wrong scope and revoked grant both denied.");
}

#[cfg(test)]
mod tests {
    #[test]
    fn example_reads_only_under_current_exact_resource_authority() {
        super::main();
    }
}
