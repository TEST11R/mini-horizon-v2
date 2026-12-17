use mini_horizon_v2::bindings::{
    BindRequest, BindingError, OperationAuthority, ProviderState, Scope,
};
use mini_horizon_v2::bootstrap::{AppVerifier, BootstrapError, Manifest, Requirement, VerifiedApp};
use mini_horizon_v2::contracts::{
    CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, OperationId,
    ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::local_runtime::{LocalRuntime, PrepareError};
use mini_horizon_v2::native_host::{HostCapacity, NativeHost};
use mini_horizon_v2::tasks::{
    CheckedAdd, NativeCleanup, Start, TaskError, TaskEvent, TaskProgress, TaskSnapshot, TaskState,
    Ticket,
};
use std::cell::Cell;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::time::{Duration, Instant};

struct FixtureAuthority {
    enabled: Cell<bool>,
    on_check: Cell<Option<(usize, Instant)>>,
    rotate_on: Cell<Option<usize>>,
    revision: Cell<NonZeroU64>,
}
impl FixtureAuthority {
    fn enabled() -> Self {
        Self {
            enabled: Cell::new(true),
            on_check: Cell::new(None),
            rotate_on: Cell::new(None),
            revision: Cell::new(NonZeroU64::MIN),
        }
    }
}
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
        if let Some((checks, deadline)) = self.on_check.get() {
            if checks == 1 {
                self.on_check.set(None);
                // This models an authorization reply that arrives at or
                // after a task's deadline, not an authority denial.
                while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait.saturating_add(Duration::from_millis(1)));
                }
            } else {
                self.on_check.set(Some((checks - 1, deadline)));
            }
        }
        if let Some(remaining) = self.rotate_on.get() {
            if remaining == 1 {
                self.rotate_on.set(None);
                self.revision.set(NonZeroU64::new(2).unwrap());
            } else {
                self.rotate_on.set(Some(remaining - 1));
            }
        }
        if self.enabled.get() && scope.operation.as_str() == "checked-add" {
            Ok(self.revision.get())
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

fn setup<T: AppVerifier + OperationAuthority>(auth: &T) -> (LocalRuntime<'_>, Manifest, Manifest) {
    let host = NativeHost::new(
        HostCapacity {
            parallelism: Some(NonZeroUsize::MIN),
            memory_bytes: None,
            storage_bytes: None,
        },
        NonZeroUsize::MIN,
    );
    setup_with_host(auth, host)
}

fn setup_with_host<T: AppVerifier + OperationAuthority>(
    auth: &T,
    host: NativeHost,
) -> (LocalRuntime<'_>, Manifest, Manifest) {
    let mut runtime =
        LocalRuntime::with_native_host(auth, auth, host, NonZeroUsize::new(8).unwrap());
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
    (runtime, one, two)
}

fn submit(
    runtime: &mut LocalRuntime<'_>,
    manifest: &Manifest,
    evidence: &[u8],
    key: u64,
    left: u64,
) -> Ticket {
    let requirement = &manifest.requirements[0];
    let mut client = runtime.client(manifest, evidence).unwrap();
    let binding = client
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .unwrap();
    client
        .submit(
            binding,
            NonZeroU64::new(key).unwrap(),
            CheckedAdd { left, right: 1 },
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap()
}

#[test]
fn ordinary_local_composition_serves_scoped_clients_without_a_remote_worker() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&auth);
    let requirement = &one.requirements[0];
    let operation = requirement.operations.first().unwrap();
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
    auth.enabled.set(false);
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &revoked),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(runtime.abandon_native(&revoked), Ok(()));
    assert_eq!(
        runtime.abandon_native(&revoked),
        Err(TaskError::StaleAttempt)
    );
    auth.enabled.set(true);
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

#[test]
fn retiring_a_client_drains_only_that_deployment_and_preserves_other_client_progress() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&auth);
    let active = submit(&mut runtime, &one, b"app-one", 1, 8);
    let queued = submit(&mut runtime, &one, b"app-one", 2, 5);
    let other = submit(&mut runtime, &two, b"app-two", 1, 7);
    let Start::Started(old_attempt) = runtime.start_native(&one, b"app-one", &active).unwrap()
    else {
        panic!("expected the first deployment to hold the native slot");
    };

    assert!(matches!(
        runtime.retire_client(&one, b"app-two", NonZeroU64::MIN),
        Err(BootstrapError::Denied)
    ));
    assert!(
        runtime
            .retire_client(&one, b"app-one", NonZeroU64::new(2).unwrap())
            .is_err()
    );
    assert!(matches!(
        runtime.start_native(&two, b"app-two", &other),
        Err(TaskError::Native(
            mini_horizon_v2::native_host::ReservationError::Saturated
        ))
    ));

    // Retirement uses authenticated lifecycle authority, even if the
    // operation grant was withdrawn while work was running.
    auth.enabled.set(false);
    let (receipt, retired) = runtime
        .retire_client_with_receipt(&one, b"app-one", NonZeroU64::MIN)
        .unwrap();
    assert_eq!(receipt.retired_revision, NonZeroU64::MIN);
    assert_eq!(receipt.fence_revision, retired.revision);
    assert_eq!(receipt.manifest_fingerprint, one.fingerprint().unwrap());
    assert_eq!(receipt.identity.client, one.client.id);
    assert_eq!(retired.revision.get(), 2);
    assert_eq!(
        retired.native_cleanup,
        NativeCleanup {
            cancelled: 2,
            pending: 0
        }
    );
    assert!(matches!(
        runtime.client(&one, b"app-one"),
        Err(BootstrapError::Denied)
    ));
    assert_eq!(
        runtime.abandon_native(&old_attempt),
        Err(TaskError::StaleAttempt)
    );

    auth.enabled.set(true);
    let Start::Started(other_attempt) = runtime.start_native(&two, b"app-two", &other).unwrap()
    else {
        panic!("retirement did not release the slot to the other deployment");
    };
    assert_eq!(
        runtime.finish_native(&two, b"app-two", &other_attempt),
        Ok(TaskState::Completed)
    );
    let mut other_client = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        other_client.snapshot(&other),
        Ok(TaskSnapshot {
            revision: 3,
            state: TaskState::Completed,
            result: Some(8),
        })
    );

    let next = runtime
        .replace_client(one.clone(), b"app-one", retired.revision)
        .unwrap();
    assert_eq!(next.revision.get(), 3);
    assert_eq!(next.native_cleanup, NativeCleanup::default());
    let fresh = submit(&mut runtime, &one, b"app-one", 1, 12);
    let mut client = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        client.snapshot(&fresh),
        Ok(TaskSnapshot {
            revision: 1,
            state: TaskState::Queued,
            result: None,
        })
    );
    for old in [&active, &queued] {
        assert_eq!(
            client.snapshot(old),
            Err(TaskError::Binding(BindingError::Stale))
        );
    }
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &old_attempt),
        Err(TaskError::Binding(BindingError::Stale))
    );
}

#[test]
fn replacing_a_live_deployment_does_not_inherit_its_receipts_or_idempotency_keys() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, one, _) = setup(&auth);
    let old_done = submit(&mut runtime, &one, b"app-one", 1, 21);
    let Start::Started(done) = runtime.start_native(&one, b"app-one", &old_done).unwrap() else {
        panic!("old deployment did not start");
    };
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &done),
        Ok(TaskState::Completed)
    );
    let old_running = submit(&mut runtime, &one, b"app-one", 2, 23);
    let Start::Started(old) = runtime
        .start_native(&one, b"app-one", &old_running)
        .unwrap()
    else {
        panic!("second old task did not start");
    };
    let (receipt, replacement) = runtime
        .replace_client_with_receipt(one.clone(), b"app-one", NonZeroU64::MIN)
        .unwrap();
    assert_eq!(receipt.deployment_revision, replacement.revision);
    assert_eq!(receipt.manifest_fingerprint, one.fingerprint().unwrap());
    assert_eq!(receipt.identity.client, one.client.id);
    assert_eq!(
        replacement.native_cleanup,
        NativeCleanup {
            cancelled: 1,
            pending: 0
        }
    );
    let fresh = submit(&mut runtime, &one, b"app-one", 1, 5);
    let retry = submit(&mut runtime, &one, b"app-one", 1, 5);
    let Start::Started(new) = runtime.start_native(&one, b"app-one", &fresh).unwrap() else {
        panic!("replacement could not reserve native capacity");
    };
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &old),
        Err(TaskError::Binding(BindingError::Stale))
    );
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &new),
        Ok(TaskState::Completed)
    );
    let mut client = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(client.observe(&retry), Ok((TaskState::Completed, Some(6))));
    assert_eq!(
        client.observe(&old_done),
        Err(TaskError::Binding(BindingError::Stale))
    );
}

