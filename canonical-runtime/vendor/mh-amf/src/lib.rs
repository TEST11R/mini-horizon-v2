#![forbid(unsafe_code)]

//! Adapter over canonical AMF crates. This is not a second guard.
//!
//! `LaboratoryGuard::memory` runs `DurableGuard`'s SSDB code path on
//! `MemoryKvStore`. That store is an AMF test double. It is not libssdb and
//! it is not a running engine. `open_ssdb` is the production constructor and
//! fails closed when no connection file exists.

pub mod workflow;

use std::path::Path;
use std::sync::Arc;

use amf_contracts::{sha256_digest, Identifier, InvocationScope};
use amf_core::{ServiceCatalogue, ServiceRecord};
use amf_guard::{Denial, DurableGuard, Grant, StoreError};
use amf_storage::{KvStore, MemoryKvStore};

pub struct LaboratoryGuard {
    inner: DurableGuard,
}

impl LaboratoryGuard {
    pub fn memory() -> Self {
        Self::from_store(Arc::new(MemoryKvStore::default()))
    }

    /// Trusted composition of the canonical Guard with an already-opened
    /// canonical store. Does not insert grants or qualify a provider.
    pub fn from_store(store: Arc<dyn KvStore>) -> Self {
        Self {
            inner: DurableGuard::from_store(store),
        }
    }

    pub fn open_ssdb(
        connection_file: impl AsRef<Path>,
        table_name: &str,
    ) -> Result<Self, StoreError> {
        Ok(Self {
            inner: DurableGuard::open_ssdb(connection_file, table_name)?,
        })
    }

    pub fn insert(&self, grant: &Grant) -> Result<(), StoreError> {
        self.inner.insert_grant(grant)
    }

    pub fn authorize(&self, scope: &InvocationScope, now_unix: u64) -> Result<(), Denial> {
        self.inner.authorize(scope, now_unix)
    }

    pub fn revoke(&self, scope: &InvocationScope) -> Result<bool, StoreError> {
        self.inner.revoke(scope)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn invocation(
    tenant: &str,
    caller: &str,
    service: &str,
    operation: &str,
    payload: &[u8],
    expires_at_unix: u64,
    nonce: [u8; 16],
    policy_revision: u64,
) -> Result<InvocationScope, amf_contracts::ContractError> {
    Ok(InvocationScope {
        tenant: Identifier::parse(tenant)?,
        caller: Identifier::parse(caller)?,
        service: Identifier::parse(service)?,
        operation: Identifier::parse_operation(operation)?,
        argument_digest: sha256_digest(payload),
        expires_at_unix,
        nonce,
        policy_revision,
    })
}

pub fn grant_for(scope: InvocationScope) -> Grant {
    Grant {
        scope,
        revoked: false,
    }
}

/// Descriptive catalogue publish. Calling it does not insert a guard grant.
pub fn publish_metadata(
    catalogue: &mut ServiceCatalogue,
    tenant: &str,
    service: &str,
    provider: &str,
    metadata: &[u8],
) -> Result<(), &'static str> {
    let id = |value: &str| Identifier::parse(value).map_err(|_| "invalid identifier");
    catalogue.publish_metadata(ServiceRecord {
        tenant: id(tenant)?,
        service: id(service)?,
        provider: id(provider)?,
        revision: 1,
        metadata_digest: sha256_digest(metadata),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(tenant: &str, nonce: u8, payload: &[u8]) -> InvocationScope {
        invocation(
            tenant,
            "caller-1",
            "echo-svc",
            "echo",
            payload,
            50,
            [nonce; 16],
            1,
        )
        .unwrap()
    }

    #[test]
    fn memory_guard_enforces_replay_tenant_and_revocation() {
        let guard = LaboratoryGuard::memory();
        let first = scope("tenant-a", 1, b"ping");
        guard.insert(&grant_for(first.clone())).unwrap();
        assert!(guard.authorize(&first, 10).is_ok());
        assert_eq!(guard.authorize(&first, 10), Err(Denial::Replay));

        let other = scope("tenant-b", 1, b"ping");
        assert_eq!(guard.authorize(&other, 10), Err(Denial::ScopeMismatch));

        let second = scope("tenant-a", 2, b"ping");
        guard.insert(&grant_for(second.clone())).unwrap();
        assert!(guard.revoke(&second).unwrap());
        assert_eq!(guard.authorize(&second, 10), Err(Denial::Revoked));
    }

    #[test]
    fn catalogue_publication_is_not_permission() {
        let mut catalogue = ServiceCatalogue::default();
        publish_metadata(
            &mut catalogue,
            "tenant-a",
            "echo-svc",
            "provider-1",
            b"meta",
        )
        .unwrap();
        let tenant = Identifier::parse("tenant-a").unwrap();
        let service = Identifier::parse("echo-svc").unwrap();
        assert!(catalogue.lookup(&tenant, &service).is_some());
        let guard = LaboratoryGuard::memory();
        let pending = scope("tenant-a", 9, b"meta");
        assert_eq!(guard.authorize(&pending, 10), Err(Denial::ScopeMismatch));
    }

    #[test]
    fn ssdb_constructor_fails_closed_without_a_connection_file() {
        let err = LaboratoryGuard::open_ssdb("/tmp/mh-no-such-ssdb-connection", "tenant_a");
        assert!(err.is_err());
    }
}
