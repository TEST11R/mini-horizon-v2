# Build 0 follow-up: exact source checkout check before cutover

Parent: `05281fb41741b65d831a72abfb34eec2f5a3ec8f`.

Run the verifier from an already trusted copy of the tool, before building
from a new disposable checkout:

```sh
python3 /path/to/trusted/ci/verify-source-checkout.py /path/to/new-checkout EXPECTED_FULL_COMMIT_SHA
```

It verifies the exact root and commit, reads the Git tree and hashes the
actual on-disk files, without trusting Git status flags. It refuses extra
files, modified files or modes, missing content, and symlinks; populate a
new checkout instead of trying to clean a live one. Run the build with a
separate target directory. This is a read-only source verification gate,
not host authentication, transfer, enrollment or deployment.

`python3 ci/test-verify-source-checkout.py -v`: four local tests passed on
disposable Git checkouts. They cover a clean checkout, wrong root or SHA,
a change hidden by Git's assume-unchanged flag, changed file mode, ignored
build data, missing files, and symlink substitution. srv22075 was not
available through the registered Fleet connection in this session.
