#!/usr/bin/env python3
"""Disposable, offline Git fixtures for the pre-cutover source check."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


CHECK = Path(__file__).with_name("verify-source-checkout.py")


class CheckoutTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name, "fixture")
        self.repo.mkdir()
        self.git("init", "--quiet", "--object-format=sha1")
        self.git("config", "user.name", "Workspace Fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("config", "commit.gpgsign", "false")
        (self.repo / "src").mkdir()
        self.source = self.repo / "src" / "lib.rs"
        self.source.write_text("pub const FIXTURE: bool = true;\n")
        (self.repo / ".gitignore").write_text("target/\n")
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Disposable verification fixture")
        self.sha = self.git("rev-parse", "HEAD").strip()

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.repo), *args], text=True)

    def check(self, target=None, sha=None):
        return subprocess.run(
            [sys.executable, str(CHECK), str(target or self.repo), sha or self.sha],
            capture_output=True,
            text=True,
        )

    def test_exact_root_and_commit_pass(self):
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Verified 2 files", result.stdout)
        self.assertNotEqual(self.check(self.repo / "src").returncode, 0)
        self.assertIn("wrong commit", self.check(sha="1" * 40).stderr)

    def test_hidden_git_status_change_and_executable_bit_are_rejected(self):
        original = self.source.read_bytes()
        self.git("update-index", "--assume-unchanged", "src/lib.rs")
        self.source.write_bytes(original + b"\n")
        self.assertEqual(self.git("status", "--porcelain"), "")
        self.assertIn("tracked file differs", self.check().stderr)
        self.source.write_bytes(original)
        self.source.chmod(0o755)
        self.assertIn("tracked file differs", self.check().stderr)

    def test_ignored_build_data_is_rejected(self):
        target = self.repo / "target"
        target.mkdir()
        (target / "old-build").touch()
        self.assertEqual(self.git("status", "--porcelain"), "")
        self.assertIn("untracked file", self.check().stderr)

    def test_replacing_tracked_file_with_symlink_or_deleting_it_fails(self):
        alternate = Path(self.temp.name, "external")
        alternate.write_bytes(self.source.read_bytes())
        self.source.unlink()
        self.assertIn("missing tracked file", self.check().stderr)
        self.source.symlink_to(alternate)
        self.assertIn("not a regular file", self.check().stderr)


if __name__ == "__main__":
    unittest.main()