#[test]
fn one_app_cancellation_leaves_the_other_running_native_reservation_intact() {
    let authority = FixtureAuthority::enabled();
    let parallelism = NonZeroUsize::new(2).unwrap();
    let host = NativeHost::new(
        HostCapacity {
            parallelism: Some(parallelism),
            memory_bytes: None,
            storage_bytes: None,
        },
        parallelism,
    );
    let (mut runtime, one, two) = setup_with_host(&authority, host);
    // Keys are local to the app, even when both target the same provider.
    let first = submit(&mut runtime, &one, b"app-one", 1, 20);
    let second = submit(&mut runtime, &two, b"app-two", 1, 40);
    let Start::Started(first_attempt) = runtime.start_native(&one, b"app-one", &first).unwrap()
    else {
        panic!("first app must hold a native reservation");
    };
    let Start::Started(second_attempt) = runtime.start_native(&two, b"app-two", &second).unwrap()
    else {
        panic!("second app must hold a distinct native reservation");
    };
    assert_eq!(runtime.native_usage().active_reservations, 2);
    let mut first_app = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        first_app.cancel(&second),
        Err(TaskError::Binding(BindingError::Denied))
    );
    first_app.cancel(&first).unwrap();
    assert_eq!(first_app.observe(&first), Ok((TaskState::Cancelled, None)));
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &first_attempt),
        Err(TaskError::StaleAttempt)
    );
    assert_eq!(runtime.native_usage().active_reservations, 1);
    let mut second_app = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(second_app.observe(&second), Ok((TaskState::Running, None)));
    assert_eq!(
        runtime.finish_native(&two, b"app-two", &second_attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert_eq!(
        runtime.client(&two, b"app-two").unwrap().observe(&second),
        Ok((TaskState::Completed, Some(41)))
    );
}

#[test]
fn native_progress_replay_is_incremental_and_reauthorized() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&auth);
    let task = submit(&mut runtime, &one, b"app-one", 1, 5);

    {
        let mut client = runtime.client(&one, b"app-one").unwrap();
        assert_eq!(
            client.progress_since(&task, 0),
            Ok(TaskProgress {
                revision: 1,
                events: vec![TaskEvent::Queued],
            })
        );
        assert_eq!(client.progress_since(&task, 2), Err(TaskError::Conflict));
    }
    assert!(matches!(
        runtime
            .client(&two, b"app-two")
            .unwrap()
            .progress_since(&task, u64::MAX),
        Err(TaskError::Binding(_))
    ));

    let Start::Started(attempt) = runtime.start_native(&one, b"app-one", &task).unwrap() else {
        panic!("native fixture did not start");
    };
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &attempt),
        Ok(TaskState::Completed)
    );
    let mut client = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        client.progress_since(&task, 1),
        Ok(TaskProgress {
            revision: 3,
            events: vec![
                TaskEvent::Started,
                TaskEvent::Terminal(TaskState::Completed)
            ],
        })
    );
    let revision = client.snapshot(&task).unwrap().revision;
    assert_eq!(
        client.progress_since(&task, revision),
        Ok(TaskProgress {
            revision,
            events: vec![],
        })
    );
    auth.enabled.set(false);
    assert_eq!(
        client.progress_since(&task, revision),
        Err(TaskError::Binding(BindingError::Denied))
    );
}

#[test]
fn inline_result_expires_after_authorization_without_discarding_progress() {
    let authority = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&authority);
    let requirement = &one.requirements[0];
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut app = runtime.client(&one, b"app-one").unwrap();
    let binding = app
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .unwrap();
    let ticket = app
        .submit(
            binding,
            NonZeroU64::MIN,
            CheckedAdd {
                left: 20,
                right: 22,
            },
            deadline,
        )
        .unwrap();
    let Start::Started(attempt) = runtime.start_native(&one, b"app-one", &ticket).unwrap() else {
        panic!("fixture must start before expiry");
    };
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &attempt),
        Ok(TaskState::Completed)
    );

    let mut owner = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(owner.observe(&ticket), Ok((TaskState::Completed, Some(42))));
    let before = owner.snapshot(&ticket).unwrap();
    let events = owner.progress(&ticket).unwrap();
    assert_eq!(before.result, Some(42));

    // The verifier returns successfully, but the result expires while it
    // is checking the grant. Neither observation surface may publish it.
    authority.on_check.set(Some((1, deadline)));
    assert_eq!(owner.observe(&ticket), Ok((TaskState::Completed, None)));
    assert_eq!(
        owner.snapshot(&ticket),
        Ok(TaskSnapshot {
            result: None,
            ..before
        })
    );
    assert_eq!(owner.progress(&ticket), Ok(events));
    let mut other = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        other.observe(&ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
}

#[test]
fn a_saturated_native_start_reclaims_an_expired_slot_without_replaying_it() {
    let authority = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&authority);
    let requirement = &one.requirements[0];
    let mut owner = runtime.client(&one, b"app-one").unwrap();
    let binding = owner
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let old = owner
        .submit(
            binding,
            NonZeroU64::MIN,
            CheckedAdd { left: 5, right: 7 },
            deadline,
        )
        .unwrap();
    let Start::Started(old_attempt) = runtime.start_native(&one, b"app-one", &old).unwrap() else {
        panic!("fixture must reserve its only slot before the deadline");
    };
    let waiting = submit(&mut runtime, &two, b"app-two", 1, 19);
    assert_eq!(runtime.native_usage().active_reservations, 1);
    // Hold the other app's first authority check until the occupant has
    // expired. This is not a sleep-based guess about when it expired.
    authority.on_check.set(Some((1, deadline)));
    let Start::Started(new_attempt) = runtime.start_native(&two, b"app-two", &waiting).unwrap()
    else {
        panic!("a currently authorized waiting task should get the reclaimed slot");
    };
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &old_attempt),
        Err(TaskError::StaleAttempt)
    );
    assert_eq!(
        runtime.finish_native(&two, b"app-two", &new_attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    let mut owner = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(owner.observe(&old), Ok((TaskState::Expired, None)));
    assert_eq!(
        owner.progress(&old).unwrap(),
        vec![
            TaskEvent::Queued,
            TaskEvent::Started,
            TaskEvent::Terminal(TaskState::Expired)
        ]
    );
    assert_eq!(
        runtime.client(&two, b"app-two").unwrap().observe(&waiting),
        Ok((TaskState::Completed, Some(20)))
    );
}

#[test]
fn disabling_a_provider_releases_only_its_tenants_native_reservations() {
    use mini_horizon_v2::local_runtime::ProviderDisable;

    struct TwoTenants {
        left: TenantId,
        right: TenantId,
        base: FixtureAuthority,
    }
    impl AppVerifier for TwoTenants {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            let mut verified = self.base.verify(evidence, manifest)?;
            verified.tenant = match evidence {
                b"app-one" => self.left.clone(),
                b"app-two" => self.right.clone(),
                _ => return Err(BootstrapError::Denied),
            };
            Ok(verified)
        }
    }
    impl OperationAuthority for TwoTenants {
        fn grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            let allowed = (scope.tenant == self.left && scope.client.as_str() == "fixture.one")
                || (scope.tenant == self.right && scope.client.as_str() == "fixture.two");
            if !allowed {
                return Err(BindingError::Denied);
            }
            self.base.grant_revision(scope)
        }
    }

    let auth = TwoTenants {
        left: TenantId::new("fixture.left").unwrap(),
        right: TenantId::new("fixture.right").unwrap(),
        base: FixtureAuthority::enabled(),
    };
    let two = NonZeroU64::new(2).unwrap();
    let one = NonZeroU64::MIN;
    let three = NonZeroU64::new(3).unwrap();
    let capacity = NonZeroUsize::new(2).unwrap();
    let mut runtime = LocalRuntime::with_native_host(
        &auth,
        &auth,
        NativeHost::new(
            HostCapacity {
                parallelism: Some(capacity),
                memory_bytes: None,
                storage_bytes: None,
            },
            capacity,
        ),
        NonZeroUsize::new(8).unwrap(),
    );
    let left = manifest("fixture.one");
    let right = manifest("fixture.two");
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let requirement = &left.requirements[0];
    let operation = requirement.operations.first().unwrap();
    let (catalogue, bindings) = runtime.configure();
    for tenant in [&auth.left, &auth.right] {
        catalogue
            .register_capability(
                tenant,
                CapabilityDescriptor {
                    id: requirement.capability.clone(),
                    contract_version: version(),
                    dependencies: Default::default(),
                },
            )
            .unwrap();
        catalogue
            .register_provider(
                tenant,
                ProviderDescriptor {
                    id: provider.clone(),
                    implementation_version: version(),
                    capability: requirement.capability.clone(),
                    supports: requirement.versions,
                },
            )
            .unwrap();
        bindings
            .register(tenant, &provider, [operation.clone()].into())
            .unwrap();
        bindings
            .observe(tenant, &provider, one, true, true)
            .unwrap();
        assert_eq!(
            bindings.transition(tenant, &provider, one, ProviderState::Enabled),
            Ok(two)
        );
    }
    runtime.register_client(b"app-one", left.clone()).unwrap();
    runtime.register_client(b"app-two", right.clone()).unwrap();
    let left_task = submit(&mut runtime, &left, b"app-one", 1, 10);
    let right_task = submit(&mut runtime, &right, b"app-two", 1, 30);
    let Start::Started(old) = runtime.start_native(&left, b"app-one", &left_task).unwrap() else {
        panic!("left tenant must hold a native slot");
    };
    let Start::Started(other) = runtime
        .start_native(&right, b"app-two", &right_task)
        .unwrap()
    else {
        panic!("right tenant must hold an independent native slot");
    };
    assert_eq!(runtime.native_usage().active_reservations, 2);
    assert_eq!(
        runtime.disable_provider(&auth.left, &provider, one),
        Err(BindingError::Stale)
    );
    assert_eq!(runtime.native_usage().active_reservations, 2);
    assert_eq!(
        runtime.disable_provider(&auth.left, &provider, two),
        Ok(ProviderDisable {
            provider_generation: three,
            native_cleanup: NativeCleanup {
                cancelled: 1,
                pending: 0
            },
        })
    );
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(
        runtime.finish_native(&left, b"app-one", &old),
        Err(TaskError::Binding(BindingError::Stale))
    );
    assert_eq!(
        runtime.finish_native(&right, b"app-two", &other),
        Ok(TaskState::Completed)
    );
    assert_eq!(
        runtime
            .client(&right, b"app-two")
            .unwrap()
            .observe(&right_task),
        Ok((TaskState::Completed, Some(31)))
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
}

