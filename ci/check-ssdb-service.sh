#!/bin/sh
# Verify the canonical service build; a socket-host lab run is explicit.
set -eu
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || { [ "$#" -eq 2 ] && [ "$2" != "--live" ] && [ "$2" != "--provider-live" ]; }; then
    printf '%s\n' "Usage: sh ci/check-ssdb-service.sh PATH_TO_EXACT_SSDB_SOURCE [--live|--provider-live]" >&2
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
cp -- "$here/../examples/provider_peer/isolation.rs" "$support/"
# Compile V2 with its own lock. Link it only into the integration test.
cargo +1.89.0 build --locked --offline --lib \
    --manifest-path "$here/../Cargo.toml" --target-dir "$lab/horizon-target"
cd "$lab"
cargo +1.89.0 build --locked --offline -p ssdb-desk -p ssdb-guardian
cargo +1.89.0 test --locked --offline -p ssdb-reception --test app_flow libssdb_frames_and_proofs_match_the_engine -- --exact
cargo +1.89.0 test --locked --offline -p ssdb-reception --test client_v1 typed_payload_fixtures_decode_without_server_encoder -- --exact
cargo +1.89.0 rustc --locked --offline --message-format=json-render-diagnostics \
    -p ssdb-reception --test v2_service_smoke -- \
    -L "dependency=$lab/horizon-target/debug/deps" \
    --extern "mini_horizon_v2=$lab/horizon-target/debug/libmini_horizon_v2.rlib" \
    > "$lab/smoke-build.jsonl"
if [ -n "${2:-}" ]; then
    smoke=$(python3 - "$lab/smoke-build.jsonl" <<'PYTEST'
import json
import sys

with open(sys.argv[1]) as output:
    executable, = [
        event["executable"]
        for event in map(json.loads, output)
        if event.get("reason") == "compiler-artifact"
        and event["target"]["name"] == "v2_service_smoke"
        and event.get("executable")
    ]
print(executable)
PYTEST
)
    "$smoke" --nocapture
    if [ "$2" = "--provider-live" ]; then
        /usr/bin/cc -static -O2 -Wall -Wextra -Werror \
            "$here/../tests/fixtures/isolated_peer_probe.c" -o "$lab/provider-probe"
        MH_V2_ISOLATED_FIXTURE="$lab/provider-probe" /usr/bin/timeout 30 "$smoke" \
            ssdb_audited_isolated_fixture --ignored --exact --nocapture
    fi
else
    printf '%s\n' 'No service started. Use --live only on an authorized disposable socket-capable host.'
fi
