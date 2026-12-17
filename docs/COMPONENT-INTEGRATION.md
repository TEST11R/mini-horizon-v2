# Mini Horizon V2 component integration map

Read this when you need to add an app, modify a provider, or decide which machine needs a component. Start with the [client app quickstart](CLIENT-APP-QUICKSTART.md) for the runnable local example. The map distinguishes **implemented and tested in a lab** from **designed or awaiting qualification**. A component being on this map is not permission to activate it.

| Component | Where it runs | Who owns activation and removal | Current evidence |
| --- | --- | --- | --- |
| App UI and client adapter | UI on the user's device; trusted Rust V2 embedding or host adapter at the runtime boundary | App team ships its UI/adapter. The embedding owns its endpoint and admission. Removing one app does not stop Mini Horizon or remove shared providers. | In-process multi-app fixture; no generic client transport shipped here |
| Application Client Catalogue and manifest | Mini Horizon runtime; installed registration backed by its existing independent authority | App declares requirements; installer/authority controls installed revisions; host opens and fences the local view | Lab enrollment, attach, upgrade and scope checks |
| Capability catalogue and binding policy | Mini Horizon runtime, not inside each app or provider | Runtime operator owns compatible providers, qualification and enablement; authority owns grants | Deterministic planning and exact resource binding lab checks |
| Provider package, driver and health | Native driver at the execution source; optional isolated provider on the host that exercises the capability | Provider team ships its package; host operator verifies, activates, drains, disables and removes it | Package/health/peer checks; general isolated invocation not qualified |
| Native host and tasks | Mini Horizon's own host, the default target | Trusted embedding configures capacity, captures input and drives attempts | In-memory native execution and negative scope tests |
| Remote workforce | Optional separate execution host/device | Worker owner operates the qualified worker; Arcum Horizon assigns workforce access; Mini Horizon fences individual attempts | Architecture only; no remote placement or worker installer in this build |
| Identity, grants and SSDB recovery | Trusted Auth/policy service and trusted SSDB storage/service, separate from app UI | Authority owners issue/revoke credentials and grants; storage operator owns restore and reconciliation | Trait, storage and compatibility evidence; no qualified general V2 recovery or Auth service activation |
| SDK, app release and enrollment | SDK on build/embedding host; application artifacts and enrollment on their designated app hosts | SDK release owner signs V2 source SDK; each app owns its installer/enrollment; deployment operator approves activation and rollback | Signed offline stage, reverify and inactive artifact restore; no production cutover proven |

## App UI and adapter

Keep product behavior in the app: for Terminal, that includes UI, Ship/device selection and applicable policy requests. The trusted adapter converts that selection to an exact app resource and invokes [`LocalRuntime` / `LocalClient`](../src/local_runtime.rs). A different app can call the same Rust boundary with its own identity, manifest and grant; it does not adopt Terminal's adapter, Ship semantics or secrets. UI-only devices do not need a copy of the native provider, SDK or worker.

You can change presentation and product workflows or add a host adapter without making the application part of the core. An adapter must authenticate callers, derive resource scope from trusted state, keep `configure()` and native driver handles private, and propagate denial or unavailable status. The Rust structs are not a stable cross-process ABI. A separate service transport requires its own reviewed contract; no generic HTTP, WebSocket, MCP or browser protocol is implied here. The app team owns starting/stopping its UI and adapter; the runtime operator decides whether the embedding can admit app requests. Removing the adapter does not remove the runtime.

**Check:** [`ordinary_local_composition_serves_scoped_clients_without_a_remote_worker`](../tests/local_runtime.rs) exercises two non-Terminal lab clients on one runtime.
<!-- test-ref: tests/local_runtime.rs#ordinary_local_composition_serves_scoped_clients_without_a_remote_worker -->

## Application Client Catalogue and manifest

Build the app's exact [typed manifest and version requirements](../src/bootstrap.rs); keep namespaced capability and operation IDs separate from an app's identity. A manifest change can affect required coverage, compatibility and the fingerprint. Discovery or registration never grants an operation. The app team proposes the manifest; a trusted installer owns authoritative deployment revisions and the host retains the local catalogue projection in [`registry.rs`](../src/registry.rs). Do not embed persistent grants or secrets in the manifest.

