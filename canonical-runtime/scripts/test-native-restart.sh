#!/bin/sh
# AI work, NOT RELEASE, not independently reviewed by a human specialist.
# Only synthetic data in a new, private directory. Never supply a live DB.
set -eu
# Each scenario receives a distinct disposable enrollment under the same policy.
case "${AMF_LAB_SCENARIO:-combined}" in combined|combined-windowed|signed-only|catalogue-only|publisher-only|publisher-archive) ;; *) echo "invalid AMF_LAB_SCENARIO" >&2; exit 2;; esac
[ "$#" -eq 0 ] || { echo "usage: SSDB_BIN=... SSDB_SHA256=... $0" >&2; exit 2; }
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
bin=$(realpath "${SSDB_BIN:?set a qualified SSDB CLI path}")
expected=${SSDB_SHA256:?set the verified CLI SHA-256}
case "$expected" in *[!0-9a-f]*) exit 2 ;; esac
[ "${#expected}" -eq 64 ] && [ -x "$bin" ] && [ -f "$bin" ] || exit 2
umask 077
dir=$(mktemp -d "${TMPDIR:-/tmp}/mhv2-amf-native.XXXXXXXX")
db="$dir/db"
cli="$dir/ssdb-cli"
pid=
cleanup() {
    if [ -n "$pid" ]; then
        timeout 15 "$cli" stop "$db" >/dev/null 2>&1 || kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf -- "$dir"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
cp -- "$bin" "$cli"
chmod 700 "$cli"
[ "$(sha256sum < "$cli" | cut -d ' ' -f 1)" = "$expected" ] || { echo "SSDB binary digest mismatch" >&2; exit 2; }
printf '%s\n' AMF_DISPOSABLE_NATIVE_V1 > "$dir/fixture-marker"
# Build on the pinned dependency graph before starting a database.
cd "$root"
timeout 180 cargo test --locked --offline --lib --no-run
timeout 30 "$cli" init "$db" >/dev/null
connection=$(timeout 30 "$cli" enroll "$db" amflab private wake_maximum=100 records=64 first_row=1 last_row=18446744073709551615)
timeout 30 "$cli" table "$db" amflab create amf-lab "!text" bytes >/dev/null
case "$(realpath "$connection")" in "$db"/*) ;; *) echo "enrollment escaped disposable DB" >&2; exit 1;; esac
start() {
    "$cli" serve "$db" > "$dir/engine.log" 2>&1 &
    pid=$!
    i=0
    until [ -S "$db/apps/amflab/nsoe.sock" ]; do
        kill -0 "$pid" 2>/dev/null && [ "$i" -lt 150 ] || { echo "disposable SSDB failed to start" >&2; return 1; }
        i=$((i+1))
        sleep 0.1
    done
}
stop() {
    timeout 20 "$cli" stop "$db" >/dev/null
    wait "$pid"
    pid=
    test ! -S "$db/apps/amflab/nsoe.sock"
}
phase() {
    AMF_LAB_ROOT="$dir" AMF_LAB_CONNECTION="$connection" AMF_LAB_PHASE="$1" \
        timeout 90 cargo test --locked --offline --lib tests::native_ssdb_disposable_restart -- --ignored --exact
}
start
phase seed
stop
if [ "${AMF_LAB_SCENARIO:-combined}" = publisher-archive ]; then
    # Genuine archive taken when the publisher was approved. No live data.
    timeout 30 "$cli" backup "$db" amflab "$dir/approved.ssdb" >/dev/null
    archive_sha=$(sha256sum < "$dir/approved.ssdb" | cut -d ' ' -f 1)
    start
    phase revoke
    stop
    # An authentic archive must not reopen the earlier trust state.
    if timeout 30 "$cli" restore "$db" amflab "$dir/approved.ssdb" latearchive > "$dir/stale-restore.log" 2>&1; then
        echo "unexpected stale publisher archive acceptance; serving NOT attempted" >&2
        exit 1
    fi
    grep -F 'backup manifest or ciphertext failed verification' "$dir/stale-restore.log" >/dev/null
    test "$(sha256sum < "$dir/approved.ssdb" | cut -d ' ' -f 1)" = "$archive_sha"
    echo "AMF-PUBLISHER-LATE-ARCHIVE-REFUSED"
fi
start
if [ "${AMF_LAB_SCENARIO:-combined}" = combined-windowed ]; then
    phase quota-boundary
    # The enrollment pin remains 100 wakes / 60 seconds. Wait for the
    # natural window to expire. No mutation, reset or re-enrollment.
    sleep 61
fi
phase check
stop
echo "AMF-DISPOSABLE-NATIVE-RESTART-PASS"
