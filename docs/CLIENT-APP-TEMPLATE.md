# Mini Horizon V2 Client App Template

**Owner:** Mini Horizon V2
**Role:** The reusable starting body for every new application client
**First real validation client:** Arcum Terminal V4

## 1. Ownership and product boundary

The template is maintained in this repository under templates/client-app/. It is not a separate product and is not owned by Terminal V4.

Every generated app receives its own stable app ID, publisher, version, configuration, user/data boundaries, deployment lifecycle and product UX. Generated apps may share qualified V2 providers, but their identities, sessions, grants, credentials, tasks, events, results, quotas and audit scopes remain isolated.

The template is not a privileged universal app. It does not own the provider registry, approve providers, grant permissions or execute arbitrary code. V2 provides shared platform abilities; each application keeps its business logic and user experience.

## 2. Runtime choices

The same language-neutral app manifest and pre-auth configuration are generated for each runtime.

- **Rust:** uses the current in-process V2 LocalClient API for capability planning and exact operation binding. It is not a general network SDK or daemon.
- **Python 3.12+:** remains an optional template runtime for other clients and provides a standard-library config loader/injected-client boundary. It is not Terminal V4's target runtime.

**Terminal V4's required target is Rust.** Its current Python 3.12 implementation is the migration source, not the destination. Terminal must be ported to the V2 Rust Client App Template in bounded slices while preserving product contracts and behaviour. Do not retain Python as the permanent backend merely because it is the current implementation.

The shared `client.config.toml` is generated for Rust, but the current Rust starter does not yet load and validate the complete pre-auth schema. Strengthen the V2-owned Rust template with a typed config loader/validator and focused tests before Terminal relies on it. The loader must validate the non-secret pre-auth contract before login UI and must not pretend to implement authentication.

Keep the integration boundary explicit: Rust LocalClient is currently an in-process API, not a qualified network transport. Do not invent one or claim arbitrary provider invocation.

## 3. Generate an app

Rust:

~~~sh
python3 tools/create_client_app.py \
  --name "Example App" \
  --slug example-app \
  --publisher example.publisher \
  --runtime rust \
  --output ../example-app
~~~

Python:

~~~sh
python3 tools/create_client_app.py \
  --name "Example App" \
  --slug example-app \
  --publisher example.publisher \
  --runtime python \
  --output ../example-app
~~~

To preserve an existing product's stable application identity, pass its already verified ID with --app-id. Do not invent a replacement or change an enrolled application's identity during migration. For a local Rust development checkout, --sdk-path supplies a path dependency; Python does not accept that option until a Python V2 transport is qualified.

The generator refuses to overwrite a non-empty destination and refuses to create an app inside the V2 checkout. It creates an app-specific project; it does not enroll, install providers, grant permissions or deploy.

## 4. Pre-auth configuration is part of the template

Every runtime receives client.config.toml. It is read before the login UI appears and contains non-secret bootstrap settings:

- app ID, publisher and version;
- environment, API origin and machine-resource URL;
- independent Operations and Administration origins;
- named authentication realms, each with its own principal namespace and session cookie;
- OIDC issuer, browser client ID, resource audience, callback path and scopes;
- local-account enablement and explicit development-only local-login mode;
- server-side tenant-subject binding rules and session-cookie requirements.

The config is operator-owned server-side configuration. It is loaded before login but is not editable from anonymous browser input. A first-run setup UI, if provided, must be bootstrap-gated, local/operator-controlled and one-time. The config never stores passwords, client-secret values, bearer tokens, signing keys or permission grants. A client-secret field contains only an environment-variable name, for example ARCUM_OIDC_CLIENT_SECRET. The host or secret manager supplies the value to the server-side auth adapter. Public OIDC clients use authorization-code flow with S256 PKCE and no client secret.

The template supports distinct realms such as:
- tenant identity: OIDC subject binding to a pre-provisioned tenant account, with an independently configured local-account fallback if the application supports it;
- platform identity: a separate platform principal namespace and separate cookie/session, never promoted from a tenant login.

For an OIDC realm, the issuer must be trusted, the browser client ID and resource audience must differ, and the callback must exactly match the selected surface origin plus callback path. Bind immutable issuer plus sub, never email. Tenant selection hints supplied before login are display/routing hints only; tenant authority comes from the authenticated server-side subject binding.

Production and staging require HTTPS and Secure, HttpOnly, SameSite session cookies. OIDC state cookies are independently named and Secure/HttpOnly/Lax in production, with a bounded short expiry. Local-development password login is restricted to explicit development/test environments and loopback endpoints. A production local-account realm is a separate first-party auth mode and must use the app's reviewed local account authority, password hashing, throttling, CSRF, recovery, session revocation and audit controls. The config loader describes settings; it is not an authentication implementation.

### Arcum Terminal compatibility aliases

The Python template currently implements these aliases in its config loader. Terminal's Rust target requires equivalent alias handling in the forthcoming Rust config loader; that Rust support is not implemented yet. The table defines the compatibility mapping so the Rust port does not require a deployment-wide variable rename:

| Existing Terminal setting | Template setting |
|---|---|
| ARCUM_ENV | APP_ENV / environment.name |
| ARCUM_API_URL | APP_API_ORIGIN / service.api_origin |
| ARCUM_MCP_URL | APP_MCP_RESOURCE_URL / service.mcp_resource_url |
| ARCUM_OPERATIONS_ORIGIN or ARCUM_PUBLIC_URL | APP_OPERATIONS_ORIGIN / surfaces.operations.origin |
| ARCUM_ADMIN_ORIGIN | APP_ADMINISTRATION_ORIGIN / surfaces.administration.origin |
| ARCUM_OIDC_ISSUER | APP_TENANT_OIDC_ISSUER / tenant realm issuer |
| ARCUM_OIDC_CLIENT_ID | APP_TENANT_OIDC_CLIENT_ID / tenant realm client ID |
| ARCUM_OAUTH_AUDIENCE | APP_TENANT_OIDC_AUDIENCE / tenant realm audience |
| ARCUM_LOCAL_AUTH_ENABLED | tenant realm local_account_enabled |
| ARCUM_OIDC_CLIENT_SECRET | secret value injected at runtime; config stores only its env-var name |

The existing .env.example remains a deployment-environment template. Do not copy its secret values into client.config.toml or browser-delivered configuration.

## 5. Capability requirements and missing ability path

app.manifest.toml declares required and optional capability IDs, contract versions and exact operations. It is a local project descriptor, not the accepted signed V2 wire format and not an authorization grant.

The normal flow is: authenticate the app client; inspect compatible providers; request exact operation bindings through the trusted V2 embedding and canonical authority; then use only the scoped binding. Discovery is not readiness, and readiness is not authorization.

If a reusable capability is absent or incompatible, the app reports a capability gap and submits a proposal to V2. V2 owns deduplication, contract definition, implementation, compatibility/security qualification, provider registration and release. The app does not create a private duplicate provider, self-register executable code or self-grant access. Provider registration never authorizes the requesting app.

## 6. Preserve the app's product

When adopting the template in an existing product, generate the starter in a separate working directory, compare it with the current application, and migrate in small slices. Preserve existing route contracts, UX, database schema/migrations, identities, sessions, module types, connector protocols, update/rollback behaviour, backups, audit and tests. The template supplies common client scaffolding and pre-auth configuration; it does not replace application-specific features.

A generated Python app can check its config and compile locally. It must not claim V2 capability invocation until the trusted Python adapter/transport is implemented and qualified.
