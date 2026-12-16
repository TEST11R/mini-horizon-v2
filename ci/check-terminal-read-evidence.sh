#!/bin/sh
# Verify Terminal's real read receipt codec and V2 capture ingestion locally.
# The test uses an in-memory reply and fixture keys. No connector runs.
set -eu
if [ "$#" -ne 1 ]; then
    printf '%s\n' 'Usage: sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL' >&2
    exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
terminal=$(CDPATH= cd -- "$1" && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
python3 "$here/copy-pinned-fixture.py" "$here/fixtures/terminal-domain-92ffdab.blobs" \
    "$terminal" "$lab"
cp -- "$here/fixtures/terminal-domain-92ffdab.Cargo.toml" "$lab/Cargo.toml"
cp -- "$here/fixtures/terminal-domain-92ffdab.Cargo.lock" "$lab/Cargo.lock"
mkdir -p "$lab/crates/arcum-domain/tests"
cp -- "$here/fixtures/terminal_verified_capture.rs" \
    "$lab/crates/arcum-domain/tests/v2_verified_capture.rs"

cargo +1.89.0 build --lib --locked --offline --manifest-path "$here/../Cargo.toml" \
    --target-dir "$lab/v2-target"
cd "$lab"
cargo +1.89.0 rustc --locked --offline --message-format=json-render-diagnostics \
    -p arcum-domain --test v2_verified_capture -- \
    -L "dependency=$lab/v2-target/debug/deps" \
    --extern "mini_horizon_v2=$lab/v2-target/debug/libmini_horizon_v2.rlib" > "$lab/build.jsonl"
test_binary=$(python3 - "$lab/build.jsonl" <<'PYTEST'
import json
import sys

with open(sys.argv[1]) as output:
    executable, = [
        event["executable"]
        for event in map(json.loads, output)
        if event.get("reason") == "compiler-artifact"
        and event["target"]["name"] == "v2_verified_capture"
        and event.get("executable")
    ]
print(executable)
PYTEST
)
"$test_binary" > "$lab/test.log" 2>&1 || {
    cat "$lab/test.log" >&2
    exit 1
}
cat "$lab/test.log"
for name in terminal_signed_exact_reply_enters_native_custody_only_for_its_current_dispatch \
    terminal_signed_short_and_empty_replies_are_previews_without_eof_claim; do
    grep -F "test $name ... ok" "$lab/test.log" >/dev/null
done
