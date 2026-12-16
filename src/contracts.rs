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