#[test]
fn trusted_qualification_loss_fences_and_cleans_up_in_one_observation() {
    use mini_horizon_v2::local_runtime::ProviderHealthUpdate;

    let authority = FixtureAuthority::enabled();
    let (mut runtime, app, _) = setup(&authority);
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let enabled = NonZeroU64::new(2).unwrap();
    let disabled = NonZeroU64::new(3).unwrap();
    let ticket = submit(&mut runtime, &app, b"app-one", 1, 8);
    let Start::Started(attempt) = runtime.start_native(&app, b"app-one", &ticket).unwrap() else {
        panic!("the current provider must hold one slot");
    };
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, enabled, false, true),
        Ok(ProviderHealthUpdate {
            provider_generation: enabled,
            disabled_by_observation: false,
            native_cleanup: NativeCleanup::default(),
        })
    );
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, enabled, true, false),
        Ok(ProviderHealthUpdate {
            provider_generation: disabled,
            disabled_by_observation: true,
            native_cleanup: NativeCleanup {
                cancelled: 1,
                pending: 0
            },
        })
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert_eq!(
        runtime.finish_native(&app, b"app-one", &attempt),
        Err(TaskError::Binding(BindingError::Stale))
    );
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, enabled, true, true),
        Err(BindingError::Stale)
    );
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, disabled, true, true),
        Ok(ProviderHealthUpdate {
            provider_generation: disabled,
            disabled_by_observation: false,
            native_cleanup: NativeCleanup::default(),
        })
    );
    let r = &app.requirements[0];
    let ask = || BindRequest {
        capability: &r.capability,
        operation: r.operations.first().unwrap(),
    };
    assert!(matches!(
        runtime.client(&app, b"app-one").unwrap().bind(ask()),
        Err(BindingError::Denied)
    ));
    runtime
        .configure()
        .1
        .transition(&tenant, &provider, disabled, ProviderState::Enabled)
        .unwrap();
    assert!(
        runtime
            .client(&app, b"app-one")
            .unwrap()
            .bind(ask())
            .is_ok()
    );
}

#[test]
fn lost_provider_qualification_requires_a_new_enabled_generation() {
    let authority = FixtureAuthority::enabled();
    let (mut runtime, app, _) = setup(&authority);
    let requirement = &app.requirements[0];
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let enabled = NonZeroU64::new(2).unwrap();
    let ask = || BindRequest {
        capability: &requirement.capability,
        operation: requirement.operations.first().unwrap(),
    };
    let old = runtime
        .client(&app, b"app-one")
        .unwrap()
        .bind(ask())
        .unwrap();
    // Brief unhealthiness is distinct from loss of qualification.
    runtime
        .configure()
        .1
        .observe(&tenant, &provider, enabled, false, true)
        .unwrap();
    assert!(matches!(
        runtime.client(&app, b"app-one").unwrap().bind(ask()),
        Err(BindingError::Denied)
    ));
    runtime
        .configure()
        .1
        .observe(&tenant, &provider, enabled, true, true)
        .unwrap();
    assert!(
        runtime
            .client(&app, b"app-one")
            .unwrap()
            .bind(ask())
            .is_ok()
    );

    let running = submit(&mut runtime, &app, b"app-one", 2, 20);
    let Start::Started(attempt) = runtime.start_native(&app, b"app-one", &running).unwrap() else {
        panic!("qualified provider must hold the native slot");
    };
    runtime
        .configure()
        .1
        .observe(&tenant, &provider, enabled, true, false)
        .unwrap();
    assert_eq!(
        runtime
            .configure()
            .1
            .observe(&tenant, &provider, enabled, true, true),
        Err(BindingError::InvalidTransition)
    );
    assert!(matches!(
        runtime.client(&app, b"app-one").unwrap().bind(ask()),
        Err(BindingError::Denied)
    ));

    assert_eq!(
        runtime.finish_native(&app, b"app-one", &attempt),
        Err(TaskError::Binding(BindingError::Unqualified))
    );
    assert_eq!(runtime.native_usage().active_reservations, 1);
    let disabled = runtime
        .disable_provider(&tenant, &provider, enabled)
        .unwrap();
    assert_eq!(
        disabled.native_cleanup,
        NativeCleanup {
            cancelled: 1,
            pending: 0
        }
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    let (_, bindings) = runtime.configure();
    bindings
        .observe(&tenant, &provider, disabled.provider_generation, true, true)
        .unwrap();
    let fresh = bindings
        .transition(
            &tenant,
            &provider,
            disabled.provider_generation,
            ProviderState::Enabled,
        )
        .unwrap();
    assert!(fresh > enabled);
    assert_eq!(
        runtime.finish_native(&app, b"app-one", &attempt),
        Err(TaskError::Binding(BindingError::Stale))
    );
    let mut client = runtime.client(&app, b"app-one").unwrap();
    assert!(matches!(
        client.submit(
            old,
            NonZeroU64::MIN,
            CheckedAdd { left: 9, right: 24 },
            Instant::now() + Duration::from_secs(5)
        ),
        Err(TaskError::Binding(BindingError::Stale))
    ));
    assert!(client.bind(ask()).is_ok());
}

#[test]
fn provider_metadata_and_generation_replace_together_only_when_disabled() {
    use mini_horizon_v2::local_runtime::{ProviderReplacement, ProviderReplacementError};
    use mini_horizon_v2::registry::RegistryError;

    let authority = FixtureAuthority::enabled();
    let (mut runtime, app, _) = setup(&authority);
    let r = &app.requirements[0];
    let operation = r.operations.first().unwrap();
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let one = NonZeroU64::MIN;
    let two = NonZeroU64::new(2).unwrap();
    let three = NonZeroU64::new(3).unwrap();
    let four = NonZeroU64::new(4).unwrap();
    let ask = || BindRequest {
        capability: &r.capability,
        operation,
    };
    let old_binding = runtime
        .client(&app, b"app-one")
        .unwrap()
        .bind(ask())
        .unwrap();
    let current = runtime
        .configure()
        .0
        .providers_for(&tenant, &r.capability)
        .next()
        .unwrap()
        .clone();
    let mut candidate = current.descriptor.clone();
    candidate.implementation_version.minor += 1;
    let pending = submit(&mut runtime, &app, b"app-one", 2, 20);
    let Start::Started(pre_replacement) = runtime.start_native(&app, b"app-one", &pending).unwrap()
    else {
        panic!("the original provider must hold the only native slot");
    };
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(
        runtime.replace_disabled_provider(
            &tenant,
            one,
            two,
            candidate.clone(),
            [operation.clone()].into()
        ),
        Err(ProviderReplacementError::Binding(
            BindingError::InvalidTransition
        ))
    );
    assert_eq!(
        runtime
            .configure()
            .0
            .providers_for(&tenant, &r.capability)
            .next(),
        Some(&current)
    );
    assert_eq!(
        runtime
            .configure()
            .1
            .transition(&tenant, &provider, two, ProviderState::Disabled),
        Ok(three)
    );
    let mut incompatible = candidate.clone();
    incompatible.supports = SupportedVersions::new(NonZeroU32::new(2).unwrap(), 0, 0).unwrap();
    assert_eq!(
        runtime.replace_disabled_provider(
            &tenant,
            one,
            three,
            incompatible,
            [operation.clone()].into()
        ),
        Err(ProviderReplacementError::Catalogue(
            RegistryError::IncompatibleContract
        ))
    );
    assert_eq!(
        runtime.replace_disabled_provider(
            &tenant,
            one,
            two,
            candidate.clone(),
            [operation.clone()].into()
        ),
        Err(ProviderReplacementError::Binding(BindingError::Stale))
    );
    assert_eq!(
        runtime
            .configure()
            .0
            .providers_for(&tenant, &r.capability)
            .next(),
        Some(&current)
    );
    assert_eq!(
        runtime.replace_disabled_provider(
            &tenant,
            one,
            three,
            candidate.clone(),
            [operation.clone()].into()
        ),
        Ok(ProviderReplacement {
            catalogue_revision: two,
            provider_generation: four,
            native_cleanup: NativeCleanup {
                cancelled: 1,
                pending: 0
            },
        })
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert_eq!(
        runtime.finish_native(&app, b"app-one", &pre_replacement),
        Err(TaskError::Binding(BindingError::Stale))
    );
    let recorded = runtime
        .configure()
        .0
        .providers_for(&tenant, &r.capability)
        .next()
        .unwrap();
    assert_eq!(recorded.revision, two);
    assert_eq!(recorded.descriptor, candidate);
    assert_eq!(
        runtime
            .configure()
            .1
            .transition(&tenant, &provider, four, ProviderState::Enabled),
        Err(BindingError::Unqualified)
    );
    assert!(matches!(
        runtime.client(&app, b"app-one").unwrap().bind(ask()),
        Err(BindingError::Denied)
    ));
    let (_, bindings) = runtime.configure();
    bindings
        .observe(&tenant, &provider, four, true, true)
        .unwrap();
    let enabled = bindings
        .transition(&tenant, &provider, four, ProviderState::Enabled)
        .unwrap();
    let mut client = runtime.client(&app, b"app-one").unwrap();
    assert!(matches!(
        client.submit(
            old_binding,
            NonZeroU64::MIN,
            CheckedAdd { left: 1, right: 2 },
            Instant::now() + Duration::from_secs(1)
        ),
        Err(TaskError::Binding(BindingError::Stale))
    ));
    assert_eq!(enabled, NonZeroU64::new(5).unwrap());
    let binding = client.bind(ask()).unwrap();
    let ticket = client
        .submit(
            binding,
            NonZeroU64::MIN,
            CheckedAdd { left: 1, right: 2 },
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    let Start::Started(attempt) = runtime.start_native(&app, b"app-one", &ticket).unwrap() else {
        panic!("freshly qualified provider must start the scoped task");
    };
    assert_eq!(
        runtime.finish_native(&app, b"app-one", &attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(
        runtime.client(&app, b"app-one").unwrap().observe(&ticket),
        Ok((TaskState::Completed, Some(3)))
    );

    // Restoring an older compatible descriptor is a new installation
    // generation, not permission to reuse any of the previous handles.
    let before_rollback = runtime
        .client(&app, b"app-one")
        .unwrap()
        .bind(ask())
        .unwrap();
    let disabled = runtime
        .configure()
        .1
        .transition(&tenant, &provider, enabled, ProviderState::Disabled)
        .unwrap();
    assert_eq!(
        runtime.replace_disabled_provider(
            &tenant,
            one,
            disabled,
            current.descriptor.clone(),
            [operation.clone()].into(),
        ),
        Err(ProviderReplacementError::Catalogue(
            RegistryError::StaleRevision
        ))
    );
    let rolled_back = runtime
        .replace_disabled_provider(
            &tenant,
            two,
            disabled,
            current.descriptor.clone(),
            [operation.clone()].into(),
        )
        .unwrap();
    assert_eq!(rolled_back.catalogue_revision, three);
    assert_eq!(rolled_back.native_cleanup, NativeCleanup::default());
    assert!(rolled_back.provider_generation > enabled);
    assert_eq!(
        runtime
            .configure()
            .0
            .providers_for(&tenant, &r.capability)
            .next()
            .unwrap()
            .descriptor,
        current.descriptor
    );
    let (_, bindings) = runtime.configure();
    assert_eq!(
        bindings.transition(
            &tenant,
            &provider,
            rolled_back.provider_generation,
            ProviderState::Enabled
        ),
        Err(BindingError::Unqualified)
    );
    bindings
        .observe(
            &tenant,
            &provider,
            rolled_back.provider_generation,
            true,
            true,
        )
        .unwrap();
    bindings
        .transition(
            &tenant,
            &provider,
            rolled_back.provider_generation,
            ProviderState::Enabled,
        )
        .unwrap();
    let mut client = runtime.client(&app, b"app-one").unwrap();
    assert!(matches!(
        client.submit(
            before_rollback,
            NonZeroU64::new(2).unwrap(),
            CheckedAdd { left: 4, right: 9 },
            Instant::now() + Duration::from_secs(5)
        ),
        Err(TaskError::Binding(BindingError::Stale))
    ));
    assert!(client.bind(ask()).is_ok());
}

#[test]
fn deployment_inspection_reads_one_proof_and_never_consults_operation_authority() {
    use mini_horizon_v2::bootstrap::{PlanState, Selection};

    struct InspectionVerifier {
        base: FixtureAuthority,
        remaining: Cell<Option<u8>>,
    }
    impl AppVerifier for InspectionVerifier {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            if let Some(remaining) = self.remaining.get() {
                let remaining = remaining.checked_sub(1).ok_or(BootstrapError::Denied)?;
                self.remaining.set(Some(remaining));
            }
            self.base.verify(evidence, manifest)
        }
    }
    impl OperationAuthority for InspectionVerifier {
        fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
            panic!("deployment inspection must not ask for an operation grant");
        }
    }

    let auth = InspectionVerifier {
        base: FixtureAuthority::enabled(),
        remaining: Cell::new(None),
    };
    let (runtime, one, two) = setup(&auth);
    auth.remaining.set(Some(1));
    let view = runtime.inspect_client_deployment(&one, b"app-one").unwrap();
    assert_eq!(auth.remaining.get(), Some(0));
    assert_eq!(view.registration.deployment_revision, NonZeroU64::MIN);
    assert_eq!(
        view.registration.manifest_fingerprint,
        one.fingerprint().unwrap()
    );
    assert_eq!(view.registration.identity.client, one.client.id);
    assert_eq!(view.plan.state, PlanState::NeedsBindings);
    assert!(matches!(
        view.plan.selections.get(&one.requirements[0].capability),
        Some(Selection::Candidate { provider, .. }) if provider.as_str() == "arcum.host.native"
    ));
    assert_eq!(
        runtime.inspect_client_deployment(&one, b"app-one"),
        Err(BootstrapError::Denied)
    );
    auth.remaining.set(Some(1));
    assert_eq!(
        runtime.inspect_client_deployment(&two, b"app-one"),
        Err(BootstrapError::Denied)
    );
}

#[test]
fn registration_view_is_exact_current_app_metadata_not_a_grant() {
    let authority = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&authority);
    let initial = runtime
        .client(&one, b"app-one")
        .unwrap()
        .registration()
        .unwrap();
    assert_eq!(initial.identity.client, one.client.id);
    assert_eq!(initial.identity.publisher, one.client.publisher);
    assert_eq!(
        initial.identity.tenant,
        TenantId::new("fixture.tenant").unwrap()
    );
    assert_eq!(initial.manifest_version, one.client.manifest_version);
    assert_eq!(initial.deployment_revision, NonZeroU64::MIN);
    assert!(matches!(
        runtime.client(&one, b"app-two"),
        Err(BootstrapError::Denied)
    ));

    let replacement = runtime
        .replace_client(one.clone(), b"app-one", initial.deployment_revision)
        .unwrap();
    authority.enabled.set(false);
    let client = runtime.client(&one, b"app-one").unwrap();
    let current = client.registration().unwrap();
    assert_eq!(current.identity, initial.identity);
    assert_eq!(current.manifest_version, initial.manifest_version);
    assert_eq!(current.deployment_revision, replacement.revision);
    assert_ne!(current.deployment_revision, initial.deployment_revision);
    assert!(matches!(
        client.prepare_bindings(),
        Err(PrepareError::Required {
            reason: BindingError::Denied,
            ..
        })
    ));

    runtime
        .retire_client(&one, b"app-one", current.deployment_revision)
        .unwrap();
    assert!(matches!(
        runtime.client(&one, b"app-one"),
        Err(BootstrapError::Denied)
    ));
    let neighbor = runtime
        .client(&two, b"app-two")
        .unwrap()
        .registration()
        .unwrap();
    assert_eq!(neighbor.identity.client, two.client.id);
    assert_eq!(neighbor.deployment_revision, NonZeroU64::MIN);
}

#[test]
fn late_final_authority_reply_cannot_publish_a_native_result() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&auth);
    let requirement = &one.requirements[0];
    let mut app = runtime.client(&one, b"app-one").unwrap();
    let binding = app
        .bind(BindRequest {
            capability: &requirement.capability,
            operation: requirement.operations.first().unwrap(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    let task = app
        .submit(
            binding,
            NonZeroU64::MIN,
            CheckedAdd { left: 1, right: 9 },
            deadline,
        )
        .unwrap();
    let Start::Started(attempt) = runtime.start_native(&one, b"app-one", &task).unwrap() else {
        panic!("fixture must start while the deadline is live");
    };
    // Deliberately let only the last authority check cross the deadline.
    // Checking the clock before that callback incorrectly publishes a sum.
    auth.on_check.set(Some((2, deadline)));
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &attempt),
        Ok(TaskState::Expired)
    );
    assert!(auth.on_check.get().is_none());
    let mut app = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        app.snapshot(&task),
        Ok(TaskSnapshot {
            revision: 3,
            state: TaskState::Expired,
            result: None
        })
    );
    assert_eq!(
        app.progress(&task),
        Ok(vec![
            TaskEvent::Queued,
            TaskEvent::Started,
            TaskEvent::Terminal(TaskState::Expired)
        ])
    );
    let other = submit(&mut runtime, &two, b"app-two", 1, 2);
    let Start::Started(available) = runtime.start_native(&two, b"app-two", &other).unwrap() else {
        panic!("expiry did not reclaim the native slot");
    };
    assert_eq!(
        runtime.finish_native(&two, b"app-two", &available),
        Ok(TaskState::Completed)
    );
}

