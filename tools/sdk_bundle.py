#!/usr/bin/env python3
"""Pack or install a signed, version-pinned V2 Rust SDK. Never executes the payload."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib


FORMAT = "mini-horizon-v2-source-sdk/1"
ROOT_FILES = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml")
MAX_BYTES = 16 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode("ascii")


def validate(files):
    require(isinstance(files, dict) and 4 <= len(files) <= 1024, "invalid file set")
    require(all(name in files for name in (*ROOT_FILES, "src/lib.rs")), "missing SDK inputs")
    for name, body in files.items():
        require(name in ROOT_FILES or re.fullmatch(
            r"src/(?:[a-zA-Z0-9_]+/)*[a-zA-Z0-9_]+\.rs", name
        ), "invalid SDK path")
        require(isinstance(body, str), "invalid file content")
    package = tomllib.loads(files["Cargo.toml"])["package"]
    require(package["name"] == "mini-horizon-v2", "wrong package")
    return package["version"]


def pack(root, target):
    files = {}
    require(not (root / "src").is_symlink(), "linked source tree")
    for path in [*(root / name for name in ROOT_FILES), *(root / "src").rglob("*")]:
        require(not path.is_symlink(), "linked input")
        if path.is_dir():
            continue
        require(path.is_file(), "invalid input")
        files[path.relative_to(root).as_posix()] = path.read_bytes().decode("utf-8")
    payload = encode({"format": FORMAT, "files": files, "version": validate(files)})
    require(len(payload) <= MAX_BYTES, "oversize bundle")
    with target.open("xb") as output:
        output.write(payload)
    print(hashlib.sha256(payload).hexdigest())


def verify_tree(prefix, files):
    root = prefix / "sdk"
    require(not prefix.is_symlink() and not root.is_symlink() and root.is_dir(),
            "expected real installation directory")
    expected = set(files)
    for name in files:
        expected.update(str(p) for p in Path(name).parents if str(p) != ".")
    for directory, dirs, names in os.walk(root, onerror=raise_walk_error):
        for item in dirs + names:
            path = Path(directory) / item
            name = path.relative_to(root).as_posix()
            require(not path.is_symlink() and name in expected, "unexpected installation entry")
            expected.remove(name)
            if name in files:
                body = files[name].encode("utf-8")
                require(path.is_file() and path.stat().st_nlink == 1
                        and path.stat().st_size == len(body) and path.read_bytes() == body,
                        "installed bytes changed")
            else:
                require(path.is_dir(), "expected directory")
    require(not expected, "missing installation entry")


def raise_walk_error(error):
    raise error


def install(args):
    with args.bundle.open("rb") as source:
        payload = source.read(MAX_BYTES + 1)
    require(len(payload) <= MAX_BYTES, "oversize bundle")
    require(hashlib.sha256(payload).hexdigest() == args.sha256, "digest mismatch")
    # Verify the same bytes we parse. Neither trust input comes from the bundle.
    with tempfile.TemporaryDirectory() as temp:
        snapshot = Path(temp) / "bundle"
        snapshot.write_bytes(payload)
        key = Path(temp) / "public.der"
        subprocess.run(["openssl", "pkey", "-pubin", "-in", str(args.public_key),
                        "-outform", "DER", "-out", str(key)], check=True)
        der = key.read_bytes()
        require(len(der) == 44 and der[:12] == bytes.fromhex("302a300506032b6570032100"),
                "expected Ed25519 public key")
        subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin",
                        "-keyform", "DER", "-inkey", str(key), "-in", str(snapshot),
                        "-sigfile", str(args.signature)], check=True)
    record = json.loads(payload)
    require(encode(record) == payload and record["format"] == FORMAT, "invalid bundle")
    files = record["files"]
    require(validate(files) == record["version"] == args.version, "version mismatch")
    if args.mode == "verify":
        verify_tree(args.prefix, files)
        return
    # The operator supplies a trusted parent. Reserve a fresh prefix exclusively.
    # An incomplete write cannot expose a partially populated sdk/ tree.
    args.prefix.mkdir(mode=0o700)
    with tempfile.TemporaryDirectory(dir=args.prefix) as temp:
        stage = Path(temp) / "stage"
        stage.mkdir()
        for name, body in files.items():
            path = stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(body.encode("utf-8"))
        os.rename(stage, args.prefix / "sdk")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    create = modes.add_parser("pack")
    create.add_argument("root", type=Path)
    create.add_argument("bundle", type=Path)
    for mode in ("install", "verify"):
        unpack = modes.add_parser(mode)
        unpack.add_argument("bundle", type=Path)
        unpack.add_argument("prefix", type=Path)
        unpack.add_argument("--signature", required=True, type=Path)
        unpack.add_argument("--public-key", required=True, type=Path)
        unpack.add_argument("--version", required=True)
        unpack.add_argument("--sha256", required=True)
    args = parser.parse_args()
    try:
        if args.mode == "pack":
            pack(args.root, args.bundle)
        else:
            install(args)
    except (ValueError, KeyError, TypeError, OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"SDK operation failed: {error}\n")


if __name__ == "__main__":
    main()
