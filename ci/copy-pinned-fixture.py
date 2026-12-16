#!/usr/bin/env python3
"""Copy only the pinned fixture bytes into an empty disposable directory."""

import argparse
from contextlib import ExitStack
import hashlib
import os
from pathlib import Path, PurePosixPath
import re
import stat
import sys


MAX_FILE_BYTES = 16 * 1024 * 1024


def parse_pins(manifest):
    entries = []
    seen = set()
    for line in manifest.read_text(encoding="ascii").splitlines():
        expected, sep, name = line.partition(" ")
        path = PurePosixPath(name)
        if (
            not sep
            or re.fullmatch(r"[0-9a-f]{40}", expected) is None
            or re.fullmatch(r"[0-9A-Za-z._/-]+", name) is None
            or path.is_absolute()
            or path.as_posix() != name
            or not path.parts
            or any(p in (".", "..", ".git") for p in path.parts)
            or name in seen
        ):
            raise ValueError(f"Invalid or duplicate source pin: {name!r}")
        seen.add(name)
        entries.append((expected, path))
    if not entries:
        raise ValueError("No pinned source files")
    return entries


def read_regular(root_fd, path):
    with ExitStack() as resources:
        current = root_fd
        for part in path.parts[:-1]:
            current = os.open(
                part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=current
            )
            resources.callback(os.close, current)
        fd = os.open(
            path.name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=current
        )
        handle = resources.enter_context(os.fdopen(fd, "rb"))
        meta = os.fstat(handle.fileno())
        if not stat.S_ISREG(meta.st_mode) or meta.st_size > MAX_FILE_BYTES:
            raise ValueError(f"Not a bounded regular source file: {path}")
        content = handle.read(MAX_FILE_BYTES + 1)
        if len(content) > MAX_FILE_BYTES:
            raise ValueError(f"Source exceeds size limit: {path}")
        return content


def copy_pinned(manifest, source, destination):
    entries = parse_pins(manifest)
    source = source.resolve(strict=True)
    destination = destination.resolve(strict=True)
    if destination.is_relative_to(source) or any(destination.iterdir()):
        raise ValueError("Destination must be empty and outside the source")
    root_fd = os.open(source, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for expected, path in entries:
            content = read_regular(root_fd, path)
            header = b"blob " + str(len(content)).encode("ascii") + b"\0"
            if hashlib.sha1(header + content).hexdigest() != expected:
                raise ValueError(f"Wrong pinned source blob: {path}")
            target = destination.joinpath(*path.parts)
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("xb") as handle:
                handle.write(content)
    finally:
        os.close(root_fd)
    return len(entries)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("manifest", type=Path)
    cli.add_argument("source", type=Path)
    cli.add_argument("disposable_destination", type=Path)
    args = cli.parse_args()
    try:
        count = copy_pinned(args.manifest, args.source, args.disposable_destination)
    except (OSError, UnicodeError, ValueError) as error:
        print(f"Pinned fixture refused: {error}", file=sys.stderr)
        return 3
    print(f"Verified and copied {count} pinned source files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
