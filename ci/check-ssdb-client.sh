#!/bin/sh
# Qualification fixture only. No socket, engine, deployment, or credentials.
set -eu
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || { [ "$#" -eq 2 ] && [ "$2" != "--fetch" ]; }; then
    printf '%s\n' "Usage: sh ci/check-ssdb-client.sh PATH_TO_EXACT_LIBSSDB [--fetch]" >&2
    exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
source_dir=$(CDPATH= cd -- "$1" && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
python3 "$here/copy-pinned-fixture.py" "$here/fixtures/ssdb-client-8cf908c.blobs" "$source_dir" "$lab"
cp -- "$here/fixtures/libssdb-8cf908c.Cargo.lock" "$lab/Cargo.lock"
cp -- "$here/fixtures/ssdb_recovery_adapter.rs" "$lab/tests/v2_recovery_adapter.rs"
if [ "${2:-}" = "--fetch" ]; then
    cargo +1.89.0 fetch --locked --manifest-path "$lab/Cargo.toml"
fi
cargo +1.89.0 test --locked --offline --manifest-path "$lab/Cargo.toml" --features client