`enroll_client` is local registration; `attach_installed_client` compares a fresh external view against a separately obtained pin. For installed upgrades, `advance_installed_client` compares old and new pins, preserves the authority's exact forward revision and fences only the old app's native work. A stale or retired pin cannot be reused after cutover. The external installer retires imported registrations; local retire/replace APIs are not a substitute. Recheck grants after the cutover and reconcile external outcomes independently.

**Check:** [`installed_registration_does_not_grant_operations` and `authoritative_cutover_fences_only_old_native_work_and_never_grants_access`](../tests/installed_registration.rs).
<!-- test-ref: tests/installed_registration.rs#installed_registration_does_not_grant_operations -->
<!-- test-ref: tests/installed_registration.rs#authoritative_cutover_fences_only_old_native_work_and_never_grants_access -->

## Capability catalogue, policy and binding

Express new abilities through reviewed versioned [capability/provider contracts](../src/contracts.rs); require a compatible contract and ready dependencies. An incompatible semantic change needs a new contract major, not reuse of the old ID/version with different behavior. The runtime operator owns provider registration/enablement and resource-required rules via [`BindingManager`](../src/bindings.rs); a provider or app cannot grant itself access. Even if providers are shared, bindings and resources belong to an authenticated tenant/app/revision and should name exact resource generations for resource-scoped operations. A ready candidate and a resource binding are separate facts.

The host may explicitly disable a provider or replace a disabled generation. That invalidates old handles and cleans up matching **local** native work using [`LocalRuntime`](../src/local_runtime.rs); it does not shut down any external process or prove closure. Stop new admissions before removal and avoid disrupting other apps using shared providers.

**Checks:** [`app_wide_grants_do_not_authorize_resource_only_operations` and `provider_metadata_and_generation_replace_together_only_when_disabled`](../tests/local_runtime.rs).
<!-- test-ref: tests/local_runtime.rs#app_wide_grants_do_not_authorize_resource_only_operations -->
<!-- test-ref: tests/local_runtime.rs#provider_metadata_and_generation_replace_together_only_when_disabled -->

## Provider package, execution driver and health

The provider author may implement a compatible capability outside core without changing app policy. Built-ins are trusted code and require a reviewed core release; do not load third-party native libraries into that process. The [extension design](EXTENSIBILITY-CONTRACT.md) calls for independently packaged, versioned, least-privilege providers with authenticated bounded IPC. It does not promise that arbitrary wheels, WASM, MCP plugins, OS plug-ins or shell scripts can be loaded today.

The current [package verifier and quarantine](../src/provider_package.rs), [launch approval/audit contract](../src/provider_package/launch.rs) and [health supervisor](../src/provider_package/supervised_health.rs) keep signature verification, inert staging, approval and health separate. [Provider wire code](../src/provider_wire.rs) implements bounded health framing; do not infer a general invocation ABI or network API from it. A compatible external package can be verified and staged without activation; its host must supply and qualify the real isolated launch path, validate the peer and enforce deadlines, scope and limits. The runtime operator manages activation and drain, then removes an obsolete package after references and data ownership are resolved. Successful health is neither execution permission nor evidence that a previously launched effect ended.

### File drivers: enrollment, OS access and app grants are separate

- **Enrollment** identifies a device. For Terminal's File Manager, the administrator-issued enrollment token is the source of the driver grant. Successful redemption records the token's explicitly granted scope for that device and connector generation; a missing, revoked or mismatched grant keeps File Manager unavailable. Root invocation can install a service but does not prove this authorization. The token is not a reusable root credential or approval of a particular file operation. This Terminal policy is not a requirement that every V2 app has a privileged driver, and the Terminal grant path still needs implementation and testing.
- **Host access** is restricted to the driver's dedicated service identity and explicitly provisioned directory or device scope. Ordinary paths need no root driver; protected paths stay unavailable unless a system administrator explicitly delegates the needed access. Do not pass arbitrary `sudo` commands through the driver.
- **Operation grants** are checked separately for the app and exact resource, operation and generation. Copy requires source read and destination write, plus authorization for the specific approved pair; it does not allow deleting the source. For future mutations, verify the target identity and outcome independently before reporting success. This is a contract, not a claim that V2 write, copy or delete is already enabled.

