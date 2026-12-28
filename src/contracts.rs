//! Bounded, typed V2 descriptors for the in-memory milestone.
//! These types are not a serialized ABI and do not confer authority.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum DescriptorError {
    InvalidId,
    InvalidVersionRange,
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.split('.').all(|part| {
            part.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
                && !part.ends_with('-')
        })
}

macro_rules! logical_ids {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: &str) -> Result<Self, DescriptorError> {
                valid_id(value)
                    .then(|| Self(value.to_owned()))
                    .ok_or(DescriptorError::InvalidId)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    )+};
}

logical_ids!(
    TenantId,
    ClientId,
    PublisherId,
    CapabilityId,
    ProviderId,
    OperationId,
    PackageId,
    NativeHostId,
    InstallationId,
    AppResourceId,
    PublisherKeyId
);

/// This initial contract supports an exact major and inclusive minor range.
/// Patch versions do not change compatibility in the in-memory slice.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version {
    pub major: NonZeroU32,
    pub minor: u32,
    pub patch: u32,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SupportedVersions {
    major: NonZeroU32,
    min_minor: u32,
    max_minor: u32,
}

impl SupportedVersions {
    pub fn new(major: NonZeroU32, min_minor: u32, max_minor: u32) -> Result<Self, DescriptorError> {
        if min_minor > max_minor {
            return Err(DescriptorError::InvalidVersionRange);
        }
        Ok(Self {
            major,
            min_minor,
            max_minor,
        })
    }

    pub fn bounds(self) -> (NonZeroU32, u32, u32) {
        (self.major, self.min_minor, self.max_minor)
    }

    pub fn supports(self, contract: Version) -> bool {
        self.major == contract.major && (self.min_minor..=self.max_minor).contains(&contract.minor)
    }
}

/// Registration metadata only, not proof of publisher or application identity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientDescriptor {
    pub id: ClientId,
    pub publisher: PublisherId,
    pub manifest_version: Version,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapabilityDescriptor {
    pub id: CapabilityId,
    pub contract_version: Version,
    pub dependencies: BTreeMap<CapabilityId, SupportedVersions>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub implementation_version: Version,
    pub capability: CapabilityId,
    pub supports: SupportedVersions,
}

/// Application-facing AMF interface. Its types expose the V2 projection,
/// never canonical mh-amf internals or a caller-controlled principal.
pub use crate::amf_adapter::{
    AmfCataloguePin as ClientAmfPin, AmfEffect as ClientAmfEffect,
    AmfProviderProjection as ClientAmfProjection, AmfServiceSummary as ClientAmfService,
    AmfWorkflowProposal as ClientAmfProposal, AmfWorkflowStep as ClientAmfStep,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientAmfCatalogue {
    /// Existing authenticated V2 app identity and deployment revision,
    /// reported by the trusted transport, not supplied by the app.
    pub application: crate::bootstrap::VerifiedApp,
    pub deployment_revision: std::num::NonZeroU64,
    pub pin: ClientAmfPin,
    pub services: Vec<ClientAmfService>,
    pub projections: Vec<ClientAmfProjection>,
}

/// A proposal-only request. The trusted embedding resolves application
/// identity and workflow scope from current catalogue custody.
pub struct ClientAmfWorkflow<'a> {
    pub pin: &'a ClientAmfPin,
    pub workflow_id: &'a str,
    pub revision: u64,
    pub trigger_event: &'a str,
    pub steps: &'a [ClientAmfStep],
}

/// Inert invocation coordinates, not authority. No tenant, caller, secret,
/// remote host or executor selection is accepted from the application.
pub struct ClientAmfInvocation<'a> {
    pub pin: &'a ClientAmfPin,
    pub service: &'a str,
    pub operation: &'a str,
    pub payload: &'a [u8],
    pub expires_at_unix: u64,
    pub nonce: [u8; 16],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientAmfError {
    Identity,
    Invalid,
    Stale,
    Missing,
    Binding,
    Denied,
    Unavailable,
    /// An effect might already have occurred; never retry automatically.
    OutcomeWithheld,
}

/// Supplied by the trusted platform embedding, not an application-created
/// authority. The implementation MUST independently authenticate the current
/// app/session, revalidate the exact binding and current signed catalogue,
/// canonical AMF Guard (including nonce), and independent destination effect
/// authority. A plan or binding alone never invokes anything.
pub trait ClientAmfPort {
    fn discover(&mut self) -> Result<ClientAmfCatalogue, ClientAmfError>;
    fn plan(
        &mut self,
        request: &ClientAmfWorkflow<'_>,
    ) -> Result<ClientAmfProposal, ClientAmfError>;
    fn invoke(
        &mut self,
        binding: &crate::bindings::Binding,
        request: &ClientAmfInvocation<'_>,
    ) -> Result<Vec<u8>, ClientAmfError>;
}
