use mini_horizon_v2::native_host::{HostCapacity, NativeHost, ReservationError};
use std::num::NonZeroUsize;
use std::time::{Duration, Instant};

fn limit(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

fn host(cpu: Option<usize>, cap: usize) -> NativeHost {
    NativeHost::new(
        HostCapacity {
            parallelism: cpu.map(limit),
            memory_bytes: None,
            storage_bytes: None,
        },
        limit(cap),
    )
}

#[test]
fn live_cpu_detection_matches_the_platform_query() {
    assert_eq!(
        HostCapacity::detect().parallelism,
        std::thread::available_parallelism().ok()
    );
}

#[test]
fn unknown_capacity_and_saturation_do_not_issue_reservations() {
    let start = Instant::now();
    let end = start + Duration::from_secs(1);
    assert!(matches!(
        host(None, 1).reserve(limit(1), end, start),
        Err(ReservationError::UnknownCapacity)
    ));
    let mut h = host(Some(4), 1);
    let active = h.reserve(limit(1), end, start).unwrap();
    assert!(matches!(
        h.reserve(limit(1), end, start),
        Err(ReservationError::Saturated)
    ));
    h.complete(&active, start).unwrap();
    assert!(h.reserve(limit(1), end, start).is_ok());
}

#[test]
fn cancelled_expired_and_foreign_reservations_cannot_close_new_work() {
    let start = Instant::now();
    let end = start + Duration::from_secs(1);
    let mut h = host(Some(1), 1);
    let mut second = host(Some(1), 1);
    let old = h.reserve(limit(1), end, start).unwrap();
    let foreign = second.reserve(limit(1), end, start).unwrap();
    assert_eq!(
        h.complete(&foreign, start),
        Err(ReservationError::StaleAttempt)
    );
    h.cancel(&old).unwrap();
    let new = h.reserve(limit(1), end, start).unwrap();
    assert_eq!(h.complete(&old, start), Err(ReservationError::StaleAttempt));
    assert_eq!(h.complete(&new, end), Err(ReservationError::Deadline));
    assert!(matches!(
        h.reserve(limit(1), end, end),
        Err(ReservationError::Deadline)
    ));
    let fresh = h
        .reserve(limit(1), end + Duration::from_secs(1), end)
        .unwrap();
    assert_eq!(h.complete(&new, end), Err(ReservationError::StaleAttempt));
    assert_eq!(h.complete(&fresh, end), Ok(()));
}

#[test]
fn memory_and_storage_budgets_deny_unknown_or_saturated_without_partial_reservations() {
    use mini_horizon_v2::native_host::ResourceRequest;
    let now = Instant::now();
    let deadline = now + Duration::from_secs(1);
    let request = |memory_bytes, storage_bytes| ResourceRequest {
        cpu: limit(1),
        memory_bytes,
        storage_bytes,
    };
    let mut h = host(Some(2), 2);
    assert!(matches!(
        h.reserve_resources(request(1, 0), deadline, now),
        Err(ReservationError::UnknownCapacity)
    ));
    assert!(matches!(
        h.reserve_resources(request(0, 1), deadline, now),
        Err(ReservationError::UnknownCapacity)
    ));

    let mut h = NativeHost::new(
        HostCapacity {
            parallelism: Some(limit(2)),
            memory_bytes: Some(8),
            storage_bytes: Some(10),
        },
        limit(2),
    );
    let active = h.reserve_resources(request(4, 5), deadline, now).unwrap();
    assert!(matches!(
        h.reserve_resources(request(4, 6), deadline, now),
        Err(ReservationError::Saturated)
    ));
    assert!(matches!(
        h.reserve_resources(request(u64::MAX, 0), deadline, now),
        Err(ReservationError::Saturated)
    ));
    let second = h.reserve_resources(request(4, 5), deadline, now).unwrap();
    h.cancel(&active).unwrap();
    assert_eq!(
        h.complete(&second, deadline),
        Err(ReservationError::Deadline)
    );
    assert!(h.reserve_resources(request(8, 10), deadline, now).is_ok());
}
