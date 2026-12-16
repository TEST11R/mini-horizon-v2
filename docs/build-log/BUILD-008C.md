# Build 8C — verify Terminal resource isolation against the pinned client

Runtime boundary: Build 3E, `c216d040de2f84d940de907b0e474ff31d8edc10`.
Pinned Terminal infra: `a7563bd182940c294979f164f079b25e31c9add6`.

Against the actual pinned Terminal infrastructure crate, an in-process lab
authority explicitly maps the exact Ship, resource, device and generation
to a resource-specific V2 grant. A different Ship, resource, device or
generation is denied. App-wide binding is refused and a rotated current
generation invalidates the old handle. The production Terminal selector
still returns Mini Horizon unqualified; this lab does not mint canonical
enrollment or authorize a live operation.

The fixture was authored on srv22075; its initial VPS compile exceeded the
time limit. With both updated source files verified to match the VPS Git
blob hashes, the separate disposable offline Rust 1.89.0 check passed both
`terminal_contract_` tests from the exact source export with Git disabled.
This is contract verification, not a Terminal service deployment or pilot.
