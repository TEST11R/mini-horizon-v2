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
}

impl ConnectorPublisherTrust for DurableConnectorCatalogue {
    fn public_key(&self, manifest: &ConnectorManifest) -> Option<[u8; 32]> {
        self.trust.public_key(manifest)
    }
}

impl ConnectorCatalogue for DurableConnectorCatalogue {
    fn current(&self, tenant: &str, router: &str, service: &str) -> Option<SignedConnector> {
        let key = connector_record_key(tenant, router, service).ok()?;
        let data = self.store.get(&key).ok()??;
        let signed = SignedConnector::decode(&data).ok()?;
        let m = &signed.manifest;
        // A valid signature on the wrong row is not a valid observation.
        (m.tenant.as_str() == tenant && m.app_router == router && m.service_id == service)
            .then_some(signed)
    }
}
