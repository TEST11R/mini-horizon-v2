use arcum_domain::execution_authority::{
    operation_digest, verify_exact_lease, Actor, Binding, Capability, CurrentAuthority, Lease, Mode,
};
use arcum_domain::read_wire::{receive_reply, send_reply, Receipt, ResultState, SignedReply};
use arcum_domain::typed_read::{ReadDispatch, ReadRequest};
use ed25519_dalek::{Signer, SigningKey};
use mini_horizon_v2::bindings::{
    BindRequest, BindingError, OperationAuthority, ProviderState, ResourceScope, Scope,
};
use mini_horizon_v2::bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp};
use mini_horizon_v2::contracts::{
    AppResourceId, CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
    ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::local_runtime::{
    LocalRuntime, NativeCapturedExactSubmission, NativeCapturedPreviewSubmission,
    NativeCapturedWindowSubmission,
};
use mini_horizon_v2::native_host::{HostCapacity, NativeHost};
use mini_horizon_v2::tasks::{SnapshotRead, SnapshotReadMode, Start, TaskState};
use std::io::Cursor;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::time::{Duration, Instant};
use uuid::Uuid;

struct LabRuntimeAuthority {
    verified: VerifiedApp,
    resource: ResourceScope,
    manifest: Manifest,
    operation: &'static str,
}

impl AppVerifier for LabRuntimeAuthority {
    fn verify(&self, evidence: &[u8], manifest: &Manifest) -> Result<VerifiedApp, BootstrapError> {
        if evidence == b"stage-only test identity" && manifest == &self.manifest {
            Ok(self.verified.clone())
        } else {
            Err(BootstrapError::Denied)
        }
    }
}
impl OperationAuthority for LabRuntimeAuthority {
    fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
        Err(BindingError::Denied)
    }
    fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
        if scope.client == self.verified.client
            && scope.tenant == self.verified.tenant
            && scope.operation.as_str() == self.operation
            && scope.resource.as_ref() == Some(&self.resource)
        {
            Ok(NonZeroU64::MIN)
        } else {
            Err(BindingError::Denied)
        }
    }
}

// No listener or connector process. A real caller must come from a verified
// product session, load the latest authority independently, and know the
// pre-enrolled device key. Test keys below are disposable fixtures.
fn verified_window<'a>(
    dispatch: &ReadDispatch,
    lease_signature: &[u8; 64],
    dispatch_signature: &[u8; 64],
    reply: &'a SignedReply,
    current: &CurrentAuthority,
    device_key: &[u8; 32],
    now: u64,
) -> Option<(SnapshotRead, Option<[u8; 32]>, &'a [u8])> {
    verify_exact_lease(&dispatch.lease, lease_signature, current, now).ok()?;
    arcum_domain::verify_execution_outcome(
        &current.issuer_public_key,
        &dispatch.signing_bytes().ok()?,
        dispatch_signature,
    )
    .ok()?;
    reply.verify(dispatch, device_key, now).ok()?;
    if reply.receipt.state != ResultState::Succeeded {
        return None;
    }
    let ReadRequest::FileRead {
        offset,
        length,
        expected_identity,
        ..
    } = dispatch.operation
    else {
        return None;
    };
    Some((
        SnapshotRead {
            offset: usize::try_from(offset).ok()?,
            length: NonZeroUsize::new(usize::try_from(length).ok()?)?,
        },
        expected_identity,
        &reply.output,
    ))
}

#[test]
fn terminal_signed_exact_reply_enters_native_custody_only_for_its_current_dispatch() {
    signed_result_enters_native_custody(Some([73; 32]), b"WXYZ");
}

#[test]
fn terminal_signed_short_and_empty_replies_are_previews_without_eof_claim() {
    signed_result_enters_native_custody(None, b"XY");
    signed_result_enters_native_custody(None, b"");
}

