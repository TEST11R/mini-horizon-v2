#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export PATH="$tmp:$PATH" COMMAND_LOG="$tmp/invocations"
export MOCK_CARGO_VERSION=1.85.0 MOCK_RUSTC_VERSION=1.85.0
unset RUSTC
cat > "$tmp/cargo" <<'SCRIPT'
#!/bin/sh
if [ "$1" = --version ]; then printf 'cargo %s (fixture)\n' "$MOCK_CARGO_VERSION"; exit 0; fi
printf '%s\n' "$*" >> "$COMMAND_LOG"
case " $* " in
    *' --example provider_peer_lab '*)
        mkdir -p "$CARGO_TARGET_DIR/release/examples"
        printf 'library\n' > "$CARGO_TARGET_DIR/release/libmini_horizon_v2.rlib"
        printf 'example\n' > "$CARGO_TARGET_DIR/release/examples/provider_peer_lab"
        ;;
esac
SCRIPT
cat > "$tmp/rustc" <<'SCRIPT'
#!/bin/sh
printf 'rustc %s (fixture)\n' "$MOCK_RUSTC_VERSION"
SCRIPT
chmod +x "$tmp/cargo" "$tmp/rustc"

cd "$tmp"
sh "$root/ci/check.sh"
printf '%s\n' \
    'fmt --all -- --check' \
    'clippy --locked --offline --all-targets --all-features -- -D warnings' \
    'test --locked --offline --all-targets --all-features' \
    'build --locked --offline --release' > "$tmp/expected"
cmp "$tmp/expected" "$COMMAND_LOG"
: > "$COMMAND_LOG"
sh "$root/ci/check-reproducible.sh" >/dev/null
test "$(wc -l < "$COMMAND_LOG")" -eq 2

for check in check.sh check-reproducible.sh; do
    : > "$COMMAND_LOG"
    if MOCK_CARGO_VERSION=1.89.0 sh "$root/ci/$check" 2>"$tmp/error"; then exit 1; fi
    grep -q 'Expected Cargo 1.85.0' "$tmp/error"
    test ! -s "$COMMAND_LOG"
    if MOCK_RUSTC_VERSION=1.85.0-nightly sh "$root/ci/$check" 2>"$tmp/error"; then exit 1; fi
    grep -q 'Expected Rust 1.85.0' "$tmp/error"
    test ! -s "$COMMAND_LOG"
    if RUSTC="$tmp/nonexistent" sh "$root/ci/$check" 2>"$tmp/error"; then exit 1; fi
    test ! -s "$COMMAND_LOG"
done
printf '%s\n' 'Core CI toolchain regression checks passed'
