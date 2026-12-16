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
while read -r expected name; do
    source_file="$source_dir/$name"
    test -f "$source_file" && test ! -L "$source_file" || exit 3
    if [ "$(git hash-object -- "$source_file")" != "$expected" ]; then
        printf 'Wrong SSDB source blob: %s\n' "$name" >&2
        exit 3
    fi
    mkdir -p -- "$lab/$(dirname -- "$name")"
    cp -- "$source_file" "$lab/$name"
done <<'FILES'
ea8c4bf7f35f6f77f75d92ad8ce8349f6e81ddba .gitignore
93964c2cfdcb81fc24b982e0bd83b41626e07111 Cargo.toml
d220ba7041f8c2f9bbbad3458bb65c7018111bce README.md
c1effbafdd5bf8b7d605bf72a77c0b3e6dc950bc compat/catalog.json
0bc4c74cf9db7f0724abfe7793da0a7eed7aa52e src/client.rs
e51c91e51943a4c4b55b913d4e8338c4f979256c src/lib.rs
6fb10efce87c002c32da99bfcdedbac8c5afa1ea tests/client_wire.rs
c38758ec63fb689ef89e03ef0229cd728c00107e tests/upgrade.rs
FILES
cp -- "$here/fixtures/libssdb-8cf908c.Cargo.lock" "$lab/Cargo.lock"
cp -- "$here/fixtures/ssdb_recovery_adapter.rs" "$lab/tests/v2_recovery_adapter.rs"
if [ "${2:-}" = "--fetch" ]; then
    cargo +1.89.0 fetch --locked --manifest-path "$lab/Cargo.toml"
fi
cargo +1.89.0 test --locked --offline --manifest-path "$lab/Cargo.toml" --features client
