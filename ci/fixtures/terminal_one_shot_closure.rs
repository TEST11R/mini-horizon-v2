#![allow(dead_code)] // The pinned support files are reused, not rewritten around the fixture.

use arcum_domain::{
    execution_authority::{operation_digest, Actor, Binding, Capability, Lease},
    read_wire::{receive_reply, send_reply, Receipt, ResultState, SignedReply},
    typed_read::{ReadDispatch, ReadRequest},
};
use ed25519_dalek::{Signer, SigningKey};
use std::{
    fs,
    io::{Read, Write},
    num::NonZeroU64,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[path = "one_shot_support/contracts.rs"]
mod contracts;
#[path = "one_shot_support/owner.rs"]
mod owner;
#[path = "one_shot_support/recovery.rs"]
mod recovery;

use owner::{LocalWorkerClosure, TerminalObserver};
use recovery::{
    reconcile_dispatch, CommittedReceipt, DispatchIdentity, IndependentClosure, ReceiptDecision,
    TaskKey,
};

fn time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn fixture_key() -> SigningKey {
    SigningKey::from_bytes(&[76; 32])
}

fn dispatch(seed: u128) -> ReadDispatch {
    let id = |n| Uuid::from_u128(seed + n);
    let operation = ReadRequest::FileRead {
        path: "fixture.txt".into(),
        offset: 0,
        length: 4,
        expected_identity: None,
    };
    let now = time();
    ReadDispatch {
        lease: Lease {
            binding: Binding {
                ship: id(1),
                actor_kind: Actor::Member,
                actor: id(2),
                membership_or_delegation: id(3),
                authority_revision: 1,
                grant: id(4),
                grant_revision: 1,
                policy_revision: 1,
                resource: id(5),
                resource_revision: 1,
                connector: id(6),
                connector_generation: 1,
                issuer: id(7),
                issuer_generation: 1,
                tool: id(8),
                tool_version: 1,
                adapter: id(9),
                adapter_version: 1,
                capability: Capability::FilesRead,
                operation_digest: operation_digest(&operation.canonical_bytes().unwrap()),
                job: id(10),
            },
            nonce: id(11),
            issued_at: now,
            expires_at: now + 28,
        },
        operation,
        request: id(12),
        job_revision: 2,
        claimed_at: now,
    }
}

// A dedicated, disposable helper. It reads only an inert file in its test
// directory, writes a signed reply, then waits for a private parent gate.
#[test]
#[ignore = "must be invoked by the dedicated one-shot lab parent"]
fn terminal_one_shot_worker_child() {
    let root = PathBuf::from(std::env::var_os("MH_ONE_SHOT_CHILD").unwrap());
    let d: ReadDispatch =
        serde_json::from_slice(&fs::read(root.join("dispatch.json")).unwrap()).unwrap();
    let output = fs::read(root.join("fixture.txt")).unwrap();
    assert_eq!(output, b"safe");
    let receipt = Receipt::new(&d, ResultState::Succeeded, &output, time()).unwrap();
    let signer = fixture_key();
    let reply = SignedReply {
        output,
        receipt_signature: signer.sign(&receipt.signing_bytes()).to_bytes().to_vec(),
        outcome_signature: signer
            .sign(&receipt.outcome_signing_bytes())
            .to_bytes()
            .to_vec(),
        receipt,
    };
    let mut bytes = Vec::new();
    send_reply(&mut bytes, &reply).unwrap();
    fs::write(root.join("pending"), bytes).unwrap();
    fs::rename(root.join("pending"), root.join("reply")).unwrap();
    let mut proceed = [0u8];
    std::io::stdin().read_exact(&mut proceed).unwrap();
    assert_eq!(proceed, [1]);
}

fn spawn(root: &Path, d: &ReadDispatch) -> (Child, ChildStdin, SignedReply) {
    fs::create_dir(root).unwrap();
    fs::write(root.join("fixture.txt"), b"safe").unwrap();
    fs::write(root.join("dispatch.json"), serde_json::to_vec(d).unwrap()).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "terminal_one_shot_worker_child"])
        .env("MH_ONE_SHOT_CHILD", root)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let gate = child.stdin.take().unwrap();
    let deadline = Instant::now() + Duration::from_secs(9);
    let data = loop {
        match fs::read(root.join("reply")) {
            Ok(bytes) => break bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                assert!(
                    Instant::now() < deadline,
                    "dedicated child never returned lab reply"
                );
                assert!(
                    child.try_wait().unwrap().is_none(),
                    "dedicated child exited early"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(other) => panic!("{other}"),
        }
    };
    let mut reader = data.as_slice();
    let reply = receive_reply(&mut reader).unwrap();
    reply
        .verify(d, &fixture_key().verifying_key().to_bytes(), time())
        .unwrap();
    assert_eq!(reply.output, b"safe");
    (child, gate, reply)
}

