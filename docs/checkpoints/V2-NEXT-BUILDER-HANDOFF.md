## Latest: AMF WRAP adapter boundary and local contract tests

src/amf_adapter.rs now defines the V2-owned WRAP boundary over canonical mh-amf. It does not implement a second Guard or planner: a trusted CanonicalAmfPort delegates to the pinned upstream LaboratoryGuard::{authorize,revoke} and mh_amf::workflow::plan_workflow contracts. With no port, guarded invocation and planning return BackendUnavailable. Catalogue projection remains descriptive and leaves imported providers unqualified and disabled.

The adapter validates bounded tenant/router/service/operation metadata, computes a stable SHA-256 catalogue digest, pins a monotonic catalogue generation, and requires the canonical policy revision to advance on every catalogue generation change. It converts service operations into versioned V2 capability/provider metadata without creating an app binding. An invocation requires both canonical Guard acceptance and the existing destination effect boundary. Workflow plans are private proposal objects; the exact workflow definition is fingerprinted, and each step must pass separate Guard and effect checks against the current catalogue pin.

Local focused evidence: cargo test --offline --test amf_adapter passed 9/9 tests; cargo test --offline --all-targets passed 115/115 across 17 test groups; cargo fmt --all -- --check and cargo clippy --offline --all-targets -- -D warnings passed. These tests use a fake port and do not qualify the canonical Guard, live SSDB, Arcum Auth, Terminal Gateway, ANP transport, remote execution or Zero OS.

The exact contract and limitations are in [AMF Adapter Contract](../AMF-ADAPTER-CONTRACT.md) and [Build 011 evidence](../build-log/BUILD-011-AMF-ADAPTER-BOUNDARY.md). The next external gate is a concrete, pinned canonical port implementation on a supported host toolchain; do not enable the projected providers or claim AMF production-ready before that gate passes.

---

# Mini Horizon V2: continuation prompt for the next builder

For what counts as a first live pilot versus release of both products, start with [Pilot and release acceptance](V2-PILOT-AND-RELEASE-ACCEPTANCE.md).

Read [the active build directive](V2-CONTINUOUS-BUILD-BUILDER-PROMPT.md)
first. Then fetch and verify the current `implementation/continuous-build`
head. Respect concurrent commits; use this handoff to find the next work,
not to overwrite changes or invent new permissions.

## Latest: trusted qualification withdrawal fences and drains local work

A trusted in-process runtime observation that withdraws qualification now disables the exact enabled provider generation and drains its older local reservations in the same call. Temporary unhealthiness with qualification retained does not fence the generation. A positive observation alone cannot enable a disabled provider.

srv22075 Rust 1.85.0 `sh ci/check.sh`, locked offline and Git disabled, exited 0: formatting, strict Clippy, 87 tests across 12 suites, and optimized release. The exact regression checks a held reservation, immediate local cleanup, rejection of stale completion and observation, and explicit fresh enable. No live provider process or remote operation was stopped. See [the exact build report](../build-log/BUILD-003-TRUSTED-QUALIFICATION-WITHDRAWAL.md).

## Latest: qualification-fence release reproduced from two clean paths

Two clean locked offline Rust 1.85.0 builds on srv22075 produced identical bytes for the library and provider lab example at the qualification-fence production source (`8e837e4`, unchanged in test-only `38e993e`). The example was compiled, not executed. These hashes do not apply to later production source. See [the exact hashes](../build-log/BUILD-000-QUALIFICATION-FENCE-REPRODUCIBILITY.md).

## Latest: in-flight completion stays fenced after qualification loss

The fixture now holds an actual native reservation when the provider loses qualification. Its completion is denied before any result is returned. Trusted disable releases the slot; after fresh qualification and enable, the earlier attempt is stale and still cannot complete.

srv22075 Rust 1.85.0 `sh ci/check.sh`, locked offline and Git disabled, exited 0: formatting, strict Clippy, 86 tests across 12 suites, and optimized release. This is native in-process custody, not external process shutdown or signed provider qualification. See [the exact build report](../build-log/BUILD-003-INFLIGHT-QUALIFICATION-LOSS.md).

Both pinned Terminal signed-read modes still passed with the new qualification fencing. srv22075 used Rust 1.89.0 locked offline with Git disabled, verified 21 source files, and passed two selected tests in each mode with exit 0. This was lab compatibility, not live enrollment or provider qualification.

## Latest: lost provider qualification cannot revive an enabled generation

Temporary unhealthiness can recover within a provider generation while qualification remains valid. Once an enabled generation loses qualification, a later positive observation cannot revive it. A trusted disable and fresh qualified enable advance the generation, so handles from before the loss stay fenced.

srv22075 Rust 1.85.0 `sh ci/check.sh`, locked offline with Git disabled, exited 0: formatting, strict Clippy, 86 tests across 12 suites, and optimized release. The regression covers temporary unhealthy recovery separately from qualification loss. No actual provider process or live qualification was tested. See [the exact build report](../build-log/BUILD-003-PROVIDER-QUALIFICATION-GENERATION-FENCE.md).

## Latest: provider disable releases only matching tenant reservations

The trusted local runtime can disable the exact current provider generation and release its older native reservations without replacing metadata. A stale disable leaves reservations untouched. With the same provider ID in two authenticated fixture tenants, disabling one leaves the other tenant's running task intact.

srv22075 locked offline Rust 1.85.0 `sh ci/check.sh`, Git disabled, exited 0: formatting, strict Clippy, 85 tests across 12 suites, and optimized release. The new test confirms exactly one released reservation, rejects stale completion, and observes result `31` from the unaffected tenant. No live provider process, authentication or remote shutdown was exercised. See [the exact build report](../build-log/BUILD-003-SCOPED-PROVIDER-DISABLE.md).

## Latest: replacing a disabled provider releases older native reservations

Successful replacement of a disabled provider now releases local native reservations associated with older generations of that same tenant/provider. The replacement receipt reports completed and pending local cleanup. A rejected replacement still leaves native reservations alone. This does not prove any external process or remote operation stopped.

srv22075 locked offline Rust 1.85.0 `sh ci/check.sh`, Git disabled, exited 0: format, strict Clippy, 84 tests across 12 suites, and optimized release. The extended replacement regression holds the only native slot before replacement, proves it is released, denies stale completion, then runs a freshly qualified task. See [the exact build report](../build-log/BUILD-003-REPLACEMENT-NATIVE-RESERVATION-CLEANUP.md).

## Latest: provider replacement release reproduced byte for byte

Two clean locked offline Rust 1.85.0 builds on srv22075 produced byte-for-byte identical release library and provider lab example at the exact provider-replacement source (`58640d9` and the test-only `d472eef` successor). The script exited 0 with Git disabled; the example was compiled, not run. This is not a signed package or service qualification. See [both artifact hashes](../build-log/BUILD-000-PROVIDER-REPLACEMENT-REPRODUCIBILITY.md).

## Latest: compatible provider metadata rollback keeps both fences

Restoring an older compatible provider descriptor still advances the catalogue revision and installation generation. A stale catalogue write cannot begin replacement. Fresh qualification is mandatory, and pre-rollback handles remain invalid even after the compatible version is restored.

srv22075 Rust 1.85.0 `sh ci/check.sh` with locked offline dependencies and Git disabled exited 0: formatting, strict Clippy, 84 tests across 12 suites, and optimized release. This verifies an in-memory metadata rollback, not a signed package rollback, executable swap, or live service. See [the exact build report](../build-log/BUILD-003-PROVIDER-METADATA-ROLLBACK-FENCE.md).

## Latest: replace disabled provider metadata and generation together

Trusted in-process replacement now updates compatible provider metadata and its disabled installation generation together. A stale generation, incompatible descriptor, or enabled installation leaves old metadata unchanged. The replacement starts registered but unqualified. Only after fresh health/qualification observations and explicit enable can new scoped handles run; old handles remain fenced.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 84 tests across 12 suites, and optimized release. The new regression drives an ordinary scoped native task through the freshly qualified fixture replacement rather than inspecting a private binding. See the [exact build report](../build-log/BUILD-003-DISABLED-PROVIDER-METADATA-REPLACEMENT.md).

For the later disposable Terminal rollout, record the stable V2 application ID separately from the installed Auth registration, verified publisher, signed release, exact manifest fingerprint/version, and deployment revision. Replace the already-enrolled identity at its current revision; confirm old handles are fenced and another authorized fixture app on the shared provider keeps running. Do not allocate a new app ID per rollout or remove retired identity fences.

## Latest: incompatible tenant scope cannot change app provider plans

The same app manifest registered in two independently verified fixture tenants resolves against each tenant's own compatible providers. A newer provider in the second tenant is not chosen by the first tenant. Both plans still need a separate binding, and an invalid proof does not reveal the plan.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 83 tests across 12 suites, and optimized release. This is a catalogue integration regression, not production auth or remote capacity. See the [exact build report](../build-log/BUILD-002-TENANT-SCOPED-PROVIDER-PLAN.md).

After the provider index change, both pinned Terminal signed-read fixture modes passed on srv22075: Rust 1.89.0, locked/offline and Git disabled, 21 source files verified, two selected tests in each mode, true exit 0. No production auth, provider activation, or deployment was tested.

## Latest: provider discovery has a scoped index

Compatible provider discovery now looks up only the requested tenant and capability rather than walking unrelated registry records. Provider identity stays unique per tenant. A rejected duplicate or incompatible registration makes no index entry; ordering of accepted candidates is unchanged. Discovery still grants no access.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 82 tests across 12 suites, and optimized release. The scoped index regression exercised two tenants and capabilities with the same provider ID. See the [exact build report](../build-log/BUILD-001-SCOPED-PROVIDER-DISCOVERY-INDEX.md).

## Latest: full app catalogue preserves retired identity fences

At a saturated tenant's App Catalogue, an unverified request still fails authentication, an overflow registration does not create a readable identity, and retiring an app does not permit resetting its revision or consume another slot. An exact replacement transitions from the retired fence to its next active revision. Another tenant can independently enroll the same app identifier and retains its own revision.

On srv22075, Rust 1.85.0 `sh ci/check.sh` with locked offline dependencies and Git disabled exited 0: formatting, strict Clippy, 81 tests across 12 suites, and optimized release. The added public bootstrap regression uses fixture identity evidence only; no real product enrollment or operation grant was tested. See the [exact build report](../build-log/BUILD-002-SATURATED-CATALOGUE-RETIREMENT.md).

## Latest: bound in-memory app catalogue identity growth

The in-memory App Catalogue holds at most 256 identity records per tenant and 4,096 in total, including fenced identities. A new identity at capacity fails explicitly without altering existing records. Duplicate registration stays a duplicate; replacing an existing record advances its revision without consuming another slot. Registration grants no operation access.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 80 tests across 12 suites, and optimized release. The new regression filled both limits and checked that the original tenant could still replace an existing record while another tenant retained its own revision. See the [exact build report](../build-log/BUILD-001-BOUNDED-APP-CATALOGUE.md).

## Latest: cancellation preserves another app's concurrent native reservation

Two independently authorized fixture apps held overlapping reservations on one native provider using the same app-local request key. The first could not cancel the second. Cancelling its own task released only its reservation and fenced its late completion; the other reservation stayed active and the second task completed with `41`.

