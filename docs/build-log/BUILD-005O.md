# Build 5O — require explicit authority before handing off a provider image

Baseline: `137b9987f7914fbb468955d405126af58442e2cf`.

The trusted local embedding now has a provider launch check scoped to
the tenant, native host, exact quarantine installation and verified
manifest. It checks authority and current package trust before and after
sealing the bytes. A changed revision or refusal prevents delivery to
the trusted backend. A successful check delivers the sealed descriptor
and accepted authority revision to the synchronous backend callback.
The native host identifier is a logical identifier supplied by the
trusted embedding. There is no configured production authority or
runtime backend in this increment.

The combined Bubblewrap example uses an explicit lab-only authority.
It verifies that missing authority, the wrong host, a changed revision
and a distinct restaged installation cannot reach the backend. The
approved fixture still passes the strict isolation and supervised health
exchange. The application operation grant interface is unchanged.

Executed locally with Rust 1.85.0 and Bubblewrap 0.12.0:
`sh ci/check.sh` passed format, Clippy, 51 tests and the locked release.
Both standalone probes, the combined supervised probe and two-path
release reproducibility passed. The prior srv22075 isolation result
remains open.
