# Build a client app on Mini Horizon V2

Terminal V4 is one application client, not a dependency for yours. This guide is for app and integration developers. It is not Terminal's end-user enrollment procedure and does not install or activate a live service. For ownership, source and test references for each part, see the [component integration map](COMPONENT-INTEGRATION.md).

## 0. Start from the reusable V2 client template

Choose the runtime that matches the application rather than rewriting its product language:

~~~sh
python3 tools/create_client_app.py \
  --name "Example App" \
  --slug example-app \
  --publisher example.publisher \
  --runtime python \
  --output ../example-app
~~~

Use --runtime rust for a Rust application. For an existing enrolled app, inspect and preserve its current app ID with --app-id; do not create a new identity during a code migration.

Both runtimes receive the same app.manifest.toml and pre-auth client.config.toml. The Python starter validates settings before login and recognises the Terminal ARCUM environment aliases. It does not provide a qualified Python V2 network transport yet. No generator command enrolls the app, grants permissions, installs providers or deploys a service.

## 1. Choose placement and packaging

| Where the work runs | What to install |
| --- | --- |
| On Mini Horizon's own host (the default) | Run the app with its trusted V2 embedding or deployed adapter. A Rust embedding uses the pinned `mini-horizon-v2` library. An app UI or operator device does not need a separate Horizon worker, workforce enrollment, or Terminal V4. |
| On a separate device for optional remote capacity | The execution device needs a compatible, qualified remote worker runtime/adapter enrolled with Arcum Horizon. The zone must have a current Horizon assignment and workforce lease, and Mini Horizon must issue a distinct task execution lease for the specific attempt. This is an architectural requirement, not an available V2 worker installer or route. Do not substitute an SSH session, Terminal installation, or SDK copy. |

Keep each provider or driver where it exercises the capability. For example, a FileRead adapter runs on the execution host with authorized source access; UI and client devices do not need a copy of that provider. Terminal's enrollment script enrolls the Terminal component only; it does not install the V2 SDK or a remote worker.

The native host is not a worker catalogue entry. Adding a second app does not create a second worker or require a provider fork: a single runtime can share providers while keeping each app's identity, grants and results separate. See [Workforce integration](WORKFORCE-INTEGRATION.md).

Consume the library from an exact reviewed revision or a verified [offline SDK stage](SDK-OFFLINE-INSTALL.md). In a Rust application workspace, an example local dependency is:

```toml
[dependencies]
mini-horizon-v2 = { path = "../verified-v2-prefix/sdk" }
```

Adjust the path to the verification output, keep Cargo build outputs outside that tree, and pin the app's own lockfile. The source SDK is not a daemon, device installer, network client protocol or production sidecar. V2 currently exposes in-process Rust APIs. A service embedding must supply its own qualified application-facing transport, if needed.

## 2. Register the app, then authorize an operation

1. Define a typed [`Manifest`](../src/bootstrap.rs) with the app ID, publisher, manifest version and bounded `Requirement` entries. Each requirement declares a capability, compatible version range, operations and whether it is required. The manifest and its fingerprint are not grants. The YAML in [Application bootstrap](APPLICATION-BOOTSTRAP.md) is illustrative, not an accepted wire format.
2. The trusted embedding creates [`LocalRuntime`](../src/local_runtime.rs) with an `AppVerifier` and `OperationAuthority` behind existing identity and policy services. Only the embedding gets `configure()` and the host-driver API. App input cannot register providers or supply authority callbacks. Resolve dependencies and check the provider's qualification, health and supported contract; a catalogue candidate is not readiness.
3. For a local development fixture, `enroll_client` authenticates the app and returns a local `RegistrationView`. To reattach a genuinely installed deployment, use `attach_installed_client` with the exact independently obtained pin. The verifier must supply a fresh matching `installed_registration` for tenant, app, publisher, version, fingerprint and deployment revision. A pin from the app alone is not proof. This library does not issue OAuth credentials or persist a canonical registration.
4. Open a scoped app view via `client_for_pinned_deployment` for an installed revision. Ask for exact resource access with `LocalClient::bind_resource` (or `prepare_resource_bindings` for a bounded set on one resource). The embedding's resource policy and `resource_grant_revision` must authorize the exact tenant/app, capability, operation, provider, resource ID and generation. An app-wide grant cannot stand in for a resource grant. Treat missing/stale grants and required-provider failures as unavailable. If an optional feature has no safe fallback, leave it disabled.

