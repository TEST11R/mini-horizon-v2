#!/usr/bin/env python3
"""Verify an exact clean Git checkout before a workspace cutover; read-only."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import stat
import subprocess
import sys


class Refused(Exception):
    pass


def git(root, *args):
    return subprocess.check_output(
        ["git", "--no-optional-locks", "-C", str(root), *args], stderr=subprocess.PIPE
    )


def verify(root, expected):
    if re.fullmatch(r"[0-9a-f]{40}", expected) is None:
        raise Refused("provide the full published SHA-1 commit")
    root = Path(root).resolve(strict=True)
    top = Path(os.fsdecode(git(root, "rev-parse", "--show-toplevel").rstrip(b"\n")))
    if root != top.resolve(strict=True):
        raise Refused("select the checkout root, not a subdirectory")
    actual = git(root, "rev-parse", "--verify", "HEAD^{commit}").strip().decode("ascii")
    if actual != expected:
        raise Refused(f"wrong commit: expected {expected}, found {actual}")

    tracked = {}
    for record in git(root, "ls-tree", "--full-tree", "-rz", expected).split(b"\0"):
        if not record:
            continue
        description, raw_name = record.split(b"\t", 1)
        mode, kind, oid = description.split()
        path = Path(os.fsdecode(raw_name))
        if (
            kind != b"blob"
            or mode not in (b"100644", b"100755")
            or path.is_absolute()
            or not path.parts
            or any(part.casefold() in (".git", "..") for part in path.parts)
        ):
            raise Refused(f"unexpected tree entry: {path}")
        tracked[path] = mode, oid

    def inaccessible(error):
        raise error

    found = set()
    for current, dirs, files in os.walk(root, followlinks=False, onerror=inaccessible):
        directory = Path(current)
        for name in tuple(dirs):
            entry = directory / name
            if directory == root and name == ".git":
                dirs.remove(name)
            elif entry.is_symlink():
                raise Refused(f"symbolic link: {entry.relative_to(root)}")
        for name in files:
            if directory == root and name == ".git":
                continue  # a linked worktree may use a .git file
            path = directory / name
            rel = path.relative_to(root)
            spec = tracked.get(rel)
            if spec is None:
                raise Refused(f"untracked file: {rel}")
            kind = path.lstat().st_mode
            if not stat.S_ISREG(kind):
                raise Refused(f"not a regular file: {rel}")
            data = path.read_bytes()
            blob = hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data)
            mode = b"100755" if kind & stat.S_IXUSR else b"100644"
            if spec != (mode, blob.hexdigest().encode()):
                raise Refused(f"tracked file differs from the commit: {rel}")
            found.add(rel)

    missing = tracked.keys() - found
    if missing:
        raise Refused(f"missing tracked file: {sorted(missing)[0]}")
    return len(found)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("workspace")
    cli.add_argument("expected_commit")
    args = cli.parse_args()
    try:
        count = verify(args.workspace, args.expected_commit)
    except (Refused, subprocess.CalledProcessError, OSError, ValueError) as error:
        print(f"Cutover verification failed: {error}", file=sys.stderr)
        return 1
    print(f"Verified {count} files at {args.expected_commit}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
