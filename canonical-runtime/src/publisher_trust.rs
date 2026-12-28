//! Read-only owner-provisioned current publisher authority in the existing
//! canonical SSDB table. Connector metadata, enrollment and application
//! registration never grant authority to mint or replace these records.
use super::*;
use ed25519_dalek::{Signature, VerifyingKey};
use mini_horizon_v2::amf_adapter::connector::{ConnectorManifest, ConnectorPublisherTrust};
use std::time::{SystemTime, UNIX_EPOCH};

const DOMAIN: &[u8; 8] = b"AMFTR001";
const BODY_BYTES: usize = 8 + 64 + 32 + 8 + 8;
const RECORD_BYTES: usize = BODY_BYTES + 64;

/// Exact key in the same canonical SSDB store. The suffix is derived from
/// the existing tenant/router/service identity, not from a caller's key.
pub fn publisher_record_key(manifest: &ConnectorManifest) -> Result<String, CanonicalRuntimeError> {
    let record = crate::connector_custody::connector_record_key(
        manifest.tenant.as_str(),
        &manifest.app_router,
        &manifest.service_id,
    )?;
    let suffix = record
        .strip_prefix("connectors/signed/v1/")
        .ok_or(CanonicalRuntimeError::InvalidIdentifier)?;
    Ok(format!("connectors/publishers/v1/{suffix}"))
}

/// Inert owner approval bytes. The issuer signs these exact bytes outside the
/// reader, after independent authority checks; this type has no signing key.
pub struct PublisherAuthorization {
    digest: [u8; 64],
    publisher_key: [u8; 32],
    not_before: u64,
    not_after: u64,
}
impl PublisherAuthorization {
    pub fn for_manifest(
        manifest: &ConnectorManifest,
        publisher_key: [u8; 32],
        not_before: u64,
        not_after: u64,
    ) -> Result<Self, CanonicalRuntimeError> {
        let digest: [u8; 64] = manifest
            .metadata_digest()
            .map_err(|_| CanonicalRuntimeError::InvalidSnapshot)?
            .as_bytes()
            .try_into()
            .map_err(|_| CanonicalRuntimeError::InvalidSnapshot)?;
        let key = VerifyingKey::from_bytes(&publisher_key)
            .map_err(|_| CanonicalRuntimeError::InvalidSnapshot)?;
        if key.is_weak()
            || not_before < manifest.issued_at_unix
            || not_after > manifest.expires_at_unix
            || not_after <= not_before
        {
            return Err(CanonicalRuntimeError::InvalidSnapshot);
        }
        Ok(Self {
            digest,
            publisher_key,
            not_before,
            not_after,
        })
    }
    pub fn signing_bytes(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(BODY_BYTES);
        body.extend_from_slice(DOMAIN);
        body.extend_from_slice(&self.digest);
        body.extend_from_slice(&self.publisher_key);
        body.extend_from_slice(&self.not_before.to_be_bytes());
        body.extend_from_slice(&self.not_after.to_be_bytes());
        body
    }
    pub fn encode(&self, owner_signature: [u8; 64]) -> Vec<u8> {
        let mut record = self.signing_bytes();
        record.extend_from_slice(&owner_signature);
        record
    }
}

pub struct DurablePublisherTrust {
    store: Arc<dyn KvStore>,
    owner: VerifyingKey,
}
impl DurablePublisherTrust {
    pub(super) fn new(
        store: Arc<dyn KvStore>,
        owner_public_key: [u8; 32],
    ) -> Result<Self, CanonicalRuntimeError> {
        let owner = VerifyingKey::from_bytes(&owner_public_key)
            .map_err(|_| CanonicalRuntimeError::InvalidSnapshot)?;
        if owner.is_weak() {
            return Err(CanonicalRuntimeError::InvalidSnapshot);
        }
        Ok(Self { store, owner })
    }
    fn key_at(&self, manifest: &ConnectorManifest, now: u64) -> Option<[u8; 32]> {
        let record = self
            .store
            .get(&publisher_record_key(manifest).ok()?)
            .ok()??;
        if record.len() != RECORD_BYTES || &record[..8] != DOMAIN {
            return None;
        }
        let (body, signature) = record.split_at(BODY_BYTES);
        self.owner
            .verify_strict(body, &Signature::from_bytes(signature.try_into().ok()?))
            .ok()?;
        let not_before = u64::from_be_bytes(body[104..112].try_into().ok()?);
        let not_after = u64::from_be_bytes(body[112..120].try_into().ok()?);
        if now < not_before || now >= not_after {
            return None;
        }
        let public_key: [u8; 32] = body[72..104].try_into().ok()?;
        let expected =
            PublisherAuthorization::for_manifest(manifest, public_key, not_before, not_after)
                .ok()?;
        (body == expected.signing_bytes()).then_some(public_key)
    }
}
impl ConnectorPublisherTrust for DurablePublisherTrust {
    fn public_key(&self, manifest: &ConnectorManifest) -> Option<[u8; 32]> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        self.key_at(manifest, now)
    }
}

