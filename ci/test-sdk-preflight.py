#!/usr/bin/env python3
"""No signing or stage. Check the standalone SDK/host classification boundary."""

import fcntl
import hashlib
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest


TOOL = Path(__file__).resolve().parents[1] / "tools" / "sdk_bundle.py"
MODULE = runpy.run_path(TOOL)
encode = MODULE["encode"]
decode = MODULE["decode_source_sdk"]
format_id = MODULE["FORMAT"]


def sdk():
    return {
        "format": format_id,
        "version": "0.1.0",
        "files": {
            "Cargo.toml": '[package]\nname = "mini-horizon-v2"\nversion = "0.1.0"\n',
            "Cargo.lock": "",
            "rust-toolchain.toml": '[toolchain]\nchannel = "1.85.0"\n',
            "src/lib.rs": "",
        },
    }


class PreflightTest(unittest.TestCase):
    def test_source_envelope_has_only_sdk_fields(self):
        record = sdk()
        self.assertEqual(decode(encode(record), "0.1.0"), record["files"])
        for extra in ("source_revision", "host_service_qualified", "service"):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                decode(encode({**record, extra: True}), "0.1.0")

    def test_other_artifact_format_does_not_fall_back_to_sdk(self):
        for media in ("arcum-terminal-v4", "mini-horizon-v1", "provider-package",
                      "mini-horizon-v2-native-host-service"):
            with self.subTest(media=media), self.assertRaises(ValueError):
                decode(encode({**sdk(), "format": media}), "0.1.0")
        with self.assertRaisesRegex(ValueError, "wrong package"):
            record = sdk()
            record["files"]["Cargo.toml"] = '[package]\nname = "app-fixture"\nversion = "0.1.0"'
            decode(encode(record), "0.1.0")
        with self.assertRaisesRegex(ValueError, "version mismatch"):
            decode(encode(sdk()), "0.2.0")

    def test_host_refuses_before_opening_artifact_or_pins(self):
        run = subprocess.run(
            [sys.executable, "-I", "-S", str(TOOL), "preflight", "/nonexistent/sdk",
             "--target", "host-service", "--public-key", "/nonexistent/key",
             "--signature", "/nonexistent/sig", "--sha256", "1" * 64,
             "--version", "0.1.0"],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(run.returncode, 1)
        self.assertEqual(run.stdout, "")
        self.assertIn("standalone V2 host service packages are not supported", run.stderr)
        self.assertNotIn("No such file", run.stderr)

    @unittest.skipUnless(sys.platform.startswith("linux") and hasattr(os, "memfd_create")
                         and hasattr(fcntl, "F_GET_SEALS"),
                         "Linux sealed verification data is unavailable")
    def test_verification_snapshot_seals_exact_non_executable_bytes(self):
        with MODULE["sealed_memory"](b"test") as fd:
            self.assertEqual(os.fstat(fd).st_mode & 0o111, 0)
            self.assertEqual(os.pread(fd, 4, 0), b"test")
            actual = fcntl.fcntl(fd, fcntl.F_GET_SEALS)
            expected = fcntl.F_SEAL_WRITE | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SEAL
            self.assertEqual(actual & expected, expected)
        with self.assertRaises(ValueError):
            with MODULE["sealed_memory"](b""):
                self.fail("empty verification data accepted")

    def test_source_preflight_does_not_select_a_path_verifier(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            substitute = root / "openssl"
            substitute.write_text("#!/bin/sh\nprintf '%s\\n' fake-verifier >&2\nexit 0\n")
            substitute.chmod(0o700)
            bundle = root / "source"
            body = encode(sdk())
            bundle.write_bytes(body)
            public = root / "invalid-public"
            public.write_bytes(b"not a public key")
            signature = root / "invalid-signature"
            signature.write_bytes(bytes(64))
            run = subprocess.run(
                [sys.executable, "-I", "-S", str(TOOL), "preflight", str(bundle),
                 "--target", "source-sdk", "--public-key", str(public),
                 "--signature", str(signature), "--sha256", hashlib.sha256(body).hexdigest(),
                 "--version", "0.1.0"],
                capture_output=True, text=True, check=False,
                env={**os.environ, "PATH": scratch},
            )
            self.assertEqual(run.returncode, 1)
            self.assertEqual(run.stdout, "")
            self.assertIn("/usr/bin/openssl", run.stderr)
            self.assertNotIn("fake-verifier", run.stderr)

    def test_source_preflight_never_accepts_without_readable_pinned_input(self):
        run = subprocess.run(
            [sys.executable, "-I", "-S", str(TOOL), "preflight", "/nonexistent/sdk",
             "--target", "source-sdk", "--public-key", "/nonexistent/key",
             "--signature", "/nonexistent/sig", "--sha256", "1" * 64,
             "--version", "0.1.0"],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(run.returncode, 1)
        self.assertEqual(run.stdout, "")
        self.assertIn("No such file", run.stderr)


if __name__ == "__main__":
    unittest.main()
