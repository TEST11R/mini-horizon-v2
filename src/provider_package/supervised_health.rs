//! Connect quarantined package evidence to a supervised health-only channel.
//! This controller cannot spawn, qualify, enable or invoke a provider.

use super::{PublisherTrust, Quarantine, StageId, StagingError};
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
    installation: Arc<()>,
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
    candidates: BTreeMap<StageId, Candidate>,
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
        let staged = package
            .quarantine
            .packages
            .get(stage)
            .ok_or(SupervisionError::Stage(StagingError::Missing))?;
        if self.candidates.len() >= MAX_CANDIDATES && !self.candidates.contains_key(stage) {
            return Err(SupervisionError::Full);
        }
        let generation = self
            .next
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(SupervisionError::Full)?;
        self.candidates.insert(
            stage.clone(),
            Candidate {
                generation,
                installation: Arc::clone(&staged.identity),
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
            .get(&ticket.stage)
            .ok_or(SupervisionError::Stale)?;
        if !Arc::ptr_eq(&self.identity, &ticket.supervisor)
            || ticket.generation != candidate.generation
        {
            return Err(SupervisionError::Stale);
        }
        let staged = package
            .quarantine
            .packages
            .get(&ticket.stage)
            .ok_or(SupervisionError::Stage(StagingError::Missing))?;
        if !Arc::ptr_eq(&staged.identity, &candidate.installation) {
            return Err(SupervisionError::Stale);
        }
        package
            .quarantine
            .reverify(&ticket.stage, package.core, package.trust)
            .map_err(SupervisionError::Stage)?;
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

    /// Discard health custody for this candidate. It says nothing about
    /// whether the separate supervisor has stopped the process.
    pub fn withdraw(&mut self, stage: &StageId) {
        self.candidates.remove(stage);
    }
}
