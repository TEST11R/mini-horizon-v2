#!/bin/sh
# Linux lab only. Launch the checked-in inert fixture, with a single health socket.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
d=$(mktemp -d /tmp/mini-horizon-isolated-peer.XXXXXX)
trap 'rm -rf -- "$d"' EXIT
printf '%s\n' 'public disposable fixture marker' > "$d/host-marker"
/usr/bin/cc -static -O2 -Wall -Wextra -Werror \
    "$here/../tests/fixtures/isolated_peer_probe.c" -o "$d/probe"
cd "$here/.."
cargo build --locked --offline --example provider_peer_lab --target-dir "$d/target"
/usr/bin/timeout 10 "$d/target/debug/examples/provider_peer_lab" --isolated-fixture \
    "$d/probe" "$d/host-marker"
