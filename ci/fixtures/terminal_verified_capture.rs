use arcum_domain::common_authority::{
    prepare_authority, AuthorityInput, Caller, Connection, Connector, ExecutionPolicy, Grant,
    Issuer, OperatingPolicy, Subject, Target, Tool,
};
use arcum_domain::enrollment::{
    claim, signing_bytes, Ceiling, Claim, ClaimOutcome, Generation, Ticket, TicketState,
};
use arcum_domain::execution_authority::{
    verify_exact_lease, Capability, CurrentAuthority, Lease, Mode,
};
use arcum_domain::inventory::{InventoryResource, ResourceType};
use arcum_domain::organization::Organization;
use arcum_domain::read_wire::{receive_reply, send_reply, Receipt, ResultState, SignedReply};
use arcum_domain::ship::{ShipMembership, ShipMemberships, ShipRole};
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
    LocalRuntime, NativeCapturedExactSubmission, NativeCapturedWindowSubmission,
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

// Model only the enrollment decision. No durable spend transaction is performed.
fn candidate_enrollment(
    device: &SigningKey,
    current: Option<&Generation>,
    ship: Uuid,
    resource: Uuid,
    connector: Uuid,
    n: u128,
) -> Generation {
    let id = |v| Uuid::from_u128(v);
    let test_secret = [72; 32];
    let public_key = device.verifying_key().to_bytes();
    let ceiling = Ceiling {
        read_only: true,
        capabilities: vec![Capability::FilesRead],
    };
    let ticket = Ticket {
        id: id(n),
        ship,
        resource,
        token_hash: arcum_domain::token_hash(&test_secret),
        device_public_key: public_key,
        resource_revision: 5,
        expires: 145,
        policy_revision: 4,
        revision: 1,
        expected_generation: current.map(|g| g.generation),
        ceiling: ceiling.clone(),
        state: TicketState::Open,
    };
    let request = Claim {
        request: id(n + 1),
        generation_id: id(n + 2),
        connector,
        public_key,
        ceiling,
    };
    let signed = device.sign(&signing_bytes(&ticket, &request)).to_bytes();
    let incorrectly_signed = SigningKey::from_bytes(&[100; 32])
        .sign(&signing_bytes(&ticket, &request))
        .to_bytes();
    assert!(claim(
        &ticket,
        current,
        4,
        &test_secret,
        &request,
        &incorrectly_signed,
        98
    )
    .is_err());
    let ClaimOutcome::Commit {
        active,
        retired,
        spent_ticket,
        ..
    } = claim(&ticket, current, 4, &test_secret, &request, &signed, 98).unwrap()
    else {
        panic!("expected the product enrollment decision to propose a commit");
    };
    assert!(matches!(spent_ticket.state, TicketState::Spent(_)));
    assert_eq!(
        retired.as_ref().map(|g| (g.public_key, g.active)),
        current.map(|g| (g.public_key, false))
    );
    assert_eq!(active.public_key, public_key);
    active
}

