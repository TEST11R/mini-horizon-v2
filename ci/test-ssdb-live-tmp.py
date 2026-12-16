#!/usr/bin/env python3
"""Byte/path preflight tests; no sockets, services or namespaces are used."""
import os
from pathlib import Path
import subprocess
import sys
import unittest

HELPER = Path(__file__).with_name("check-ssdb-live-tmp.py")
TAIL = ".tmpXXXXXX/db/apps/fixturerestored/nsoe.sock"
LIMIT = 107


class TmpDirCheck(unittest.TestCase):
    def run_for(self, root: str):
        return subprocess.run(
            [sys.executable, str(HELPER)],
            env={**os.environ, "TMPDIR": root},
            capture_output=True,
            text=True,
            check=False,
        )

    def test_byte_boundary(self):
        root = "/" + "x" * (LIMIT - len(TAIL) - 2)
        self.assertEqual(len(os.fsencode(os.path.join(root, TAIL))), LIMIT)
        self.assertEqual(self.run_for(root).returncode, 0)
        refused = self.run_for(root + "x")
        self.assertEqual(refused.returncode, 2)
        self.assertIn("108 bytes (maximum 107)", refused.stderr)

    def test_non_ascii_uses_bytes(self):
        root = "/" + "x" * (LIMIT - len(TAIL) - 3) + "é"
        self.assertEqual(len(os.path.join(root, TAIL)), LIMIT)
        self.assertGreater(len(os.fsencode(os.path.join(root, TAIL))), LIMIT)
        self.assertEqual(self.run_for(root).returncode, 2)

    def test_short_absolute_only(self):
        self.assertEqual(self.run_for("/tmp").returncode, 0)
        self.assertEqual(self.run_for("relative").returncode, 2)
        self.assertEqual(self.run_for("").returncode, 2)


if __name__ == "__main__":
    unittest.main()
