#!/bin/sh
# Disposable test signing only. No network, enrollment, provider or service.
set -eu
umask 077
case "$#" in
    0) ;;
    1) set -- "$(CDPATH= cd -- "$1" && pwd -P)" ;;
    *) echo "Usage: sh ci/check-sdk-install.sh [PINNED_TERMINAL]" >&2; exit 2 ;;
esac
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
sdk() { python3 "$root/tools/sdk_bundle.py" "$@"; }
cd "$lab"
digest=$(sdk pack "$root" one)
sdk pack "$root" two > second-digest
cmp one two
test "$digest" = "$(cat second-digest)"
for id in test other; do
    openssl genpkey -algorithm Ed25519 -out "$id.key"
    openssl pkey -in "$id.key" -pubout -out "$id.pub"
done
sign() { openssl pkeyutl -sign -rawin -inkey test.key -in "$1" -out "$1.sig"; }
sign one
install_sdk() {
    sdk install "$1" "$2" --signature "$3" --public-key "$4" --sha256 "$5" --version "$6"
}
reject() {
    if install_sdk "$@" > denial 2>&1; then
        echo "unexpected installer success" >&2
        exit 1
    fi
    test ! -e rejected
}
version=$(python3 -c 'import json; print(json.load(open("one"))["version"])')
reject one rejected one.sig other.pub "$digest" "$version"
reject one rejected one.sig test.pub "$digest" "0.0.0-wrong"
reject one rejected one.sig test.pub bad "$version"
python3 - <<'PY'
import json
from pathlib import Path
data = json.loads(Path("one").read_bytes())
data["files"]["src/lib.rs"] += "\n// changed\n"
Path("changed").write_text(json.dumps(data, sort_keys=True, separators=(",", ":")))
data["files"]["src/../../outside.rs"] = "forbidden"
Path("unsafe").write_text(json.dumps(data, sort_keys=True, separators=(",", ":")))
PY
reject changed rejected one.sig test.pub "$(sha256sum changed | cut -d' ' -f1)" "$version"
sign unsafe
reject unsafe rejected unsafe.sig test.pub "$(sha256sum unsafe | cut -d' ' -f1)" "$version"
test ! -e outside.rs
install_sdk one installed one.sig test.pub "$digest" "$version"
touch installed/marker
reject one installed one.sig test.pub "$digest" "$version"
test -f installed/marker
verify_sdk() {
    sdk verify one installed --signature one.sig --public-key test.pub \
        --sha256 "$digest" --version "$version"
}
verify_sdk
mv installed/sdk/src/lib.rs original
if verify_sdk > denial 2>&1; then exit 1; fi
ln -s "$lab/original" installed/sdk/src/lib.rs
if verify_sdk > denial 2>&1; then exit 1; fi
unlink installed/sdk/src/lib.rs
cp original installed/sdk/src/lib.rs
printf 'x' >> installed/sdk/src/lib.rs
if verify_sdk > denial 2>&1; then exit 1; fi
mv original installed/sdk/src/lib.rs
touch installed/sdk/build.rs
if verify_sdk > denial 2>&1; then exit 1; fi
unlink installed/sdk/build.rs
verify_sdk
sdk pack installed/sdk roundtrip > installed-digest
cmp one roundtrip
echo "Verified SDK $version $digest and ten denials"
export CARGO_TARGET_DIR="$lab/target"
(cd installed/sdk && cargo +1.85.0 build --locked --offline --release --lib)
if [ "$#" -eq 1 ]; then
    sh "$root/ci/check-terminal-read-evidence.sh" "$1" --all-modes --installed-sdk installed/sdk
    verify_sdk
fi
