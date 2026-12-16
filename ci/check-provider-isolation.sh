#!/bin/sh
# Optional Linux lab preflight. This must never run downloaded provider code.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
d=$(mktemp -d /tmp/mini-horizon-provider-probe.XXXXXX)
trap 'rm -f -- "$d/host-marker" "$d/probe"; rmdir -- "$d"' EXIT
printf '%s\n' 'public disposable fixture marker' > "$d/host-marker"
test -s "$d/host-marker"
/usr/bin/cc -static -O2 -Wall -Wextra -Werror \
    "$here/../tests/fixtures/isolation_probe.c" -o "$d/probe"
/usr/bin/bwrap --version
/usr/bin/timeout 5 /usr/bin/prlimit \
    --as=134217728 --cpu=2 --fsize=1048576 --nofile=32 --core=0 -- \
    /usr/bin/bwrap --unshare-all --unshare-user --disable-userns \
    --die-with-parent --new-session --clearenv --cap-drop ALL \
    --size 1048576 --tmpfs / --ro-bind "$d/probe" /provider --chdir / \
    -- /provider "$d/host-marker"
