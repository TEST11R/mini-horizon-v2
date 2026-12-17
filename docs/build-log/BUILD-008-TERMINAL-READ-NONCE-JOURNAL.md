# Build 8: exact connector nonce claim stays durable across reopening

The optional disposable file runner extracts the existing nonce helper
from the same verified Terminal connector source
`f7ff2808661823dd6c007168350be0389fac1d26`, product revision
`92ffdabcaead4c0172edfb9be6ee4271f1671717`. It persists the verified
lab dispatch digest in a private temporary directory. Reopening that
directory rejects the same nonce for both the original request and a
distinct fixture request, and leaves the exact first digest intact.

This does not run the entire connector or test a crash, result delivery,
a live authority credential, a committed outcome, or independent closure.
The file is an actual temporary fixture, never a real Terminal file.
Both the optional and default runner modes use locked offline Rust 1.89.0
on srv22075 with Git disabled. Evidence:
`.build-tools/ci-dot-terminal-durable-read-nonce/{output,exit}`.
