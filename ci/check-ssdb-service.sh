#!/bin/sh
# Verify the canonical service build; a socket-host lab run is explicit.
set -eu
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || { [ "$#" -eq 2 ] && [ "$2" != "--live" ]; }; then
    printf '%s\n' "Usage: sh ci/check-ssdb-service.sh PATH_TO_EXACT_SSDB_SOURCE [--live]" >&2
    exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
source_dir=$(CDPATH= cd -- "$1" && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
while read -r expected name; do
    source_file="$source_dir/$name"
    test -f "$source_file" && test ! -L "$source_file" || exit 3
    if [ "$(git hash-object -- "$source_file")" != "$expected" ]; then
        printf 'Wrong SSDB source blob: %s\n' "$name" >&2
        exit 3
    fi
    mkdir -p -- "$lab/$(dirname -- "$name")"
    cp -- "$source_file" "$lab/$name"
done < "$here/fixtures/ssdb-service-8cf908c.blobs"
cp -- "$here/fixtures/ssdb_service_smoke.rs" "$lab/crates/ssdb-reception/tests/v2_service_smoke.rs"
support="$lab/crates/ssdb-reception/tests/v2_support"
mkdir -p "$support"
cp -- "$here/../src/contracts.rs" "$here/../src/recovery.rs" "$support/"
cd "$lab"
cargo +1.89.0 build --locked --offline -p ssdb-desk -p ssdb-guardian
cargo +1.89.0 test --locked --offline -p ssdb-reception --test app_flow libssdb_frames_and_proofs_match_the_engine -- --exact
cargo +1.89.0 test --locked --offline -p ssdb-reception --test client_v1 typed_payload_fixtures_decode_without_server_encoder -- --exact
cargo +1.89.0 test --locked --offline -p ssdb-reception --test v2_service_smoke --no-run
if [ "${2:-}" = "--live" ]; then
    cargo +1.89.0 test --locked --offline -p ssdb-reception --test v2_service_smoke enrolled_client_updates_only_its_own_disposable_scope -- --exact --nocapture
else
    printf '%s\n' 'No service started. Use --live only on an authorized disposable socket-capable host.'
fi
