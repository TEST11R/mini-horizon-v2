# Native signed connector manifest custody

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The existing canonical Mini Horizon V2/AMF node now has an actual
read-only durable manifest source. It uses the same already opened SSDB
KvStore as the canonical service registry, catalogue and Guard; manually
assembled ports without that shared store cannot open this custody path.
An external trusted publisher must provision the exact record and current
publisher trust independently. A record cannot nominate its own key.

The canonical format is the existing version-one signing input followed by
a fixed 64-byte detached signature, with a maximum 12 KiB record, below the
16 KiB native SSDB value limit. Decoding rejects unknown formats or tags,
oversized/truncated/trailing bytes, invalid IDs, noncanonical operation
ordering and duplicates. Encoding/decoding alone conveys no trust.
The current row key is a domain-separated length-delimited digest of tenant,
application router and service; the reader independently compares the exact
decoded scope. Missing/corrupt/substituted records fail closed. The signed
node then verifies the current independent signer, exact canonical metadata
digest, policy and operation scope; existing Guard and effect authority
remain mandatory. There is no production manifest writer in this change.

ERA ARM64, Rust 1.89.0, locked offline:
- All 123 root tests (17 AMF adapter tests including two new codec cases),
  all 12 canonical runtime ordinary tests (one explicit native test ignored),
  both formatting checks, strict all-target Clippy and optimized builds passed
  in job_744fb3156803.
- Actual disposable native SSDB seed and engine/process restart check passed
  in job_ce9a144459ed (5.33 s and 3.37 s). A test-only publisher wrote one exact
  signed connector record, the canonical node read the durable record,
  dispatched a synthetic effect under a real consumed native Guard grant,
  then reopened the same canonical table and re-read the signed record
  after restart. A different router and a replayed call were refused.
- Synthetic trust and effect destination are used; no real production owner
  signature, live panel, terminal/provider transport, remote peer, or user
  login has been qualified. No GitHub Actions or live changes.

Next: platform-owned app client wiring through the existing Mini Horizon
native authenticated IPC and application/action grants, independently
verified Ship/pilot identity, canonical AMF node and Zero Workload. Do not
add a Terminal-owned transport or silently use the old lab host as product
routing. ANP application traffic remains unqualified.
