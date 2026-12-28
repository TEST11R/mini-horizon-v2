# Shared signed connector metadata, V1

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The three connector families (Infrastructure/server agents, AI Providers,
and Platform connectors) use the same Mini Horizon V2 AMF metadata contract.
Terminal V4 is an application client, not a fabric or authority. Its Gateway
may consume a platform-owned catalogue and invoke through the existing
AMF Guard and separate Zero Workload effect boundary. This API is metadata
and authorization composition, not a transport, execution destination,
identity issuer, or credential enrollment service.

The version-one signed bytes are domain-separated, length-prefixed, and
bind family, publisher/key, tenant, application router, service/provider,
manifest revision, canonical catalogue generation and policy revision,
issue/expiry, payload/result bounds and exact read/write operation list.
The embedding supplies CURRENT scoped publisher trust; material inside the
descriptor never nominates its own trusted key. The signed bytes' digest must
match the existing canonical catalogue metadata digest, and the exact
operation and bounds projection must match. Unknown formats or incomplete,
duplicated, substituted, expired, or untrusted records are refused.

The strict signed projection validates every service before calling the
existing V2 registry projection; it does not activate providers or grant
any operation. Signed authorization invokes the existing AMF Guard and
independent effect boundary. At dispatch the signer and exact current
catalogue must still match, with the ordinary effect revalidation and no
second Guard nonce consumption. Existing trusted legacy catalogue APIs are
unchanged. The canonical runtime must explicitly adopt the signed path;
a caller-provided descriptor never replaces canonical SSDB metadata or
its current authenticated authority.

Verification on ERA ARM64, Rust 1.89.0, offline locked dependencies:
- 15 focused AMF adapter tests, including four new signed connector cases,
  passed (job_f047b51e4ba1).
- 121 root Rust tests passed; formatting check, strict all-target Clippy,
  optimized build passed (job_4fe522559d43).
- No GitHub Actions, network transport, production identity, live panel,
  or remote worker execution was tested by this checkpoint. Tests use
  synthetic publishers and independent Guard/effect fixtures.
- Next: compose this path into the existing canonical node service with
  trusted manifest custody, current signer withdrawal, native SSDB
  catalogue, and existing Zero Workload destination. Do not create a
  separate Terminal transport. ANP application transport remains closed.