#[test]
fn client_preparation_yields_required_handles_and_reports_optional_gaps() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, mut one, two) = setup(&auth);
    let optional = CapabilityId::new("fixture.optional").unwrap();
    let optional_op = OperationId::new("optional").unwrap();
    one.requirements.push(Requirement {
        capability: optional.clone(),
        versions: one.requirements[0].versions,
        required: false,
        operations: [optional_op.clone()].into(),
    });
    runtime
        .replace_client(one.clone(), b"app-one", NonZeroU64::MIN)
        .unwrap();

    let required = &one.requirements[0];
    let required_op = required.operations.first().unwrap();
    let app = runtime.client(&one, b"app-one").unwrap();
    let mut prepared = app.prepare_bindings().unwrap();
    assert!(prepared.initial_coverage().missing_required.is_empty());
    assert_eq!(
        prepared.initial_coverage().missing_optional,
        [(optional.clone(), optional_op.clone())].into()
    );
    assert!(prepared.take(&optional, &optional_op).is_none());
    let only = prepared.take(&required.capability, required_op).unwrap();
    assert!(prepared.take(&required.capability, required_op).is_none());
    assert_eq!(
        runtime.client(&two, b"app-two").unwrap().coverage(&[&only]),
        Err(BindingError::Denied)
    );

    let ticket = runtime
        .client(&one, b"app-one")
        .unwrap()
        .submit(
            only,
            NonZeroU64::MIN,
            CheckedAdd { left: 35, right: 7 },
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    let Start::Started(attempt) = runtime.start_native(&one, b"app-one", &ticket).unwrap() else {
        panic!("required operation should run on the native host");
    };
    assert_eq!(
        runtime.finish_native(&one, b"app-one", &attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(
        runtime.client(&one, b"app-one").unwrap().observe(&ticket),
        Ok((TaskState::Completed, Some(42)))
    );
}

#[test]
fn no_prepared_handles_escape_a_required_denial_or_a_changed_grant() {
    let auth = FixtureAuthority::enabled();
    let (mut runtime, mut one, two) = setup(&auth);
    let denied = OperationId::new("zz-unavailable").unwrap();
    one.requirements[0].operations.insert(denied.clone());
    runtime
        .replace_client(one.clone(), b"app-one", NonZeroU64::MIN)
        .unwrap();
    assert!(matches!(
        runtime.client(&one, b"app-one").unwrap().prepare_bindings(),
        Err(PrepareError::Required { operation, reason: BindingError::Denied, .. }) if operation == denied
    ));
    auth.rotate_on.set(Some(2));
    assert!(matches!(
        runtime.client(&two, b"app-two").unwrap().prepare_bindings(),
        Err(PrepareError::Revalidation(BindingError::Stale))
    ));
    // Fresh preparation succeeds once the authority is stable again.
    assert!(
        runtime
            .client(&two, b"app-two")
            .unwrap()
            .prepare_bindings()
            .is_ok()
    );

    let mut blocked = two.clone();
    blocked.requirements.push(Requirement {
        capability: CapabilityId::new("fixture.required-missing").unwrap(),
        versions: blocked.requirements[0].versions,
        required: true,
        operations: [OperationId::new("missing").unwrap()].into(),
    });
    runtime
        .replace_client(blocked.clone(), b"app-two", NonZeroU64::MIN)
        .unwrap();
    auth.rotate_on.set(Some(1));
    assert!(matches!(
        runtime
            .client(&blocked, b"app-two")
            .unwrap()
            .prepare_bindings(),
        Err(PrepareError::BlockedPlan)
    ));
    assert_eq!(auth.rotate_on.get(), Some(1));
}

#[test]
fn app_wide_grants_do_not_authorize_resource_only_operations() {
    use mini_horizon_v2::bindings::ResourceScope;
    use mini_horizon_v2::contracts::AppResourceId;

    let auth = FixtureAuthority::enabled();
    let (mut runtime, one, _) = setup(&auth);
    let req = &one.requirements[0];
    let op = req.operations.first().unwrap();
    let target = ResourceScope {
        id: AppResourceId::new("fixture.inventory-one").unwrap(),
        generation: NonZeroU64::MIN,
    };
    let request = || BindRequest {
        capability: &req.capability,
        operation: op,
    };
    let app = runtime.client(&one, b"app-one").unwrap();
    assert!(matches!(
        app.bind_resource(request(), target.clone()),
        Err(BindingError::Denied)
    ));
    let old = app.bind(request()).unwrap();

    let tenant = TenantId::new("fixture.tenant").unwrap();
    runtime
        .configure()
        .1
        .require_resource(&tenant, &req.capability, op)
        .unwrap();
    let mut app = runtime.client(&one, b"app-one").unwrap();
    assert!(matches!(app.bind(request()), Err(BindingError::Denied)));
    assert!(matches!(
        app.bind_resource(request(), target),
        Err(BindingError::Denied)
    ));
    assert_eq!(app.coverage(&[&old]), Err(BindingError::Denied));
    assert!(matches!(
        app.submit(
            old,
            NonZeroU64::MIN,
            CheckedAdd { left: 1, right: 2 },
            Instant::now() + Duration::from_secs(5)
        ),
        Err(TaskError::Binding(BindingError::Denied))
    ));
}

#[test]
fn resource_binding_rechecks_exact_app_target_and_current_generation() {
    use mini_horizon_v2::bindings::ResourceScope;
    use mini_horizon_v2::contracts::AppResourceId;

    struct ScopedAuthority {
        base: FixtureAuthority,
        generation: Cell<NonZeroU64>,
    }
    impl AppVerifier for ScopedAuthority {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            self.base.verify(evidence, manifest)
        }
    }
    impl OperationAuthority for ScopedAuthority {
        fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
            Ok(NonZeroU64::MIN)
        }
        fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            if scope.client.as_str() != "fixture.one"
                || !scope.resource.as_ref().is_some_and(|r| {
                    r.id.as_str() == "fixture.inventory-one"
                        && r.generation == self.generation.get()
                })
            {
                return Err(BindingError::Denied);
            }
            Ok(self.base.revision.get())
        }
    }

    let auth = ScopedAuthority {
        base: FixtureAuthority::enabled(),
        generation: Cell::new(NonZeroU64::MIN),
    };
    let (mut runtime, one, two) = setup(&auth);
    let req = &one.requirements[0];
    let op = req.operations.first().unwrap();
    let request = || BindRequest {
        capability: &req.capability,
        operation: op,
    };
    let tenant = TenantId::new("fixture.tenant").unwrap();
    runtime
        .configure()
        .1
        .require_resource(&tenant, &req.capability, op)
        .unwrap();

    let target = ResourceScope {
        id: AppResourceId::new("fixture.inventory-one").unwrap(),
        generation: NonZeroU64::MIN,
    };
    let wrong = ResourceScope {
        id: AppResourceId::new("fixture.inventory-two").unwrap(),
        generation: NonZeroU64::MIN,
    };
    let app = runtime.client(&one, b"app-one").unwrap();
    let bound = app.bind_resource(request(), target.clone()).unwrap();
    assert_eq!(app.verify_resource_binding(&bound, &target), Ok(()));
    assert_eq!(
        app.verify_resource_binding(&bound, &wrong),
        Err(BindingError::Denied)
    );
    assert_eq!(app.coverage(&[&bound]), Err(BindingError::Denied));
    assert!(matches!(
        app.prepare_bindings(),
        Err(PrepareError::Required { .. })
    ));
    let other = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        other.verify_resource_binding(&bound, &target),
        Err(BindingError::Denied)
    );
    assert!(matches!(
        other.bind_resource(request(), target.clone()),
        Err(BindingError::Denied)
    ));

    let mut app = runtime.client(&one, b"app-one").unwrap();
    auth.base.revision.set(NonZeroU64::new(2).unwrap());
    assert_eq!(
        app.verify_resource_binding(&bound, &target),
        Err(BindingError::Stale)
    );
    let fresh = app.bind_resource(request(), target.clone()).unwrap();
    auth.generation.set(NonZeroU64::new(2).unwrap());
    assert_eq!(
        app.verify_resource_binding(&fresh, &target),
        Err(BindingError::Denied)
    );
    let next = ResourceScope {
        generation: auth.generation.get(),
        ..target.clone()
    };
    let binding = || BindRequest {
        capability: &req.capability,
        operation: op,
    };
    let input = CheckedAdd { left: 1, right: 2 };
    let deadline = Instant::now() + Duration::from_secs(30);
    let replacement = app.bind_resource(binding(), next.clone()).unwrap();
    assert!(matches!(
        app.submit(replacement, NonZeroU64::MIN, input, deadline),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    let replacement = app.bind_resource(binding(), next.clone()).unwrap();
    assert!(matches!(
        app.submit_for_resource(&wrong, replacement, NonZeroU64::MIN, input, deadline),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    let replacement = app.bind_resource(binding(), next.clone()).unwrap();
    let ticket = app
        .submit_for_resource(&next, replacement, NonZeroU64::MIN, input, deadline)
        .unwrap();
    assert_eq!(
        app.snapshot(&ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(
        app.cancel_for_resource(&target, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(
        app.progress_since_for_resource(&next, &ticket, 0)
            .unwrap()
            .events,
        vec![TaskEvent::Queued]
    );

    assert!(matches!(
        runtime.start_native(&one, b"app-one", &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    assert!(matches!(
        runtime.start_native_for_resource(&one, b"app-one", &target, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&one, b"app-one", &next, &ticket)
        .unwrap()
    else {
        panic!("the exact scoped task did not start");
    };
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(runtime.native_usage().cpu_reserved, 1);
    assert_eq!(
        runtime.finish_native_for_resource(&one, b"app-one", &wrong, &attempt),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(
        runtime.finish_native_for_resource(&one, b"app-one", &next, &attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert_eq!(runtime.native_usage().cpu_reserved, 0);
    let mut app = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        app.snapshot_for_resource(&next, &ticket).unwrap().result,
        Some(3)
    );
    auth.generation.set(NonZeroU64::new(3).unwrap());
    assert_eq!(
        app.snapshot_for_resource(&next, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
}

#[test]
fn resource_bootstrap_is_all_or_nothing_and_freshly_revalidated() {
    use mini_horizon_v2::bindings::ResourceScope;
    use mini_horizon_v2::contracts::AppResourceId;

    struct BatchAuthority {
        fixture: FixtureAuthority,
        deny_read: Cell<bool>,
        calls: Cell<u32>,
        rotate_on: Cell<Option<u32>>,
        revision: Cell<NonZeroU64>,
    }
    impl AppVerifier for BatchAuthority {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            self.fixture.verify(evidence, manifest)
        }
    }
    impl OperationAuthority for BatchAuthority {
        fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
            Err(BindingError::Denied)
        }

        fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            let n = self.calls.get() + 1;
            self.calls.set(n);
            if self.rotate_on.get() == Some(n) {
                self.revision.set(NonZeroU64::new(2).unwrap());
            }
            if !scope.resource.as_ref().is_some_and(|r| {
                r.id.as_str() == "fixture.inventory-one" && r.generation == NonZeroU64::MIN
            }) || (scope.operation.as_str() == "read" && self.deny_read.get())
            {
                return Err(BindingError::Denied);
            }
            Ok(self.revision.get())
        }
    }
    let authority = BatchAuthority {
        fixture: FixtureAuthority::enabled(),
        deny_read: Cell::new(true),
        calls: Cell::new(0),
        rotate_on: Cell::new(None),
        revision: Cell::new(NonZeroU64::MIN),
    };
    let (mut runtime, mut app_manifest, _) = setup(&authority);
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let capability = CapabilityId::new("fixture.files").unwrap();
    let provider = ProviderId::new("fixture.files-provider").unwrap();
    let list = OperationId::new("list").unwrap();
    let read = OperationId::new("read").unwrap();
    let supported = app_manifest.requirements[0].versions;
    let operations = [list.clone(), read.clone()].into();
    app_manifest.requirements = vec![Requirement {
        capability: capability.clone(),
        versions: supported,
        required: true,
        operations,
    }];
    let (catalogue, manager) = runtime.configure();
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
                supports: supported,
            },
        )
        .unwrap();
    manager
        .register(&tenant, &provider, [list.clone(), read.clone()].into())
        .unwrap();
    manager
        .observe(&tenant, &provider, NonZeroU64::MIN, true, true)
        .unwrap();
    manager
        .transition(&tenant, &provider, NonZeroU64::MIN, ProviderState::Enabled)
        .unwrap();
    manager
        .require_resource(&tenant, &capability, &list)
        .unwrap();
    manager
        .require_resource(&tenant, &capability, &read)
        .unwrap();
    runtime
        .replace_client(app_manifest.clone(), b"app-one", NonZeroU64::MIN)
        .unwrap();

    let target = ResourceScope {
        id: AppResourceId::new("fixture.inventory-one").unwrap(),
        generation: NonZeroU64::MIN,
    };
    let app = runtime.client(&app_manifest, b"app-one").unwrap();
    let list_request = || BindRequest {
        capability: &capability,
        operation: &list,
    };
    let requests = || {
        [
            list_request(),
            BindRequest {
                capability: &capability,
                operation: &read,
            },
        ]
    };
    assert!(matches!(
        app.prepare_resource_bindings(target.clone(), &[list_request(), list_request()]),
        Err(PrepareError::InvalidResourceBatch)
    ));
    assert_eq!(authority.calls.get(), 0);
    assert!(matches!(
        app.prepare_resource_bindings(target.clone(), &requests()),
        Err(PrepareError::Required { operation, reason: BindingError::Denied, .. }) if operation == read
    ));
    assert_eq!(authority.calls.get(), 2);

    authority.deny_read.set(false);
    authority.rotate_on.set(Some(4));
    assert!(matches!(
        app.prepare_resource_bindings(target.clone(), &requests()),
        Err(PrepareError::Revalidation(BindingError::Stale))
    ));
    let mut prepared = app
        .prepare_resource_bindings(target.clone(), &requests())
        .unwrap();
    assert_eq!(prepared.resource(), &target);
    for operation in [&list, &read] {
        let handle = prepared.take(&capability, operation).unwrap();
        assert_eq!(app.verify_resource_binding(&handle, &target), Ok(()));
    }
    assert!(prepared.take(&capability, &read).is_none());
}

#[test]
fn bounded_native_byte_result_requires_exact_fresh_resource_authority() {
    use mini_horizon_v2::bindings::ResourceScope;
    use mini_horizon_v2::contracts::AppResourceId;
    use mini_horizon_v2::local_runtime::{
        NativeCapturedExactSubmission, NativeCapturedPreviewSubmission, NativeSnapshotSubmission,
    };
    use mini_horizon_v2::tasks::{SnapshotRead, SnapshotReadMode};

    struct SnapshotAuthority {
        verifier: FixtureAuthority,
        expected: ResourceScope,
        deny_after: Cell<Option<usize>>,
    }
    impl AppVerifier for SnapshotAuthority {
        fn verify(
            &self,
            evidence: &[u8],
            manifest: &Manifest,
        ) -> Result<VerifiedApp, BootstrapError> {
            self.verifier.verify(evidence, manifest)
        }
    }
    impl OperationAuthority for SnapshotAuthority {
        fn grant_revision(&self, _: &Scope) -> Result<NonZeroU64, BindingError> {
            Err(BindingError::Denied)
        }
        fn resource_grant_revision(&self, scope: &Scope) -> Result<NonZeroU64, BindingError> {
            match self.deny_after.get() {
                Some(0) => {
                    self.deny_after.set(None);
                    return Err(BindingError::Denied);
                }
                Some(n) => self.deny_after.set(Some(n - 1)),
                None => {}
            }
            if self.verifier.enabled.get()
                && scope.tenant.as_str() == "fixture.tenant"
                && matches!(scope.client.as_str(), "fixture.one" | "fixture.two")
                && matches!(scope.operation.as_str(), "read-slice" | "read-preview")
                && scope.resource.as_ref() == Some(&self.expected)
            {
                Ok(NonZeroU64::MIN)
            } else {
                Err(BindingError::Denied)
            }
        }
    }

    let exact = ResourceScope {
        id: AppResourceId::new("fixture.snapshot-one").unwrap(),
        generation: NonZeroU64::MIN,
    };
    let auth = SnapshotAuthority {
        verifier: FixtureAuthority::enabled(),
        expected: exact.clone(),
        deny_after: Cell::new(None),
    };
    let neighbor = ResourceScope {
        id: AppResourceId::new("fixture.snapshot-two").unwrap(),
        ..exact.clone()
    };
    let mut runtime = LocalRuntime::with_native_host(
        &auth,
        &auth,
        NativeHost::new(
            HostCapacity {
                parallelism: Some(NonZeroUsize::MIN),
                memory_bytes: Some(1024),
                storage_bytes: None,
            },
            NonZeroUsize::MIN,
        ),
        // Keep task slots spare so Full tests the captured-byte budget.
        NonZeroUsize::new(12).unwrap(),
    );
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let capability = CapabilityId::new("arcum.host.snapshot").unwrap();
    let operation = OperationId::new("read-slice").unwrap();
    let preview = OperationId::new("read-preview").unwrap();
    let supports = SupportedVersions::new(NonZeroU32::MIN, 0, 0).unwrap();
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

    let make_manifest = |id| {
        let mut m = manifest(id);
        m.requirements = vec![Requirement {
            capability: capability.clone(),
            versions: supports,
            required: true,
            operations: [operation.clone(), preview.clone()].into(),
        }];
        m
    };
    let one = make_manifest("fixture.one");
    let two = make_manifest("fixture.two");
    runtime.register_client(b"app-one", one.clone()).unwrap();
    runtime.register_client(b"app-two", two.clone()).unwrap();

    let binding = |runtime: &mut LocalRuntime<'_>| {
        runtime
            .client(&one, b"app-one")
            .unwrap()
            .bind_resource(
                BindRequest {
                    capability: &capability,
                    operation: &operation,
                },
                exact.clone(),
            )
            .unwrap()
    };
    let read = SnapshotRead {
        offset: 7,
        length: NonZeroUsize::new(6).unwrap(),
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    let bytes = b"header-abcdef-tail";
    let mut request = NativeSnapshotSubmission {
        resource: &neighbor,
        binding: binding(&mut runtime),
        idempotency: NonZeroU64::MIN,
        read,
        snapshot: bytes,
        deadline,
    };
    assert!(matches!(
        runtime.submit_native_snapshot(&one, b"app-one", request),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    request = NativeSnapshotSubmission {
        resource: &exact,
        binding: binding(&mut runtime),
        idempotency: NonZeroU64::MIN,
        read: SnapshotRead {
            offset: usize::MAX,
            ..read
        },
        snapshot: bytes,
        deadline,
    };
    assert!(matches!(
        runtime.submit_native_snapshot(&one, b"app-one", request),
        Err(TaskError::Unsupported)
    ));
    let oversized = [0_u8; 1025];
    request = NativeSnapshotSubmission {
        resource: &exact,
        binding: binding(&mut runtime),
        idempotency: NonZeroU64::MIN,
        read: SnapshotRead {
            offset: 0,
            length: NonZeroUsize::new(oversized.len()).unwrap(),
        },
        snapshot: &oversized,
        deadline,
    };
    assert!(matches!(
        runtime.submit_native_snapshot(&one, b"app-one", request),
        Err(TaskError::Full)
    ));

    let admitted = binding(&mut runtime);
    let ticket = runtime
        .submit_native_snapshot(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: admitted,
                idempotency: NonZeroU64::MIN,
                read,
                snapshot: bytes,
                deadline,
            },
        )
        .unwrap();
    assert_eq!(
        runtime
            .client(&one, b"app-one")
            .unwrap()
            .read_snapshot_result(&exact, &ticket),
        Ok(None)
    );
    assert_eq!(
        runtime
            .client(&two, b"app-two")
            .unwrap()
            .read_snapshot_result(&exact, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&one, b"app-one", &exact, &ticket)
        .unwrap()
    else {
        panic!("the admitted scoped read did not start");
    };
    assert_eq!(runtime.native_usage().memory_reserved_bytes, 6);
    assert_eq!(
        runtime.finish_native_for_resource(&one, b"app-one", &exact, &attempt),
        Ok(TaskState::Completed)
    );
    assert_eq!(runtime.native_usage().memory_reserved_bytes, 0);

    let repeated = binding(&mut runtime);
    let prior = runtime
        .submit_native_snapshot(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: repeated,
                idempotency: NonZeroU64::MIN,
                read,
                snapshot: bytes,
                deadline,
            },
        )
        .unwrap();
    assert!(matches!(
        runtime.start_native_for_resource(&one, b"app-one", &exact, &prior),
        Ok(Start::Unchanged(TaskState::Completed))
    ));
    let altered = binding(&mut runtime);
    assert!(matches!(
        runtime.submit_native_snapshot(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: altered,
                idempotency: NonZeroU64::MIN,
                read,
                snapshot: b"header-changed",
                deadline,
            }
        ),
        Err(TaskError::Conflict)
    ));
    let mut owner = runtime.client(&one, b"app-one").unwrap();
    assert_eq!(
        owner
            .read_snapshot_result(&exact, &ticket)
            .unwrap()
            .unwrap()
            .as_ref(),
        b"abcdef"
    );
    let output = owner
        .read_snapshot_output(&exact, &ticket)
        .unwrap()
        .unwrap();
    let expected_sha: [u8; 32] = <sha2::Sha256 as sha2::Digest>::digest(b"abcdef").into();
    assert_eq!(output.bytes.as_ref(), b"abcdef");
    assert_eq!(output.receipt.resource, exact);
    assert_eq!(output.receipt.offset, 7);
    assert_eq!(output.receipt.length, 6);
    assert_eq!(output.receipt.requested_length, 6);
    assert_eq!(output.receipt.mode, SnapshotReadMode::Exact);
    assert!(!output.receipt.end_of_snapshot);
    assert_eq!(output.receipt.task_revision, 3);
    assert_eq!(output.receipt.sha256, expected_sha);
    auth.verifier.enabled.set(false);
    assert_eq!(
        owner.read_snapshot_result(&exact, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert!(matches!(
        owner.read_snapshot_output(&exact, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    ));
    auth.verifier.enabled.set(true);

    let preview_binding = |runtime: &mut LocalRuntime<'_>| {
        runtime
            .client(&one, b"app-one")
            .unwrap()
            .bind_resource(
                BindRequest {
                    capability: &capability,
                    operation: &preview,
                },
                exact.clone(),
            )
            .unwrap()
    };
    let tiny = b"tiny";
    let preview_window = SnapshotRead {
        offset: 0,
        length: NonZeroUsize::new(32_768).unwrap(),
    };
    let checked_preview = preview_binding(&mut runtime);
    assert!(matches!(
        runtime.submit_native_snapshot(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: checked_preview,
                idempotency: NonZeroU64::new(2).unwrap(),
                read: preview_window,
                snapshot: tiny,
                deadline,
            },
        ),
        Err(TaskError::Unsupported)
    ));
    let requested_preview = preview_binding(&mut runtime);
    let preview_ticket = runtime
        .submit_native_snapshot_preview(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: requested_preview,
                idempotency: NonZeroU64::new(2).unwrap(),
                read: preview_window,
                snapshot: tiny,
                deadline,
            },
        )
        .unwrap();
    let Start::Started(active) = runtime
        .start_native_for_resource(&one, b"app-one", &exact, &preview_ticket)
        .unwrap()
    else {
        panic!("the tiny preview did not start");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&one, b"app-one", &exact, &active),
        Ok(TaskState::Completed)
    );
    let preview_result = runtime
        .client(&one, b"app-one")
        .unwrap()
        .read_snapshot_output(&exact, &preview_ticket)
        .unwrap()
        .unwrap();
    assert_eq!(preview_result.bytes.as_ref(), tiny);
    assert_eq!(preview_result.receipt.mode, SnapshotReadMode::Preview);
    assert_eq!(preview_result.receipt.requested_length, 32_768);
    assert_eq!(preview_result.receipt.length, tiny.len());
    assert!(preview_result.receipt.end_of_snapshot);

    let eof_read = SnapshotRead {
        offset: tiny.len(),
        ..preview_window
    };
    let eof_binding = preview_binding(&mut runtime);
    let eof = runtime
        .submit_native_snapshot_preview(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: eof_binding,
                idempotency: NonZeroU64::new(3).unwrap(),
                read: eof_read,
                snapshot: tiny,
                deadline,
            },
        )
        .unwrap();
    let Start::Started(active) = runtime
        .start_native_for_resource(&one, b"app-one", &exact, &eof)
        .unwrap()
    else {
        panic!("the EOF preview did not start");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&one, b"app-one", &exact, &active),
        Ok(TaskState::Completed)
    );
    let eof_result = runtime
        .client(&one, b"app-one")
        .unwrap()
        .read_snapshot_output(&exact, &eof)
        .unwrap()
        .unwrap();
    assert!(eof_result.bytes.is_empty());
    assert!(eof_result.receipt.end_of_snapshot);
    for invalid in [
        SnapshotRead {
            offset: tiny.len() + 1,
            ..preview_window
        },
        SnapshotRead {
            offset: 0,
            length: NonZeroUsize::new(32_769).unwrap(),
        },
    ] {
        let b = preview_binding(&mut runtime);
        assert!(matches!(
            runtime.submit_native_snapshot_preview(
                &one,
                b"app-one",
                NativeSnapshotSubmission {
                    resource: &exact,
                    binding: b,
                    idempotency: NonZeroU64::new(4).unwrap(),
                    read: invalid,
                    snapshot: tiny,
                    deadline,
                },
            ),
            Err(TaskError::Unsupported)
        ));
    }
    let b = preview_binding(&mut runtime);
    assert!(matches!(
        runtime.submit_native_snapshot_preview(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: b,
                idempotency: NonZeroU64::new(3).unwrap(),
                read: SnapshotRead {
                    length: NonZeroUsize::MIN,
                    ..eof_read
                },
                snapshot: tiny,
                deadline,
            },
        ),
        Err(TaskError::Conflict)
    ));

    // The trusted capture service returned only this window from a larger
    // resource. Its source offset is not an index into a complete copy.
    let window = SnapshotRead {
        offset: 4096,
        length: NonZeroUsize::new(4).unwrap(),
    };
    let key = NonZeroU64::new(100).unwrap();
    let submit_window = |runtime: &mut LocalRuntime<'_>, read, key, bytes: &[u8]| {
        let binding = preview_binding(runtime);
        runtime.submit_native_captured_preview(
            &one,
            b"app-one",
            NativeCapturedPreviewSubmission {
                resource: &exact,
                binding,
                idempotency: key,
                read,
                bytes,
                deadline,
            },
        )
    };
    assert!(matches!(
        submit_window(&mut runtime, window, key, b"extra"),
        Err(TaskError::Unsupported)
    ));
    assert!(matches!(
        submit_window(
            &mut runtime,
            SnapshotRead {
                offset: usize::MAX,
                ..window
            },
            key,
            b""
        ),
        Err(TaskError::Unsupported)
    ));
    let exact_only = binding(&mut runtime);
    assert!(matches!(
        runtime.submit_native_captured_preview(
            &one,
            b"app-one",
            NativeCapturedPreviewSubmission {
                resource: &exact,
                binding: exact_only,
                idempotency: key,
                read: window,
                bytes: b"XYZ",
                deadline,
            },
        ),
        Err(TaskError::Unsupported)
    ));
    let captured = submit_window(&mut runtime, window, key, b"XYZ").unwrap();
    let replay = submit_window(&mut runtime, window, key, b"XYZ").unwrap();
    assert!(matches!(
        submit_window(&mut runtime, window, key, b"XYW"),
        Err(TaskError::Conflict)
    ));
    let mut complete = vec![0; window.offset];
    complete.extend_from_slice(b"XYZ");
    let full_binding = preview_binding(&mut runtime);
    assert!(matches!(
        runtime.submit_native_snapshot_preview(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: full_binding,
                idempotency: key,
                read: window,
                snapshot: &complete,
                deadline,
            },
        ),
        Err(TaskError::Conflict)
    ));
    for (ticket, bytes) in [
        (captured, b"XYZ".as_slice()),
        (
            submit_window(&mut runtime, window, NonZeroU64::new(101).unwrap(), b"").unwrap(),
            b"".as_slice(),
        ),
    ] {
        let Start::Started(attempt) = runtime
            .start_native_for_resource(&one, b"app-one", &exact, &ticket)
            .unwrap()
        else {
            panic!("an authorized bounded capture must start");
        };
        assert_eq!(
            runtime.finish_native_for_resource(&one, b"app-one", &exact, &attempt),
            Ok(TaskState::Completed)
        );
        let output = runtime
            .client(&one, b"app-one")
            .unwrap()
            .read_snapshot_output(&exact, &ticket)
            .unwrap()
            .unwrap();
        assert_eq!(output.bytes.as_ref(), bytes);
        assert_eq!(output.receipt.offset, 4096);
        assert_eq!(output.receipt.requested_length, 4);
        assert_eq!(output.receipt.mode, SnapshotReadMode::CapturedPreview);
        assert!(!output.receipt.end_of_snapshot);
    }
    assert!(matches!(
        runtime.start_native_for_resource(&one, b"app-one", &exact, &replay),
        Ok(Start::Unchanged(TaskState::Completed))
    ));

    // Pinned exact readback neither accepts a short preview nor reuses a
    // previous receipt if the trusted identity changed with identical bytes.
    let pin = [19; 32];
    let exact_key = NonZeroU64::new(102).unwrap();
    let submit_pinned =
        |runtime: &mut LocalRuntime<'_>, supplied: &[u8], expected, verified, preview_grant| {
            let scoped = if preview_grant {
                preview_binding(runtime)
            } else {
                binding(runtime)
            };
            runtime.submit_native_captured_exact(
                &one,
                b"app-one",
                NativeCapturedExactSubmission {
                    window: NativeCapturedPreviewSubmission {
                        resource: &exact,
                        binding: scoped,
                        idempotency: exact_key,
                        read: window,
                        bytes: supplied,
                        deadline,
                    },
                    expected_file_identity: expected,
                    verified_file_identity: verified,
                },
            )
        };
    for (bytes, expected, verified, preview_grant) in [
        (b"XYZ".as_slice(), pin, pin, false),
        (b"WXYZ".as_slice(), pin, [20; 32], false),
        (b"WXYZ".as_slice(), [0; 32], [0; 32], false),
        (b"WXYZ".as_slice(), pin, pin, true),
    ] {
        assert!(matches!(
            submit_pinned(&mut runtime, bytes, expected, verified, preview_grant),
            Err(TaskError::Unsupported)
        ));
    }
    let pinned = submit_pinned(&mut runtime, b"WXYZ", pin, pin, false).unwrap();
    assert!(matches!(
        submit_pinned(&mut runtime, b"WXYZ", [20; 32], [20; 32], false),
        Err(TaskError::Conflict)
    ));
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&one, b"app-one", &exact, &pinned)
        .unwrap()
    else {
        panic!("a verified exact window should start");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&one, b"app-one", &exact, &attempt),
        Ok(TaskState::Completed)
    );
    let exact_output = runtime
        .client(&one, b"app-one")
        .unwrap()
        .read_snapshot_output(&exact, &pinned)
        .unwrap()
        .unwrap();
    assert_eq!(exact_output.bytes.as_ref(), b"WXYZ");
    assert_eq!(exact_output.receipt.offset, window.offset);
    assert_eq!(
        exact_output.receipt.mode,
        SnapshotReadMode::CapturedExact { file_identity: pin }
    );
    assert!(!exact_output.receipt.end_of_snapshot);

    // A fenced app's retained bytes must no longer consume another
    // authorized app's byte budget. No backing path or provider is involved.
    let active_binding = preview_binding(&mut runtime);
    let active = runtime
        .submit_native_snapshot_preview(
            &one,
            b"app-one",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: active_binding,
                idempotency: NonZeroU64::new(4).unwrap(),
                read: preview_window,
                snapshot: tiny,
                deadline,
            },
        )
        .unwrap();
    let Start::Started(active_attempt) = runtime
        .start_native_for_resource(&one, b"app-one", &exact, &active)
        .unwrap()
    else {
        panic!("fixture preview must hold the native reservation");
    };
    let whole = [7u8; 1024];
    let admit_other = |runtime: &mut LocalRuntime<'_>, request: NonZeroU64, until: Instant| {
        let approved = runtime
            .client(&two, b"app-two")
            .unwrap()
            .bind_resource(
                BindRequest {
                    capability: &capability,
                    operation: &operation,
                },
                exact.clone(),
            )
            .unwrap();
        runtime.submit_native_snapshot(
            &two,
            b"app-two",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: approved,
                idempotency: request,
                read: SnapshotRead {
                    offset: 0,
                    length: NonZeroUsize::new(whole.len()).unwrap(),
                },
                snapshot: &whole,
                deadline: until,
            },
        )
    };
    assert!(matches!(
        admit_other(&mut runtime, NonZeroU64::MIN, deadline),
        Err(TaskError::Full)
    ));
    assert!(
        runtime
            .retire_client(&one, b"app-two", NonZeroU64::MIN)
            .is_err()
    );
    assert!(matches!(
        admit_other(&mut runtime, NonZeroU64::MIN, deadline),
        Err(TaskError::Full)
    ));
    assert_eq!(
        runtime.native_usage().memory_reserved_bytes,
        tiny.len() as u64
    );

    let retired = runtime
        .retire_client(&one, b"app-one", NonZeroU64::MIN)
        .unwrap();
    assert_eq!(retired.native_cleanup.cancelled, 1);
    assert_eq!(retired.native_cleanup.pending, 0);
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert!(runtime.client(&one, b"app-one").is_err());
    assert!(
        runtime
            .finish_native_for_resource(&one, b"app-one", &exact, &active_attempt)
            .is_err()
    );
    let ends = Instant::now() + Duration::from_millis(900);
    let other = admit_other(&mut runtime, NonZeroU64::MIN, ends).unwrap();
    let Start::Started(other_attempt) = runtime
        .start_native_for_resource(&two, b"app-two", &exact, &other)
        .unwrap()
    else {
        panic!("the independently authorized app must have capacity");
    };
    assert_eq!(
        runtime.finish_native_for_resource(&two, b"app-two", &exact, &other_attempt),
        Ok(TaskState::Completed)
    );
    let mut other_client = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        other_client.read_snapshot_result(&exact, &ticket),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(
        other_client
            .read_snapshot_result(&exact, &other)
            .unwrap()
            .unwrap()
            .as_ref(),
        &whole
    );
    let next_id = NonZeroU64::new(2).unwrap();
    assert!(matches!(
        admit_other(&mut runtime, next_id, deadline),
        Err(TaskError::Full)
    ));
    // Wait to the actual monotonic deadline, never a guessed ordering.
    while Instant::now() < ends {
        std::thread::sleep(ends.saturating_duration_since(Instant::now()));
    }
    let pending = admit_other(&mut runtime, next_id, deadline).unwrap();
    assert!(matches!(
        admit_other(&mut runtime, NonZeroU64::MIN, deadline),
        Err(TaskError::Deadline)
    ));
    let mut app = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        app.read_snapshot_result(&exact, &other),
        Err(TaskError::Deadline)
    );
    assert_eq!(
        app.snapshot_for_resource(&exact, &other).unwrap().state,
        TaskState::Completed
    );
    assert_eq!(app.read_snapshot_result(&exact, &pending), Ok(None));

    // Cancellation releases the queued byte budget, but keeps the exact
    // idempotency tombstone and never makes the old payload retrievable.
    let fresh_id = NonZeroU64::new(3).unwrap();
    assert!(matches!(
        admit_other(&mut runtime, fresh_id, deadline),
        Err(TaskError::Full)
    ));
    let mut app = runtime.client(&two, b"app-two").unwrap();
    app.cancel_for_resource(&exact, &pending).unwrap();
    assert_eq!(app.read_snapshot_result(&exact, &pending), Ok(None));
    let replay = admit_other(&mut runtime, next_id, deadline).unwrap();
    let mut app = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        app.snapshot_for_resource(&exact, &replay).unwrap().state,
        TaskState::Cancelled
    );
    let changed = [8u8; 1024];
    let approved = app
        .bind_resource(
            BindRequest {
                capability: &capability,
                operation: &operation,
            },
            exact.clone(),
        )
        .unwrap();
    assert!(matches!(
        runtime.submit_native_snapshot(
            &two,
            b"app-two",
            NativeSnapshotSubmission {
                resource: &exact,
                binding: approved,
                idempotency: next_id,
                read: SnapshotRead {
                    offset: 0,
                    length: NonZeroUsize::new(changed.len()).unwrap(),
                },
                snapshot: &changed,
                deadline,
            },
        ),
        Err(TaskError::Conflict)
    ));
    let fresh = admit_other(&mut runtime, fresh_id, deadline).unwrap();
    let mut app = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        app.snapshot_for_resource(&exact, &fresh).unwrap().state,
        TaskState::Queued
    );
    let Start::Started(attempt) = runtime
        .start_native_for_resource(&two, b"app-two", &exact, &fresh)
        .unwrap()
    else {
        panic!("the fresh capture did not start");
    };
    auth.deny_after.set(Some(1));
    assert_eq!(
        runtime.finish_native_for_resource(&two, b"app-two", &exact, &attempt),
        Err(TaskError::Binding(BindingError::Denied))
    );
    assert_eq!(auth.deny_after.get(), None);
    assert_eq!(runtime.native_usage().active_reservations, 0);

    let replay = admit_other(&mut runtime, fresh_id, deadline).unwrap();
    let mut client = runtime.client(&two, b"app-two").unwrap();
    assert_eq!(
        client.snapshot_for_resource(&exact, &replay).unwrap().state,
        TaskState::Failed
    );
    assert_eq!(client.read_snapshot_result(&exact, &replay), Ok(None));
    let _distinct = admit_other(&mut runtime, NonZeroU64::new(4).unwrap(), deadline).unwrap();
}

