#!/usr/bin/env python3
"""Read-only checks for two independently signed, inactive artifacts."""

import argparse
import ctypes
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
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
RENAME_NOREPLACE = 1


def checked(path, digest, limit):
    if not path.is_file() or path.is_symlink():
        raise ValueError("regular file required")
    with path.open("rb") as f:
        body = f.read(limit + 1)
    if len(body) > limit or hashlib.sha256(body).hexdigest() != digest:
        raise ValueError("artifact or verifier digest mismatch")
    return body


def sdk_action(args, action, prefix):
    sdk = Path(__file__).resolve().with_name("sdk_bundle.py")
    subprocess.run([sys.executable, "-I", "-S", sdk, action, args.sdk_bundle,
                    prefix, "--signature", args.sdk_signature,
                    "--public-key", args.sdk_public_key, "--version", args.sdk_version,
                    "--sha256", args.sdk_sha256], check=True, stdout=subprocess.DEVNULL)


def terminal_action(args, verifier, action, prefix=None):
    command = [sys.executable, "-I", "-S", "-B", "-c",
               "import runpy,sys; sys.path.insert(0,sys.argv.pop(1)); "
               "runpy.run_module('bundle',run_name='__main__')",
               verifier, action, args.terminal_bundle.absolute()]
    if prefix is not None:
        command.append(prefix.absolute())
    command.extend([args.terminal_public_key.absolute(),
                    "--expect-version", args.terminal_version,
                    "--expect-source-revision", args.terminal_revision])
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)


def verify_stages(args, verifier, sdk_prefix, terminal_prefix):
    sdk_action(args, "verify", sdk_prefix)
    terminal_action(args, verifier, "verify-bundle")
    terminal_action(args, verifier, "verify-stage", terminal_prefix)
    checked(terminal_prefix / "manifest.json", args.terminal_manifest_sha256, 65536)


def sync_tree(directory):
    # Both staging tools created and verified these entries under our private parent.
    for member in directory.iterdir():
        if member.is_dir():
            sync_tree(member)
        else:
            with member.open("rb") as source:
                os.fsync(source.fileno())
    fd = os.open(directory, os.O_RDONLY | os.O_NOFOLLOW | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def publish_new(parent_fd, temporary_name, destination_name):
    # A cooperative flock cannot stop another process creating the prefix.
    # Linux RENAME_NOREPLACE enforces non-overwrite at the actual rename.
    try:
        rename = ctypes.CDLL(None, use_errno=True).renameat2
    except AttributeError as error:
        raise ValueError("atomic non-overwriting restore is not supported") from error
    rename.argtypes = (ctypes.c_int, ctypes.c_char_p, ctypes.c_int,
                       ctypes.c_char_p, ctypes.c_uint)
    rename.restype = ctypes.c_int
    if rename(parent_fd, os.fsencode(temporary_name), parent_fd,
              os.fsencode(destination_name), RENAME_NOREPLACE) != 0:
        code = ctypes.get_errno()
        if code == errno.EEXIST:
            raise ValueError("restore prefix appeared; existing path is untouched")
        raise OSError(code, os.strerror(code), destination_name)


def cold_restore(args, verifier):
    """Reconstitute fresh, inactive stages from copies; never replace a prefix."""
    destination = args.restore_prefix.absolute()
    parent = destination.parent
    if parent.resolve(strict=True) != parent:
        raise ValueError("restore parent must be a real path")
    for name in ("installers", "sdk_bundle", "sdk_signature", "sdk_public_key",
                 "terminal_bundle", "terminal_public_key"):
        source = getattr(args, name).resolve(strict=True)
        if source.is_relative_to(destination) or destination.is_relative_to(source):
            raise ValueError("restore inputs and destination must be separate")
    fd = os.open(parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if destination.exists() or destination.is_symlink():
            raise ValueError("fresh restore prefix required; existing path is untouched")
        temporary = Path(tempfile.mkdtemp(prefix=".arcum-recovery-", dir=parent))
        try:
            sdk_prefix, terminal_prefix = temporary / "v2", temporary / "terminal"
            sdk_action(args, "install", sdk_prefix)
            terminal_action(args, verifier, "stage", terminal_prefix)
            verify_stages(args, verifier, sdk_prefix, terminal_prefix)
            sync_tree(temporary)
            publish_new(fd, temporary.name, destination.name)
            temporary = None
            try:
                os.fsync(fd)
            except OSError as error:
                raise ValueError("restore was published but its durability is unknown; "
                                 "verify both stages before retrying") from error
        finally:
            if temporary is not None:
                shutil.rmtree(temporary)
    finally:
        os.close(fd)


def verify(args):
    with tempfile.TemporaryDirectory() as temp:
        verifier = Path(temp)
        for filename, digest in INSTALLER_PINS[args.terminal_verifier_revision].items():
            body = checked(args.installers / filename, digest, 262144)
            (verifier / filename).write_bytes(body)
        checked(args.terminal_bundle / "manifest.json", args.terminal_manifest_sha256, 65536)
        if args.restore_prefix is not None:
            cold_restore(args, verifier)
        else:
            verify_stages(args, verifier, args.sdk_prefix, args.terminal_prefix)
    report = {
        "scope": "offline-sdk-and-inactive-terminal-stage-only",
        "sdk_version": args.sdk_version, "sdk_sha256": args.sdk_sha256,
        "terminal_version": args.terminal_version, "terminal_revision": args.terminal_revision,
        "terminal_manifest_sha256": args.terminal_manifest_sha256,
        "terminal_verifier_revision": args.terminal_verifier_revision,
    }
    if args.restore_prefix is not None:
        report.update(scope="cold-recovery-of-inactive-artifacts-only",
                      restore_prefix=str(args.restore_prefix.absolute()),
                      services_started=False, data_restored=False)
    print(json.dumps(report, sort_keys=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("installers", "sdk-bundle", "sdk-signature", "sdk-public-key",
                 "terminal-bundle", "terminal-public-key"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("sdk-version", "sdk-sha256", "terminal-version", "terminal-revision",
                 "terminal-manifest-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--terminal-verifier-revision", choices=tuple(INSTALLER_PINS),
                        default="a7563bd182940c294979f164f079b25e31c9add6",
                        help="use exactly one reviewed Terminal verifier pair")
    for name in ("sdk-prefix", "terminal-prefix"):
        parser.add_argument("--" + name, type=Path)
    parser.add_argument("--restore-prefix", type=Path,
                        help="recreate both inactive stages beneath a fresh real prefix")
    args = parser.parse_args()
    if args.restore_prefix is None:
        if args.sdk_prefix is None or args.terminal_prefix is None:
            parser.error("supply both stage prefixes, or one fresh --restore-prefix")
    elif args.sdk_prefix is not None or args.terminal_prefix is not None:
        parser.error("--restore-prefix cannot be combined with existing stage prefixes")
    try:
        verify(args)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"offline verification failed: {error}\n")


if __name__ == "__main__":
    main()
