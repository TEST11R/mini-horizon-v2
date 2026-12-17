#!/bin/sh
# Synthetic Terminal payloads test verification only. Nothing is launched.
set -eu
umask 077
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
installer=$(CDPATH= cd -- "$1" && pwd -P)
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
cd "$lab"
export PYTHONDONTWRITEBYTECODE=1
mkdir verifier
python3 -I -S - "$root/tools/verify_offline_pair.py" "$installer" <<'PY'
from pathlib import Path
import runpy
import sys
module = runpy.run_path(sys.argv[1])
for name, digest in module["INSTALLER"].items():
    body = module["checked"](Path(sys.argv[2]) / name, digest, 262144)
    (Path("verifier") / name).write_bytes(body)
PY
installer="$lab/verifier"
for name in sdk terminal; do
    openssl genpkey -algorithm Ed25519 -out "$name.key"
    openssl pkey -in "$name.key" -pubout -out "$name.pub"
done
digest=$(python3 "$root/tools/sdk_bundle.py" pack "$root" sdk.bundle)
version=$(python3 -c 'import json; print(json.load(open("sdk.bundle"))["version"])')
openssl pkeyutl -sign -rawin -inkey sdk.key -in sdk.bundle -out sdk.sig
python3 "$root/tools/sdk_bundle.py" install sdk.bundle v2 --signature sdk.sig \
    --public-key sdk.pub --version "$version" --sha256 "$digest"
mkdir inputs
for name in ssdb arcum-operations arcum-admin arcum-connector arcum-mcp arcum-schema; do
    printf 'synthetic installer input %s\n' "$name" > "inputs/$name"
    chmod 700 "inputs/$name"
done
revision=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
python3 "$installer/bundle.py" pack inputs bundle terminal.key --version 0.0.1 --source-revision "$revision"
python3 "$installer/bundle.py" stage bundle stage terminal.pub --expect-version 0.0.1 \
    --expect-source-revision "$revision"
manifest=$(sha256sum bundle/manifest.json | cut -d' ' -f1)
pair() {
    python3 "$root/tools/verify_offline_pair.py" --installers "$installer" \
        --sdk-bundle sdk.bundle --sdk-signature sdk.sig --sdk-prefix v2 --sdk-public-key sdk.pub \
        --sdk-version "$version" --sdk-sha256 "$digest" --terminal-bundle bundle \
        --terminal-prefix stage --terminal-public-key "$1" --terminal-version 0.0.1 \
        --terminal-revision "$2" --terminal-manifest-sha256 "$3"
}
deny() {
    if pair "$@" > report 2> error; then exit 1; fi
    test ! -s report
}
pair terminal.pub "$revision" "$manifest"
deny sdk.pub "$revision" "$manifest"
deny terminal.pub bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb "$manifest"
deny terminal.pub "$revision" "$digest"
touch v2/sdk/build.rs
deny terminal.pub "$revision" "$manifest"
unlink v2/sdk/build.rs
cp verifier/install.py original
printf '\n# modified verifier\n' >> verifier/install.py
deny terminal.pub "$revision" "$manifest"
mv original verifier/install.py
pair terminal.pub "$revision" "$manifest"
printf 'changed' >> stage/bin/arcum-connector
deny terminal.pub "$revision" "$manifest"
echo "Synthetic offline pair verified and six mismatches rejected"