#[test]
fn deployment_pin_rejects_a_replaced_identical_manifest_and_unrelated_proofs() {
    let authority = FixtureAuthority::enabled();
    let (mut runtime, one, two) = setup(&authority);
    let initial = runtime.inspect_client_deployment(&one, b"app-one").unwrap();
    let pin = &initial.registration;
    let mut wrong = pin.clone();
    wrong.manifest_fingerprint = two.fingerprint().unwrap();
    assert_ne!(wrong.manifest_fingerprint, pin.manifest_fingerprint);
    assert_eq!(
        runtime.inspect_pinned_deployment(&one, b"app-one", &wrong),
        Err(BootstrapError::Denied)
    );
    assert_eq!(
        runtime.inspect_pinned_deployment(&one, b"app-two", pin),
        Err(BootstrapError::Denied)
    );
    runtime
        .replace_client(one.clone(), b"app-one", pin.deployment_revision)
        .unwrap();
    assert_eq!(
        runtime.inspect_pinned_deployment(&one, b"app-one", pin),
        Err(BootstrapError::Denied)
    );
    assert!(matches!(
        runtime.client_for_pinned_deployment(&one, b"app-one", pin),
        Err(BootstrapError::Denied)
    ));
    assert!(runtime.client(&two, b"app-two").is_ok());
    let current = runtime.inspect_client_deployment(&one, b"app-one").unwrap();
    let mut updated = pin.clone();
    updated.deployment_revision = current.registration.deployment_revision;
    authority.enabled.set(false);
    assert!(matches!(
        runtime.client_for_pinned_deployment(&one, b"app-two", &updated),
        Err(BootstrapError::Denied)
    ));
    let pinned = runtime
        .client_for_pinned_deployment(&one, b"app-one", &updated)
        .unwrap();
    let requirement = &one.requirements[0];
    assert!(
        pinned
            .bind(BindRequest {
                capability: &requirement.capability,
                operation: requirement.operations.first().unwrap(),
            })
            .is_err()
    );
    assert_eq!(
        runtime.inspect_pinned_deployment(&one, b"app-one", &updated),
        Ok(current)
    );
}

