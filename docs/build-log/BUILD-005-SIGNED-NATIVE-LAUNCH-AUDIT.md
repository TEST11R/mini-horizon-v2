# Build 5: refusal after a real signed local launch audit

The V2 file-only companion now links the actual V2 prelaunch
library. Its lab audit sink uses canonical pinned local SSDB
Reception ordered append, not an in-memory audit stub. A valid
signed package still cannot hand off the image if the audit writer
is not an enrolled stream member. Once exact append is acknowledged,
the fixture launch authority withdraws its approval. V2 refuses
handoff before any image backend call, returns the exact intent
request ID, and a separate signed reader confirms the protected
row's package digest and exact test approval. No provider starts.

`sh ci/check-ssdb-ordered-local.sh PATH_TO_EXACT_SSDB_SOURCE`:
Rust 1.89.0, locked offline and Git stubbed, 190 pinned files at
SSDB `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`; all three
selected tests passed on disposable Dot Cloud, exit 0. Includes
the preceding V2 signed recovery, two upstream cases, and this
added prelaunch assertion in the V2 companion. Exact core
`e467e457dc53cde534d3067817262e5523fec379` was independently verified on srv22075 with
68 Rust 1.85.0 core tests. Shell syntax and fixture format passed.

Runner blob `9473563f1bd48345229aefd4d6cd8e048efe413f`; fixture blob `d770f8ddb0a2755a8da5016b6a9b1455285cfc48`.
Test identities/storage keys and the launch decision are synthetic.
This does not enable an app, expose an enrolled wire route, create
production policy, or qualify the strict provider host.
