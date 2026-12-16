# Build 6: terminal metadata proof through native SSDB receipt and read

The native file-backed test confirms one exact single-row CAS using
its committed native receipt and a separately reopened scoped row.
The pinned engine binds the exact request and mutations and writes
the committed generation as the revision of that row. An unchanged
value at a later native revision is not the original write and must
not confirm the old receipt. A V2 confirmation still contains no
payload and never permits replay or disclosure.

Exact tested fixture blob `7cc80c37a964583612ffc4c4bce3698e6a4105ef` was formatted on srv22075.
In the permissible disposable cloud fallback, Rust 1.89.0 with
Git stubbed verified all 68 pinned SSDB storage source files
(at `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`) and ran
`sh ci/check-ssdb-storage.sh PATH_TO_EXACT_SSDB_SOURCE` without
network fetch. All 19 locked offline tests across five suites passed,
including the extended guarded terminal write and the actual file
restore no-replay case. No socket, process provider or service was
started.

The native keyed-store receipt is not qualified evidence for the
generic enrolled Wire response or atomic insert-only witness
policy. The current product Terminal app and Ship grant are
independent gates.
