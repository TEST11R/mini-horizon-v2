import hashlib
from pathlib import Path
import sys

source, destination = map(Path, sys.argv[1:])
if not source.is_file() or source.is_symlink():
    raise SystemExit("expected regular pinned Terminal connector source")
raw = source.read_bytes()
oid = hashlib.sha1(b"blob " + str(len(raw)).encode() + b"\0" + raw).hexdigest()
if oid != "f7ff2808661823dd6c007168350be0389fac1d26":
    raise SystemExit("Terminal connector source does not match the approved pin")
s = raw.decode("utf-8")


def exact(start, end):
    if s.count(start) != 1 or s.count(end) != 1:
        raise SystemExit("unexpected pinned source layout")
    cursor = s.index(start)
    return s[cursor:s.index(end, cursor)]


headers = """use arcum_domain::{execution_authority::operation_digest, typed_read::ReadDispatch};
use std::{
    ffi::CString,
    fs::{File, Metadata, OpenOptions},
    io::Write,
    os::{fd::{AsRawFd, FromRawFd}, unix::fs::{FileExt, MetadataExt, OpenOptionsExt}},
    path::Path,
};
"""
parts = [
    exact("#[derive(Debug)]\npub enum ReadError", "/// These fields come"),
    exact("pub(crate) fn root_dir", "/// Never re-execute a nonce"),
    exact("pub(crate) fn claim_nonce", "// Linux openat2 rejects"),
    exact("#[repr(C)]\nstruct OpenHow", "/// Names only, without following entries"),
    exact("fn file_identity(", "/// Create-only publication"),
]
wrappers = """
pub(crate) fn persist_claim(root: &Path, request: &ReadDispatch) -> Result<(), ReadError> {
    claim_nonce(&root_dir(root, true)?, request)
}

pub(crate) fn observe(root: &Path) -> Result<Vec<u8>, ReadError> {
    file_stat(&root_dir(root, true)?, "fixture-only.txt")
}

pub(crate) fn read_exact(root: &Path, identity: &[u8; 32]) -> Result<Vec<u8>, ReadError> {
    bounded_file(&root_dir(root, true)?, "fixture-only.txt", 4096, 4, Some(identity))
}
"""
destination.write_text(headers + "\n".join(parts) + wrappers, encoding="utf-8")