**Adapter contract fixture:** [The two non-Terminal app tests](../tests/file_mutation_contract.rs) prove the scoped grants and separate copy-pair check using existing V2 APIs. They do not perform filesystem mutations or qualify Terminal's enrollment gate.
<!-- test-ref: tests/file_mutation_contract.rs#registration_and_read_permission_do_not_grant_file_mutations -->
<!-- test-ref: tests/file_mutation_contract.rs#bounded_copy_needs_both_exact_resource_roles_and_separate_pair_approval -->

**Checks:** [`tampered_manifest_or_bytes_fails_closed`](../tests/provider_package.rs), [`socketpair_accepts_exact_kernel_credentials_not_caller_supplied_identity`](../tests/provider_peer.rs), and [`no_response_returns_deadline_and_closes_instead_of_hanging`](../tests/provider_health_socket.rs). The [Bubblewrap isolation probe](../ci/check-provider-isolation.sh) and [isolated peer fixture](../ci/check-provider-isolated-peer.sh) need an authorized suitable Linux host; build or health passes do not substitute for that gate. In the restricted cloud lab the probe stopped at Bubblewrap loopback setup, not at a successful isolated launch.
<!-- test-ref: tests/provider_package.rs#tampered_manifest_or_bytes_fails_closed -->
<!-- test-ref: tests/provider_peer.rs#socketpair_accepts_exact_kernel_credentials_not_caller_supplied_identity -->
<!-- test-ref: tests/provider_health_socket.rs#no_response_returns_deadline_and_closes_instead_of_hanging -->

## Native host, bounded reads and task lifecycle

The trusted host driver runs at the execution source and supplies already captured, bounded bytes. It validates source identity and access independently; the core does not open a path from the app. The [native host](../src/native_host.rs) tracks reservations and the [native queue](../src/tasks.rs) handles deadline, exact target, progress, idempotency and result checks in memory. Current built-ins are checked arithmetic and scoped snapshot reads (`read-slice` and `read-preview`); no generic command, upload or remove. Keep preview distinct from exact bytes and do not assert source EOF from a window-only preview. A snapshot digest is local integrity metadata, not signed origin or independent closure.

The runtime owns capacity and native lifecycle; the embedding may drive, cancel or expire only the appropriate local attempt. Preserve exact grant and generation checks when modifying a driver, and do not widen the source filesystem, process or network access. The read-only [example](../examples/client_native_read.rs) uses immutable in-memory bytes, not a real filesystem or production authority. These tasks are not durable across process restart.

**Checks:** [`bounded_native_byte_result_requires_exact_fresh_resource_authority` and `one_app_cancellation_leaves_the_other_running_native_reservation_intact`](../tests/local_runtime.rs), plus [`cancelled_expired_and_foreign_reservations_cannot_close_new_work`](../tests/native_host.rs).
<!-- test-ref: tests/local_runtime.rs#bounded_native_byte_result_requires_exact_fresh_resource_authority -->
<!-- test-ref: tests/local_runtime.rs#one_app_cancellation_leaves_the_other_running_native_reservation_intact -->
<!-- test-ref: tests/native_host.rs#cancelled_expired_and_foreign_reservations_cannot_close_new_work -->

## Optional remote worker

A remote worker is neither an app-facing adapter nor the default `NativeHost`. Only an execution device offering optional remote capacity would need a qualified worker runtime/adapter. The [workforce contract](WORKFORCE-INTEGRATION.md) calls for a current Arcum Horizon assignment and workforce lease for that exact tenant/zone/worker, plus a separate Mini Horizon task lease for the attempt. Both are needed alongside destination authorization. A socket, heartbeat or old lease is not permission to act. Device owner and runtime operator coordinate draining before removing a worker; lease expiry alone does not establish termination.

**Check:** [`default_placement_is_native_host`](../src/lib.rs). There is no remote placement variant, end-to-end remote dispatch test, or automatic device enrollment path in this V2 core. Work on those parts belongs in the separately versioned workforce and transport contracts, not a Terminal-specific exception or a fallback when native access is denied. Production ANP transport, canonical AMF policy and ZERO execution are not qualified by this core.
<!-- test-ref: src/lib.rs#default_placement_is_native_host -->

## Auth, operation grants and SSDB recovery

The trusted embedding provides [`AppVerifier`](../src/bootstrap.rs) and [`OperationAuthority`](../src/bindings.rs); installed-app evidence, resource grants and provider launch approval are separate checks. Test doubles are for local validation only. Integrate through approved authority services and exact current evidence. Do not retain passwords or tokens in app manifests, expose proofs in logs, or issue synthetic grants when the authority is unavailable. Revocation must stay effective after restore; ownership and rotation stay with the authority operator.