Rust 1.85.0 `sh ci/check.sh` on srv22075, locked/offline and Git disabled: formatting, strict Clippy, 79 tests across 12 suites, optimized release and exit 0. This is a local concurrency and scope regression, not second-product onboarding or a remote worker test. See the [exact build report](../build-log/BUILD-004-CONCURRENT-APP-CANCELLATION.md).

## Latest: signed Terminal preview cancellation is fenced in native custody

The pinned Terminal fixture now checks cancellation of one locally admitted verified short preview. The local reservation is released, its old completion is stale, and an identical resubmission still sees Cancelled and no bytes. The already obtained capture is reused inside the fixture; no second request is sent to a Terminal server.

On srv22075, Rust 1.89.0 `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes` ran locked, offline and with Git disabled: 21 source files verified, both default in-memory and connector file-observation modes passed their two selected tests, exit 0. This is not live enrollment, independent remote cancellation, or provider qualification. See [the exact lab report](../build-log/BUILD-008-TERMINAL-SIGNED-PREVIEW-CANCELLATION.md).

## Latest: release queue-owned bytes on native snapshot cancellation

Cancelling an authorized native snapshot task now drops its queue-owned bytes without losing the retry fence. A private typed fingerprint compares any resubmission: identical input returns the same cancelled task, changed input conflicts, and neither returns bytes. A distinct authorized request can use the freed memory. This does not reclaim bytes already delivered or prove external cancellation.

On srv22075, Rust 1.85.0 `sh ci/check.sh` exited 0 with locked offline dependencies and Git disabled: formatting, strict Clippy, 78 tests across 12 suites, and optimized release. The extended bounded-byte result test independently exercises the byte limit with a spare task record. See [the exact build report](../build-log/BUILD-004-CANCELLED-SNAPSHOT-CUSTODY.md).

## Latest: inspect application deployment and compatibility with one proof

`LocalRuntime::inspect_client_deployment` returns the authenticated app's exact catalogue registration and compatibility plan under one proof, without establishing an operation-granted client session. The plan does not assert readiness or authorize access. Other apps cannot inspect that deployment using their own proof.

- srv22075: locked/offline Rust 1.85.0 `sh ci/check.sh`, Git disabled, exited 0: formatting, strict Clippy, 78 tests across 12 suites and optimized release. The regression `deployment_inspection_reads_one_proof_and_never_consults_operation_authority` verifies one proof, correct exact registration, no operation lookup and wrong-app denial.
- srv22075: pinned Rust 1.89.0 Terminal runner `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes` passed both modes with 21 exact source files verified and two selected signed-read cases per mode. The lab reads app identity and compatibility before independently binding the exact resource. No live enrollment, Ship grant, or persistent worker closure was tested.

See [the exact build report](../build-log/BUILD-002-SINGLE-PROOF-DEPLOYMENT-INSPECTION.md).

## Latest: offline recovery build reproduced byte for byte

On srv22075, two clean source/build paths produced byte-for-byte equal locked offline Rust 1.85.0 release artifacts from `aa965d179448f19c8ea34bcabda00c0e7c4163ef`. `sh ci/check-reproducible.sh` exited 0; the compiled example was not executed. This establishes reproducibility of these exact bytes, not a signed bundle or a qualified provider run. [Exact artifact hashes](../build-log/BUILD-000-PREFENCE-RELEASE-REPRODUCIBILITY.md).

## Latest: check dispatch evidence before proposing a recovery fence

A witness-aware caller can now refresh independently authenticated dispatch evidence before proposing a queued recovery fence. A matching unresolved dispatch, unreadable evidence, or invalid scope prevents the proposal. Existing native compare and separate post-write observation remain mandatory; no proposal authorizes retry or dispatch.

- srv22075: Rust 1.85.0 `sh ci/check.sh`, locked/offline and Git disabled, exited 0: formatting, strict Clippy, 77 tests in 12 suites, and optimized release. The new exact regression is `fresh_witness_is_checked_before_proposing_a_queued_fence`.
- Disposable file-only SSDB: Rust 1.89.0 `sh ci/check-ssdb-ordered-local.sh <pinned-ssdb-source>` exited 0 with 190 verified pinned files and three selected passing cases. A real scoped signed late witness blocked the proposal with the row unchanged; reader revocation returned explicit unavailable. The earlier post-fence and audit cases still passed. No live socket service, provider process, or Terminal production access was tested.

See [the exact build report](../build-log/BUILD-006-WITNESS-BEFORE-QUEUED-FENCE.md).

## Latest: Terminal can distinguish a signed empty preview from expiry

The pinned Terminal read fixture distinguishes a queued result from a successful signed zero-byte preview. After the preview's delivery deadline, the task is still complete at the same event revision with no new events, but the read returns `TaskError::Deadline`. The test does not submit another operation; the event cursor is not a freshness check.

On srv22075, locked/offline Rust 1.89.0 `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes` ran with Git disabled, verified 21 pinned files, and exited 0. Two selected signed-read tests passed in each of the default in-memory and connector file-observation modes. Production source and browser behavior are unchanged; no live enrollment or persistent closure was tested. See [the exact lab report](../build-log/BUILD-008-TERMINAL-EMPTY-RESULT-EXPIRY.md).

## Latest: revoke stale health sockets without touching replacements

Withdrawing an obsolete health channel now closes the old socket only for its owning supervisor; it does not unregister the replacement candidate. A sibling supervisor or wrong quarantine cannot probe or close the current channel. This is health-only local bookkeeping, not evidence of provider process startup, shutdown, or isolation.

On srv22075 Rust 1.85.0, locked/offline `sh ci/check.sh` with Git disabled exited 0: formatting, strict Clippy, 76 tests in 12 suites, and locked release. The separate exact socket-custody regression also passed under unprivileged UID/GID 65534, with empty environment except system PATH, no supplementary groups and no new privileges. It verified obsolete peer EOF, that the replacement stayed open after foreign calls, and normal owner withdrawal. See the [exact build report](../build-log/BUILD-005-OWNED-STALE-HEALTH-CLEANUP.md).

Separately, pinned Terminal read compatibility on `7f425947064bfafee446728a221e8811ed4fef9b` passed both modes on srv22075 with Rust 1.89.0, locked/offline/Git disabled: 21 exact sources copied, two selected signed-read tests in each mode, exit 0. This does not qualify live Terminal enrollment.

## Latest: native inline result expiry

Both native inline observation surfaces apply the existing exclusive task deadline after checking current grant. Expired arithmetic output is withheld, while an authorized caller can still see the terminal state and event history until collection. An unrelated app is still denied. Snapshot bytes retain their unchanged expiration rules. No new external operation or live gate was tested.

