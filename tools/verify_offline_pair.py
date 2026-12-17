#!/usr/bin/env python3
"""Read-only checks for two independently signed, inactive artifacts."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile


# TEST11R/arcum-terminal-v4 a7563bd182940c294979f164f079b25e31c9add6.
# Copy only verified modules. Never import from a bundle or checkout.
INSTALLER = {
    "install.py": "91392d5915a8ecfcbc433ab5252fd3248c1335326062a9f3a50005b56749e989",
    "bundle.py": "a0ef897a43c49358619a00cae06c83787da4fe5e6aaaa4ac1dd1af62373c8da0",
}
INSTALLER_PINS = {
    "a7563bd182940c294979f164f079b25e31c9add6": INSTALLER,
    "457ba228b1eb48098a5f30a03fbebd0cba31ecdb": {
        "install.py": "310e6369f159e7f9b87d658bb97a4a09052ef75c8b8299d0f9335e1fe2c9d9a6",
        "bundle.py": "1a832261be427b47b1df339202281b92288a253a788c97b3069dc95df104ba39",
    },
}


def checked(path, digest, limit):
    if not path.is_file() or path.is_symlink():
        raise ValueError("regular file required")
    with path.open("rb") as f:
        body = f.read(limit + 1)
    if len(body) > limit or hashlib.sha256(body).hexdigest() != digest:
        raise ValueError("artifact or verifier digest mismatch")
    return body


def verify(args):
    sdk = Path(__file__).resolve().with_name("sdk_bundle.py")
    subprocess.run([sys.executable, "-I", "-S", sdk, "verify", args.sdk_bundle,
                    args.sdk_prefix, "--signature", args.sdk_signature,
                    "--public-key", args.sdk_public_key, "--version", args.sdk_version,
                    "--sha256", args.sdk_sha256], check=True, stdout=subprocess.DEVNULL)
    with tempfile.TemporaryDirectory() as temp:
        for filename, digest in INSTALLER_PINS[args.terminal_verifier_revision].items():
            body = checked(args.installers / filename, digest, 262144)
            (Path(temp) / filename).write_bytes(body)
        checked(args.terminal_bundle / "manifest.json", args.terminal_manifest_sha256, 65536)
        # Use Terminal's own version, engine, signature, binary and stage checks.
        for action in ("verify-bundle", "verify-stage"):
            command = [sys.executable, "-I", "-S", "-B", "-c",
                       "import runpy,sys; sys.path.insert(0,sys.argv.pop(1)); "
                       "runpy.run_module('bundle',run_name='__main__')",
                       temp, action, args.terminal_bundle.absolute()]
            if action == "verify-stage":
                command.append(args.terminal_prefix.absolute())
            command.extend([args.terminal_public_key.absolute(),
                            "--expect-version", args.terminal_version,
                            "--expect-source-revision", args.terminal_revision])
            subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        checked(args.terminal_prefix / "manifest.json", args.terminal_manifest_sha256, 65536)
    print(json.dumps({
        "scope": "offline-sdk-and-inactive-terminal-stage-only",
        "sdk_version": args.sdk_version, "sdk_sha256": args.sdk_sha256,
        "terminal_version": args.terminal_version, "terminal_revision": args.terminal_revision,
        "terminal_manifest_sha256": args.terminal_manifest_sha256,
        "terminal_verifier_revision": args.terminal_verifier_revision,
    }, sort_keys=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("installers", "sdk-bundle", "sdk-signature", "sdk-prefix", "sdk-public-key",
                 "terminal-bundle", "terminal-prefix", "terminal-public-key"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("sdk-version", "sdk-sha256", "terminal-version", "terminal-revision",
                 "terminal-manifest-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--terminal-verifier-revision", choices=tuple(INSTALLER_PINS),
                        default="a7563bd182940c294979f164f079b25e31c9add6",
                        help="use exactly one reviewed Terminal verifier pair")
    try:
        verify(parser.parse_args())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"offline verification failed: {error}\n")


if __name__ == "__main__":
    main()
