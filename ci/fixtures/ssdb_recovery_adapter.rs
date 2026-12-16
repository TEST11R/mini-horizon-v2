//! Compile and test the recovery boundary against the pinned upstream SDK.
//! No session is dialed by this fixture and no credential or live data is used.

use libssdb::client::{
    Endpoint, Error, Operation, Outcome, Profile, ScalarRef, Session, encode_request,
};
use std::num::NonZeroU64;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ResultClass {
    CommitGeneration(NonZeroU64),
    Unknown,
}

fn classify(outcome: Result<Outcome, Error>) -> ResultClass {
    match outcome {
        Ok(Outcome::Committed(generation)) => NonZeroU64::new(generation)
            .map(ResultClass::CommitGeneration)
            .unwrap_or(ResultClass::Unknown),
        // Keep exactly the same request identity for any later receipt
        // reconciliation. Do not treat a protocol or I/O error as a retry grant.
        _ => ResultClass::Unknown,
    }
}

// This pin must come from the approved recovery assignment, not from
// an endpoint or from application-supplied request metadata.
#[derive(Clone, Copy, Eq, PartialEq)]
struct ExpectedScope<'a> {
    socket: &'a Path,
    peer_uid: u32,
    peer_gid: u32,
    building: [u8; 16],
    floor: [u8; 16],
    flat: [u8; 16],
    reception: [u8; 16],
    principal: [u8; 16],
    read_delegation: [u8; 16],
    write_delegation: [u8; 16],
    policy_epoch: u64,
    table: u64,
    profile: Profile,
}

impl<'a> ExpectedScope<'a> {
    fn presented(endpoint: &'a Endpoint) -> Self {
        Self {
            socket: &endpoint.socket,
            peer_uid: endpoint.uid,
            peer_gid: endpoint.gid,
            building: endpoint.building,
            floor: endpoint.floor,
            flat: endpoint.flat,
            reception: endpoint.reception,
            principal: endpoint.principal,
            read_delegation: endpoint.read_delegation,
            write_delegation: endpoint.write_delegation,
            policy_epoch: endpoint.policy_epoch,
            table: endpoint.table,
            profile: endpoint.profile,
        }
    }
}

#[derive(Clone, Copy)]
struct UpdateIntent<'a> {
    id: [u8; 16],
    expected_epoch: NonZeroU64,
    expected_scope: ExpectedScope<'a>,
    row: NonZeroU64,
    expected_row_version: NonZeroU64,
    values: &'a [ScalarRef<'a>],
}

enum Rejected {
    WrongEpoch,
    WrongScope,
    EmptyId,
    ReusedId,
}

impl<'a> UpdateIntent<'a> {
    fn operation(self, endpoint: &Endpoint) -> Result<Operation<'a>, Rejected> {
        if endpoint.epoch != self.expected_epoch.get() {
            return Err(Rejected::WrongEpoch);
        }
        if self.expected_scope != ExpectedScope::presented(endpoint) {
            return Err(Rejected::WrongScope);
        }
        if self.id == [0; 16] {
            return Err(Rejected::EmptyId);
        }
        Ok(Operation::Update {
            row: self.row.get(),
            version: self.expected_row_version.get(),
            values: self.values,
        })
    }

    // This wrapper is type-checked against the real client but never invoked
    // by the fixture. An adapter still needs trusted current enrollment and
    // separate authenticated effect/closure evidence.
    fn submit(self, session: &Session) -> Result<ResultClass, Rejected> {
        let operation = self.operation(session.endpoint())?;
        Ok(classify(session.submit(self.id, &operation)))
    }
}

/// Read from the same approved enrollment as the paired write, using a
/// distinct request. An arbitrary read, a commit generation, and a miss are
/// not positive evidence of a new row revision.
struct ReadIntent<'a> {
    write: UpdateIntent<'a>,
    request: [u8; 16],
    columns: &'a [u8],
}

impl<'a> ReadIntent<'a> {
    fn operation(&self, endpoint: &Endpoint) -> Result<Operation<'a>, Rejected> {
        self.write.operation(endpoint)?;
        if self.request == [0; 16] {
            return Err(Rejected::EmptyId);
        }
        if self.request == self.write.id {
            return Err(Rejected::ReusedId);
        }
        Ok(Operation::Read {
            row: self.write.row.get(),
            columns: self.columns,
        })
    }

    // Type-checked against libssdb only. Runtime integration must decode and
    // validate the authenticated projected fields before accepting the row.
    fn read_row(&self, session: &Session) -> Result<Option<NonZeroU64>, Rejected> {
        let operation = self.operation(session.endpoint())?;
        Ok(read_version(session.submit(self.request, &operation)))
    }
}

fn read_version(result: Result<Outcome, Error>) -> Option<NonZeroU64> {
    match result {
        Ok(Outcome::Data { version, .. }) => NonZeroU64::new(version),
        _ => None,
    }
}

fn endpoint() -> Endpoint {
    Endpoint {
        socket: "/tmp/ssdb-fixture-unused.sock".into(),
        uid: 1,
        gid: 1,
        key: "/tmp/ssdb-fixture-unused.key".into(),
        reception: [2; 16],
        principal: [3; 16],
        read_delegation: [4; 16],
        write_delegation: [14; 16],
        building: [5; 16],
        floor: [9; 16],
        flat: [6; 16],
        epoch: 2,
        policy_epoch: 1,
        table: 1,
        request_bytes: 256,
        output_bytes: 128,
        records: 1,
        profile: Profile::Private,
        tables: Vec::new(),
    }
}

