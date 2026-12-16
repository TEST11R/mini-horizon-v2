//! Connect quarantined package evidence to a supervised health-only channel.
//! This controller cannot spawn, qualify, enable or invoke a provider.

use super::{PublisherTrust, Quarantine, StageCoordinate, StageId, StagingError};
use crate::contracts::Version;
use crate::provider_wire::unix::{
    Health, ProbeError,
    linux_peer::{ExpectedPeer, PeerError, PeerHealthChannel},
    probe_deadline,
};
use std::collections::BTreeMap;
use std::num::NonZeroU64;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_CANDIDATES: usize = 256;

pub struct PackageContext<'a> {
    pub quarantine: &'a Quarantine,
    pub core: Version,
    pub trust: &'a dyn PublisherTrust,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SupervisionError {
    Full,
    Stale,
    Stage(StagingError),
    Peer(PeerError),
    Probe(ProbeError),
}

struct Candidate {
    generation: NonZeroU64,
    stage: StageId,
    expected: ExpectedPeer,
}

pub struct ProbeTicket {
    stage: StageId,
    generation: NonZeroU64,
    supervisor: Arc<()>,
}

pub struct ObservedChannel {
    ticket: ProbeTicket,
    channel: Option<PeerHealthChannel>,
}

#[derive(Default)]
pub struct ProbeSupervisor {
    candidates: BTreeMap<StageCoordinate, Candidate>,
    next: u64,
    identity: Arc<()>,
}

impl ProbeSupervisor {
    /// Called by a trusted embedding with the identity of a process it
    /// supervises. Does not start anything or imply package authorization.
    pub fn prepare(
        &mut self,
        package: &PackageContext<'_>,
        stage: &StageId,
        expected: ExpectedPeer,
    ) -> Result<ProbeTicket, SupervisionError> {
        package
            .quarantine
            .reverify(stage, package.core, package.trust)
            .map_err(SupervisionError::Stage)?;
        if self.candidates.len() >= MAX_CANDIDATES
            && !self.candidates.contains_key(&stage.coordinate)
        {
            return Err(SupervisionError::Full);
        }
        let generation = self
            .next
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(SupervisionError::Full)?;
        self.candidates.insert(
            stage.coordinate.clone(),
            Candidate {
                generation,
                stage: stage.clone(),
                expected,
            },
        );
        self.next = generation.get();
        Ok(ProbeTicket {
            stage: stage.clone(),
            generation,
            supervisor: Arc::clone(&self.identity),
        })
    }

    fn candidate(
        &self,
        package: &PackageContext<'_>,
        ticket: &ProbeTicket,
    ) -> Result<&Candidate, SupervisionError> {
        let candidate = self
            .candidates
            .get(&ticket.stage.coordinate)
            .ok_or(SupervisionError::Stale)?;
        if !Arc::ptr_eq(&self.identity, &ticket.supervisor)
            || ticket.generation != candidate.generation
            || ticket.stage != candidate.stage
        {
            return Err(SupervisionError::Stale);
        }
        package
            .quarantine
            .reverify(&ticket.stage, package.core, package.trust)
            .map_err(|error| match error {
                StagingError::Stale => SupervisionError::Stale,
                other => SupervisionError::Stage(other),
            })?;
        Ok(candidate)
    }

    pub fn attach(
        &self,
        package: &PackageContext<'_>,
        ticket: ProbeTicket,
        socket: UnixStream,
    ) -> Result<ObservedChannel, SupervisionError> {
        let expected = self.candidate(package, &ticket)?.expected;
        let channel = PeerHealthChannel::from_accepted_socket(socket, expected)
            .map_err(SupervisionError::Peer)?;
        Ok(ObservedChannel {
            ticket,
            channel: Some(channel),
        })
    }

    pub fn probe(
        &self,
        package: &PackageContext<'_>,
        observed: &mut ObservedChannel,
        timeout: Duration,
    ) -> Result<Health, SupervisionError> {
        let result = (|| {
            let deadline = probe_deadline(timeout).map_err(SupervisionError::Probe)?;
            let live = observed.channel.as_mut().ok_or(SupervisionError::Stale)?;
            self.candidate(package, &observed.ticket)?;
            let health = live
                .probe_until(deadline)
                .map_err(SupervisionError::Probe)?;
            self.candidate(package, &observed.ticket)?;
            if Instant::now() >= deadline {
                return Err(SupervisionError::Probe(ProbeError::Deadline));
            }
            Ok(health)
        })();
        if result.is_err() {
            observed.channel.take();
        }
        result
    }

    /// Withdraw all health observations for this exact installation only.
    /// This says nothing about whether its supervised process has stopped.
    pub fn withdraw(&mut self, stage: &StageId) -> Result<(), SupervisionError> {
        if !self
            .candidates
            .get(&stage.coordinate)
            .is_some_and(|c| c.stage == *stage)
        {
            return Err(SupervisionError::Stale);
        }
        self.candidates.remove(&stage.coordinate);
        Ok(())
    }
}
