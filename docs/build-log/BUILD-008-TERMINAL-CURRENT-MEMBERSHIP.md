# Build 8: current Terminal authority before V2 custody

With the exact Terminal domain pin `92ffdabcaead4c0172edfb9be6ee4271f1671717`,
the same in-memory signed exact and preview cases now use Terminal's actual
`common_authority::prepare_authority` before signing and again before
accepting a reply. The fixture has two Pilots and one Master. Selecting a
member never grants access by itself. The expected result is accepted only
for the member whose exact resource grant, revisions, issuer, and connector
still match. Tests cover a different member, withdrawn membership, explicit
grant revocation, mismatched connection generation, and a signed old reply
after a valid generation change. No storage-service, deployment, file
opening, or credential material is involved; all records are local fixtures.

Test command: `sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL`
on srv22075 with locked offline Rust 1.89.0 and Git disabled. Exit/evidence:
`.build-tools/ci-dot-terminal-current-membership/{output,exit}`.
