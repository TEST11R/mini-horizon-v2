//! Shared signed metadata contract for application-independent connectors.
//! This is not a new Guard, transport, identity issuer, or execution authority.
use super::*;
use crate::contracts::{PublisherId, PublisherKeyId};
use ed25519_dalek::{Signature, VerifyingKey};

const DOMAIN: &[u8] = b"arcum.amf.connector.v1\0";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum ConnectorFamily {
    Infrastructure = 1,
    AiProvider = 2,
    Platform = 3,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConnectorManifest {
    pub format: u16,
    pub family: ConnectorFamily,
    pub publisher: PublisherId,
    pub key: PublisherKeyId,
    pub tenant: TenantId,
    pub app_router: String,
    pub service_id: String,
    pub provider_id: String,
    pub revision: u64,
    pub generation: u64,
    pub policy_revision: u64,
    pub issued_at_unix: u64,
    pub expires_at_unix: u64,
    pub max_payload_bytes: u32,
    pub max_result_bytes: u32,
    pub operations: BTreeMap<String, AmfEffect>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignedConnector {
    pub manifest: ConnectorManifest,
    pub signature: [u8; 64],
}

/// Embedding-supplied CURRENT publisher trust for the entire exact scope.
/// This establishes metadata provenance only, never permissions to invoke.
pub trait ConnectorPublisherTrust {
    fn public_key(&self, manifest: &ConnectorManifest) -> Option<[u8; 32]>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConnectorError {
    InvalidManifest,
    Stale,
    UntrustedPublisher,
    InvalidSignature,
    CatalogueMismatch,
    Adapter(AmfAdapterError),
}

impl From<AmfAdapterError> for ConnectorError {
    fn from(value: AmfAdapterError) -> Self {
        Self::Adapter(value)
    }
}

impl ConnectorManifest {
    /// Canonical domain-separated, length-delimited bytes. The same schema
    /// applies to every family. No credential or network address is included.
    pub fn signing_bytes(&self) -> Result<Vec<u8>, ConnectorError> {
        if self.format != 1
            || !valid_amf_identifier(&self.app_router)
            || !valid_amf_identifier(&self.service_id)
            || !valid_amf_identifier(&self.provider_id)
            || self.revision == 0
            || self.generation == 0
            || self.policy_revision == 0
            || self.issued_at_unix == 0
            || self.expires_at_unix <= self.issued_at_unix
            || !(64..=65_536).contains(&self.max_payload_bytes)
            || !(64..=65_536).contains(&self.max_result_bytes)
            || self.operations.is_empty()
            || self.operations.len() > MAX_AMF_OPERATIONS_PER_SERVICE
            || self
                .operations
                .keys()
                .any(|name| !valid_amf_operation(name))
        {
            return Err(ConnectorError::InvalidManifest);
        }
        let mut out = DOMAIN.to_vec();
        out.extend_from_slice(&self.format.to_be_bytes());
        out.push(self.family as u8);
        for id in [
            self.publisher.as_str(),
            self.key.as_str(),
            self.tenant.as_str(),
            &self.app_router,
            &self.service_id,
            &self.provider_id,
        ] {
            put_string(&mut out, id);
        }
        for value in [
            self.revision,
            self.generation,
            self.policy_revision,
            self.issued_at_unix,
            self.expires_at_unix,
        ] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        out.extend_from_slice(&self.max_payload_bytes.to_be_bytes());
        out.extend_from_slice(&self.max_result_bytes.to_be_bytes());
        out.extend_from_slice(&(self.operations.len() as u32).to_be_bytes());
        for (name, effect) in &self.operations {
            put_string(&mut out, name);
            out.push(match effect {
                AmfEffect::Read => 0,
                AmfEffect::Write => 1,
            });
        }
        Ok(out)
    }

    pub fn metadata_digest(&self) -> Result<String, ConnectorError> {
        Ok(digest_hex(&self.signing_bytes()?))
    }
}

impl AmfAdapter {
    /// Verify current signed metadata only. This is not a Guard proof.
    pub fn verify_connector_metadata(
        &self,
        signed: &SignedConnector,
        trust: &dyn ConnectorPublisherTrust,
        now_unix: u64,
    ) -> Result<AmfCataloguePin, ConnectorError> {
        let m = &signed.manifest;
        let bytes = m.signing_bytes()?;
        if now_unix < m.issued_at_unix || now_unix >= m.expires_at_unix {
            return Err(ConnectorError::Stale);
        }
        let key = trust
            .public_key(m)
            .ok_or(ConnectorError::UntrustedPublisher)?;
        let key = VerifyingKey::from_bytes(&key).map_err(|_| ConnectorError::UntrustedPublisher)?;
        key.verify_strict(&bytes, &Signature::from_bytes(&signed.signature))
            .map_err(|_| ConnectorError::InvalidSignature)?;
        let (snapshot, pin) = self.snapshot(m.tenant.as_str(), &m.app_router, now_unix)?;
        let service = snapshot
            .services
            .iter()
            .find(|s| s.service_id == m.service_id)
            .ok_or(ConnectorError::CatalogueMismatch)?;
        if m.generation != snapshot.generation
            || m.policy_revision != snapshot.policy_revision
            || service.provider_id != m.provider_id
            || service.metadata_digest.to_ascii_lowercase() != digest_hex(&bytes)
            || service.max_payload_bytes != m.max_payload_bytes as usize
            || service.max_result_bytes != m.max_result_bytes as usize
            || service.operations.len() != m.operations.len()
            || service
                .operations
                .iter()
                .any(|op| m.operations.get(&op.name) != Some(&op.effect))
        {
            return Err(ConnectorError::CatalogueMismatch);
        }
        Ok(pin)
    }

    /// Project the entire signed catalogue through the existing V2 registry.
    /// Any missing/extra/duplicate or invalid connector refuses before mutation.
    /// All resulting providers remain registered, not enabled or authorized.
    pub fn project_signed_connectors(
        &mut self,
        catalogues: &mut Catalogues,
        bindings: &mut BindingManager,
        scope: (&TenantId, &str),
        signed: &[SignedConnector],
        trust: &dyn ConnectorPublisherTrust,
        now_unix: u64,
    ) -> Result<Vec<AmfProviderProjection>, ConnectorError> {
        let (tenant, app_router) = scope;
        let (snapshot, _) = self.snapshot(tenant.as_str(), app_router, now_unix)?;
        if signed.len() != snapshot.services.len() {
            return Err(ConnectorError::CatalogueMismatch);
        }
        let mut seen = BTreeSet::new();
        for connector in signed {
            let m = &connector.manifest;
            if &m.tenant != tenant
                || m.app_router != app_router
                || !seen.insert(m.service_id.as_str())
            {
                return Err(ConnectorError::CatalogueMismatch);
            }
            self.verify_connector_metadata(connector, trust, now_unix)?;
        }
        Ok(self.project_into_v2(catalogues, bindings, tenant, app_router, now_unix)?)
    }

    /// The signed metadata must still match the current canonical projection.
    /// Invocation goes through the same Guard and independent effect boundary.
    pub fn authorize_connector(
        &self,
        connector: &SignedConnector,
        trust: &dyn ConnectorPublisherTrust,
        request: AmfInvocationRequest<'_>,
        effect_boundary: Option<&dyn AmfEffectBoundary>,
        now_unix: u64,
    ) -> Result<AmfAuthorizationProof, ConnectorError> {
        self.verify_connector_metadata(connector, trust, now_unix)?;
        let m = &connector.manifest;
        if request.tenant != m.tenant.as_str()
            || request.app_router != m.app_router
            || request.service != m.service_id
            || request.policy_revision != m.policy_revision
            || request.expires_at_unix > m.expires_at_unix
            || !m.operations.contains_key(request.operation)
        {
            return Err(ConnectorError::CatalogueMismatch);
        }
        Ok(self.authorize(request, effect_boundary, now_unix)?)
    }

    /// Recheck CURRENT signer and catalogue at dispatch, without consuming
    /// another canonical Guard nonce. The independent effect check remains.
    pub fn revalidate_connector_proof(
        &self,
        connector: &SignedConnector,
        trust: &dyn ConnectorPublisherTrust,
        proof: &AmfAuthorizationProof,
        effect_boundary: Option<&dyn AmfEffectBoundary>,
        now_unix: u64,
    ) -> Result<(), ConnectorError> {
        let pin = self.verify_connector_metadata(connector, trust, now_unix)?;
        let m = &connector.manifest;
        if !same_catalogue(&pin, &proof.pin)
            || proof.scope.service != m.service_id
            || proof.scope.expires_at_unix > m.expires_at_unix
            || m.operations.get(&proof.scope.operation) != Some(&proof.effect)
        {
            return Err(ConnectorError::CatalogueMismatch);
        }
        Ok(self.revalidate_proof(proof, effect_boundary, now_unix)?)
    }
}

/// Native SSDB values are capped at 16 KiB; the schema's worst case fits
/// below 12 KiB including the fixed detached signature.
pub const MAX_SIGNED_CONNECTOR_BYTES: usize = 12 * 1024;

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ConnectorError> {
        let (head, tail) = self
            .0
            .split_at_checked(n)
            .ok_or(ConnectorError::InvalidManifest)?;
        self.0 = tail;
        Ok(head)
    }
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N], ConnectorError> {
        self.take(N)?
            .try_into()
            .map_err(|_| ConnectorError::InvalidManifest)
    }
    fn u32(&mut self) -> Result<u32, ConnectorError> {
        Ok(u32::from_be_bytes(self.fixed()?))
    }
    fn u64(&mut self) -> Result<u64, ConnectorError> {
        Ok(u64::from_be_bytes(self.fixed()?))
    }
    fn string(&mut self, max: usize) -> Result<&'a str, ConnectorError> {
        let n = self.u32()? as usize;
        if n == 0 || n > max {
            return Err(ConnectorError::InvalidManifest);
        }
        std::str::from_utf8(self.take(n)?).map_err(|_| ConnectorError::InvalidManifest)
    }
}

