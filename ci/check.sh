#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"

. "$root/ci/core-toolchain.sh"
check_core_toolchain
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets --all-features -- -D warnings
cargo test --locked --offline --all-targets --all-features
python3 "$root/tools/test_client_app_template.py"
cargo build --locked --offline --release
