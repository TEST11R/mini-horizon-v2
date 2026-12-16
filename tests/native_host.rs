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

#[test]
fn aggregate_usage_matches_committed_reservations_only() {
    use mini_horizon_v2::native_host::{HostUsage, ResourceRequest};
    let now = Instant::now();
    let end = now + Duration::from_secs(1);
    let mut h = NativeHost::new(
        HostCapacity {
            parallelism: Some(limit(8)),
            memory_bytes: Some(16),
            storage_bytes: Some(24),
        },
        limit(2),
    );
    let idle = HostUsage {
        cpu_limit: Some(limit(2)),
        cpu_reserved: 0,
        memory_limit_bytes: Some(16),
        memory_reserved_bytes: 0,
        storage_limit_bytes: Some(24),
        storage_reserved_bytes: 0,
        active_reservations: 0,
    };
    assert_eq!(h.usage(), idle);
    assert_eq!(host(None, 1).usage().cpu_limit, None);
    assert_eq!(host(Some(1), 1).usage().memory_limit_bytes, None);

    let request = ResourceRequest {
        cpu: limit(1),
        memory_bytes: 5,
        storage_bytes: 10,
    };
    let first = h.reserve_resources(request, end, now).unwrap();
    let foreign = host(Some(1), 1).reserve(limit(1), end, now).unwrap();
    assert_eq!(h.cancel(&foreign), Err(ReservationError::StaleAttempt));
    assert!(matches!(
        h.reserve_resources(
            ResourceRequest {
                storage_bytes: 15,
                ..request
            },
            end,
            now,
        ),
        Err(ReservationError::Saturated)
    ));
    assert_eq!(
        h.usage(),
        HostUsage {
            cpu_reserved: 1,
            memory_reserved_bytes: 5,
            storage_reserved_bytes: 10,
            active_reservations: 1,
            ..idle
        }
    );

    let second = h.reserve_resources(request, end, now).unwrap();
    h.cancel(&first).unwrap();
    assert_eq!(h.usage().active_reservations, 1);
    assert_eq!(h.complete(&second, end), Err(ReservationError::Deadline));
    assert_eq!(h.usage(), idle);
}
