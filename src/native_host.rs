//! Native-host resource bookkeeping. Reservations are local and are not
//! authorization, worker records, remote leases, or process CPU isolation.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HostCapacity {
    pub parallelism: Option<NonZeroUsize>,
    /// Allocatable memory is not inferred from total physical RAM.
    pub memory_bytes: Option<u64>,
    /// Storage depends on the actual destination volume.
    pub storage_bytes: Option<u64>,
}

impl HostCapacity {
    pub fn detect() -> Self {
        Self {
            parallelism: std::thread::available_parallelism().ok(),
            memory_bytes: None,
            storage_bytes: None,
        }
    }
}

/// Local admission accounting only, not measured process consumption.
/// Keep this aggregate snapshot at the trusted host-embedding boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HostUsage {
    pub cpu_limit: Option<NonZeroUsize>,
    pub cpu_reserved: usize,
    pub memory_limit_bytes: Option<u64>,
    pub memory_reserved_bytes: u64,
    pub storage_limit_bytes: Option<u64>,
    pub storage_reserved_bytes: u64,
    pub active_reservations: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReservationError {
    UnknownCapacity,
    Saturated,
    StaleAttempt,
    Exhausted,
    Deadline,
}

/// A reservation against bounded budgets supplied by the host runtime.
/// Nonzero requests for unknown capacity fail closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceRequest {
    pub cpu: NonZeroUsize,
    pub memory_bytes: u64,
    pub storage_bytes: u64,
}

pub struct Reservation {
    id: u64,
    owner: Arc<()>,
}

#[derive(Clone, Copy)]
struct Slot {
    resources: ResourceRequest,
    deadline: std::time::Instant,
}

/// CPU/concurrency admission for a bounded built-in execution slice. The
/// budget controls reservations, not host-level OS enforcement.
pub struct NativeHost {
    capacity: HostCapacity,
    ceiling: Option<NonZeroUsize>,
    used: usize,
    memory_used: u64,
    storage_used: u64,
    next: u64,
    runtime: Arc<()>,
    slots: BTreeMap<u64, Slot>,
}

impl NativeHost {
    pub fn new(capacity: HostCapacity, configured_ceiling: NonZeroUsize) -> Self {
        Self {
            capacity,
            ceiling: capacity
                .parallelism
                .map(|known| known.min(configured_ceiling)),
            used: 0,
            memory_used: 0,
            storage_used: 0,
            next: 0,
            runtime: Arc::new(()),
            slots: BTreeMap::new(),
        }
    }

    pub fn capacity(&self) -> HostCapacity {
        self.capacity
    }

    pub fn usage(&self) -> HostUsage {
        HostUsage {
            cpu_limit: self.ceiling,
            cpu_reserved: self.used,
            memory_limit_bytes: self.capacity.memory_bytes,
            memory_reserved_bytes: self.memory_used,
            storage_limit_bytes: self.capacity.storage_bytes,
            storage_reserved_bytes: self.storage_used,
            active_reservations: self.slots.len(),
        }
    }

    pub fn reserve(
        &mut self,
        cpu: NonZeroUsize,
        deadline: std::time::Instant,
        now: std::time::Instant,
    ) -> Result<Reservation, ReservationError> {
        self.reserve_resources(
            ResourceRequest {
                cpu,
                memory_bytes: 0,
                storage_bytes: 0,
            },
            deadline,
            now,
        )
    }

    pub fn reserve_resources(
        &mut self,
        resources: ResourceRequest,
        deadline: std::time::Instant,
        now: std::time::Instant,
    ) -> Result<Reservation, ReservationError> {
        if now >= deadline {
            return Err(ReservationError::Deadline);
        }
        let ceiling = self.ceiling.ok_or(ReservationError::UnknownCapacity)?;
        let used = self
            .used
            .checked_add(resources.cpu.get())
            .ok_or(ReservationError::Saturated)?;
        if used > ceiling.get() {
            return Err(ReservationError::Saturated);
        }
        let memory = checked_budget(
            self.memory_used,
            resources.memory_bytes,
            self.capacity.memory_bytes,
        )?;
        let storage = checked_budget(
            self.storage_used,
            resources.storage_bytes,
            self.capacity.storage_bytes,
        )?;
        let id = self
            .next
            .checked_add(1)
            .ok_or(ReservationError::Exhausted)?;
        self.slots.insert(
            id,
            Slot {
                resources,
                deadline,
            },
        );
        self.used = used;
        self.memory_used = memory;
        self.storage_used = storage;
        self.next = id;
        Ok(Reservation {
            id,
            owner: Arc::clone(&self.runtime),
        })
    }

    fn lookup(&self, reservation: &Reservation) -> Result<Slot, ReservationError> {
        if !Arc::ptr_eq(&self.runtime, &reservation.owner) {
            return Err(ReservationError::StaleAttempt);
        }
        self.slots
            .get(&reservation.id)
            .copied()
            .ok_or(ReservationError::StaleAttempt)
    }

    /// A late completion returns Deadline and frees its reservation exactly
    /// once. A stale or foreign completion cannot release another attempt.
    pub fn complete(
        &mut self,
        reservation: &Reservation,
        now: std::time::Instant,
    ) -> Result<(), ReservationError> {
        let slot = self.lookup(reservation)?;
        self.release(reservation, slot);
        if now < slot.deadline {
            Ok(())
        } else {
            Err(ReservationError::Deadline)
        }
    }

    pub fn cancel(&mut self, reservation: &Reservation) -> Result<(), ReservationError> {
        let slot = self.lookup(reservation)?;
        self.release(reservation, slot);
        Ok(())
    }

    fn release(&mut self, reservation: &Reservation, slot: Slot) {
        self.slots.remove(&reservation.id);
        self.used -= slot.resources.cpu.get();
        self.memory_used -= slot.resources.memory_bytes;
        self.storage_used -= slot.resources.storage_bytes;
    }
}

fn checked_budget(used: u64, requested: u64, limit: Option<u64>) -> Result<u64, ReservationError> {
    if requested == 0 {
        return Ok(used);
    }
    let limit = limit.ok_or(ReservationError::UnknownCapacity)?;
    match used.checked_add(requested) {
        Some(total) if total <= limit => Ok(total),
        _ => Err(ReservationError::Saturated),
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod connected_peer;
