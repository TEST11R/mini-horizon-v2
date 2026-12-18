#!/bin/sh
# Synthetic Terminal payloads test verification only. Nothing is launched.
set -eu
umask 077
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
installer=$(CDPATH= cd -- "$1" && pwd -P)
verifier_revision=${2:-a7563bd182940c294979f164f079b25e31c9add6}
bundle_format=${3:-2}
case "$bundle_format" in
    2) set -- ;;
    3)
        if [ "$verifier_revision" != 457ba228b1eb48098a5f30a03fbebd0cba31ecdb ]; then
            printf '%s\n' 'format 3 requires the pinned enrollment-capable Terminal verifier' >&2
            exit 2
        fi
        set -- --include-enrollment ;;
    *) printf '%s\n' 'fixture format must be 2 or 3' >&2; exit 2 ;;
esac
lab=$(mktemp -d)
trap 'rm -rf -- "$lab"' EXIT
cd "$lab"
export PYTHONDONTWRITEBYTECODE=1
mkdir verifier
python3 -I -S - "$root/tools/verify_offline_pair.py" "$installer" "$verifier_revision" <<'PY'
from pathlib import Path
import runpy
import sys
module = runpy.run_path(sys.argv[1])
for name, digest in module["INSTALLER_PINS"][sys.argv[3]].items():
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
removed_member=arcum-admin
if [ "$bundle_format" = 3 ]; then
    printf 'synthetic installer input %s\n' arcum-enroll > inputs/arcum-enroll
    chmod 700 inputs/arcum-enroll
    removed_member=arcum-enroll
fi
revision=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
python3 "$installer/bundle.py" pack inputs bundle terminal.key --version 0.0.1 \
    --source-revision "$revision" "$@"
python3 -I -S - "$bundle_format" "$revision" <<'PY_MANIFEST'
import json
import sys

with open("bundle/manifest.json") as manifest:
    record = json.load(manifest)
expected = {"ssdb", "arcum-operations", "arcum-admin", "arcum-connector",
            "arcum-mcp", "arcum-schema"}
if sys.argv[1] == "3":
    expected.add("arcum-enroll")
assert record["format"] == int(sys.argv[1])
assert record["source_revision"] == sys.argv[2]
assert set(record["files"]) == expected
PY_MANIFEST
python3 "$installer/bundle.py" stage bundle stage terminal.pub --expect-version 0.0.1 \
    --expect-source-revision "$revision"
manifest=$(sha256sum bundle/manifest.json | cut -d' ' -f1)
check() {
    key=$1 revision_arg=$2 manifest_arg=$3
    shift 3
    python3 "$root/tools/verify_offline_pair.py" --installers "$installer" \
        --terminal-verifier-revision "$verifier_revision" \
        --sdk-bundle sdk.bundle --sdk-signature sdk.sig --sdk-public-key sdk.pub \
        --sdk-version "$version" --sdk-sha256 "$digest" --terminal-bundle bundle \
        --terminal-public-key "$key" --terminal-version 0.0.1 \
        --terminal-revision "$revision_arg" --terminal-manifest-sha256 "$manifest_arg" "$@"
}
pair() {
    check "$@" --sdk-prefix v2 --terminal-prefix stage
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

# Reconstruct from custody copies alone, without either original stage or any private key.
mkdir custody recovery
cp -R sdk.bundle sdk.sig bundle custody/
rm -r v2 stage bundle
rm sdk.bundle sdk.sig sdk.key terminal.key
restore() {
    python3 "$root/tools/verify_offline_pair.py" --installers "$installer" \
        --terminal-verifier-revision "$verifier_revision" \
        --sdk-bundle custody/sdk.bundle --sdk-signature custody/sdk.sig --sdk-public-key sdk.pub \
        --sdk-version "$version" --sdk-sha256 "$digest" --terminal-bundle custody/bundle \
        --terminal-public-key "$1" --terminal-version 0.0.1 \
        --terminal-revision "$revision" --terminal-manifest-sha256 "$manifest" \
        --restore-prefix "$2"
}
refuse_restore() {
    if restore "$@" > refused 2> error; then exit 1; fi
    test ! -s refused
    test -z "$(find recovery -name '.arcum-recovery-*' -print)"
}
refuse_restore sdk.pub recovery/wrong-key
test ! -e recovery/wrong-key
mv "custody/bundle/$removed_member" "custody/$removed_member"
refuse_restore terminal.pub recovery/missing-member
test ! -e recovery/missing-member
mv "custody/$removed_member" "custody/bundle/$removed_member"
mkdir recovery/existing
printf '%s\n' preserve > recovery/existing/sentinel
refuse_restore terminal.pub recovery/existing
test "$(cat recovery/existing/sentinel)" = preserve
ln -s existing recovery/linked
refuse_restore terminal.pub recovery/linked
test -L recovery/linked
restore terminal.pub recovery/recovered > receipt.json
python3 - <<'PY_TEST'
import json
with open("receipt.json") as file:
    receipt = json.load(file)
assert receipt["scope"] == "cold-recovery-of-inactive-artifacts-only"
assert receipt["services_started"] is False
assert receipt["data_restored"] is False
PY_TEST
test -f recovery/recovered/v2/sdk/src/lib.rs
test -x recovery/recovered/terminal/bin/arcum-operations
if [ "$bundle_format" = 3 ]; then
    test -x recovery/recovered/terminal/bin/arcum-enroll
    cmp custody/bundle/arcum-enroll recovery/recovered/terminal/bin/arcum-enroll
fi
test -z "$(find recovery/recovered/terminal/data -mindepth 1 -print)"
echo "Both inactive stages recovered from custody copies; four failed attempts left no partial stages"

python3 -I -S - "$root/tools/verify_offline_pair.py" <<'PY_TEST'
from pathlib import Path
import os
import runpy
import sys

publish = runpy.run_path(sys.argv[1])["publish_new"]
parent = Path("recovery")
staged = parent / "atomic-stage"
occupied = parent / "atomic-occupied"
staged.mkdir()
(staged / "sentinel").write_text("staged")
occupied.mkdir()
inode = occupied.stat().st_ino
fd = os.open(parent, os.O_RDONLY | os.O_DIRECTORY)
try:
    try:
        publish(fd, staged.name, occupied.name)
    except ValueError as error:
        assert "existing path is untouched" in str(error)
    else:
        raise AssertionError("an existing empty directory was overwritten")
    assert occupied.stat().st_ino == inode and not list(occupied.iterdir())
    assert (staged / "sentinel").read_text() == "staged"
    publish(fd, staged.name, "atomic-published")
    assert not staged.exists()
    assert (parent / "atomic-published" / "sentinel").read_text() == "staged"
finally:
    os.close(fd)
PY_TEST
echo "Atomic publication preserved an occupied prefix and accepted a fresh prefix"
