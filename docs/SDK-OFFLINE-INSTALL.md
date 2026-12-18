# Offline V2 SDK installation and Terminal staging

For integrating an app after SDK verification, see the [client app developer quickstart](CLIENT-APP-QUICKSTART.md). This is separate from Terminal end-user enrollment.

The source SDK contains the Rust library, Cargo manifest, lockfile and toolchain pin. The installer needs Python 3.11+ and OpenSSL 3 with Ed25519. Compilation requires a populated offline Cargo cache. Use a trusted checkout and dedicated real directories under exclusive operator control. Keep public verification keys and approved version and digest pins separate from artifact delivery. Use a new prefix for every install. An interrupted install may leave an empty prefix. Inspect it and choose a fresh one.

## Prepare and check the SDK

Run the packer against reviewed source. Submit the exact output to the approved signing process for a detached raw Ed25519 signature. Independently verify the printed SHA-256 against the approved digest before use. This procedure does not establish publisher identity or make a production signing decision.

On Linux with non-executable memfd sealing and procfs, check the signed SDK without staging it:

```sh
python3 tools/sdk_bundle.py preflight "$BUNDLE" --target source-sdk \
  --public-key "$SDK_PUBLIC_KEY" --signature "$SIGNATURE" \
  --version "$VERSION" --sha256 "$SDK_SHA256"
```

The JSON scope is `verified-v2-source-sdk-only`: the signature matched the
supplied key on the exact, version-pinned archive. The archive does not attest
a source revision or publisher identity. Obtain the approved source revision,
digest and key from an independent custody record. `--target host-service`
always refuses: there is no supported standalone V2 host service package.
Neither Terminal's installer nor a provider package or V1 archive substitutes
for it. Preflight writes no SDK stage, runs no bundled code, and starts no service.
Read-only preflight requires the trusted system OpenSSL 3 at
`/usr/bin/openssl`. It uses the system OpenSSL configuration, not inherited
PATH, crypto provider or loader settings, and refuses if that fixed verifier
is unavailable or fails. This prerequisite does not change install or verify.

To prepare a new SDK archive and stage it after it has been independently signed:

```sh
python3 tools/sdk_bundle.py pack . "$BUNDLE"
python3 tools/sdk_bundle.py install "$BUNDLE" "$PREFIX" \
  --public-key "$SDK_PUBLIC_KEY" --signature "$SIGNATURE" \
  --version "$VERSION" --sha256 "$SDK_SHA256"
python3 tools/sdk_bundle.py verify "$BUNDLE" "$PREFIX" \
  --public-key "$SDK_PUBLIC_KEY" --signature "$SIGNATURE" \
  --version "$VERSION" --sha256 "$SDK_SHA256"
cargo +1.85.0 build --manifest-path "$PREFIX/sdk/Cargo.toml" \
  --target-dir "$BUILD_DIR" --locked --offline --release --lib
```

Keep build outputs outside the verified tree. Verification rejects extra entries, changed or missing files and linked files. It is a point-in-time check. It provides no runtime isolation or protection against concurrent writers.

## Check both inactive artifacts

Use Terminal's own signed lab packer and installer to stage its binaries in a fresh prefix. Choose the pinned verifier for the package format:

- **Format 2, six binaries:** the default Terminal verifier is `a7563bd182940c294979f164f079b25e31c9add6`.
- **Format 3, seven binaries including `arcum-enroll`:** use modules matching `457ba228b1eb48098a5f30a03fbebd0cba31ecdb` and add `--terminal-verifier-revision 457ba228b1eb48098a5f30a03fbebd0cba31ecdb` to the verify or restore command. The default verifier does not accept format 3.

The verifier revision selects an already-pinned module pair. It is not the bundle's release source revision. Supply that source revision and the SHA-256 of the exact signed Terminal manifest from independent custody; the manifest digest is distinct from the SDK archive digest and the V2 application manifest fingerprint. A different verifier requires a reviewed pin update.

```sh
python3 tools/verify_offline_pair.py --installers "$TERMINAL_SOURCE/installers" \
  --sdk-bundle "$BUNDLE" --sdk-prefix "$PREFIX" --sdk-signature "$SIGNATURE" \
  --sdk-public-key "$SDK_PUBLIC_KEY" --sdk-version "$VERSION" --sdk-sha256 "$SDK_SHA256" \
  --terminal-bundle "$TERMINAL_BUNDLE" --terminal-prefix "$TERMINAL_PREFIX" \
  --terminal-public-key "$TERMINAL_PUBLIC_KEY" --terminal-version "$TERMINAL_VERSION" \
  --terminal-revision "$TERMINAL_SOURCE_SHA" --terminal-manifest-sha256 "$MANIFEST_SHA256"
```

Success emits one JSON inventory record. It does not attest binary provenance, compatibility, installed OAuth registration, Ship access, backend selection, execution or closure. No service starts. An active Terminal installation is outside this check.

## Development checks

- `sh ci/check-sdk-install.sh` uses disposable signing keys and compiles the installed library. An optional pinned Terminal source path adds both signed-read modes and a final installed-tree verification.
- For the six-file fixture, run `sh ci/check-offline-pair.sh "$TERMINAL_SOURCE/installers"` with the default pinned modules.
- For the enrollment-inclusive fixture, run `sh ci/check-offline-pair.sh "$TERMINAL_SOURCE/installers" 457ba228b1eb48098a5f30a03fbebd0cba31ecdb 3` with matching pinned modules. It checks the exact seven-member inventory and the recovered `arcum-enroll` bytes, and refuses recovery if that member is missing.
- Both fixtures use synthetic Terminal bytes and an SDK in a disposable workspace with ephemeral test keys. Neither fixture executes a staged binary, signs a release, enrolls a device, or verifies live data recovery.

## Rehearse recovery of the release artifacts

In an isolated recovery workspace, copy in the SDK bundle and detached signature and
the whole signed Terminal bundle from backup custody. Supply the verification
keys, expected versions, revisions and digests from a separate trusted record.
Neither original installation is needed. Use the same verification command
above, but replace **both** prefix flags with `--restore-prefix "$FRESH_PREFIX"`.
The destination's existing parent must be a trusted real directory with no
unrelated writers. Keep the artifact input directories separate from the
destination. Both stages are verified and published together under
`$FRESH_PREFIX/v2` and `$FRESH_PREFIX/terminal`; a refusal never replaces an
existing prefix. After an uncertain publication, verify the two existing stages
before trying again.

The JSON scope is `cold-recovery-of-inactive-artifacts-only`. This proves that the
provided copies can recreate the two inactive artifacts without the original
installation or signing keys. It does not prove that the copies were stored
off-host, that the products can reconnect, or that SSDB data or authority can
be recovered. It does not start services, restore data, authorize cutover, or
change SSDB's generation check. Qualify those separately in the isolated pilot.
