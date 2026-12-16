#!/usr/bin/env python3
"""Validate the longest Linux SSDB lab socket path without opening a socket."""
import os
import sys

# Linux sockaddr_un.sun_path is 108 bytes, including the pathname terminator.
MAX_PATH_BYTES = 107
# TempDir's default .tmp + six random characters, with the longest app name
# in the enrolled service fixture. Existing releases don't change this path.
TAIL = ".tmpXXXXXX/db/apps/fixturerestored/nsoe.sock"


def main() -> int:
    root = os.environ.get("TMPDIR", "/tmp")
    if not os.path.isabs(root):
        print("SSDB live fixture needs an absolute, short TMPDIR", file=sys.stderr)
        return 2
    size = len(os.fsencode(os.path.join(root, TAIL)))
    if size > MAX_PATH_BYTES:
        print(
            f"SSDB live fixture Unix socket path would be {size} bytes "
            f"(maximum {MAX_PATH_BYTES}); use a shorter absolute TMPDIR",
            file=sys.stderr,
        )
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
