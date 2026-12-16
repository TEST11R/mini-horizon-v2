#!/bin/sh
# Compare fresh, locked release outputs from two different source paths.
# This smoke check requires an already populated Cargo cache and no network.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"

. "$root/ci/core-toolchain.sh"
check_core_toolchain
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
unset CARGO_BUILD_RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTFLAGS

build() (
    work="$scratch/$1"
    mkdir -p "$work"
    cp -- "$root/Cargo.toml" "$root/Cargo.lock" "$root/rust-toolchain.toml" "$work/"
    cp -R -- "$root/src" "$root/examples" "$work/"
    cd -- "$work"
    export CARGO_TARGET_DIR="$work/target"
    export CARGO_INCREMENTAL=0
    export SOURCE_DATE_EPOCH=0
    export RUSTFLAGS="--remap-path-prefix=$work=/mini-horizon-v2"
    cargo build --locked --offline --release --lib --example provider_peer_lab
)

build run-one
build nested/run-two
first="$scratch/run-one/target/release"
second="$scratch/nested/run-two/target/release"
for file in libmini_horizon_v2.rlib examples/provider_peer_lab
do
    test -s "$first/$file"
    test -s "$second/$file"
    printf '%s\n' "$file"
    sha256sum "$first/$file" "$second/$file"
    if ! cmp -s "$first/$file" "$second/$file"; then
        printf '%s\n' "Non-reproducible build: $file" >&2
        exit 1
    fi
done
