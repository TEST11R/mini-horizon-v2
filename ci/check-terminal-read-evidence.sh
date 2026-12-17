#!/bin/sh
# Verify Terminal's real read receipt codec and V2 capture ingestion locally.
# The test uses an in-memory reply and fixture keys. No connector runs.
set -eu
sdk_manifest=
if [ "$#" -eq 4 ] && [ "$2" = --all-modes ] && [ "$3" = --installed-sdk ]; then
    sdk_manifest=$(CDPATH= cd -- "$4" && pwd -P)/Cargo.toml
    set -- "$1" "$2"
    echo 'Testing explicitly selected installed SDK'
fi
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    printf '%s\n' 'Usage: sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL [--connector-file-observation|--all-modes]' >&2
    exit 2
fi
mode=${2:-}
case "$mode" in
    ''|--connector-file-observation|--all-modes) ;;
    *) printf '%s\n' "Unknown option: $mode" >&2; exit 2 ;;
esac
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
if [ -z "$sdk_manifest" ]; then sdk_manifest="$here/../Cargo.toml"; fi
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

cargo +1.89.0 build --lib --locked --offline --manifest-path "$sdk_manifest" \
    --target-dir "$lab/v2-target"
cd "$lab"
# In combined mode both separately compiled fixtures share the exact pinned
# source workspace and V2 library. Run each before compiling the next target.
run_selected() (
    selected=$1
    if [ "$selected" = --connector-file-observation ]; then
        printf '%s\n' 'Terminal signed read evidence: connector file observation'
    else
        printf '%s\n' 'Terminal signed read evidence: default in-memory'
    fi
    set -- '--check-cfg=cfg(terminal_connector_file_observation)'
    if [ "$selected" = --connector-file-observation ]; then
        python3 "$here/extract-pinned-terminal-file-observation.py" \
            "$terminal/crates/arcum-connector/src/typed_read.rs" \
            "$lab/crates/arcum-domain/tests/connector_observation.rs"
        cargo +1.89.0 build --lib --locked --offline --message-format=json-render-diagnostics \
            -p arcum-domain > "$lab/connector-deps.jsonl"
        libc_rlib=$(python3 - "$lab/connector-deps.jsonl" <<'PYLIBC'
import json
import sys
with open(sys.argv[1]) as output:
    paths = {
        path for ev in map(json.loads, output)
        if ev.get("reason") == "compiler-artifact" and ev["target"]["name"] == "libc"
        for path in ev["filenames"] if path.endswith(".rlib")
    }
path, = paths
print(path)
PYLIBC
    )
        set -- "$@" --cfg terminal_connector_file_observation --extern "libc=$libc_rlib"
        MH_TERMINAL_OBSERVATION_ROOT="$lab/observed-file"
        mkdir -m 700 "$MH_TERMINAL_OBSERVATION_ROOT"
        export MH_TERMINAL_OBSERVATION_ROOT
    fi
    cargo +1.89.0 rustc --locked --offline --message-format=json-render-diagnostics \
        -p arcum-domain --test v2_verified_capture -- \
        -L "dependency=$lab/v2-target/debug/deps" \
        --extern "mini_horizon_v2=$lab/v2-target/debug/libmini_horizon_v2.rlib" "$@" > "$lab/build.jsonl"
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
)

if [ "$mode" = --all-modes ]; then
    run_selected ''
    run_selected --connector-file-observation
else
    run_selected "$mode"
fi