## 3. Run a read-only native example

From the V2 checkout with Rust 1.85.0 and an already populated Cargo cache:

```sh
cargo run --locked --offline --example client_native_read
```

[The runnable example](../examples/client_native_read.rs) registers one lab app and reads six bytes from an immutable byte string supplied by the trusted embedding. It verifies that a neighboring resource and later grant revocation both deny result access. It opens no file, network socket or shell, requires no elevated privileges, and uses a deliberately fake verifier and grant. Never deploy those fixtures.

In a real embedding, the host adapter must independently verify the source and bounds before capturing a read. For a complete trusted snapshot, the host calls `submit_native_snapshot`, then `start_native_for_resource` and `finish_native_for_resource` with the exact target. For already-captured windows, the `submit_native_captured_preview` and `submit_native_captured_exact` contracts differ: a preview does not assert complete source EOF; exact requires matching independently checked file-identity pins. Mini Horizon does not resolve an app-provided path, fetch bytes, or authenticate a source merely because these functions were called. An idempotency key is scoped to the local deployment; do not treat it as proof of durable retry across restarts.

The app-facing view polls `progress_since_for_resource`, reads bounded bytes with `read_snapshot_output`, or requests `cancel_for_resource`. Each call must still pass current identity and exact grant checks. The output's digest is local integrity metadata, not a signed source attestation or independent operation closure. No Console, general remote shell, arbitrary command execution, or write access is implied by enrollment or this example.

## 4. Own the install lifecycle

- **Install/enroll:** The app's installer owns its application files and enrollment UX; the embedding owns Mini Horizon authority, provider configuration, capture and dispatch. Stage each version in a fresh prefix, verify independent version/digest/signature pins, and provision the exact app registration separately from per-resource grants. Do not expose an app as ready on the strength of signed files, a catalogue record or a dry run. Enrollment must not silently uninstall legacy software or wipe data.
- **Upgrade:** Stage and verify before activation. For imported installations, the authoritative installer must issue the exact newer registration for the same app/publisher. In the embedding, `advance_installed_client` compares the exact old and new pins, refuses lower versions or non-increasing revisions, invalidates old handles, and cleans up only the old deployment's native tasks. Recheck grants and open a new pinned view; no external effect is cancelled or closed by that cleanup. Local-development registrations instead have the local `replace_client_with_receipt` path.
- **Rollback:** Preserve the prior signed artifacts and backups. Do not replay an old registration pin, decrement a revision, or restore SSDB data as part of an app artifact rollback. If a reviewed binary rollback is compatible, the app installer must qualify it under a new forward deployment revision with a manifest accepted by the current version policy; otherwise stop and use a separately tested recovery/migration procedure. Recheck retained data, app grants, dependencies and current authority before reactivation.
- **Uninstall:** Make it a separate explicit operator action. For an installed deployment, revoke grants and retire the registration at its authoritative installer, not through the local-only `retire_client_with_receipt`. Stop admissions and reconcile outstanding work. A trusted driver with the exact attempt can use `abandon_native` for local bookkeeping; `collect_expired_tasks` is expiry maintenance only. An uncertain outcome does not authorize a retry. Remove only this app's designated installation files after checks. Preserve application data, backups and shared runtime/providers unless their separately authorized removal is intended. Do not claim a remote operation ended until it is independently closed.

## Qualification boundary

This proves a local in-process read against trusted in-memory bytes and selected lab denials. It does not qualify live Auth/AMF or an enrolled SSDB service, persist native tasks across restart, qualify external provider isolation or a remote worker route, or activate Terminal V4. A production pilot needs the app's real registration and current resource grant, the real qualified source/provider and transport, independently observed closure where required, and a tested restore. Use [the offline stage guide](SDK-OFFLINE-INSTALL.md) for artifact staging evidence and [the security model](SECURITY-MODEL.md) for deployment boundaries.
