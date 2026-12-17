#!/usr/bin/env python3
"""Check component-map paths and named Rust test references without network."""

from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parent.parent
MAP = ROOT / "docs/COMPONENT-INTEGRATION.md"
QUICKSTART = ROOT / "docs/CLIENT-APP-QUICKSTART.md"
LINK = re.compile(r"(?<![!\\])\[[^\]\n]+\]\(([^)\s]+)\)")
TEST = re.compile(r"<!-- test-ref: ([\w./-]+)#([a-z][a-z0-9_]*) -->")


def checked_file(path):
    candidate = path.resolve()
    if not candidate.is_relative_to(ROOT) or not candidate.is_file():
        raise ValueError(f"missing or out-of-tree reference: {path}")
    return candidate


def main():
    links = checked = 0
    for page in (MAP, QUICKSTART):
        text = page.read_text(encoding="utf-8")
        for target in LINK.findall(text):
            if target.startswith(("#", "https://", "http://")):
                continue
            checked_file(page.parent / target.split("#", 1)[0])
            links += 1
        references = TEST.findall(text)
        if len(references) != text.count("<!-- test-ref:"):
            raise ValueError(f"malformed Rust test reference: {page}")
        for path, name in references:
            source = checked_file(ROOT / path).read_text(encoding="utf-8")
            if not re.search(rf"(?m)^\s*#\[test\]\s*fn {re.escape(name)}\s*\(", source):
                raise ValueError(f"missing Rust #[test]: {path}#{name}")
            checked += 1
    if not links or not checked or "](COMPONENT-INTEGRATION.md)" not in QUICKSTART.read_text(encoding="utf-8"):
        raise ValueError("component source/test references or quickstart link missing")
    print(f"Component integration: {links} relative links and {checked} Rust test references verified.")


if __name__ == "__main__":
    try:
        main()
    except ValueError as exc:
        sys.exit(str(exc))
