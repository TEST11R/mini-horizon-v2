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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReservationError {
    UnknownCapacity,
    Saturated,
    StaleAttempt,
    Exhausted,
    Deadline,
}

pub struct Reservation {
    id: u64,
    owner: Arc<()>,
}

#[derive(Clone, Copy)]
struct Slot {
    cpu: NonZeroUsize,
    deadline: std::time::Instant,
}

/// CPU/concurrency admission for a bounded built-in execution slice. The
/// budget controls reservations, not host-level OS enforcement.
pub struct NativeHost {
    capacity: HostCapacity,
    ceiling: Option<NonZeroUsize>,
    used: usize,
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
            next: 0,
            runtime: Arc::new(()),
            slots: BTreeMap::new(),
        }
    }

    pub fn capacity(&self) -> HostCapacity {
        self.capacity
    }

    pub fn reserve(
        &mut self,
        cpu: NonZeroUsize,
        deadline: std::time::Instant,
        now: std::time::Instant,
    ) -> Result<Reservation, ReservationError> {
        if now >= deadline {
            return Err(ReservationError::Deadline);
        }
        let ceiling = self.ceiling.ok_or(ReservationError::UnknownCapacity)?;
        let used = self
            .used
            .checked_add(cpu.get())
            .ok_or(ReservationError::Saturated)?;
        if used > ceiling.get() {
            return Err(ReservationError::Saturated);
        }
        let id = self
            .next
            .checked_add(1)
            .ok_or(ReservationError::Exhausted)?;
        self.slots.insert(id, Slot { cpu, deadline });
        self.used = used;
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
        self.used -= slot.cpu.get();
    }
}
