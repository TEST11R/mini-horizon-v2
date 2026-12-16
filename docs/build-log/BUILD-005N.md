# Build 5N — seal verified provider bytes before isolation

Baseline: `8abda65b6069f6a4e7a0c9514f68e55542ec2e00`.

On Linux, verified package bytes can be copied into a close-on-exec memfd
with write, grow, shrink and seal changes blocked. The descriptor uses
`MFD_NOEXEC_SEAL`, which requires Linux 6.3 or later. Failed kernel calls
return errors. A verified descriptor carries executable custody evidence
for the isolation backend. Launch authority still requires a separate check.

The combined lab now reverifies the quarantine stage and hands Bubblewrap
the sealed descriptor through stdin. Bubblewrap consumes it to build the
single read-only executable mount under the existing sandbox policy. The
fixture checks that it inherits neither the source descriptor nor the
Bubblewrap launch metadata descriptor. The parent checks that the verified
bytes round-trip unchanged and that writes, truncation, growth and setting
execute permission are rejected.

The lab keeps the existing kernel-authenticated health exchange and stale
stage closure checks. The host-side path for the prior executable copy
has been removed from this lab.

Executed locally on disposable Linux with Rust 1.85.0 and Bubblewrap 0.12.0:
`sh ci/check.sh` (format, Clippy, 51 tests and locked release), both
standalone probes, the combined supervised probe, and byte-identical
release comparison across two source paths.
