#!/bin/sh
# Read-only layout and Rust toolchain preflight for V2 development.
# No Git, network, checkout modification or provider startup.
set -eu

fail() { printf '%s\n' "V2 preflight: $*" >&2; exit 2; }

if [ "$#" -ne 5 ] && [ "$#" -ne 6 ]; then
    fail 'usage: check-development-layout.sh DATA_VOLUME SOURCE BUILD_TOOLS TARGET TMPDIR [--pinned-service]'
fi
data=$(CDPATH= cd -- "$1" && pwd -P) || fail 'data volume unavailable'
source=$(CDPATH= cd -- "$2" && pwd -P) || fail 'source unavailable'
tools=$(CDPATH= cd -- "$3" && pwd -P) || fail 'build tools unavailable'
target=$(CDPATH= cd -- "$4" && pwd -P) || fail 'target path unavailable'
temporary=$(CDPATH= cd -- "$5" && pwd -P) || fail 'temporary path unavailable'
service=${6:-}
[ -z "$service" ] || [ "$service" = --pinned-service ] || fail 'unknown option'

[ "$data" != / ] || fail 'the root filesystem is not a development volume'
volume_dev=$(stat -c %d -- "$data")
[ "$volume_dev" != "$(stat -c %d -- /)" ] || fail 'development volume is on the root filesystem'
[ -f "$source/Cargo.lock" ] && [ -f "$source/ci/check.sh" ] || fail 'expected V2 source files missing'
rust_home=$(CDPATH= cd -- "$tools/rustup" && pwd -P) || fail 'Rust toolchain directory unavailable'
cargo_home=$(CDPATH= cd -- "$tools/cargo" && pwd -P) || fail 'Cargo cache directory unavailable'

for path in "$source" "$tools" "$target" "$temporary" "$rust_home" "$cargo_home"; do
    case "$path" in "$data"/*) ;; *) fail "outside development volume: $path" ;; esac
    [ "$(stat -c %d -- "$path")" = "$volume_dev" ] || fail "different mounted filesystem: $path"
done
for path in "$tools" "$target" "$temporary" "$rust_home" "$cargo_home"; do
    case "$path" in "$source"|"$source"/*) fail "build writes would land in source: $path" ;; esac
    [ -w "$path" ] || fail "not writable: $path"
done

available_kib=$(df -Pk -- "$data" | awk 'NR == 2 {print $4}')
case "$available_kib" in ''|*[!0-9]*) fail 'could not read free space' ;; esac
[ "$available_kib" -ge 2097152 ] || fail 'less than 2 GiB free on the development volume'

export RUSTUP_HOME="$rust_home" CARGO_HOME="$cargo_home" TMPDIR="$temporary" CARGO_TARGET_DIR="$target"
export PATH="$CARGO_HOME/bin:$PATH"
rustup="$CARGO_HOME/bin/rustup"
[ -x "$rustup" ] || fail 'workspace rustup not installed'
version=$("$rustup" run 1.85.0 rustc --version) || fail 'Rust 1.85.0 not installed'
case "$version" in 'rustc 1.85.0 '*) ;; *) fail 'unexpected core Rust version' ;; esac
"$rustup" run 1.85.0 cargo fmt --version
"$rustup" run 1.85.0 cargo clippy --version
if [ -n "$service" ]; then
    version_189=$("$rustup" run 1.89.0 rustc --version) || fail 'Rust 1.89.0 not installed'
    case "$version_189" in 'rustc 1.89.0 '*) ;; *) fail 'unexpected service Rust version' ;; esac
    printf '%s\n' "$version_189"
fi
printf 'V2 preflight passed: %s; at least 2 GiB free; outputs off root and outside source.\n' "$version"
