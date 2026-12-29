//! Read-only connector manifest custody over the existing canonical SSDB table.
//! The publisher trust provider is independently provisioned; this module
//! does not write manifests, grant authority, or launch a destination.
use super::*;
use gateway::ConnectorCatalogue;
use mini_horizon_v2::amf_adapter::connector::{
    ConnectorManifest, ConnectorPublisherTrust, SignedConnector,
};
use mini_horizon_v2::contracts::TenantId;

/// Deterministic exact-scope row identity for a separate trusted publisher.
/// This is a key derivation, not authority to write that row.
pub fn connector_record_key(
    tenant: &str,
    router: &str,
    service: &str,
) -> Result<String, CanonicalRuntimeError> {
    TenantId::new(tenant).map_err(|_| CanonicalRuntimeError::InvalidIdentifier)?;
    let mut scope = b"arcum.amf.connector.current.v1".to_vec();
    for value in [tenant, router, service] {
        Identifier::parse(value).map_err(|_| CanonicalRuntimeError::InvalidIdentifier)?;
        // The signature contract's router and service IDs share this bound.
        if value.len() > 128 {
            return Err(CanonicalRuntimeError::InvalidIdentifier);
        }
        scope.extend_from_slice(&(value.len() as u32).to_be_bytes());
        scope.extend_from_slice(value.as_bytes());
    }
    Ok(format!(
        "connectors/signed/v1/{}",
        amf_contracts::sha256_digest(&scope)
    ))
}

/// Bounded, non-sensitive lookup failure for recovery and operational checks.
/// A refused storage read is never interpreted as an absent connector.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectorReadError {
    InvalidScope,
    StorageUnavailable,
    MalformedRecord,
    ScopeMismatch,
}

pub struct DurableConnectorCatalogue {
    store: Arc<dyn KvStore>,
    trust: Arc<dyn ConnectorPublisherTrust + Send + Sync>,
}

impl DurableConnectorCatalogue {
    pub(super) fn new(
        store: Arc<dyn KvStore>,
        trust: Arc<dyn ConnectorPublisherTrust + Send + Sync>,
    ) -> Self {
        Self { store, trust }
    }

    /// Read exactly one current connector record. This is metadata custody,
    /// not an authorization decision. Storage rejection remains distinguishable
    /// from a genuinely absent row, with no raw backend detail or retry.
    pub fn read_current(
        &self,
        tenant: &str,
        router: &str,
        service: &str,
    ) -> Result<Option<SignedConnector>, ConnectorReadError> {
        let key = connector_record_key(tenant, router, service)
            .map_err(|_| ConnectorReadError::InvalidScope)?;
        let Some(data) = self
            .store
            .get(&key)
            .map_err(|_| ConnectorReadError::StorageUnavailable)?
        else {
            return Ok(None);
        };
        let signed =
            SignedConnector::decode(&data).map_err(|_| ConnectorReadError::MalformedRecord)?;
        let m = &signed.manifest;
        if m.tenant.as_str() != tenant || m.app_router != router || m.service_id != service {
            return Err(ConnectorReadError::ScopeMismatch);
        }
        Ok(Some(signed))
    }
}

impl ConnectorPublisherTrust for DurableConnectorCatalogue {
    fn public_key(&self, manifest: &ConnectorManifest) -> Option<[u8; 32]> {
        self.trust.public_key(manifest)
    }
}

impl ConnectorCatalogue for DurableConnectorCatalogue {
    fn current(&self, tenant: &str, router: &str, service: &str) -> Option<SignedConnector> {
        self.read_current(tenant, router, service).ok().flatten()
    }
}