/// Disposable native restart test only. The lab explicitly provisions the
/// synthetic owner record; the production reader never writes its trust row.
#[cfg(test)]
pub(super) fn native_phase(port: Arc<SsdbCanonicalAmfPort>, seed: bool) {
    use ed25519_dalek::{Signer, SigningKey};
    let manifest = super::signed_node_tests::signed_fixture().manifest;
    let owner = SigningKey::from_bytes(&[76; 32]);
    let publisher = SigningKey::from_bytes(&[91; 32]).verifying_key().to_bytes();
    let store = port.connector_store.as_ref().unwrap();
    let key = publisher_record_key(&manifest).unwrap();
    let auth = PublisherAuthorization::for_manifest(
        &manifest,
        publisher,
        manifest.issued_at_unix,
        manifest.expires_at_unix,
    )
    .unwrap();
    let record = auth.encode(owner.sign(&auth.signing_bytes()).to_bytes());
    let trust = port
        .publisher_trust(owner.verifying_key().to_bytes())
        .unwrap();
    if seed {
        assert_eq!(trust.public_key(&manifest), None);
        store.compare_put(&key, None, &record).unwrap();
        assert_eq!(trust.public_key(&manifest), Some(publisher));
        let mut changed = manifest.clone();
        changed.policy_revision += 1;
        assert_eq!(trust.public_key(&changed), None);
    } else {
        assert_eq!(trust.public_key(&manifest), Some(publisher));
        let wrong_owner = SigningKey::from_bytes(&[77; 32]);
        let other = port
            .publisher_trust(wrong_owner.verifying_key().to_bytes())
            .unwrap();
        assert_eq!(other.public_key(&manifest), None);
        let mut tampered = record.clone();
        tampered[72] ^= 1;
        store.compare_put(&key, Some(&record), &tampered).unwrap();
        assert_eq!(trust.public_key(&manifest), None);
        store.compare_put(&key, Some(&tampered), &record).unwrap();
        assert_eq!(trust.public_key(&manifest), Some(publisher));
        store.compare_delete(&key, &record).unwrap();
        assert_eq!(trust.public_key(&manifest), None);
    }
}

/// Only the isolated archive rehearsal can invoke these synthetic owner actions.
#[cfg(test)]
pub(super) fn archive_phase(port: Arc<SsdbCanonicalAmfPort>, phase: &str) {
    use ed25519_dalek::{Signer, SigningKey};
    let original = super::signed_node_tests::signed_fixture().manifest;
    let mut control = original.clone();
    control.service_id = "fresh-control".into();
    let owner = SigningKey::from_bytes(&[76; 32]);
    let publisher = SigningKey::from_bytes(&[91; 32]).verifying_key().to_bytes();
    let store = port.connector_store.as_ref().unwrap();
    let trust = port
        .publisher_trust(owner.verifying_key().to_bytes())
        .unwrap();
    let record = |manifest: &ConnectorManifest| {
        let auth = PublisherAuthorization::for_manifest(
            manifest,
            publisher,
            manifest.issued_at_unix,
            manifest.expires_at_unix,
        )
        .unwrap();
        auth.encode(owner.sign(&auth.signing_bytes()).to_bytes())
    };
    let key = publisher_record_key(&original).unwrap();
    let control_key = publisher_record_key(&control).unwrap();
    assert_ne!(key, control_key);
    match phase {
        "seed" => {
            assert_eq!(trust.public_key(&original), None);
            assert_eq!(trust.public_key(&control), None);
            store.compare_put(&key, None, &record(&original)).unwrap();
            store
                .compare_put(&control_key, None, &record(&control))
                .unwrap();
            assert_eq!(trust.public_key(&original), Some(publisher));
            assert_eq!(trust.public_key(&control), Some(publisher));
        }
        "revoke" => {
            assert_eq!(trust.public_key(&original), Some(publisher));
            assert_eq!(trust.public_key(&control), Some(publisher));
            store.compare_delete(&key, &record(&original)).unwrap();
            assert_eq!(trust.public_key(&original), None);
            assert_eq!(trust.public_key(&control), Some(publisher));
        }
        "check" => {
            assert_eq!(trust.public_key(&original), None);
            assert_eq!(trust.public_key(&control), Some(publisher));
        }
        _ => panic!("invalid archive phase"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use amf_storage::MemoryKvStore;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn current_owner_record_binds_exact_manifest_and_rejects_revocation() {
        let manifest = super::super::signed_node_tests::signed_fixture().manifest;
        let owner = SigningKey::from_bytes(&[76; 32]);
        let publisher = SigningKey::from_bytes(&[91; 32]).verifying_key().to_bytes();
        let store: Arc<dyn KvStore> = Arc::new(MemoryKvStore::default());
        let trust =
            DurablePublisherTrust::new(store.clone(), owner.verifying_key().to_bytes()).unwrap();
        let key = publisher_record_key(&manifest).unwrap();
        assert!(trust.key_at(&manifest, 10).is_none());
        let auth = PublisherAuthorization::for_manifest(&manifest, publisher, 2, 100).unwrap();
        let record = auth.encode(owner.sign(&auth.signing_bytes()).to_bytes());
        store.put(&key, &record).unwrap();
        assert_eq!(trust.key_at(&manifest, 10), Some(publisher));
        assert!(trust.key_at(&manifest, 1).is_none());
        assert!(trust.key_at(&manifest, 100).is_none());
        let mut changed = manifest.clone();
        changed.revision += 1;
        assert!(trust.key_at(&changed, 10).is_none());
        let mut changed = manifest.clone();
        changed.app_router = "other-router".into();
        assert!(trust.key_at(&changed, 10).is_none());
        let mut tampered = record.clone();
        tampered[72] ^= 1;
        store.put(&key, &tampered).unwrap();
        assert!(trust.key_at(&manifest, 10).is_none());
        let foreign = SigningKey::from_bytes(&[77; 32]);
        store
            .put(
                &key,
                &auth.encode(foreign.sign(&auth.signing_bytes()).to_bytes()),
            )
            .unwrap();
        assert!(trust.key_at(&manifest, 10).is_none());
        store.put(&key, &record).unwrap();
        store.delete(&key).unwrap();
        assert!(trust.key_at(&manifest, 10).is_none());
    }
}