fn signed_result_enters_native_custody(file_identity: Option<[u8; 32]>, output: &[u8]) {
    let id = |n| Uuid::from_u128(n);
    let issuer = SigningKey::from_bytes(&[61; 32]);
    let device = SigningKey::from_bytes(&[62; 32]);
    let device_key = device.verifying_key().to_bytes();
    let operation = ReadRequest::FileRead {
        path: "fixture-only.txt".into(),
        offset: 4096,
        length: 4,
        expected_identity: file_identity,
    };
    let binding = Binding {
        ship: id(1),
        actor_kind: Actor::Member,
        actor: id(2),
        membership_or_delegation: id(3),
        authority_revision: 2,
        grant: id(4),
        grant_revision: 3,
        policy_revision: 4,
        resource: id(5),
        resource_revision: 5,
        connector: id(6),
        connector_generation: 6,
        issuer: id(7),
        issuer_generation: 7,
        tool: id(8),
        tool_version: 8,
        adapter: id(9),
        adapter_version: 9,
        capability: Capability::FilesRead,
        operation_digest: operation_digest(&operation.canonical_bytes().unwrap()),
        job: id(10),
    };
    let current = CurrentAuthority {
        binding: binding.clone(),
        issuer_public_key: issuer.verifying_key().to_bytes(),
        active: true,
        mode: Mode::Ready,
        read_only: true,
        maintenance_allowed: false,
        valid_until: 160,
        max_lease_seconds: 30,
    };
    let dispatch = ReadDispatch {
        lease: Lease {
            binding,
            nonce: id(11),
            issued_at: 100,
            expires_at: 130,
        },
        operation,
        request: id(12),
        job_revision: 2,
        claimed_at: 102,
    };
    let lease_signature = issuer.sign(&dispatch.lease.signing_bytes()).to_bytes();
    let dispatch_signature = issuer.sign(&dispatch.signing_bytes().unwrap()).to_bytes();
    assert!(Receipt::new(&dispatch, ResultState::Succeeded, b"oversized", 104).is_err());
    if file_identity.is_some() {
        assert!(Receipt::new(&dispatch, ResultState::Succeeded, b"XYZ", 104).is_err());
    }
    let receipt = Receipt::new(&dispatch, ResultState::Succeeded, output, 104).unwrap();
    let reply = SignedReply {
        output: output.to_vec(),
        receipt_signature: device.sign(&receipt.signing_bytes()).to_bytes().to_vec(),
        outcome_signature: device
            .sign(&receipt.outcome_signing_bytes())
            .to_bytes()
            .to_vec(),
        receipt,
    };
    let mut memory = Vec::new();
    send_reply(&mut memory, &reply).unwrap();
    let decoded = receive_reply(&mut Cursor::new(memory)).unwrap();
    let verify = |d: &ReadDispatch, response, scope, now| {
        verified_window(
            d,
            &lease_signature,
            &dispatch_signature,
            response,
            scope,
            &device_key,
            now,
        )
    };
    let mut changed = dispatch.clone();
    changed.request = id(13);
    assert!(verify(&changed, &decoded, &current, 105).is_none());
    let mut changed_actor = current.clone();
    changed_actor.binding.actor = id(14);
    assert!(verify(&dispatch, &decoded, &changed_actor, 105).is_none());
    let mut revoked = current.clone();
    revoked.active = false;
    assert!(verify(&dispatch, &decoded, &revoked, 105).is_none());
    assert!(verify(&dispatch, &decoded, &current, 130).is_none());
    let mut tampered = decoded.clone();
    if let Some(first) = tampered.output.first_mut() {
        *first ^= 1;
    } else {
        tampered.output.push(b'X');
    }
    assert!(verify(&dispatch, &tampered, &current, 105).is_none());
    let (read, verified_pin, bytes) = verify(&dispatch, &decoded, &current, 105).unwrap();

    let tenant = TenantId::new("fixture.tenant").unwrap();
    let app = ClientId::new("fixture.terminal").unwrap();
    let publisher = PublisherId::new("fixture.publisher").unwrap();
    let capability = CapabilityId::new("arcum.host.snapshot").unwrap();
    let read_operation = if file_identity.is_some() {
        "read-slice"
    } else {
        "read-preview"
    };
    let operation = OperationId::new(read_operation).unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let version = Version {
        major: NonZeroU32::MIN,
        minor: 0,
        patch: 0,
    };
    let versions = SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap();
    let manifest = Manifest {
        client: ClientDescriptor {
            id: app.clone(),
            publisher: publisher.clone(),
            manifest_version: version,
        },
        requirements: vec![Requirement {
            capability: capability.clone(),
            versions,
            required: true,
            operations: [operation.clone()].into(),
        }],
    };
    let resource = ResourceScope {
        id: AppResourceId::new(&format!(
            "fixture.device-{}",
            current.binding.connector.simple()
        ))
        .unwrap(),
        generation: NonZeroU64::new(current.binding.connector_generation).unwrap(),
    };
    let authority = LabRuntimeAuthority {
        verified: VerifiedApp {
            tenant: tenant.clone(),
            client: app,
            publisher,
        },
        resource: resource.clone(),
        manifest: manifest.clone(),
        operation: read_operation,
    };
    let mut runtime = LocalRuntime::with_native_host(
        &authority,
        &authority,
        NativeHost::new(
            HostCapacity {
                parallelism: Some(NonZeroUsize::MIN),
                memory_bytes: Some(1024),
                storage_bytes: None,
            },
            NonZeroUsize::MIN,
        ),
        NonZeroUsize::MIN,
    );
    let (catalogue, bindings) = runtime.configure();
    catalogue
        .register_capability(
            &tenant,
            CapabilityDescriptor {
                id: capability.clone(),
                contract_version: version,
                dependencies: Default::default(),
            },
        )
        .unwrap();
    catalogue
        .register_provider(
            &tenant,
            ProviderDescriptor {
                id: provider.clone(),
                implementation_version: version,
                capability: capability.clone(),
                supports: versions,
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
    let request = BindRequest {
        capability: &capability,
        operation: &operation,
    };
    bindings
        .require_resources(
            &tenant,
            &[BindRequest {
                capability: &capability,
                operation: &operation,
            }],
        )
        .unwrap();
    let evidence = b"stage-only test identity";
    runtime.register_client(evidence, manifest.clone()).unwrap();
    let binding = runtime
        .client(&manifest, evidence)
        .unwrap()
        .bind_resource(request, resource.clone())
        .unwrap();
    let window = NativeCapturedWindowSubmission {
        resource: &resource,
        binding,
        idempotency: NonZeroU64::MIN,
        read,
        bytes,
        deadline: Instant::now() + Duration::from_secs(5),
    };
    let (ticket, expected_mode) = match (file_identity, verified_pin) {
        (Some(expected_file_identity), Some(verified_file_identity)) => (
            runtime
                .submit_native_captured_exact(
                    &manifest,
                    evidence,
                    NativeCapturedExactSubmission {
                        window,
                        expected_file_identity,
                        verified_file_identity,
                    },
                )
                .unwrap(),
            SnapshotReadMode::CapturedExact {
                file_identity: expected_file_identity,
            },
        ),
        (None, None) => (
            runtime
                .submit_native_captured_preview(&manifest, evidence, window)
                .unwrap(),
            SnapshotReadMode::CapturedPreview,
        ),
        _ => panic!("capture class must match the signed request"),
    };
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&manifest, evidence, &resource, &ticket)
        .unwrap()
    else {
        panic!("the preverified capture must enter native custody");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&manifest, evidence, &resource, &attempt),
        Ok(TaskState::Completed)
    );
    let result = runtime
        .client(&manifest, evidence)
        .unwrap()
        .read_snapshot_output(&resource, &ticket)
        .unwrap()
        .unwrap();
    assert_eq!(result.bytes.as_ref(), output);
    assert_eq!(result.receipt.mode, expected_mode);
    assert_eq!(result.receipt.offset, 4096);
    assert_eq!(result.receipt.requested_length, 4);
    assert_eq!(result.receipt.length, output.len());
    assert!(!result.receipt.end_of_snapshot);
}