The [recovery module](../src/recovery.rs) plans fencing and reconciles exact receipts with separately observed closure. It has no power to authorize replay, result disclosure or arbitrary durable writes. Storage operators should use supported SSDB backup/restore and test against disposable state before any cutover. A fresh epoch does not establish that a former queued task never dispatched; unknown outcomes require reconciliation. Native storage and pinned client fixtures qualify bounded behavior, not an enrolled production adapter.

**Checks:** [The exact dispatch confirmation tests](../tests/recovery.rs) include `receipt_and_independent_closure_are_required_for_exact_dispatch` and `restore_plan_never_requeues_older_epoch_work_even_if_it_looks_queued`. The [pinned SSDB storage check](../ci/check-ssdb-storage.sh) uses disposable files, and the [pinned service check](../ci/check-ssdb-service.sh) defaults to compile/parity only. Live SSDB and isolated-provider runs are explicit separate gates.
<!-- test-ref: tests/recovery.rs#receipt_and_independent_closure_are_required_for_exact_dispatch -->
<!-- test-ref: tests/recovery.rs#restore_plan_never_requeues_older_epoch_work_even_if_it_looks_queued -->

## Release SDK, app packaging and enrollment

A [signed V2 SDK stage](SDK-OFFLINE-INSTALL.md) is a source dependency, not an installed daemon. The V2 release owner verifies the approved artifact/signature/digest/version; an app release owner stages its binaries under a new dedicated prefix and owns the app's own installer, credential flow and activation. Terminal's enrollment shell script enrolls its Terminal component only; it does not install V2 or an optional remote worker. Never hide a legacy uninstall, data wipe, provider removal or credential fallback in enrollment.

Before activation or retirement, separately qualify app identity, selected backend, resource permissions, and any required recovery or rollback. Activation and uninstall are operator choices; preserve existing installations, signed artifacts, data and backups unless removal is independently authorized. A rollback to previously reviewed binaries does not justify moving the deployment revision backwards or restoring stale grants. The [offline pair check](../ci/check-offline-pair.sh) stages and recovers inactive artifacts and checks that failures do not replace existing prefixes; it does not start apps or recover service state.

## Terminal V4 support boundary

The [V2-owned pinned interface fixture](../ci/check-terminal-v4-client.sh) proves local contract behavior, not stock Terminal deployment. It tests read-only discovery, exact enrollment metadata without a grant, the requirement for current resource access, bounded snapshot bytes and denial after revocation. Those results are not proof that an actual Ship connects or that Terminal successfully delivered bytes.

The [Terminal V4 review checkpoint](https://github.com/TEST11R/arcum-terminal-v4/tree/bd7079e63bde13166dab93d05c2576a08d97e929) is a separate Terminal source/release review, not a production branch. Its V2 File Manager lane is scoped to read-only `FileStat` and `FileRead` under qualified installed facts and explicit operation authority; signed V2 closure must remain required where that route is used. V2 upload, remove and V2-integrated Console are unsupported. A separately configured Terminal Console is not a V2 feature or remote-execution proof. Neither the interface fixture nor signed offline staging qualifies initial real enrollment, the authenticated two-host read, independent destination closure, an automatic worker install or production cutover.

**Checks:** [`terminal_contract_returns_exact_scoped_native_snapshot_bytes` and `terminal_contract_native_workload_progress_obeys_grant_revocation`](../ci/fixtures/terminal_v4_client.rs).
<!-- test-ref: ci/fixtures/terminal_v4_client.rs#terminal_contract_returns_exact_scoped_native_snapshot_bytes -->
<!-- test-ref: ci/fixtures/terminal_v4_client.rs#terminal_contract_native_workload_progress_obeys_grant_revocation -->

## Safe change order

1. Change the part you own and keep identity, version, resource and authority boundaries explicit.
2. Run the cited unit or offline fixture and include at least one denial case. For core changes, run `sh ci/check.sh` with the pinned Rust toolchain and populated offline cache. Run `python3 ci/check-component-integration.py` from the repository root to check this map's links and named tests; this is not an execution test.
3. Stage separately from activation. Before approving a new deployment, check the real entry point on a disposable authorized target and record what has not been qualified. Do not reclassify a lab pass as a live feature.