#[test]
fn qualification_loss_while_draining_cleans_up_without_reopening_ids() {
    use mini_horizon_v2::local_runtime::ProviderHealthUpdate;

    let authority = FixtureAuthority::enabled();
    let (mut runtime, app, _) = setup(&authority);
    let tenant = TenantId::new("fixture.tenant").unwrap();
    let provider = ProviderId::new("arcum.host.native").unwrap();
    let enabled = NonZeroU64::new(2).unwrap();
    let draining = NonZeroU64::new(3).unwrap();
    let disabled = NonZeroU64::new(4).unwrap();
    let ticket = submit(&mut runtime, &app, b"app-one", 1, 8);
    let Start::Started(attempt) = runtime.start_native(&app, b"app-one", &ticket).unwrap() else {
        panic!("fixture must hold one native slot");
    };
    assert_eq!(
        runtime
            .configure()
            .1
            .transition(&tenant, &provider, enabled, ProviderState::Draining),
        Ok(draining)
    );
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, draining, true, true),
        Ok(ProviderHealthUpdate {
            provider_generation: draining,
            disabled_by_observation: false,
            native_cleanup: NativeCleanup::default(),
        })
    );
    assert_eq!(runtime.native_usage().active_reservations, 1);
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, draining, false, false),
        Ok(ProviderHealthUpdate {
            provider_generation: disabled,
            disabled_by_observation: true,
            native_cleanup: NativeCleanup {
                cancelled: 1,
                pending: 0
            },
        })
    );
    assert_eq!(runtime.native_usage().active_reservations, 0);
    assert_eq!(
        runtime.finish_native(&app, b"app-one", &attempt),
        Err(TaskError::Binding(BindingError::Stale))
    );
    assert_eq!(
        runtime.observe_provider_health(&tenant, &provider, draining, true, true),
        Err(BindingError::Stale)
    );
    assert!(
        !runtime
            .observe_provider_health(&tenant, &provider, disabled, true, true)
            .unwrap()
            .disabled_by_observation
    );
    let req = &app.requirements[0];
    let ask = || BindRequest {
        capability: &req.capability,
        operation: req.operations.first().unwrap(),
    };
    assert!(matches!(
        runtime.client(&app, b"app-one").unwrap().bind(ask()),
        Err(BindingError::Denied)
    ));
    assert_eq!(
        runtime
            .configure()
            .1
            .transition(&tenant, &provider, disabled, ProviderState::Enabled),
        Ok(NonZeroU64::new(5).unwrap())
    );
    let mut client = runtime.client(&app, b"app-one").unwrap();
    let binding = client.bind(ask()).unwrap();
    assert!(matches!(
        client.submit(
            binding,
            NonZeroU64::MIN,
            CheckedAdd { left: 8, right: 1 },
            Instant::now() + Duration::from_secs(5)
        ),
        Err(TaskError::Binding(BindingError::Stale))
    ));
    let _ = submit(&mut runtime, &app, b"app-one", 2, 8);
}
