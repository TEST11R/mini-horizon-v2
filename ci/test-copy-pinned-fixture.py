#!/usr/bin/env python3
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class PinnedFixtureTest(unittest.TestCase):
    def test_exact_bytes_and_refusal_cases(self):
        helper = Path(__file__).with_name("copy-pinned-fixture.py")
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            source = root / "source"
            source.mkdir()
            (source / "nested").mkdir()
            content = b"pinned source\n"
            (source / "nested/value").write_bytes(content)
            expected = hashlib.sha1(b"blob " + str(len(content)).encode() + b"\0" + content).hexdigest()
            manifest = root / "pins"
            record = f"{expected} nested/value\n"

            def attempt(name, pins):
                dest = root / name
                dest.mkdir()
                manifest.write_text(pins, encoding="ascii")
                result = subprocess.run(
                    [sys.executable, str(helper), str(manifest), str(source), str(dest)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                return dest, result

            dest, result = attempt("ok", record)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual((dest / "nested/value").read_bytes(), content)

            _, result = attempt("duplicate", record + record)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("duplicate", result.stderr)

            _, result = attempt("wrong", f"{'0' * 40} nested/value\n")
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("Wrong pinned source blob", result.stderr)

            _, result = attempt("traversal", f"{expected} ../nested/value\n")
            self.assertNotEqual(result.returncode, 0)

            (source / "nested").rename(root / "outside")
            (source / "nested").symlink_to(root / "outside", target_is_directory=True)
            dest, result = attempt("linked", record)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((dest / "nested/value").exists())


if __name__ == "__main__":
    unittest.main()