- srv22075, Rust 1.85.0, `sh ci/check.sh` with locked offline dependencies and Git disabled: exit 0, formatting, strict Clippy, 76 tests across 12 suites, optimized release. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-inline-result-expiry`, logs `.build-tools/ci-dot-inline-result-expiry/{output,exit}`. See the [exact build report](../build-log/BUILD-004-NATIVE-INLINE-RESULT-EXPIRY.md).

## Latest: retain durable provider intent on uncertain handoff

- The Opt-in `with_audited_handoff` returns the acknowledged intent with the backend outcome, even when that outcome is an error. A refusal before handoff still does not return a dispatch result. Treat uncertainty as evidence to reconcile, not permission to retry.
- On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with Git disabled and dependencies offline: formatting, strict Clippy, 75 tests in 12 suites, and locked release. See the [provider handoff build log](../build-log/BUILD-005-AUDITED-PROVIDER-HANDOFF.md) for exact blobs.
- In a disposable file-only lab, Rust 1.89.0 `sh ci/check-ssdb-ordered-local.sh <pinned-ssdb-checkout>` verified the record separately under the scoped reader after an inert backend timeout. No provider started. Strict isolation, live Terminal enrollment and persistent worker closure remain open.

## Latest: app lifecycle release is reproducible

[Build evidence](../build-log/BUILD-000-APP-LIFECYCLE-REPRODUCIBILITY.md)
records matching bytes from two clean offline builds of the exact
app replacement and retirement core. The offline implementation is
qualified for this checkpoint, not deployed.

The next live Terminal gate is the existing trusted deployment record
linking the authenticated app client, publisher, signed release and
exact V2 manifest. Current Ship/device authorization and a separately
provisioned owner observation are also required. A dedicated child's
exit is not independent closure for an operation in a persistent worker.
The published worker catalogue remains optional; no remote path is enabled.

## Latest: app retirement returns its exact historical fence receipt

[Build 2 deployment retirement](../build-log/BUILD-002-APP-RETIREMENT-RECEIPT.md)
returns the scoped app identity, retired manifest fingerprint, prior
deployment revision and new fence revision from the same admitted
proof. The native caller also gets cleanup for only that deployment.
The receipt is historical: the retired app cannot act or read an active
registration, and reactivation requires a newly admitted replacement
under the latest fence.

This makes local shutdown observable without overstating external
closure. A persistent or remote effect still needs separately
authenticated observation; real Terminal app provenance remains
unverified. Do not use this receipt to open the production selector.

## Latest: app replacement returns its exact admitted deployment receipt

[Build 2 deployment replacement receipt](../build-log/BUILD-002-APP-REPLACEMENT-RECEIPT.md)
returns the new revision, exact manifest fingerprint and app identity from
the same single-use authenticated replacement proof. The native host
also returns cleanup of the previous generation. Stale application
revision does not replace current metadata, and previous work is not
inherited by the new deployment. The earlier revision-only methods are
still available.

The preceding witness-read recovery core at `e0400b1` also reproduced on
srv22075: both clean locked offline builds were byte-for-byte identical.
Exact hashes are in this build log; they do not describe the newer app
replacement release.

This is catalogue and native-runtime code, not a grant or declaration of
product readiness. No real publisher/deployed Terminal binding is assumed.
The live pilot and independent per-operation closure still require the
source-of-truth deployment records and actual authorized operation.

## Latest: both Terminal evidence modes share one exact offline build

[Build 8 combined Terminal evidence](../build-log/BUILD-008-TERMINAL-COMBINED-OFFLINE-CHECK.md)
adds an optional `--all-modes` entry point. It verifies the exact Terminal
source export and builds V2 once, then compiles and runs the default and
actual file observation fixtures separately. Each mode must report both
named tests. The original arguments still work; unknown options fail closed.

Use this to avoid rebuilding identical inputs on the development VPS.
Keep `check-reproducible.sh` separate when qualifying a new release.
Neither runner exercises a deployed connector or independent owner.
The genuine Terminal app deployment and current Ship/device authority
remain prerequisites for the live pilot.

## Latest: authenticated pre-dispatch backup restores safely without retry

[Build 6 earlier snapshot](../build-log/BUILD-006-AUTHENTICATED-PRE-DISPATCH-BACKUP.md)
verifies a pinned encrypted SSDB backup from before the signed dispatch
witness. Restoration uses a new key and epoch, retains the actual queued
row and earlier signed records, and correctly omits the later witness.
Even that genuine absence cannot authorize retry from the old epoch.
This is a file-only restore rehearsal, not restored application enrollment
or live service recovery.

Two clean VPS builds of recovery core at `9e21e86` also matched
byte-for-byte with Rust 1.85.0, locked offline. The library and compiled
example hashes are in the build log. The real pilot still needs trusted
app deployment, current Ship authority and the separately held owner
observation; do not use the restore or one-shot evidence to imply them.

## Latest: a signed Terminal reply still needs an independently observed end

[Build 8 dedicated one-shot observer](../build-log/BUILD-008-TERMINAL-ONE-SHOT-OWNER-OBSERVATION.md)
uses Terminal's exact dedicated-child helper. A live child returns a
valid signed read reply, but closure is withheld and V2 remains waiting.
Another exact operation on a separately dedicated child reaches actual
successful exit, and the independent observation permits only terminal
metadata consideration given a matching fixture commitment.

This qualifies the one-shot helper, not the production owner. For the
persistent worker, independently observe the end of that specific
operation without exiting the worker, then qualify a second distinct
operation through the same still-running worker. App provenance,
current Ship and device authority, and real deployed owner custody are
still separate live gates.

## Latest: unavailable witness observation cannot be treated as empty

[Build 6 witness read unavailable](../build-log/BUILD-006-WITNESS-READ-UNAVAILABLE.md)
requires the witness-aware recovery paths to distinguish a verified empty
observation from a read the adapter could not complete. The latter blocks
both planning and post-write confirmation rather than quietly allowing
requeue. The existing no-witness entry point keeps its original behavior.

The actual disk-only SSDB check revokes the scoped reader and passes
the real denial to the new recovery APIs. The Terminal lab continues to
check known signed journal custody. Neither establishes the real Terminal
app deployment link, independent owner closure, or live SSDB restore.

## Latest: a late Terminal journal claim blocks a confirmed fence

[Build 8 late Terminal journal](../build-log/BUILD-008-TERMINAL-LATE-JOURNAL-CONFIRMATION.md)
feeds the actual persisted nonce digest from a disposable child into
the post-fence check. The signed read identifies the exact task scope
and attempt in the lab. An otherwise valid queued fence verifies without
the fixture witness and is denied once that matching unresolved dispatch
is observed. No reservation or operation is started.

The encrypted SSDB late-witness and native preflight race remain
separately tested. Live acceptance still requires a verified application
deployment association, exact current Ship/device authority and a
separately provisioned owner observing actual closure.

## Latest: a late signed witness invalidates a stale native write preflight

[Build 6 storage race](../build-log/BUILD-006-SSDB-LATE-WITNESS-RACE.md)
checks both defenses with the existing encrypted-file SSDB implementation.
The signed append advances native generation without changing the queue
row. A previously valid write preflight cannot commit at that earlier
generation. An independently read scoped witness also prevents fresh
V2 confirmation. The prior signed launch-intent case remains intact.

This is a disposable disk-only test, not a deployed app or closure check.
Continue the separate Terminal late-journal fixture and repro checks.
The live pilot still needs authorized app deployment, current Ship
permission and a separately provisioned owner observer.

## Latest: a real late SSDB witness blocks a native queued-fence confirmation

[Build 6 signed late SSDB witness](../build-log/BUILD-006-SSDB-LATE-ORDERED-WITNESS.md)
exercises the current V2 recovery code against native encrypted-file
SSDB in a disposable Cloud workspace. The queued fence commits and is
reread before a matching signed witness is appended. A separately granted
read observes it, blocking confirmation even though the queue row did
not change. The existing genuine signed pre-launch audit case is kept
and retested; no provider was started.

A denied witness read is not proof that no dispatch exists. The
Terminal-specific late journal test remains a separate VPS check.
Neither lab qualifies the deployed SSDB service, independent owner
closure, or authentic Terminal app enrollment and current Ship grant.

## Latest: late unresolved dispatch can deny a confirmed requeue fence

[Build 6 late dispatch witness](../build-log/BUILD-006-LATE-UNRESOLVED-DISPATCH.md)
adds a post-write check for newly observed unresolved dispatch evidence.
The existing exact native receipt and fresh row must still match. Even
then, an authenticated witness for the same scoped task blocks new
admission consideration. Invalid evidence rejects the confirmation, while a
valid witness for a different task does not change it.

Next: prove that the actual private Terminal journal observation still
blocks consideration at this later gate, and independently qualify the
real storage and owner receipt path. A local confirmation never reserves
or starts work. Live app approval and independent closure remain separate.

## Latest: the actual Terminal claim keeps same-epoch recovery unresolved

[Build 8 same-epoch journal witness](../build-log/BUILD-008-TERMINAL-SAME-EPOCH-RECOVERY-WITNESS.md)
feeds the actual durable digest from a disposable child into the new
core witness-aware plan. The lab binds the digest to the signed
dispatch and exact local task. A same-epoch queued row for that task
cannot acquire a fresh attempt fence; an unrelated task still can.

Next: recheck newly arrived unresolved evidence after the revision
fence and before considering fresh admission. Keep the registered app
publisher binding, independent Terminal owner and current Ship grant
as separate live acceptance gates. The lab is not a deployed witness
adapter or permission to retry the original call.

## Latest: verified unresolved dispatch blocks a same-epoch requeue

[Build 6 witnessed dispatch](../build-log/BUILD-006-UNRESOLVED-DISPATCH-WITNESS.md)
adds an opt-in recovery input for an authenticated unresolved dispatch. A
queued row does not make that same task eligible for a fresh attempt,
even if the row is from the current epoch or the witness's attempt does
not match the stale row. Other queued tasks remain eligible for their
existing revision fence. Invalid or foreign evidence rejects the plan.

Next: feed the real private Terminal journal claim into this planner in
the portable fail-stop test and preserve the distinction between witness,
committed receipt and independent closure. The live adapter still needs
trusted publisher/manifest/deployment evidence and independent owner
custody. Do not promote test records into the production selector.

## Latest: a correlated Terminal device receipt is not independent closure

[Build 8 receipt and closure](../build-log/BUILD-008-TERMINAL-DEVICE-RECEIPT-NOT-CLOSURE.md)
adds exact Terminal scheduling and device receipt evidence to the portable
lab. A validated device reply alone leaves recovery waiting for durable
commit and independent closure. Either observation alone is insufficient;
closure for a different dispatch is denied. Two matching planner inputs
produce only a conditional terminal metadata proposal.

For the real pilot, verify where Terminal's independently provisioned
`FileOwnerEvidence` process is deployed and how its protected authority
binds the exact claim and observed stop. Do not substitute a worker receipt
or process existence for that proof. Separately find the trusted app
deployment association between Auth identity, publisher and exact V2
manifest/release. Until then the pilot selector stays disabled.

## Latest: a fail-stop after the Terminal claim leaves the outcome unknown

[Build 8 lost reply](../build-log/BUILD-008-TERMINAL-LOST-REPLY-RECOVERY.md)
terminates only a disposable child after the actual nonce helper syncs its
claim, before the child reports a result. The parent keeps the first
dispatch digest, cannot claim that nonce again, and requires both a
committed receipt and independent closure. V2 does not treat a
pre-dispatch backup row in an older epoch as retry permission.

Next: verify the actual durable receipt and independent closure on the
approved end-to-end lane once an authoritative Terminal app deployment
association is available. It must bind the real Auth tenant/client,
established publisher, signed Terminal release and exact V2 manifest and
deployment. Keep that proof independent of the current Ship grant. No
promotion or change to live services is justified by this local test.

## Latest: a reopened Terminal nonce journal keeps the original claim

[Build 8 read nonce journal](../build-log/BUILD-008-TERMINAL-READ-NONCE-JOURNAL.md)
adds the exact connector nonce helper to the private disposable file lab.
It reopens the journal, refuses both the repeated signature-bearing
dispatch and a changed fixture request that reuses its nonce, and confirms
the first dispatch digest is unchanged. A local claim does not establish
completion, delivery or safe retry. The default in-memory mode keeps the
same test cases without opening a journal.

Next: connect durable claim-only restart evidence to V2's existing
unknown-outcome recovery without supplying a fake committed receipt or
independent closure. Continue to keep the live selector disabled pending
the trusted Auth client/publisher/release/manifest deployment association
and genuine authorized pilot.

## Latest: signed-stats runner can observe and read a disposable file

[Build 8 connector file observation](../build-log/BUILD-008-TERMINAL-REAL-FILE-OBSERVATION.md)
uses the pinned product connector's path-opening, FileStat, and bounded
read helpers on an inert file in a newly created private temporary root.
An actual file identity and four file bytes feed the signed result;
changing the file invalidates the old identity. The default mode remains
a stat-metadata lab. Neither mode launches the connector or opens a socket.

The live pilot still needs an independently trusted binding between the
actual tenant/client in Arcum Auth, the established Terminal publisher and
exact signed release, and the exact V2 manifest and deployment. OAuth client
registration, a release signature, and a manifest hash do not establish that
link on their own. Keep the live selector disabled until this link and
current Ship permission, actual connector deployment, and operation closure
are independently verified.

## Latest: an independently signed earlier FileStat pins the exact read

[Build 8 signed FileStat lineage](../build-log/BUILD-008-TERMINAL-SIGNED-STAT-LINEAGE.md)
uses two separately authorized Terminal requests and verifies both signatures.
A stat observed after the read claim or for a different path, scope, file
identity or range is not usable. The stat output uses the product JSON shape
with lab metadata. No file was opened by this batch.

Next: exercise the exact connector file observation on an inert disposable
file without bringing up a service. For the live pilot, locate the trusted
association between the enrolled Auth tenant/client, established publisher,
exact signed Terminal release and V2 manifest and deployment. OAuth
registration or a signed bundle alone cannot establish that association.
Keep the independent Ship grant and exact device generation checks.

## Latest: signed producer key comes from the Terminal enrollment decision

[Build 8 connector enrollment decision](../build-log/BUILD-008-TERMINAL-CONNECTOR-ENROLLMENT-DECISION.md)
composes Terminal's real connector claim and replacement rules with its
current membership and signed-read verifier. The lab uses the key,
generation, and read-only ceiling returned by the claim decision. A
different proof key cannot claim the ticket, and a valid replacement
does not authorize an old signed reply. Ticket spending and retirement are
returned candidates, not persisted production records.

Next: find the authoritative application publisher and client enrollment
record used by the deployed Terminal and Arcum Auth. Keep app identity
distinct from the connector generation. Do not enable the production
selector until live current Ship-grant, FileStat and signed read closure are
verified, along with the existing isolation and storage gates.

## Latest: signed read verification uses current Terminal membership

[Build 8 current authority](../build-log/BUILD-008-TERMINAL-CURRENT-MEMBERSHIP.md)
rebuilds the Terminal lease binding with the actual product-domain authority
function before delivery. The tests supply local records for a Ship, its
memberships and resource grant, issuer, and connector. Withdrawing a member
or revoking the grant blocks the result; a newly valid connector generation
cannot accept an old signed reply. The exact and preview contracts remain
separate under the native host. No production authority was involved.

Next: have the application boundary obtain these records from verified
enrollment and current authenticated Ship context, never from request data.
Real qualification still needs a correctly enrolled publisher/client and
device, one authorized FileStat and signed read, and separately observed
closure. Keep live routing disabled until then.

## Latest: signed short and empty replies stay distinct from exact reads

[Build 8 signed preview](../build-log/BUILD-008-TERMINAL-SIGNED-PREVIEW.md)
tests actual Terminal signed short and empty responses under the separate V2
preview operation. Neither response claims EOF or carries a verified file
identity. The exact pinned four-byte case is retained. No production routes,
publisher trust, or credentials were used.

Next: use the established Terminal product-domain harness to check the actual
current membership or delegation and exact device-grant contracts together.
A live pilot still needs genuine publisher/app enrollment, current Ship and
device authority, a real authorized FileStat/read, and independently observed
operation closure. Keep the production selector disabled until those pass.

## Latest: actual Terminal signed reply passes the portable V2 check

[Build 8 signed-reply evidence](../build-log/BUILD-008-TERMINAL-SIGNED-REPLY-CORE.md)
records 50 pinned Terminal domain tests and one portable cross-crate test
passing on srv22075, with Rust 1.89.0, a locked offline build and Git disabled.
The test covers the actual signed dispatch and reply verifier, then admits the
verified exact four-byte window to native custody only for the authorized
request. It uses lab keys, an in-memory reply and a lab-supplied file pin.
It does not authenticate or enroll a real Terminal client, connect to a device,
or establish File Manager readiness.

Next: cover the separate unpinned preview reply with actual signed short and
empty windows and no EOF assertion. For pilot qualification, establish genuine
publisher/app enrollment and current Ship/device grant, then prove a permitted
FileStat, signed exact reply and independently observed closure. Keep the native
host default and any remote capacity optional. Do not enable the production
selector, weaken VPS isolation, or treat the native SSDB file tests as live
enrolled service evidence.

## Latest: pinned Terminal lab refuses a different exact file version

[Build 8 exact captured window](../build-log/BUILD-008-PINNED-EXACT-TERMINAL-WINDOW.md)
passed all 18 pinned tests on srv22075. The adapter preserves
separate expected and verified source pins through the exact
read, refuses a different pin, and returns exact bytes only
under the matching preview-or-download contract. Earlier member
and replay fences remain. The bytes and credentials are
fixtures, not a live FileStat or an Arcum Auth pilot.

## Latest: native exact-window capture keeps the authorized source pin

[Build 4 exact window](../build-log/BUILD-004-PINNED-EXACT-WINDOW.md)
passed 69 VPS core tests, strict Clippy, formatting and release.
The trusted host can now supply a complete exact read window
without loading the whole file. It needs the exact-read grant,
full requested bytes up to 32 KiB, and matching nonzero expected
and verified file identities. Identical bytes from a different
file version are a different idempotent input. The source must
still verify those identities; comparing pins is not provenance
or proof of a live Terminal operation.

## Latest: pinned Terminal lab passes a verified-window-shaped preview

[Build 8 preview capture lab](../build-log/BUILD-008-CAPTURED-TERMINAL-PREVIEW.md)
passed all 18 pinned composition tests on srv22075. The trusted
fixture supplies a bounded window for source offset 4,096, matching
the exact request and current member. A changed offset is denied.
Native delivery returns the fixture bytes without loading a complete
file or claiming EOF. Real Terminal must verify the connector's
signed response and current Ship grant before supplying that window.

## Latest: native previews can consume one verified capture window

[Build 4 capture window](../build-log/BUILD-004-CAPTURED-PREVIEW-WINDOW.md)
passed 69 VPS core tests, formatting, strict Clippy and locked release.
The trusted embedding can supply the already verified bytes for one
bounded preview without first copying the whole file. Native callers
still need a separately authorized preview and exact resource scope.
It rejects out-of-budget and overflowing ranges, does not reslice
at the source offset, and records a distinct captured-window mode
with no source EOF claim. Staged on srv22075 at
`/mnt/arcum-lab/mini-horizon-v2/dot-build-captured-preview`.

For Terminal, verify the existing signed dispatch and result under
the current Ship, device and member authorization before handing a
window to V2. The wire reply is not a complete file, and its mere
byte length does not grant authority or prove source identity. Keep
the production selector closed until the actual pilot passes.

## Latest: isolate two members sharing the same Terminal app and device

[Build 8 member boundary lab](../build-log/BUILD-008-SAME-APP-MEMBER-FENCE.md)
passed all 18 pinned Terminal composition tests on srv22075.
A second fixture member of the same app deployment and device
cannot read, cancel, or replay another member's task key.
Even when a second member gets their own current grant, it
cannot take the prior result. Revocation and rotation stale
the old handle and key; a new grant can submit a fresh key.
This logic stays at the lab Terminal adapter, not V2 core.
The real product test must reuse Terminal's current grant,
not a fixture member ID or an app registration receipt.

## Latest: the pinned Terminal lab signs exact manifest and tenant evidence

[Build 8 signed lab enrollment](../build-log/BUILD-008-SIGNED-FIXTURE-MANIFEST.md)
passed all 18 VPS composition tests. The pinned Terminal v1
Enrollment trait submits real Ed25519 fixture signatures that
bind the exact V2 manifest fingerprint and tenant. The wrong
tenant and changed requested operations are rejected even when
the version is unchanged. An enrolled test app still lacks an
operation grant. The test-only signer, proof encoding, and
in-process verifier are not an Arcum Auth product integration.

## Latest: the catalogue identifies the exact accepted app manifest

[Build 2 manifest fingerprint](../build-log/BUILD-002-EXACT-MANIFEST-FINGERPRINT.md)
passed 69 VPS core tests, strict Clippy, formatting and offline
release. An accepted registration now includes a deterministic
fingerprint of its exact manifest. A same-version replacement with
different capabilities has a different fingerprint and fences the
old readback. The fingerprint is content metadata, not a trusted
issuer signature, a current Ship grant, or a product enrollment.

The first real Terminal pilot must use separately verified app,
publisher and exact-manifest evidence and current per-member Ship
authority. Use one granted member, a second member of the same
Terminal app and device without the grant, then withdraw the first
member's grant and confirm old delivery fails. Keep that membership
at Terminal's boundary, not in Horizon's app catalogue.

## Latest: a signed local SSDB record survives a V2 launch refusal

[Build 5 signed audit composition](../build-log/BUILD-005-SIGNED-NATIVE-LAUNCH-AUDIT.md)
passed all three selected checks on disposable Cloud. Actual V2
prelaunch code used real signed local SSDB ordered append for its
audit sink. A nonmember cannot write intent or hand off the image.
After a signed append succeeds, withdrawing the fixture launch grant
blocks handoff; the exact acknowledged ID remains available and a
separate signed reader confirms the protected row. No provider,
listener, production grant or service was executed.

## Latest: a refused provider handoff preserves its recorded intent

[Build 5 handoff audit](../build-log/BUILD-005-ACKNOWLEDGED-INTENT-REFUSALS.md)
passed 68 core tests, formatting, strict Clippy and offline release
on srv22075. After the sink acknowledges a launch intent, a publisher
trust withdrawal, authority refusal, changed approval or deadline
cannot hide the recorded ID. No refusal invokes the image backend.
The ID is for reconciliation, not proof of a launch or a retry grant.
No provider process or new isolation policy was exercised.

Separately, all 18 pinned Terminal composition tests passed on
srv22075 for the immediately preceding core `0230f5c7e59bffa0077bcf5cb0c7622f7dc95e61`. No
live Terminal access was exercised.

## Latest: reclaim expired native snapshot bytes under quota pressure

[Build 4 byte-pressure cleanup](../build-log/BUILD-004-EXPIRED-SNAPSHOT-BYTE-PRESSURE.md)
passed 68 core tests, formatting, strict Clippy and offline release
on srv22075. A new authorized submission can release expired snapshot
bytes only when no reservation owns them, preserving the old task's
history, idempotency key and expired-result denial. The queue checks
the new grant and deadline again before copying the new slice.
No old task is restarted. Source stage:
`/mnt/arcum-lab/mini-horizon-v2/dot-build-expired-snapshot-bytes`.

## Latest: signed witness recovery detects an intervening SSDB commit

[Build 6 generation fence](../build-log/BUILD-006-SIGNED-WITNESS-GENERATION-FENCE.md)
passed all three selected checks on disposable Cloud. A successful
preflight does not reserve storage. A different write advances the
native generation and the exact old proposal fails, even though its
task row did not change. Re-read the signed witness and current task
before a new generation-bound write; the exact receipt replays only
under the original generation precondition. No change to the live
wire, product enrollment or provider settings.

## Latest: signed ordered witness gates V2 recovery in the file-backed lab

[Build 6 V2 signed witness](../build-log/BUILD-006-SIGNED-V2-WITNESS.md)
passed all three selected tests on disposable Cloud. The V2 fixture
uses actual pinned SSDB signed intake, typed membership, scoped custody
and native storage. A signed body cannot be swapped; a nonmember
cannot append or read the witness. An authorized fresh read of the
exact marker and the fixture's separate closure allow one guarded
native terminal write. Revoking both memberships blocks subsequent
append/replay and witness reads. No enrolled protocol, production
custody, live external callback or deployment was exercised.

## Latest: verified the pinned signed local SSDB ordered route

[Build 6 signed local check](../build-log/BUILD-006-SIGNED-LOCAL-ORDERED-APPEND.md)
passed both selected upstream tests. The exact ordered request signature
is distinct from generic writes; persisted typed stream membership survives
reopening, and withdrawing membership blocks further reads and appends.
Run `sh ci/check-ssdb-ordered-local.sh PATH_TO_EXACT_SSDB_SOURCE`.
This file-only test on disposable Cloud opened no socket and used
test identities. It does not enable or qualify an enrolled wire route.
The earlier native V2 ordered witness fixture remains separate.

## Latest: protect a V2 dispatch witness with native ordered append

[Build 6 ordered witness fixture](../build-log/BUILD-006-ORDERED-NATIVE-WITNESS.md)
passed 25 selected native and crash tests on disposable Cloud.
A real scoped SSDB ordered row prevents ordinary typed update and
delete. The fixture verifies exact dispatch bytes on fresh read,
requires the same principal/delegation for receipt replay, and
allows only a separately guarded terminal row update. It does not
use actual product effect closure or an enrolled write listener.

The pinned Reception source has a signed, locally fenced
`ReadOffice::append_ordered_local` route requiring stream
membership. No equivalent operation was found on the pinned
enrolled client/TLS route. The next separate authentication gate
is qualifying that actual signed local route, not treating a
generic write or response generation as a protected witness.

## Latest: one native SSDB receipt for two competing writers

[Build 6 concurrent write fixture](../build-log/BUILD-006-COMPETING-NATIVE-WRITERS.md)
passed all 24 selected native and crash tests on disposable Cloud,
plus 32 standalone repetitions of the new race. Two guarded writes
begin from the same exact encrypted file version. Only one can
commit and present the matching receipt; the losing write cannot
reuse the winner's receipt or overwrite the row. The storage
engine, contention and fresh reads are real. Upstream effect
closure in this fixture is synthetic, and the live wire witness
remains unavailable. No live data or isolation rule was touched.

## Latest: reusable full Terminal check and real SSDB file crash coverage

[Build 8 full Terminal check](../build-log/BUILD-008-ALL-TERMINAL-TESTS.md)
adds the optional `--all-tests` flag. It passed all 18 tests on
srv22075 with the exact pinned three-file Terminal export, offline
and without Git. Default invocation still selects the five
Terminal-specific tests.

[Build 6 native SSDB crash coverage](../build-log/BUILD-006-PINNED-STORAGE-CRASH.md)
passed 19 file-backed tests and four upstream abrupt-child-exit
matrices on a disposable cloud workspace. This proves native
file recovery, not an enrolled service, protected wire witness,
or live app operation. Keep the strict provider gate unchanged.

## Latest: keep native snapshots borrowed until admission

[Build 4 snapshot allocation](../build-log/BUILD-004-SNAPSHOT-ADMISSION-BYTES.md)
passed all 68 core tests, formatting, strict Clippy and locked offline
release on srv22075. V2 now keeps the exact slice borrowed while it
checks scope, deadline, quota and a possible replay. It only copies
bytes for a fresh accepted task. Exact replays still compare both
bytes and metadata. No change to product authorization or snapshot
integrity semantics. Source stage:
`/mnt/arcum-lab/mini-horizon-v2/dot-build-snapshot-borrow`.

The separately pinned Terminal composition fixture remains the one
tested below. Continue by checking the combined core/fixture and
using real app enrollment and Ship authority for the eventual pilot.

## Latest: exercise the pinned Terminal workload cancellation contract

[Build 8 cancellation lab](../build-log/BUILD-008-TERMINAL-CANCEL.md)
passed all five selected Terminal contract tests on srv22075. Actual
pinned `Workloads::cancel` with synthetic authority denies when the
grant is absent and succeeds for the exact running task when the
grant returns. It releases the native reservation, exposes no bytes
for the cancelled task, and rejects stale completion. Retiring the
app fences old completed handles even with the fixture grant restored.

Use `/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-cancel`. This
is not a complete product shutdown, an authentic Terminal pilot,
or a real filesystem operation. The product selector remains closed.

## Latest: retire an app without retaining its captured bytes

[Build 4 data cleanup](../build-log/BUILD-004-RETIRED-SNAPSHOT-CLEANUP.md)
passed all 67 core tests, strict Clippy, formatting and locked release
on srv22075. Work from `/mnt/arcum-lab/mini-horizon-v2/dot-build-retire-snap`.
Once the exact app revision is fenced and its native reservation
released, the queue drops its snapshot bytes and digest, preserving
task and idempotency records until their deadlines. An incorrect
retirement changes nothing and the other app still needs its own
current grant. This is neither secure erasure nor recall of bytes
previously delivered to an authorized app.

Two clean offline Rust 1.85 releases of the preceding snapshot
preview tree, `5f883fd7e737a11f94cb9ea9cd10dd8dafd3a3e3`, produced identical libraries
and lab example binaries. For the product pilot the unclosed gates
remain authenticated app enrollment, current Ship authority and the
trusted capture handoff. Keep provider isolation, SSDB service
and remote deployment qualifications separate.

## Latest: pinned Terminal contract accepts short and empty previews

[Build 8 preview fixture](../build-log/BUILD-008-SNAPSHOT-PREVIEW.md)
passed all five selected pinned Terminal contract tests on srv22075.
The local lab submits the same 32 KiB preview window shape as
Terminal's browser and gets six bytes or an empty result at exact
snapshot EOF. Exact reads still use a distinct grant; neighboring
device denial and readback revocation remain verified. The production
selector stays closed. Continue from
`/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-preview-eof-fix`.

The adapter and capture are lab fixtures. Nothing connects to the
real File Manager, opens a host path, or issues an authentic grant.
The next product gate is an exact app/publisher/manifest enrollment
and current Ship grant supplying a trusted capture; do not qualify
production from this fixture. The build log above records the verified offline release pair.

## Latest: native snapshot previews preserve short and empty EOF

[Build 4 preview behavior](../build-log/BUILD-004-SNAPSHOT-PREVIEW.md)
passed all 67 core tests, strict Clippy, formatting and offline
release on srv22075. Continue from
`/mnt/arcum-lab/mini-horizon-v2/dot-build-native-preview-eof`.
A separately granted native preview uses a trusted complete
captured snapshot and caps the request at 32 KiB. It can return
fewer bytes or empty at exact EOF. Past-EOF offsets and oversized
requests fail, and exact reads still need their full requested
range and their own operation grant.

For the real Terminal pilot use an inert seed below 32 KiB, despite
the older one-read probe advertising 64 KiB. Preserve the native
connector's actual FileStat identity check for pinned downloads;
a V2 digest of bytes or end-of-snapshot bit cannot substitute for
that capture proof. No Terminal repository or live service changed.

## Latest: scoped native byte integrity metadata

[Build 4 snapshot result metadata](../build-log/BUILD-004-SNAPSHOT-RESULT-CHECK.md)
passed 67 VPS core tests, strict Clippy, formatting and a locked
release on srv22075. An authorized result can now include its exact
resource generation, byte window, SHA-256 and task revision in the
same observation as the bytes. Hashing is bounded by the original
completion deadline. The description is not signed and grants no
authority. No path or provider was opened.

Use `/mnt/arcum-lab/mini-horizon-v2/dot-build-native-snapshot-receipt`.
Next preserve the distinct product behaviors for a 32 KiB preview
request on a tiny file, empty EOF, and identity-pinned exact downloads.
Keep the trusted capture boundary in Terminal; do not have V2 resolve
paths or treat the lab result as an authorized Terminal pilot.

## Latest: pinned Terminal workload receives exact lab bytes

[Build 8 snapshot lab](../build-log/BUILD-008-NATIVE-SNAPSHOT.md)
passed five selected pinned Terminal contract tests on srv22075.
The real Terminal v1 `Workloads` interface feeds the exact typed
lab device into the native scoped snapshot task. The trusted lab
supplies seeded bytes, the expected slice matches, the neighboring
device fails, and revocation blocks delivery. This is not a
filesystem provider or live Terminal access.

Actual staging:
`/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-snapshot-read`.
Continue the production seam only with authentic app/publisher
enrollment, current exact Ship authority, a lawfully captured
snapshot tied to it, and the qualified provider/operational path.
Do not enable the selector from the lab.

## Latest: scoped native byte results

[Build 4 snapshot reads](../build-log/BUILD-004-NATIVE-SNAPSHOT-READ.md)
passed 67 core tests, formatting, strict Clippy and locked release on
srv22075. The built-in native queue can now return a bounded slice
of an immutable snapshot already supplied by trusted embedding,
only for the exact authorized app and resource. It opens no path
or socket. Scope, memory reservation, current grant, completion and
deadline all gate delivery. Repeating identical scoped input is
idempotent; changed bytes are not the same request.

Use `/mnt/arcum-lab/mini-horizon-v2/dot-build-native-snapshot-read`.
Next use this byte-result path in the pinned Terminal-shaped lab
or integrate the actual product only if its canonical authority
and trusted snapshot producer are available. Do not expose path
reads, launch a provider or enable the production selector from this
evidence. The release comparison recorded below belongs to 4564455.

## Latest: two-app native reclamation integration passed

[Build 4 two-app native capacity test](../build-log/BUILD-004-NATIVE-RECLAIM-INTEGRATION.md)
verified the old expired attempt releases the built-in slot, a second
authorized app gets that slot, and late completion from the first
cannot publish or release the new attempt. The old task remains
observable as Expired with no result, so it was not replayed.
All 66 core tests, formatting, strict Clippy and locked release
passed on srv22075. Source stage:
`/mnt/arcum-lab/mini-horizon-v2/dot-build-native-reclaim-integration`.
No external provider or real Terminal call was exercised.

## Latest: reclaim expired native reservations at saturation

[Build 4 reservation reclamation](../build-log/BUILD-004-EXPIRED-NATIVE-CAPACITY.md)
passed 65 Rust 1.85.0 tests, Clippy, format and locked release on
srv22075. Source stage:
`/mnt/arcum-lab/mini-horizon-v2/dot-build-native-expired-reclaim`.
The built-in queue can reclaim a reservation that outlived its
deadline when an authorized new start would otherwise be saturated.
It retains task and idempotency bookkeeping, and rechecks the new
task's current grant and original deadline before trying again once.
This does not cancel an external provider, assume replay safety, or
activate the Terminal product.

## Latest: verified native terminal metadata receipt

[Build 6 native terminal receipt](../build-log/BUILD-006-NATIVE-TERMINAL-RECEIPT.md)
passed 19 locked offline file-backed SSDB tests. The native exact CAS
receipt confirms one matching fresh terminal row; a later identical
value at a different revision fails the old receipt. Fixture was
authored on srv22075 at
`/mnt/arcum-lab/mini-horizon-v2/dot-build-native-terminal-receipt`,
and executed in the permitted disposable cloud fallback.

This uses native keyed Flat storage and the pinned contract, not an
enrolled-client network receipt, protected witness authority, or
permission to disclose a result. The separate live service and
strict provider isolation tests remain open. The real Terminal
enrollment/Ship lab must still use canonical product authority.

## Latest: actual file-backed SSDB restore passed

[Build 6 native encrypted restore](../build-log/BUILD-006-NATIVE-BACKUP-QUEUE.md)
passed 19 pinned native storage tests in the allowed cloud fallback.
A real encrypted checkpoint preceded inert metadata completion.
Restoring the checkpoint under a new key and epoch exposed the old
queued row, not the later marker; the V2 recovery planner refused
a requeue fence. Both source and restored state were checked
read-only after restoration. No task was replayed.

The matching source is staged at
`/mnt/arcum-lab/mini-horizon-v2/dot-build-native-backup-queued`.
This is real native file/backup behavior, not an enrolled socket
service, an isolated provider, product Terminal enrollment, or a
restore of live customer data. Continue enrolled-service qualification
only with verified input and an authorized socket-capable host.

## Latest: pinned Terminal Enrollment trait lab

[Build 8 enrollment lab](../build-log/BUILD-008-ENROLLMENT-CONTRACT.md)
passed all four selected pinned Terminal contract tests on srv22075,
Rust 1.89.0 locked offline with Git unavailable. It exercises the
real v1 `Enrollment` trait on the one-pass local receipt and denies
a neighboring identity, duplicate registration and production
Mini Horizon selection. This uses a lab claim and verifier, no
real service or product enrollment.

Use `/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-enrollment-contract`.
The product can progress when Terminal has authentic app/publisher
enrollment and exact current Ship authority. Neither providing a
view nor returning a lab receipt qualifies the real file/console
route. Use that gate rather than accumulating further enrollment
doubles.

## Latest: one-pass application enrollment receipt

[Build 2 enrollment receipt](../build-log/BUILD-002-SINGLE-PASS-ENROLLMENT.md)
passed 64 core tests, strict Clippy, formatting and locked release
on srv22075. Use
`/mnt/arcum-lab/mini-horizon-v2/dot-build-single-pass-enrollment`.
Initial registration can return the exact local catalogue record
from the same verification without resubmitting the presentation.
The legacy registration method still returns its prior state and
later reads/operations still verify current identity and policy.

Next bind real Terminal enrollment to canonical authenticated app
and publisher evidence plus its exact manifest. The local receipt is
not an Auth credential, operation grant, or production readiness
claim. For Terminal file execution, separately require the actual
current Ship decision and qualified provider path.

## Latest: authenticated app catalogue registration view

[Build 2 registration view](../build-log/BUILD-002-REGISTRATION-VIEW.md)
passed all 63 core tests, strict Clippy, formatting and a locked
offline release on srv22075. The in-process app client can read
only its exact current publisher, identity, manifest version and
deployment revision. This is registration metadata only. It does
not make an app Ready, grant any operation, or expose another app.

Continue in `/mnt/arcum-lab/mini-horizon-v2/dot-build-application-registration`.
A real Terminal call still requires a canonical publisher/app enrollment
and the current exact Ship grant. Add any Terminal lab coverage through
that existing interface only and keep its synthetic authority explicit.
The separate pairwise release proof in the log is for preceding 4703e60.

## Latest: older queued backups cannot authorize replay

[Restore epoch gate](../build-log/BUILD-006-RESTORED-QUEUE-FENCE.md)
passed 62 core tests, strict Clippy, formatting and locked release on
srv22075. Continue from
`/mnt/arcum-lab/mini-horizon-v2/dot-build-restore-queued-fence`.
A row that looks queued in an older backup could have dispatched
after that snapshot. The new epoch now treats it as an unknown
outcome and refuses even a requeue-fence proposal. Same-epoch queued
recovery still needs the exact native comparison, committed receipt,
fresh read and new authorization before admission.

The revised SSDB lab compiles offline with exact pins. Its recovered
historical queued row must be refused; the receipt experiment now
uses an independently fresh task inserted after re-enrollment.
No service or live restore ran. A real socket-capable window and the
protected canonical receipt remain separate from this core protection.

## Latest: exact-generation provider health cleanup

[Build 5 probe cleanup](../build-log/BUILD-005-PROBE-CLEANUP.md)
adds generation-fenced cleanup for pending and attached probes. A
stale probe or one from another supervisor cannot withdraw its
replacement. Withdrawing a current attached probe closes its
health-only channel without touching the provider process, package
stage or runtime qualification.

Continue from
`/mnt/arcum-lab/mini-horizon-v2/dot-build-probe-cleanup`.
Strict provider isolation remains an independent gate; the health
channel tests use local fixture sockets, not real sandbox startup.
The SSDB restore fixture below remains compile-only. For the live
Terminal pilot, use verified app enrollment and current exact Ship
authority rather than lab grant objects.

## Latest: compiled a restore-before-completion drill

[Build 6 restore fixture](../build-log/BUILD-006-SSDB-RESTORE-UNKNOWN.md)
backs up a disposable dispatched task, then completes it outside the
checkpoint. The opt-in service case verifies restored history has a
new enrolled epoch, the original dispatched row and no post-backup
marker. Neither the missing marker nor a fixture closure may authorize
a replay. The marker is not a native protected receipt.

Use `/mnt/arcum-lab/mini-horizon-v2/dot-build-ssdb-restore-unknown`.
Exact source compiled offline on the cloud fallback against the pinned
SSDB build and both upstream parity tests passed. The new service case
was listed, not run. Next run under short TMPDIR only on an authorized
socket-capable disposable host with the exact source. Still not a
live backup drill, guaranteed custody, provider isolation, or Terminal
app enrollment.

## Latest: preflight live SSDB socket path length

The Linux live-service harness now rejects an overlong Unix socket
path before reading source or compiling. On srv22075, both `--live`
and `--provider-live` rejected the 121-byte per-job path, and the
short `.build-tools/tmp` data-volume path passed preflight. Use a
pre-existing suitable short absolute TMPDIR when live source/capability
becomes available. The check never opened a socket and is not an
isolation qualification or service pass. The frozen core and
compile-only fixture evidence below still applies.

## Latest: fresh core reproduction passed

On srv22075, two fresh Rust 1.85.0 locked offline builds of the
`072120d` core from different directory depths produced byte-identical
library and lab executable artifacts. The
[build log](../build-log/BUILD-006-SSDB-TERMINAL-RECEIPT.md#fresh-core-reproducibility)
records both matching hashes. No provider or database was launched.
This does not change the separate compile-only SSDB fixture result
or the pending real Terminal enrollment and Ship grant.

## Latest: exact SSDB receipt lab compiled, live run pending

[Canonical SSDB receipt fixture](../build-log/BUILD-006-SSDB-TERMINAL-RECEIPT.md)
was written and formatted on srv22075 at
`/mnt/arcum-lab/mini-horizon-v2/dot-build-ssdb-terminal-receipt`.
The cloud fallback had the exact pinned SSDB source. Its locked offline
Rust 1.89.0 run verified that input and compiled both upstream binaries
and the extended live fixture; both upstream parity tests passed.
The new opt-in case was listed in the built executable but was not
run: no Unix-socket service was started.

The test uses disposable terminal metadata, not the Terminal V4
product. It must deny custody even when a generic commit succeeds
and a plausible exact row is observed, without an authenticated exact
write receipt. Run those actual service assertions only on a suitable
authorized socket host with verified source. A native protected
receipt and strict provider isolation remain separate gates.

## Latest: confirm recovered terminal task metadata

[Terminal task recovery confirmation](../build-log/BUILD-006-TERMINAL-CUSTODY.md)
passed 62 tests, strict Clippy, formatting and locked release on
srv22075. Use
`/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-custody-confirmation`.
The recovery planner requires the exact committed terminal metadata
write receipt and an independently authenticated fresh row in the same
enrolled epoch. A mismatch in attempt, revision, request or observation
cannot confirm custody. This code has no access to the result payload
and cannot authorize replay or dispatch.

The next durable gate is a canonical protected write and exact fresh
read through the pinned SSDB adapter, on approved disposable inputs.
No database or provider was started here. Terminal V4 authenticated
enrollment and the product's current exact Ship grant are separate.

## Latest: trusted native host reservation accounting

[Native usage build](../build-log/BUILD-004-NATIVE-USAGE.md) passed
61 tests, format, strict Clippy and locked offline release on srv22075.
Continue from `/mnt/arcum-lab/mini-horizon-v2/dot-build-native-usage`.
The trusted embedding can now distinguish configured CPU/memory/storage
budgets from actually committed reservations. No aggregate usage or
other tenants' data is returned to application clients.

The exact pinned SSDB source still has not been found on the VPS:
nine previously present candidates failed the lockfile pin. Do not
substitute them or retry a transport policy denial. Next qualify the
actual app enrollment/current Ship grant or continue a separate
durable-recovery slice; the pinned Terminal arithmetic lab is not
a live pilot and must not open the selector.

## Latest: pinned Terminal exact-resource lab verified

[Exact-resource Terminal lab](../build-log/BUILD-008-EXACT-RESOURCE.md)
passed all three selected tests on srv22075, Rust 1.89.0 offline and
without Git. Use `/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-exact-resource`.
It feeds the verified pinned contract's typed DeviceScope to the V2
native task in a lab. Unscoped/neighboring driver requests and polling
after lab grant revocation fail. It is not deployed Terminal.

The next Terminal product acceptance still requires authentic app
and publisher/manifest enrollment and the exact current Ship grant,
using the actual product file path rather than the arithmetic fixture.
Do not activate the selector or successors on lab evidence.

## Latest: exact-resource native execution

[Exact-resource native build](../build-log/BUILD-004-EXACT-RESOURCE.md)
adds explicitly targeted submission, driver start and finish, and
application progress, snapshot and cancellation for the existing
built-in arithmetic operation. The supplied resource and generation
must match the binding on every authorized step. The non-resource
entry points still deny resource-only tasks; no worker, external
process or File Manager provider was activated.

On srv22075 use `/mnt/arcum-lab/mini-horizon-v2/dot-build-native-exact-resource`.
Next adapt the existing pinned Terminal lab to supply its exact typed
DeviceScope to this path and prove grant withdrawal/target rotation
through it. This remains lab-only until the Terminal product provides
authenticated app enrollment and a current exact Ship grant. Do not
treat an arithmetic result as a native Terminal file operation.

## Latest: app bootstrap input gate

[Bootstrap input build](../build-log/BUILD-002-BOOTSTRAP-INPUT.md)
passed 60 offline tests, strict Clippy, formatting and release on
srv22075. Source staging:
`/mnt/arcum-lab/mini-horizon-v2/dot-build-bootstrap-input`.
The core refuses malformed manifest structure and empty or oversized
proof data before calling the external verifier. Valid-shaped proof
is still untrusted until the configured adapter verifies it.

For the real Terminal pilot, Arcum Auth's native authentication checks
sender evidence and resource audience; introspection does not prove
the presenting request. JWT-SVID returns a current workload identifier,
not a Terminal manifest publisher. Bind the canonical publisher/app
enrollment separately and require the exact current Terminal Ship
decision in the product path. Do not authorize via discovery or use a
live Auth call as a build probe. The selector remains closed.

## Latest: atomic resource policy installation

The trusted embedding can apply one bounded policy group all at
once. Empty, duplicate and oversized input, or insufficient rule
capacity, changes nothing. Successful policies remain monotonic;
a repeated group does not consume additional capacity, and its
rules affect only the named tenant. This does not grant any app
access, mint operation handles or activate a provider.

Use the verified source staging tree
`/mnt/arcum-lab/mini-horizon-v2/dot-build-resource-policy`. See
[build evidence](../build-log/BUILD-003-RESOURCE-POLICY.md).
For the actual Terminal pilot, bind authentic Arcum Auth caller
and publisher evidence to the exact Terminal app identity, then
follow the existing native Bridge `authorize_file` path:
`workspace_with_member`, current exact grant-bearing tool and
device generation, followed by fresh `FileAuthorization::matches`
checks before release. A member grant list or a synthetic verifier
is not a substitute. Leave the live selector closed until proven.

## Latest: fresh VPS reproducibility passed

Two independently rooted, locked offline builds on srv22075 of the
`a87c004` core source produced byte-identical [artifacts with recorded
SHA-256 values](../build-log/BUILD-008-PROGRESS.md#fresh-two-directory-reproducibility-follow-up).
This settles the earlier comparison timeout for that source only.

Next: finish testing the staged atomic resource-policy batch on
srv22075 before publishing it. Its all-or-nothing control is for the
trusted embedding, not a grant or real Terminal enrollment. For the
Terminal product handoff, compare the native `ShipAccessStore` current
member/fence checks and actual file runtime's exact tool/device gate;
listing grants or reusing lab authority does not authorize a V2 call.

## Latest: pinned Terminal workload polling lab passed

[Terminal workload lab](../build-log/BUILD-008-PROGRESS.md) passed all
three selected contract tests on srv22075 with Rust 1.89.0, fully
offline and with Git stubbed to fail. The real Terminal v1 Workloads
start/cancel trait is linked from the exact verified export; the poll
is lab-only because the trait has no progress method. Do not repin the
export for this lab: the Rust contract already matches the newer
Terminal integration head, whose manifests are different.

Continue from the verified VPS source
`/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-progress`.
Next product gate: authentic Terminal app enrollment plus current
exact Ship authorization through the product path, independently of
strict provider isolation and protected SSDB witness custody. Keep
Terminal first, then the roadmap's R2D2 and SellxBuy. No live selector
or successor app work was activated by this lab.

## Latest: native progress polling verified on srv22075

[Native progress build](../build-log/BUILD-004-PROGRESS.md) passed 58
tests, formatting, strict Clippy and a locked offline release on
srv22075. Work from the verified
`/mnt/arcum-lab/mini-horizon-v2/dot-build-native-progress` staging tree.
The caller may poll events after its last revision for the same opaque
ticket; identity and grant are checked first, future revisions fail,
and nothing is durable across a restart.

Next wire incremental event reads into the pinned Terminal lab client
only, then verify the same current grant before and after revocation.
Do not enable the live Terminal selector without authentic app
enrollment and the current exact Ship grant. SSDB witness custody and
strict provider isolation are separate gates. Do not treat the release
hash as two-directory reproducibility evidence.

## Current handoff: enforce the pinned core toolchain offline

- Core and reproducibility entry points now resolve the checkout from the
  script path and reject a wrong Cargo or compiler version before build
  phases. The core pin is Rust 1.85.0; the separate pinned SSDB and
  Terminal checks retain Rust 1.89.0. No Git or GitHub Actions is needed
  to run these local checks.
- On srv22075, all four changed shell files passed syntax checks,
  `sh ci/test-core-toolchain.sh` passed from outside the checkout, and the
  actual installed Rust 1.85.0 passed `cargo fmt --all -- --check`.
  Both entry points also rejected the actual installed Cargo 1.89.0
  before building. The regression uses mock tools for phase ordering
  and does not assert reproducible Rust binaries.
- The exact scoped-operation Build 3F source is staged on the VPS. The
  targeted VPS Rust test timed out while compiling; the recorded 57
  core tests, locked release and both Terminal fixtures are separate
  offline fallback evidence. Do not re-run a duplicate under the same
  short limit or claim a VPS runtime pass.
- Use the VPS data volume, with temporary and target directories
  outside the source. Rerun the locked compilation as one bounded
  phase at a time after checking existing logs. Do not stage payloads
  on the gateway or bypass refused transfers. For product acceptance,
  the outstanding gates are authenticated Terminal enrollment and a
  current exact Ship grant, protected SSDB witness custody, and strict
  provider isolation. A fixture pass must not open the live selector.

## Verified facts for this batch

- [Build 5J](../build-log/BUILD-005J.md) at `9df709d5c6bb5de2b24f63101b36300d4326a4cd`:
  stage handles fence exact installations; a previous stage cannot change
  the new one after restaging the same package coordinates.
- [Build 5K](../build-log/BUILD-005K.md) at `c57982cca13c350bcf99595893f004804bafdf45`:
  the supervisor reclaims removed-stage capacity without affecting a
  different quarantine or evicting live candidates. `sh -x ci/check.sh`
  passed 51 tests plus lint and locked release. No provider was launched.
- [Build 6L](../build-log/BUILD-006L.md) records the pinned native storage
  and client baseline. [Build 6W](../build-log/BUILD-006W.md) records the
  later live enrolled SSDB and isolated launch qualification on disposable
  Linux.

## Continue from here

1. If the registered Fleet connection is exposed, select **srv22075** and
   verify the host and use `/mnt/arcum-lab/mini-horizon-v2/source` as the
   source checkout with build tooling and artifacts kept in sibling
   `.build-tools`.
   Migrate the latest verified source through Fleet. Verify it with
   `ci/verify-source-checkout.py` from a trusted copy of the tool, then
   run the locked build with a separate target directory. Keep the cloud
   copy intact until the new workspace passes. Use the gateway only
   for Fleet routing and temporary source transfer staging. Use
   srv22075 for development.
2. On that authorized, disposable development workspace, run the locked
   local checks. Advance provider isolation only with the unchanged
   `ci/check-provider-isolation.sh` and the separate child-peer probe.
   Qualify the actual enrolled SSDB service separately with
   `ci/check-ssdb-service.sh`, using the pinned source in its fixture
   manifest and no production data. Do not substitute easier probes.
3. While the host or live gate is unavailable, advance independent safe
   work locally: prepare durable audit evidence for package lifecycle
   decisions or tie the pinned SSDB fixture to canonical recovery scope. Never relax isolation, fabricate authority,
   start remote execution, or call a fixture a Terminal V4 pilot.
   Terminal V4 is an application client; the native host remains the
   default target and is not registered as a worker.

Make a coherent implementation batch, run `sh ci/check.sh` locally, verify
the published commit on the implementation branch, and update this handoff
with what passed, what remains, and the next concrete action. GitHub Actions
is supplementary. The ten-minute wake is fallback, not the pace of the work.

## Build 6M update

[Build 6M](../build-log/BUILD-006M.md) records the refreshed local baseline,
separate strict Linux probes and live pinned SSDB smoke test on the disposable
cloud workspace. The recovery fixture now pins the Unix socket and peer UID
and GID in addition to the enrollment scope. Continue from the current branch
head. The next qualification is to bind an actual isolated provider child to
the supervised peer channel while preserving the existing strict policy.
Also carry the pinned SSDB service evidence into the native recovery adapter,
including a fresh scoped observation after restore. The real Terminal V4
pilot still requires its application-client interface and authority.

Fleet verified the Build 6M checkout on srv22075. Its locked checks and
separate child-peer probe passed. Its unchanged Bubblewrap probe failed
while setting up loopback. Use the disposable local Linux environment,
where both separate probes passed, to develop and verify the combined
strict launch and peer-binding path. Retain the srv22075 failure until
that host passes the unchanged check.

## Build 5L update

[Build 5L](../build-log/BUILD-005L.md) passed the new combined Linux lab probe
locally. One inert Bubblewrap child checked isolation and completed the
kernel-authenticated health exchange over its sole mounted socket. Run
`sh ci/check-provider-isolated-peer.sh` alongside the two existing probes.
The next provider gate binds a verified quarantine installation to the
launched child's lifetime through the package supervisor. Keep the srv22075
strict-probe failure open and continue native SSDB recovery adapter work
independently.

## Build 5M update

[Build 5M](../build-log/BUILD-005M.md) completed the combined lab probe through
the package supervisor. The exact quarantined bytes ran under Bubblewrap,
and restaging identical bytes closed the original child's health channel.
The next provider gate is a runtime launch path that preserves verified
executable custody and checks explicit authority before spawn.

## Build 5N update

[Build 5N](../build-log/BUILD-005N.md) delivers sealed custody for verified
provider bytes and exercises descriptor-only materialization in the local
supervised Bubblewrap lab. Runtime activation still requires an explicit
provider launch decision bound to the current exact installation and host.
The native SSDB recovery adapter remains independent of that launch gate.

## Build 6N update

[Build 6N](../build-log/BUILD-006N.md) qualified the canonical pinned SSDB
restore and reconnect path on the disposable local service. A freshly
enrolled client read the recovered row at the higher epoch. The service
explicitly rejected both the old enrollment on the restored socket and a
stale row-version update. Use this path to qualify the Mini Horizon task
recovery adapter with its own scoped rows and exact receipts.

## Build 6O update

[Build 6O](../build-log/BUILD-006O.md) exercised the existing queued recovery
guard against a task fixture through the live pinned SSDB service. The
guard fenced the queued row after reconnect and rejected the old epoch and
stale plan. A live commit generation and a later read still leave
confirmation at `MissingReceipt`. The next gate is verified exact mutation
receipt evidence for the written row revision before reconsidering task
admission.

## Build 6P update

[Build 6P](../build-log/BUILD-006P.md) verified queue fence persistence across
a second live service restart and demonstrated a same-value rewrite with
a newer revision. The pinned ordinary client lacks a separate authenticated
mutation receipt with the written row revision. Keep confirmation gated
until that evidence is available. Provider launch authority and the real
Terminal V4 composition remain separate qualification gates.

## Build 5O update

[Build 5O](../build-log/BUILD-005O.md) exercises an explicit trusted local
launch check at the sealed-image handoff. The lab authorizes the exact
tenant, native host, staged installation and verified manifest. It
rejects missing, mismatched and changed decisions before invoking the
backend. Runtime activation still needs canonical authority and a
configured isolation backend with verified host identity.

## Build 6Q update

[Build 6Q](../build-log/BUILD-006Q.md) requires a distinct nonzero read
identity in the queued-fence confirmation API. The live service fixture
passes the actual libssdb read request ID. Keep admission gated on an
exact write receipt and authenticated fresh observation. Launch authority
integration and the real Terminal V4 pilot remain open.

## Build 8A update

[Build 8A](../build-log/BUILD-008A.md) compiles the actual pinned Terminal V4
infrastructure crate with a read-only V2 application-client lab. The
Terminal scope checks and V2 operation-grant denial both passed. The
production selector still rejects the Mini Horizon path. The real pilot
needs verified Terminal enrollment, live Ship authority and a qualified
application composition before enabling that path.

## Build 5P update

[Build 5P](../build-log/BUILD-005P.md) gates sealed-image handoff on an
acknowledged launch intent, then rechecks current trust and authority.
The local test uses an in-memory audit stand-in. Qualify a real SSDB
audit adapter with durable installation identity and separate launch
outcome evidence before production activation.

## Build 6R update

[Build 6R](../build-log/BUILD-006R.md) qualified separate launch intent and
outcome rows over the disposable live SSDB service. Both survived restart,
a conflicting insert could not replace the intent and an adjacent
enrollment could not read it. Use this evidence when wiring the runtime
audit adapter. Durable installation identity and authoritative launch
outcome receipts remain open.

## Build 5Q update

[Build 5Q](../build-log/BUILD-005Q.md) carries the installation ID and
authority revision together through launch intent and backend handoff.
Substituting the ID during audit denies launch even at the same
revision. The production authority still must resolve the persistent
installation record, and SSDB audit adapter and outcome integration
remain open.

## Build 6S update

[Build 6S](../build-log/BUILD-006S.md) linked the real launch audit hook
into the pinned live SSDB fixture. The sealed-image callback received its
intent identity only after the enrolled client acknowledged the write.
The intent contains the verified manifest digest and survived restart.
Production event allocation and authenticated reconciliation after an
uncertain write remain open.

## Build 6T update

[Build 6T](../build-log/BUILD-006T.md) verified that a rebuilt audit adapter
cannot reuse an occupied intent row to trigger another backend handoff.
It also exercised a real committed intent with its acknowledgement
discarded at the adapter. The persisted row was recovered by an enrolled
read, while the uncertain handoff stayed denied.

## Build 6U update

[Build 6U](../build-log/BUILD-006U.md) qualified one end-to-end laboratory
launch using the real SSDB audit hook, the sealed image and the strict
Bubblewrap health peer. Use the opt-in `--provider-live` mode on a
qualified disposable Linux host. Production launch authority, event
allocation, authenticated outcome reconciliation and the real Terminal
V4 pilot remain open.

## Build 6V update

[Build 6V](../build-log/BUILD-006V.md) ties the recorded laboratory exit
outcome to readiness on the supervised child's pidfd. A healthy response
alone leaves the process running. Production process custody and
reconciliation after a supervisor disconnect remain open.

## Build 6W update

[Build 6W](../build-log/BUILD-006W.md) qualified abrupt loss of the lab
launcher with the child health socket still open. The child's pidfd
reported exit and a separate abnormal outcome survived SSDB restart.
The production launch and recovery paths still need trusted process
custody, authenticated outcome reconciliation and canonical authority.

## Fleet checkout refresh

Fleet verified all 130 tracked files at
`2c29c13c921b2cb2ca3c0f71b5b954d4eda3391d` in
`/mnt/arcum-lab/mini-horizon-v2/source` on srv22075. The unchanged
strict preflight with Bubblewrap 0.9.0 still fails there with
`loopback: Failed RTM_NEWADDR: Operation not permitted`. Continue
combined provider qualification on disposable local Linux. The pinned
Terminal V4 discovery fixture passed again locally at Build 6W.
The local locked runtime baseline and all 22 pinned storage tests,
including the four selected crash cases, also passed at that checkout.
On srv22075 the Rust 1.85.0 locked baseline passed at Build 6W. The
existing job returned exit 0 after formatting, Clippy, all 51 tests and
the locked release build. The evidence is in
`/mnt/arcum-lab/mini-horizon-v2/.build-tools/ci-2c29c13/output`
and the sibling `exit` file.

## Build 6X update

[Build 6X](../build-log/BUILD-006X.md) confirms the queued fence in the
live fixture using an insert-only witness written atomically with the
task row. The witness read supplies the exact written revision. A later
same-value rewrite fails confirmation. Before production use, qualify
witness allocation, write authority and append-only custody.

## Build 6Y update

[Build 6Y](../build-log/BUILD-006Y.md) reconstructs fence evidence after a
live SSDB restart. The original client write acknowledgement is out of
scope. A competing commit with an occupied witness key is rejected
atomically, and the task row stays unchanged. The production adapter still
needs protected witness custody and a durable exact-request allocation.

## Build 6Z update

[Build 6Z](../build-log/BUILD-006Z.md) showed that an ordinary enrolled write
grant can rewrite the witness, even with identical bytes. The new revision
fails confirmation against the unchanged task. Production admission
requires protecting witness custody under the same atomic write boundary.

## Provider host recheck at Build 6Z

The unchanged non-root preflight still failed on srv22075 with
Ubuntu kernel `6.8.0-149-generic`, Bubblewrap `0.9.0-1ubuntu0.3`
and `RTM_NEWADDR: Operation not permitted`. The kernel audit for that
run recorded the transition from `unconfined` to `unprivileged_userns`
at namespace creation. This identifies the host policy at the failing
run. Keep strict isolation qualification on a suitable disposable host.

At `6545d386fbb98130142823c2d135ae4de097b0a0`, the local pinned
`--provider-live` suite passed both upstream checks, both live service
fixtures and both strict audited launch cases. The local locked baseline
passed formatting, Clippy, 51 tests and release.

## Build 5R update

[Build 5R](../build-log/BUILD-005R.md) at `fcd2b69f2f1e1efea1827e585cdf6a4def1f7f76` carries one
deadline across trust, authority, sealed image and durable audit before
handoff. Rust 1.85.0 locked format, Clippy, 52 tests and release passed in
the rehydrated Dot sandbox. The deadline regression does not launch a
provider. The strict local isolation probe was denied during loopback;
keep the earlier passing disposable Linux evidence separate from this
sandbox. Do not relax that check.

Next: on an independently qualified disposable Linux host, run the pinned
Rust 1.89.0 `ci/check-ssdb-service.sh PATH --provider-live` using the exact
new source and preserve the acknowledged-intent/no-spawn distinction.
Continue Terminal V4's real enrollment/Ship binding separately from the
production SSDB witness write-policy gap. Use any authorized Fleet
connection only for srv22075 and verify the server checkout first; do not
write or build on the gateway.

Rust 1.89.0 follow-up: all 190 SSDB source blobs matched the pin, the
canonical binaries built, both parity checks passed, and the updated
combined fixture compiled offline. This sandbox denied AF_UNIX listener
creation as well as Bubblewrap loopback, so do not repeat the live command
here or infer a live pass. The next useful live run needs a suitable
disposable Linux workspace; continue independent Terminal scope work
without enabling its unqualified selector.

## Build 0C: verified VPS development without relying on direct Git

[Build 0C](../build-log/BUILD-000C.md) records the verified source at
`0ec62352e4f244f26cde7c5c254a0643433d310e`: 134 files matched, 52 Rust tests and
the separately resumed locked release passed on srv22075. Continue from
the files on `/mnt/arcum-lab/mini-horizon-v2/source-0ec6235`; keep
Builder 2's earlier `source` intact. Build, test and keep local notes even
if GitHub is unavailable; publish checkpoints independently when possible.
Keep temporary files, Rust homes and targets on the large volume.

Run `ci/check-development-layout.sh` from a trusted copy before creating
new outputs. Its optional `--pinned-service` checks Rust 1.89.0 separately
from core Rust 1.85.0. At first VPS preflight, 1.89.0 was missing; verify
its toolchain result before running those tests. The unchanged strict
srv22075 confinement gate remains open and no provider may activate there
without a passing approved isolation check. Continue the Terminal V4
enrollment/Ship authority and protected SSDB witness gates separately.

## Build 8B: Git-free pinned Terminal fixture

[Build 8B](../build-log/BUILD-008B.md) passed the pinned Terminal V4
read-only discovery/grant-denial fixture on srv22075 with Rust 1.89.0
and no Git executable. The byte-verified export is staged under
`/mnt/arcum-lab/mini-horizon-v2/.build-tools/ci-dot-008b/pinned-terminal`.
Run only on the data volume with explicit Rust homes and TMPDIR; use
`--source-export` for the exact three pinned files. The same harness
rejected modified input before compilation. This still is not the
real Terminal pilot, which needs authentic enrollment and live Ship
authority tied to the exact V2 app and operation.

## Build 5S: carry the launch deadline into the backend

[Build 5S](../build-log/BUILD-005S.md) verified 54 Rust 1.85.0 tests,
formatting, lint and the separately finished locked release on srv22075.
Use the checked VPS sources in `/mnt/arcum-lab/mini-horizon-v2/dot-build-005s`.
The backend uses the original authorization deadline at spawn and for
bounded startup metadata. Missing or late metadata cannot return custody.
Do not infer a live launch from these tests. Keep test and release commands
separate on slower targets so the Fleet command ceiling does not interrupt
the combined gate. Next, qualify the updated pinned SSDB integration
fixture offline and run a live combined check only on suitable isolated lab
infrastructure. Terminal V4's canonical enrollment and Ship grant
composition remains separate. Do not require Git networking for either.

## Build 6AA: Git-free pinned SSDB source checks

[Build 6AA](../build-log/BUILD-006AA.md) verifies and copies pinned
SSDB inputs without invoking Git. The shared copy check and all refusal
cases passed on srv22075. Continue in
`/mnt/arcum-lab/mini-horizon-v2/dot-build-006aa`. Verify all 190 files
from the separate pinned export before the checked Rust 1.89.0 service
fixture. A finite on-VPS worker waits for all exact transfer parts and
starts validation when they arrive; consult the existing job logs before
attempting another build. Duplicate/wrong pins and link traversal must
fail before the affected file is copied. A socket-only SSDB run does not
qualify strict provider isolation or a real Terminal pilot.

Build 6AA follow-up: all 190 pinned SSDB files passed hash verification,
both upstream parity tests passed and the 5S-updated integration fixture
compiled offline with Rust 1.89.0 and Git disabled. That compatibility
check was supplementary and compile-only; development and the 54-test
baseline remain on srv22075. The VPS transfer was blocked before
service startup. Do not bypass its safeguard or loop on the same
transfer. Continue a separate substantive product slice while an
approved source delivery path is unavailable.

## Build 3E: exact application-resource grants

[Build 3E](../build-log/BUILD-003E.md) adds an opt-in resource-specific
binding gate. No legacy app-wide grant, manifest coverage, or native
arithmetic path can substitute for an exact resource authorization.
Work in the verified VPS source `/mnt/arcum-lab/mini-horizon-v2/dot-build-003e`.
The VPS compiler timed out during verification; identical VPS source
blobs passed 56 tests and a locked release offline in a disposable
fallback. Do not call this a new VPS release pass. The separate pinned
Terminal fixture must still prove scope handoff in its lab; a real pilot
needs verified Terminal enrollment and current Ship authority tied to
the exact V2 app and operation.

## Build 8C: Terminal scope separation verified against pinned source

[Build 8C](../build-log/BUILD-008C.md) connects the typed Terminal
Ship/resource/device/generation tuple to the new V2 resource gate in the
inert pinned-client fixture. Separate offline Rust 1.89.0 verification
passed both Terminal contract tests with Git disabled after the VPS
compile timed out. The two fixture file hashes match the VPS authored
source. Do not open Terminal's unqualified production selector: the
remaining gate is an authentic enrollment and live Ship decision bound
to this exact application and operation, not another synthetic grant.

## Build 3F: prepare scoped operation groups without partial grants

[Build 3F](../build-log/BUILD-003F.md) passed 57 core tests, release and
both pinned Terminal fixture tests in offline fallback. The exact
resource batch is bounded and all-or-nothing, with a final current
grant check and no manifest-wide coverage claim. A separate verified
copy is being staged for VPS development; do not rely on a Git fetch.
Live Terminal still needs canonical enrollment and Ship authority tied
to this exact resource and operation. Production provider isolation
and protected SSDB witness custody are independently open.


## Build 009: V2-owned Client App Template — first scaffold slice

See the exact [Build 009 report](../build-log/BUILD-009-CLIENT-APP-TEMPLATE.md). The reusable client-app starter lives in this V2 repository under templates/client-app/; tools/create_client_app.py creates a separate app project with its own identity and an exact V2 SDK revision pin. The generated Rust shell compiles against the actual current LocalClient API and exposes compatibility planning plus exact operation binding, without creating trusted authority or claiming generic provider invocation.

The implementation is committed as [7ab9a62](https://github.com/TEST11R/mini-horizon-v2/commit/7ab9a62c14f0c8fa6f0d3a03b2e2b7961e91bb7f) on implementation/continuous-build. ERA verification passed all standard checks: pinned Rust 1.85.0, formatting, strict Clippy, 106 Rust tests, five generator tests (including generated-app check/test and in-repository path rejection), and optimized release build. The Terminal V4 integration directive now states that the template is owned by V2 and Terminal is the first validation client, not its owner.

The first slice is not the finished universal client runtime. General typed capability invocation, a qualified application-facing transport, durable app registration and the persistent capability-proposal/review/build/qualification workflow remain open. No live service or product deployment was changed.


## Build 010: multi-runtime template and pre-auth configuration

See the exact [Build 010 report](../build-log/BUILD-010-MULTI-RUNTIME-PREAUTH.md). The V2-owned template now generates Rust or Python clients from the same app manifest and non-secret pre-auth config. It supports stable app-ID preservation for existing clients. The Python 3.12 starter validates pre-login API/surface settings, tenant OIDC and separate platform/local-account realms, ARCUM-compatible environment aliases, subject binding, audience separation, cookie/session policy, OIDC state/nonce/S256 PKCE and secret references.

The implementation is committed as [5ad2877](https://github.com/TEST11R/mini-horizon-v2/commit/5ad2877cd2862525a3ba1c773483175bf29987dd) on implementation/continuous-build. ERA local validation passed py_compile, eight generator tests, generated Rust Cargo lock/check/test, generated Python compilation and seven focused pre-auth tests. The complete pinned Rust 1.85.0 ci/check.sh passed: formatting, strict Clippy, 106 Rust tests, eight generator tests and optimized release build. git diff --check passed.

The Python client still needs a qualified V2 adapter/transport and typed capability invocation. The config loader does not implement authentication; each app auth adapter must perform real OIDC discovery/JWKS, signature, issuer/audience, state/nonce/PKCE, subject binding, session/logout/revocation checks. No external IdP, provider activation, live Terminal config, service or two-VPS pilot was changed.
