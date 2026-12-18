# Tests for the Mini Horizon V2 client-app scaffold generator.

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GENERATOR = ROOT / "tools" / "create_client_app.py"


class ClientAppTemplateTests(unittest.TestCase):
    def generate(self, output: Path) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [
                sys.executable, str(GENERATOR),
                "--name", "Example App",
                "--slug", "example-app",
                "--publisher", "example.publisher",
                "--output", str(output),
                "--sdk-path", str(ROOT),
            ],
            text=True, capture_output=True, check=False,
        )

    def test_generates_complete_scaffold_and_resolves_placeholders(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mhv2-template-") as temp:
            output = Path(temp) / "example-app"
            result = self.generate(output)
            self.assertEqual(result.returncode, 0, result.stderr)
            expected = [
                "Cargo.toml", "README.md", "app.manifest.toml",
                "src/lib.rs", "src/main.rs", "src/product.rs",
            ]
            for relative in expected:
                self.assertTrue((output / relative).is_file(), relative)
                content = (output / relative).read_text(encoding="utf-8")
                self.assertNotRegex(content, r"\{\{[A-Z0-9_]+\}\}")
            cargo = (output / "Cargo.toml").read_text(encoding="utf-8")
            manifest = (output / "app.manifest.toml").read_text(encoding="utf-8")
            self.assertIn(str(ROOT), cargo)
            self.assertIn('id = "app.example-app"', manifest)
            self.assertIn('publisher = "example.publisher"', manifest)
            lock = subprocess.run(
                ["cargo", "generate-lockfile", "--offline", "--manifest-path", str(output / "Cargo.toml")],
                cwd=ROOT, text=True, capture_output=True, check=False, timeout=180,
            )
            self.assertEqual(lock.returncode, 0, lock.stdout + lock.stderr)
            for command in (
                ["cargo", "check", "--locked", "--offline", "--manifest-path", str(output / "Cargo.toml")],
                ["cargo", "test", "--locked", "--offline", "--manifest-path", str(output / "Cargo.toml")],
            ):
                built = subprocess.run(
                    command, cwd=ROOT, text=True, capture_output=True,
                    check=False, timeout=300,
                )
                self.assertEqual(built.returncode, 0, built.stdout + built.stderr)


    def test_pins_the_requested_v2_revision_for_git_clients(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mhv2-template-") as temp:
            output = Path(temp) / "pinned-app"
            revision = "0123456789abcdef0123456789abcdef01234567"
            result = subprocess.run(
                [
                    sys.executable, str(GENERATOR),
                    "--name", "Pinned App", "--slug", "pinned-app",
                    "--publisher", "example.publisher",
                    "--output", str(output), "--v2-rev", revision,
                ],
                text=True, capture_output=True, check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            cargo = (output / "Cargo.toml").read_text(encoding="utf-8")
            self.assertIn('rev = "' + revision + '"', cargo)
            self.assertNotIn("path =", cargo)


    def test_rejects_output_inside_the_v2_checkout(self) -> None:
        output = ROOT / "tools" / ".must-not-be-created"
        result = self.generate(output)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(output.exists())

    def test_rejects_invalid_slug_without_creating_output(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mhv2-template-") as temp:
            output = Path(temp) / "bad-app"
            result = subprocess.run(
                [
                    sys.executable, str(GENERATOR),
                    "--name", "Bad App", "--slug", "../bad",
                    "--publisher", "example.publisher",
                    "--output", str(output),
                ],
                text=True, capture_output=True, check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(output.exists())

    def test_refuses_to_overwrite_nonempty_directory(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mhv2-template-") as temp:
            output = Path(temp) / "existing"
            output.mkdir()
            marker = output / "keep.txt"
            marker.write_text("preserve", encoding="utf-8")
            result = self.generate(output)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(marker.read_text(encoding="utf-8"), "preserve")


if __name__ == "__main__":
    unittest.main()