#[test]
fn stale_restore_epoch_is_refused_before_request_encoding() {
    let endpoint = endpoint();
    let values = [ScalarRef::Integer(1)];
    let mut intent = UpdateIntent {
        id: [1; 16],
        expected_epoch: NonZeroU64::MIN,
        expected_scope: ExpectedScope::presented(&endpoint),
        row: NonZeroU64::new(4).unwrap(),
        expected_row_version: NonZeroU64::new(5).unwrap(),
        values: &values,
    };
    assert!(matches!(
        intent.operation(&endpoint),
        Err(Rejected::WrongEpoch)
    ));
    intent.expected_epoch = NonZeroU64::new(endpoint.epoch).unwrap();
    let first = intent.operation(&endpoint).ok().unwrap();
    let frame = encode_request(&endpoint, intent.id, &first).unwrap();
    assert_eq!(&frame[..6], b"NSOE\x01\x03");
    let mut changed = intent;
    changed.expected_row_version = NonZeroU64::new(6).unwrap();
    let next = changed.operation(&endpoint).ok().unwrap();
    assert_ne!(frame, encode_request(&endpoint, intent.id, &next).unwrap());
    changed.id = [0; 16];
    assert!(matches!(
        changed.operation(&endpoint),
        Err(Rejected::EmptyId)
    ));
}

#[test]
fn real_client_outcomes_do_not_turn_ambiguity_into_a_retry_or_row_version() {
    let _compile_contract = UpdateIntent::submit;
    assert_eq!(classify(Err(Error::Protocol)), ResultClass::Unknown);
    assert_eq!(
        classify(Err(Error::Exchange(std::io::ErrorKind::TimedOut.into()))),
        ResultClass::Unknown
    );
    assert_eq!(classify(Ok(Outcome::Committed(0))), ResultClass::Unknown);
    assert_eq!(
        classify(Ok(Outcome::Committed(17))),
        ResultClass::CommitGeneration(NonZeroU64::new(17).unwrap())
    );
}

#[test]
fn matching_restore_epoch_cannot_use_another_enrollment_or_policy() {
    let expected = endpoint();
    let values = [ScalarRef::Integer(1)];
    let intent = UpdateIntent {
        id: [1; 16],
        expected_epoch: NonZeroU64::new(expected.epoch).unwrap(),
        expected_scope: ExpectedScope::presented(&expected),
        row: NonZeroU64::MIN,
        expected_row_version: NonZeroU64::MIN,
        values: &values,
    };
    assert!(intent.operation(&expected).is_ok());
    let mut wrong_flat = expected.clone();
    wrong_flat.flat = [99; 16];
    let mut wrong_principal = expected.clone();
    wrong_principal.principal = [98; 16];
    let mut old_policy = expected.clone();
    old_policy.policy_epoch += 1;
    let mut wrong_delegation = expected.clone();
    wrong_delegation.write_delegation = [67; 16];
    let mut wrong_table = expected.clone();
    wrong_table.table += 1;
    for other in [
        wrong_flat,
        wrong_principal,
        old_policy,
        wrong_delegation,
        wrong_table,
    ] {
        assert!(matches!(
            intent.operation(&other),
            Err(Rejected::WrongScope)
        ));
    }
}

#[test]
fn fresh_row_read_is_pinned_to_the_same_enrollment_profile_and_distinct_request() {
    let expected = endpoint();
    let values = [ScalarRef::Integer(2)];
    let write = UpdateIntent {
        id: [5; 16],
        expected_epoch: NonZeroU64::new(expected.epoch).unwrap(),
        expected_scope: ExpectedScope::presented(&expected),
        row: NonZeroU64::new(4).unwrap(),
        expected_row_version: NonZeroU64::new(6).unwrap(),
        values: &values,
    };
    let mut read = ReadIntent {
        write,
        request: [6; 16],
        columns: &[0, 1],
    };
    let _compile_contract = ReadIntent::read_row;
    let frame = encode_request(
        &expected,
        read.request,
        &read.operation(&expected).ok().unwrap(),
    )
    .unwrap();
    assert_eq!(&frame[..6], b"NSOE");

    let mut wrong_reader = expected.clone();
    wrong_reader.read_delegation[0] ^= 1;
    let mut alternate_socket = expected.clone();
    alternate_socket.socket = "/tmp/ssdb-fixture-other.sock".into();
    let mut wrong_uid = expected.clone();
    wrong_uid.uid += 1;
    let mut wrong_gid = expected.clone();
    wrong_gid.gid += 1;
    let mut wrong_profile = expected.clone();
    wrong_profile.profile = Profile::Public;
    for endpoint in [
        &wrong_reader,
        &wrong_profile,
        &alternate_socket,
        &wrong_uid,
        &wrong_gid,
    ] {
        assert!(matches!(
            write.operation(endpoint),
            Err(Rejected::WrongScope)
        ));
        assert!(matches!(
            read.operation(endpoint),
            Err(Rejected::WrongScope)
        ));
    }

    wrong_profile.profile = Profile::Private;
    read.request = write.id;
    assert!(matches!(
        read.operation(&wrong_profile),
        Err(Rejected::ReusedId)
    ));
    read.request = [0; 16];
    assert!(matches!(
        read.operation(&wrong_profile),
        Err(Rejected::EmptyId)
    ));
}

#[test]
fn only_a_versioned_row_response_supplies_the_read_side_of_confirmation() {
    for result in [
        Ok(Outcome::Committed(17)),
        Ok(Outcome::Missing),
        Err(Error::Protocol),
        Ok(Outcome::Data {
            version: 0,
            bytes: vec![1].into(),
        }),
    ] {
        assert_eq!(read_version(result), None);
    }
    assert_eq!(
        read_version(Ok(Outcome::Data {
            version: 5,
            bytes: vec![1].into()
        })),
        NonZeroU64::new(5)
    );
}
