"""Extract only the exact Terminal one-shot closure helper for an inert lab."""
import hashlib
from pathlib import Path
import sys

source, destination = map(Path, sys.argv[1:])
if not source.is_file() or source.is_symlink():
    raise SystemExit("expected regular pinned Terminal native delivery source")
raw = source.read_bytes()
oid = hashlib.sha1(b"blob " + str(len(raw)).encode() + b"\0" + raw).hexdigest()
if oid != "a2cc60acbc167c0f4165622c4ca754bbc5376642":
    raise SystemExit("Terminal native delivery source does not match the approved pin")
s = raw.decode("utf-8")


def exact(start, end):
    if s.count(start) != 1 or s.count(end) != 1:
        raise SystemExit("unexpected pinned source layout")
    cursor = s.index(start)
    return s[cursor:s.index(end, cursor)]


headers = """use arcum_domain::{read_wire::SignedReply, typed_read::ReadDispatch};
use std::time::{SystemTime, UNIX_EPOCH};
// Only the error cases used by the copied one-shot helper are needed here.
#[derive(Debug)]
pub enum DeliveryError { Clock, Unconfirmed }
"""
parts = [
    exact("pub trait TerminalObserver", "#[derive(Debug)]\npub enum DeliveryError"),
    exact("fn now() -> Result<u64, DeliveryError>", "fn deliver("),
    exact("/// Local lab observer for a dedicated", "#[cfg(all(unix, test))]\nmod closure_tests"),
]
destination.write_text(headers + "\n".join(parts), encoding="utf-8")