impl SignedConnector {
    /// Exact bounded record: canonical signing bytes followed by a 64-byte
    /// detached signature. This is inert serialization, not verification.
    pub fn encode(&self) -> Result<Vec<u8>, ConnectorError> {
        let mut bytes = self.manifest.signing_bytes()?;
        bytes.extend_from_slice(&self.signature);
        if bytes.len() > MAX_SIGNED_CONNECTOR_BYTES {
            return Err(ConnectorError::InvalidManifest);
        }
        Ok(bytes)
    }

    /// No normalization, ignored extension, alternative order, or trailing
    /// bytes. An untrusted decoded descriptor must still be verified.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConnectorError> {
        if bytes.len() > MAX_SIGNED_CONNECTOR_BYTES {
            return Err(ConnectorError::InvalidManifest);
        }
        let mut r = Reader(
            bytes
                .strip_prefix(DOMAIN)
                .ok_or(ConnectorError::InvalidManifest)?,
        );
        let format = u16::from_be_bytes(r.fixed()?);
        if format != 1 {
            return Err(ConnectorError::InvalidManifest);
        }
        let family = match r.fixed::<1>()?[0] {
            1 => ConnectorFamily::Infrastructure,
            2 => ConnectorFamily::AiProvider,
            3 => ConnectorFamily::Platform,
            _ => return Err(ConnectorError::InvalidManifest),
        };
        let publisher =
            PublisherId::new(r.string(128)?).map_err(|_| ConnectorError::InvalidManifest)?;
        let key =
            PublisherKeyId::new(r.string(128)?).map_err(|_| ConnectorError::InvalidManifest)?;
        let tenant = TenantId::new(r.string(128)?).map_err(|_| ConnectorError::InvalidManifest)?;
        let app_router = r.string(128)?.to_owned();
        let service_id = r.string(128)?.to_owned();
        let provider_id = r.string(128)?.to_owned();
        let revision = r.u64()?;
        let generation = r.u64()?;
        let policy_revision = r.u64()?;
        let issued_at_unix = r.u64()?;
        let expires_at_unix = r.u64()?;
        let max_payload_bytes = r.u32()?;
        let max_result_bytes = r.u32()?;
        let count = r.u32()? as usize;
        if count == 0 || count > MAX_AMF_OPERATIONS_PER_SERVICE {
            return Err(ConnectorError::InvalidManifest);
        }
        let mut operations = BTreeMap::new();
        for _ in 0..count {
            let name = r.string(160)?.to_owned();
            let effect = match r.fixed::<1>()?[0] {
                0 => AmfEffect::Read,
                1 => AmfEffect::Write,
                _ => return Err(ConnectorError::InvalidManifest),
            };
            if operations
                .last_key_value()
                .is_some_and(|(prior, _)| prior >= &name)
            {
                return Err(ConnectorError::InvalidManifest);
            }
            operations.insert(name, effect);
        }
        let signature = r.fixed()?;
        let signed = Self {
            manifest: ConnectorManifest {
                format,
                family,
                publisher,
                key,
                tenant,
                app_router,
                service_id,
                provider_id,
                revision,
                generation,
                policy_revision,
                issued_at_unix,
                expires_at_unix,
                max_payload_bytes,
                max_result_bytes,
                operations,
            },
            signature,
        };
        if !r.0.is_empty() || signed.encode()? != bytes {
            return Err(ConnectorError::InvalidManifest);
        }
        Ok(signed)
    }
}
