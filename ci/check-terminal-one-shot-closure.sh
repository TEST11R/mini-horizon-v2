#!/bin/sh
# Dedicated child only. No worker daemon, network, credentials, or services.
set -eu
if [ "$#" -ne 1 ]; then
    printf '%s\n' 'Usage: sh ci/check-terminal-one-shot-closure.sh PATH_TO_PINNED_TERMINAL' >&2
    exit 2
fi
test "$(uname -s)" = Linux
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
terminal=$(CDPATH= cd -- "$1" && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
python3 "$here/copy-pinned-fixture.py" "$here/fixtures/terminal-domain-92ffdab.blobs" \
    "$terminal" "$lab"
cp -- "$here/fixtures/terminal-domain-92ffdab.Cargo.toml" "$lab/Cargo.toml"
cp -- "$here/fixtures/terminal-domain-92ffdab.Cargo.lock" "$lab/Cargo.lock"
tests="$lab/crates/arcum-domain/tests"
mkdir -p "$tests/one_shot_support" "$lab/inert-root"
chmod 700 "$lab/inert-root"
cp -- "$here/fixtures/terminal_one_shot_closure.rs" "$tests/v2_one_shot_closure.rs"
cp -- "$here/../src/contracts.rs" "$here/../src/recovery.rs" "$tests/one_shot_support/"
python3 "$here/extract-pinned-terminal-oneshot-closure.py" \
    "$terminal/crates/arcum-control/src/native_delivery.rs" "$tests/one_shot_support/owner.rs"
cd "$lab"
export MH_ONE_SHOT_ROOT="$lab/inert-root"
name=only_independent_exact_child_exit_allows_terminal_consideration
cargo +1.89.0 test --locked --offline -p arcum-domain --test v2_one_shot_closure "$name" -- --exact > "$lab/test.log" 2>&1 || {
    cat "$lab/test.log" >&2
    exit 1
}
cat "$lab/test.log"
grep -F "test $name ... ok" "$lab/test.log" >/dev/null
