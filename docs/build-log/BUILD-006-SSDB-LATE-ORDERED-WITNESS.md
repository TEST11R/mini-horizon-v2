# Build 6: native SSDB late ordered witness versus queue-fence confirmation

The disposable encrypted-file lab uses 190 verified sources from SSDB
`8cf908c` and 18 V2 library and build files matching `8316a29384fd6e3e2a9bd30513d1122b8cf1e183`,
Rust 1.89.0 locked offline, Git disabled. No socket service or provider
starts. The earlier signed intent case is kept and passed again, including
refusal to start after the grant changed.

A current queue row receives a generation-checked native CAS, then a
separately granted read verifies the current fence. A signed ordered
witness arrives afterward. A scoped read recovers the exact typed record.
The queue version and fenced attempt are unchanged, but V2 rejects
confirmation and the old attempt stays unresolved. Revoking reader
membership denies observation. Fixture task mapping is not a new
wire format; we do not assert an outside effect or real owner closure.

`sh ci/check-ssdb-ordered-local.sh PATH_TO_EXACT_SSDB_SOURCE` passed three
selected tests, including the existing combined signed witness and launch
case. Evidence on the disposable Dot Cloud computer:
`v2-resume/0059-merged-signed-late-witness/{output,exit}`.
