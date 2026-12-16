#!/bin/sh
# Native storage tests use disposable files only, with no listener or live data.
set -eu
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || { [ "$#" -eq 2 ] && [ "$2" != "--fetch" ] && [ "$2" != "--crash" ]; }; then
    printf '%s\n' "Usage: sh ci/check-ssdb-storage.sh PATH_TO_EXACT_SSDB_SOURCE [--fetch|--crash]" >&2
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
done < "$here/fixtures/ssdb-storage-8cf908c.blobs"
cat > "$lab/Cargo.toml" <<'ROOT'
[workspace]
members = ["crates/ssdb-storage", "libssdb"]
resolver = "3"

[workspace.package]
edition = "2024"
rust-version = "1.89"
ROOT
cp -- "$here/fixtures/ssdb-storage-8cf908c.Cargo.lock" "$lab/Cargo.lock"
fixture="$lab/crates/ssdb-storage/tests"
mkdir -p "$fixture/v2_support"
cp -- "$here/../src/contracts.rs" "$fixture/v2_support/contracts.rs"
cp -- "$here/../src/recovery.rs" "$fixture/v2_support/recovery.rs"
cp -- "$here/fixtures/ssdb_storage_recovery.rs" "$fixture/v2_storage_recovery.rs"
if [ "${2:-}" = "--fetch" ]; then
    cargo +1.89.0 fetch --locked --manifest-path "$lab/Cargo.toml"
fi
cargo +1.89.0 test --locked --offline --manifest-path "$lab/Cargo.toml" \
    -p ssdb-storage --test receipts --test restore --test backup --test generation_write --test v2_storage_recovery

# These upstream tests kill only their own named disposable child process.
# Do not enable ignored strace/system-call injection cases here.
if [ "${2:-}" = "--crash" ]; then
    for name in \
        sigkill_matrix_recovers_whole_transactions_and_releases_lock \
        incremental_sigkill_preserves_atomic_receipts_during_append_and_compaction \
        unprepared_abort_sigkill_preserves_exact_fence_or_no_receipt \
        restore_sigkill_leaves_no_partial_destination
    do
        test_name="rack::tests::$name"
        if cargo +1.89.0 test --locked --offline --manifest-path "$lab/Cargo.toml" \
            -p ssdb-storage --lib "$test_name" -- --exact > "$lab/crash-output.log" 2>&1
        then
            cat "$lab/crash-output.log"
            grep -F "test $test_name ... ok" "$lab/crash-output.log" >/dev/null
        else
            cat "$lab/crash-output.log" >&2
            exit 4
        fi
    done
fi
