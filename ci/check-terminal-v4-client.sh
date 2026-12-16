#!/bin/sh
# Lab-only composition using the pinned Terminal V4 infrastructure contract.
set -eu
usage() {
    printf '%s\n' "Usage: sh ci/check-terminal-v4-client.sh PATH_TO_PINNED_TERMINAL [--source-export] [--all-tests]" >&2
    exit 2
}
[ "$#" -ge 1 ] || usage
source_path=$1
shift
source_export=false
all_tests=false
for option do
    case "$option" in
        --source-export) [ "$source_export" = false ] || usage; source_export=true ;;
        --all-tests) [ "$all_tests" = false ] || usage; all_tests=true ;;
        *) usage ;;
    esac
done
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
terminal=$(CDPATH= cd -- "$source_path" && pwd -P)
pin=a7563bd182940c294979f164f079b25e31c9add6
if [ "$source_export" = true ]; then
    # The export labels its upstream revision; the pinned hashes below
    # independently verify every file the lab consumes. This is not proof
    # of checkout history or of files outside the three-file fixture.
    test -f "$terminal/PINNED_REVISION" && test ! -L "$terminal/PINNED_REVISION"
    test "$(cat "$terminal/PINNED_REVISION")" = "$pin"
else
    test "$(git -C "$terminal" rev-parse HEAD)" = "$pin"
fi
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
while read -r expected path; do
    source="$terminal/$path"
    test -f "$source" && test ! -L "$source" || exit 3
    actual=$(python3 - "$source" <<'PYBLOB'
import hashlib
from pathlib import Path
import sys

data = Path(sys.argv[1]).read_bytes()
header = b"blob " + str(len(data)).encode("ascii") + b"\0"
print(hashlib.sha1(header + data).hexdigest())
PYBLOB
)
    if [ "$actual" != "$expected" ]; then
        printf 'Wrong Terminal V4 source blob: %s\n' "$path" >&2
        exit 3
    fi
done <<'PINS'
e30b53486a36ea41a796156a336e78bb9761c295 Cargo.toml
627ec390cde167bd44ac195ea32fe99def4d7f3a crates/arcum-infra/Cargo.toml
3fc96e090c16339165e0fba3d881e503775e7eda crates/arcum-infra/src/lib.rs
PINS
cp -- "$terminal/crates/arcum-infra/src/lib.rs" "$lab/arcum-infra.rs"
rustc +1.89.0 --edition=2021 --crate-name=arcum_infra --crate-type=rlib \
    "$lab/arcum-infra.rs" -o "$lab/libarcum_infra.rlib"
cp -- "$root/Cargo.toml" "$root/Cargo.lock" "$root/rust-toolchain.toml" "$lab/"
cp -R -- "$root/src" "$lab/src"
mkdir "$lab/tests"
cp -- "$root/tests/local_runtime.rs" "$lab/tests/"
cp -- "$root/ci/fixtures/terminal_v4_client.rs" "$lab/tests/"
cd "$lab"
export CARGO_TARGET_DIR="$lab/target"
cargo +1.89.0 rustc --locked --offline --message-format=json-render-diagnostics --test terminal_v4_client \
    -- --extern "arcum_infra=$lab/libarcum_infra.rlib" > "$lab/build.jsonl"
test_binary=$(python3 - "$lab/build.jsonl" <<'PY'
import json
import sys

with open(sys.argv[1]) as output:
    executable, = [
        event["executable"]
        for event in map(json.loads, output)
        if event.get("reason") == "compiler-artifact"
        and event["target"]["name"] == "terminal_v4_client"
        and event.get("executable")
    ]
print(executable)
PY
)
if [ "$all_tests" = true ]; then
    "$test_binary"
else
    "$test_binary" terminal_contract_
fi
