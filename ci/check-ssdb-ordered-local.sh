#!/bin/sh
# Verify the signed, file-only ordered append route from the canonical SSDB export.
# The enrolled socket service and isolated provider are intentionally not started.
set -eu
if [ "$#" -ne 1 ]; then
    printf '%s\n' "Usage: sh ci/check-ssdb-ordered-local.sh PATH_TO_EXACT_SSDB_SOURCE" >&2
    exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
source_dir=$(CDPATH= cd -- "$1" && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
python3 "$here/copy-pinned-fixture.py" "$here/fixtures/ssdb-service-8cf908c.blobs" "$source_dir" "$lab"
mkdir -p "$lab/crates/ssdb-reception/tests/v2_support"
cp -- "$here/../src/contracts.rs" "$here/../src/recovery.rs" "$lab/crates/ssdb-reception/tests/v2_support/"
cp -- "$here/fixtures/ssdb_signed_ordered_witness.rs" "$lab/crates/ssdb-reception/tests/v2_signed_ordered_witness.rs"
cd "$lab"

run_exact() {
    name=$1
    shift
    cargo +1.89.0 test --locked --offline "$@" "$name" -- --exact > "$lab/test.log" 2>&1 || {
        cat "$lab/test.log" >&2
        return 1
    }
    cat "$lab/test.log"
    grep -F "test $name ... ok" "$lab/test.log" >/dev/null
}

run_exact nsoe::typed_projection_cursor_tests::ordered_append_digest_is_distinct_and_binds_the_canonical_row \
    -p ssdb-authority --lib
run_exact ordered_stream_read_membership_survives_reconnect_and_revocation \
    -p ssdb-reception --test intake

run_exact v2_signed_ordered_witness_guards_one_exact_terminal_write \
    -p ssdb-reception --test v2_signed_ordered_witness
