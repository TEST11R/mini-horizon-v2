#!/usr/bin/env python3
"""Generate a new application from the Mini Horizon V2 Client App Template."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEMPLATE = ROOT / "templates" / "client-app"
SLUG_RE = re.compile(r"^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")
PUBLISHER_RE = re.compile(r"^[a-z][a-z0-9]*(?:[.-][a-z0-9]+)*$")
VERSION_RE = re.compile(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$")
PLACEHOLDER_RE = re.compile(r"\{\{[A-Z0-9_]+\}\}")


def fail(message: str) -> None:
    raise SystemExit(f"create-client-app: {message}")


def current_revision() -> str:
    try:
        result = subprocess.run(
            ["git", "-C", str(ROOT), "rev-parse", "HEAD"],
            text=True, capture_output=True, check=True,
        )
    except (OSError, subprocess.CalledProcessError) as exc:
        fail(f"cannot determine V2 Git revision; pass --v2-rev explicitly ({exc})")
    revision = result.stdout.strip()
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        fail("the V2 HEAD is not a full 40-character commit SHA")
    return revision


def safe_destination(raw: Path) -> Path:
    destination = raw.expanduser().resolve()
    if destination == ROOT or ROOT in destination.parents:
        fail("output must be a new app directory outside the V2 repository template")
    if destination.exists():
        if not destination.is_dir() or any(destination.iterdir()):
            fail(f"refusing to overwrite non-empty or non-directory destination: {destination}")
    return destination


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True, help="human-readable application name")
    parser.add_argument("--slug", required=True, help="lowercase kebab-case application slug")
    parser.add_argument("--publisher", required=True, help="publisher ID, e.g. example.publisher")
    parser.add_argument("--version", default="0.1.0", help="initial app version (default: 0.1.0)")
    parser.add_argument("--output", required=True, type=Path, help="new application directory")
    parser.add_argument("--v2-rev", help="exact Mini Horizon V2 commit SHA to pin")
    parser.add_argument(
        "--sdk-path",
        type=Path,
        help="use a local V2 checkout instead of a pinned Git dependency (development only)",
    )
    args = parser.parse_args()

    name = args.name.strip()
    if not name or len(name) > 80 or any(ord(ch) < 32 for ch in name):
        fail("--name must be 1..80 printable characters")
    if not SLUG_RE.fullmatch(args.slug):
        fail("--slug must be lowercase kebab-case and begin with a letter")
    if not PUBLISHER_RE.fullmatch(args.publisher):
        fail("--publisher must be a lowercase dotted/hyphenated publisher ID")
    if not VERSION_RE.fullmatch(args.version):
        fail("--version must be a stable x.y.z version")
    destination = safe_destination(args.output)
    crate_name = args.slug.replace("-", "_")
    app_id = f"app.{args.slug}"

    revision = None
    if args.sdk_path:
        sdk = args.sdk_path.expanduser().resolve()
        if not (sdk / "Cargo.toml").is_file():
            fail(f"--sdk-path is not a V2 Rust crate: {sdk}")
        dependency = f'mini-horizon-v2 = {{ path = {json.dumps(str(sdk))} }}'
    else:
        revision = args.v2_rev or current_revision()
        if not re.fullmatch(r"[0-9a-f]{40}", revision):
            fail("--v2-rev must be a full 40-character lowercase commit SHA")
        dependency = (
            'mini-horizon-v2 = { git = "https://github.com/TEST11R/mini-horizon-v2.git", '
            f'rev = "{revision}" }}'
        )

    replacements = {
        "APP_NAME": name,
        "APP_ID": app_id,
        "APP_NAME_RUST": json.dumps(name),
        "APP_ID_JSON": json.dumps(app_id),
        "APP_NAME_JSON": json.dumps(name),
        "PUBLISHER_ID": args.publisher,
        "PUBLISHER_ID_JSON": json.dumps(args.publisher),
        "APP_VERSION": args.version,
        "APP_VERSION_JSON": json.dumps(args.version),
        "CRATE_NAME": crate_name,
        "V2_DEPENDENCY": dependency,
    }

    generated: list[Path] = []
    for source in sorted(TEMPLATE.rglob("*.template")):
        relative = source.relative_to(TEMPLATE)
        target_relative = Path(str(relative)[:-len(".template")])
        target = destination / target_relative
        target.parent.mkdir(parents=True, exist_ok=True)
        content = source.read_text(encoding="utf-8")
        for key, value in replacements.items():
            content = content.replace("{{" + key + "}}", value)
        unresolved = PLACEHOLDER_RE.findall(content)
        if unresolved:
            fail(f"unresolved template token(s) in {relative}: {', '.join(unresolved)}")
        target.write_text(content, encoding="utf-8")
        generated.append(target)

    destination.mkdir(parents=True, exist_ok=True)
    print(f"Generated {len(generated)} files for {name} ({app_id})")
    print(f"Output: {destination}")
    if args.sdk_path:
        print("Dependency: local V2 checkout (development only)")
    else:
        print(f"Dependency: Mini Horizon V2 pinned to {revision}")
    print("No app registration, provider installation, permission grant or deployment was performed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