fn scoped_identity(d: &ReadDispatch, task: u64) -> DispatchIdentity {
    DispatchIdentity {
        scope: TaskKey {
            tenant: contracts::TenantId::new("fixture.tenant").unwrap(),
            client: contracts::ClientId::new("fixture.terminal").unwrap(),
            task: NonZeroU64::new(task).unwrap(),
        },
        attempt: NonZeroU64::MIN,
        dispatch_digest: operation_digest(&d.signing_bytes().unwrap()),
    }
}

#[test]
fn only_independent_exact_child_exit_allows_terminal_consideration() {
    let root = PathBuf::from(std::env::var_os("MH_ONE_SHOT_ROOT").unwrap());
    let epoch = NonZeroU64::MIN;
    let d = dispatch(100);
    let (mut child, mut gate, reply) = spawn(&root.join("held"), &d);
    assert!(child.try_wait().unwrap().is_none());
    let scoped = scoped_identity(&d, 1);
    // This is a lab commitment to test the independent closure requirement,
    // not an assertion that the Terminal worker wrote or enrolled in SSDB.
    let receipt = CommittedReceipt {
        dispatch: scoped.clone(),
        row_revision: NonZeroU64::new(7).unwrap(),
        epoch,
    };
    let mut observer = LocalWorkerClosure::new(child, &d, Duration::from_millis(30)).unwrap();
    assert!(!observer.independently_closed(&d, &reply));
    assert_eq!(
        reconcile_dispatch(&scoped, epoch, Some(&receipt), None),
        Ok(ReceiptDecision::AwaitIndependentClosure),
    );
    gate.write_all(&[1]).unwrap();
    drop(gate);
    // The position has already failed closed. This verdict cannot be
    // turned into a late retry/success by another observe call.
    assert!(!observer.independently_closed(&d, &reply));
    assert!(observer.into_child().wait().unwrap().success());

    let good = dispatch(200);
    let (child, mut gate, reply) = spawn(&root.join("successful"), &good);
    let mut observer = LocalWorkerClosure::new(child, &good, Duration::from_secs(4)).unwrap();
    let mut wrong = good.clone();
    wrong.request = Uuid::from_u128(999);
    assert!(!observer.independently_closed(&wrong, &reply));
    gate.write_all(&[1]).unwrap();
    drop(gate);
    assert!(observer.independently_closed(&good, &reply));
    let exact = scoped_identity(&good, 2);
    let receipt = CommittedReceipt {
        dispatch: exact.clone(),
        ..receipt
    };
    let closure = IndependentClosure {
        dispatch: exact.clone(),
    };
    assert_eq!(
        reconcile_dispatch(&exact, epoch, Some(&receipt), Some(&closure)),
        Ok(ReceiptDecision::TerminalMetadataOnly {
            epoch,
            expected_revision: receipt.row_revision,
        }),
    );
    assert!(!observer.independently_closed(&good, &reply));
    assert!(observer.into_child().wait().unwrap().success());
}