fn signed_result_enters_native_custody(file_identity: Option<[u8; 32]>, output: &[u8]) {
    let id = |n| Uuid::from_u128(n);
    let issuer = SigningKey::from_bytes(&[61; 32]);
    let device = SigningKey::from_bytes(&[62; 32]);
    let operation = ReadRequest::FileRead {
        path: "fixture-only.txt".into(),
        offset: 4096,
        length: 4,
        expected_identity: file_identity,
    };
    let ship = id(1);
    let resource_type = ResourceType {
        id: "fixture-device".into(),
        version: 1,
    };
    let resource = InventoryResource {
        id: id(5),
        ship_id: ship,
        resource_type: resource_type.clone(),
        name: "Fixture only".into(),
        revision: 5,
    };
    let member = |user_id, membership, role, active| ShipMembership {
        id: membership,
        user_id,
        ship_id: ship,
        role,
        active,
        revision: 2,
    };
    let membership_snapshot = |active| {
        ShipMemberships::validate(
            ship,
            4,
            vec![
                member(id(2), id(3), ShipRole::Pilot, active),
                member(id(14), id(15), ShipRole::Pilot, true),
                member(id(16), id(17), ShipRole::Master, true),
            ],
        )
        .unwrap()
    };
    let members = membership_snapshot(true);
    let actor = members.select(id(2)).unwrap();
    let other = members.select(id(14)).unwrap();
    let org = Organization::from_snapshot(
        ship,
        1,
        4,
        std::slice::from_ref(&resource),
        vec![],
        vec![],
        vec![],
    )
    .unwrap();
    let grant = Grant {
        id: id(4),
        ship,
        subject: Subject::Member(id(3)),
        subject_revision: 2,
        target: Target::Resource(resource.id),
        capability: Capability::FilesRead,
        revision: 3,
        policy_revision: 4,
        expires: 160,
        active: true,
    };
    let policy = OperatingPolicy {
        ship,
        mode: Mode::Ready,
        revision: 4,
        changed_by: id(16),
        changed_at: 90,
        reason: id(18),
    };
    let execution = ExecutionPolicy {
        ship,
        resource: resource.id,
        capability: Capability::FilesRead,
        revision: 1,
        policy_revision: 4,
        max_lease_seconds: 30,
        concurrency_limit: 1,
        maintenance_allowed: false,
        active: true,
    };
    let tool = Tool {
        id: id(8),
        resource_type,
        version: 8,
        adapter: id(9),
        adapter_version: 9,
        capability: Capability::FilesRead,
        active: true,
    };
    let enrolled = candidate_enrollment(&device, None, ship, resource.id, id(6), 30);
    let connector = Connector {
        id: enrolled.connector,
        ship: enrolled.ship,
        resource: enrolled.resource,
        generation: enrolled.generation,
        read_only: enrolled.ceiling.read_only,
        capabilities: enrolled.ceiling.capabilities.clone(),
        active: enrolled.active,
        valid_until: 160,
    };
    let connection = Connection {
        id: id(19),
        ship,
        resource: resource.id,
        connector: connector.id,
        generation: enrolled.generation,
        host_identity: [71; 32],
        observed_host_identity: [71; 32],
        allocation: None,
        revision: 1,
        active: true,
    };
    let issuer_record = Issuer {
        id: id(7),
        ship,
        generation: 7,
        public_key: issuer.verifying_key().to_bytes(),
        expires: 160,
        active: true,
    };
    let parameters = operation.canonical_bytes().unwrap();
    let resolve = |members, ctx, grants, connector, connection, now| {
        prepare_authority(AuthorityInput {
            members,
            org: &org,
            caller: Caller::Member(ctx),
            resource: &resource,
            rented: false,
            resource_active: true,
            grants,
            grant_id: id(4),
            operating: &policy,
            execution: &execution,
            tool: &tool,
            connector,
            connection,
            issuer: &issuer_record,
            canonical_parameters: &parameters,
            job: id(10),
            now,
            active_jobs: 0,
        })
    };
    let current = resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        100,
    )
    .unwrap();
    let binding = current.binding.clone();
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
            &enrolled.public_key,
            now,
        )
    };
    let mut changed = dispatch.clone();
    changed.request = id(13);
    assert!(verify(&changed, &decoded, &current, 105).is_none());
    assert!(resolve(
        &members,
        &other,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        105
    )
    .is_err());
    let withdrawn = membership_snapshot(false);
    assert!(resolve(
        &withdrawn,
        &actor,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        105
    )
    .is_err());
    let mut revoked = grant.clone();
    revoked.active = false;
    assert!(resolve(
        &members,
        &actor,
        std::slice::from_ref(&revoked),
        &connector,
        &connection,
        105
    )
    .is_err());
    let replacement_key = SigningKey::from_bytes(&[70; 32]);
    let replacement = candidate_enrollment(
        &replacement_key,
        Some(&enrolled),
        ship,
        resource.id,
        connector.id,
        40,
    );
    assert_ne!(replacement.public_key, enrolled.public_key);
    let mut rotated = connector.clone();
    rotated.generation = replacement.generation;
    assert!(resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &rotated,
        &connection,
        105
    )
    .is_err());
    let mut current_connection = connection.clone();
    current_connection.generation = rotated.generation;
    let current_other_device = resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &rotated,
        &current_connection,
        105,
    )
    .unwrap();
    assert!(decoded
        .verify(&dispatch, &replacement.public_key, 105)
        .is_err());
    assert!(verify(&dispatch, &decoded, &current_other_device, 105).is_none());
    let still_current = resolve(
        &members,
        &actor,
        std::slice::from_ref(&grant),
        &connector,
        &connection,
        105,
    )
    .unwrap();
    assert!(verify(&dispatch, &decoded, &current, 130).is_none());
    let mut tampered = decoded.clone();
    if let Some(first) = tampered.output.first_mut() {
        *first ^= 1;
    } else {
        tampered.output.push(b'X');
    }
    assert!(verify(&dispatch, &tampered, &current, 105).is_none());
    let (read, verified_pin, bytes) = verify(&dispatch, &decoded, &still_current, 105).unwrap();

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
