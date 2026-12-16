//! Opt-in canonical client/service probe. Builds against the pinned upstream
//! workspace and uses isolated temporary state, never a production service.
use libssdb::client::{Outcome, Profile, Scalar, ScalarRef, Session, decode_scalars};
use ssdb_reception::deploy;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct Shutdown<'a>(&'a AtomicBool);
impl Drop for Shutdown<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn await_socket(socket: &Path, exit: &Receiver<String>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        if let Ok(reason) = exit.try_recv() {
            panic!("private fixture exited before opening its socket: {reason}");
        }
        assert!(
            Instant::now() < deadline,
            "private fixture socket did not open"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn enrolled_client_updates_only_its_own_disposable_scope() {
    let root = TempDir::new().unwrap();
    let deployment = root.path().join("db");
    deploy::init(&deployment).unwrap();
    deploy::upgrade(&deployment).unwrap();
    let a = deploy::enroll(&deployment, "fixturea", Profile::Private).unwrap();
    let b = deploy::enroll(&deployment, "fixtureb", Profile::Private).unwrap();

    let shutdown = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let stop = Shutdown(&shutdown);
        let (sender, exit) = sync_channel(1);
        let reference = &deployment;
        let flag = &shutdown;
        let server = scope.spawn(move || {
            let outcome = deploy::serve(reference, flag);
            let reason = outcome
                .as_ref()
                .err()
                .map_or_else(|| "stopped".to_owned(), ToString::to_string);
            let _ = sender.send(reason);
            outcome
        });
        await_socket(&deployment.join("apps/fixturea/nsoe.sock"), &exit);
        await_socket(&deployment.join("apps/fixtureb/nsoe.sock"), &exit);

        let a = Session::open(&a).unwrap();
        let b = Session::open(&b).unwrap();
        a.insert([1; 16], 7, &[ScalarRef::Text("old"), ScalarRef::Integer(1)])
            .unwrap();
        let Outcome::Data { version, bytes } = a.read([2; 16], 7, &[0, 1]).unwrap() else {
            panic!("enrolled fixture row was missing")
        };
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![Scalar::Text("old".into()), Scalar::Integer(1)]
        );
        assert!(matches!(
            b.read([3; 16], 7, &[0]).unwrap(),
            Outcome::Missing
        ));

        a.update(
            [4; 16],
            7,
            version,
            &[ScalarRef::Text("new"), ScalarRef::Integer(2)],
        )
        .unwrap();
        assert!(
            a.update(
                [5; 16],
                7,
                version,
                &[ScalarRef::Text("stale"), ScalarRef::Integer(3)]
            )
            .is_err()
        );
        let Outcome::Data { bytes, .. } = a.read([6; 16], 7, &[0, 1]).unwrap() else {
            panic!("updated fixture row was missing")
        };
        assert_eq!(
            decode_scalars(&bytes).unwrap(),
            vec![Scalar::Text("new".into()), Scalar::Integer(2)]
        );
        assert!(matches!(
            b.read([7; 16], 7, &[0]).unwrap(),
            Outcome::Missing
        ));

        drop(stop);
        server.join().unwrap().unwrap();
    });
    let backup = root.path().join("fixturea.bak");
    deploy::backup(&deployment, "fixturea", &backup).unwrap();
    let restored = deploy::restore(&deployment, "fixturea", &backup, "fixturecopy").unwrap();
    assert!(restored.join("epoch").is_file());
    // Qualification covers service CRUD and scoped receipt/CAS, then a
    // separate restore operation, not enrollment or sign-in after restore.
}
