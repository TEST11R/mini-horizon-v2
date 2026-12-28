//! Canonical destination policy naming. The separate Arcum Auth policy
//! grants exactly one current catalogue/service/operation/caller/effect
//! scope. Canonical AMF Guard remains responsible for the exact arguments,
//! one-use nonce, and invocation admission.
use amf_contracts::Identifier;
use mini_horizon_v2::amf_adapter::{AmfCataloguePin, AmfEffect, CanonicalInvocationScope};

pub const DESTINATION_READ_ACTION: &str = "amf.destination.read";
pub const DESTINATION_WRITE_ACTION: &str = "amf.destination.write";

pub struct DestinationPolicyResource {
    pub action: &'static str,
    pub resource: String,
}

fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Public deterministic naming for owner provisioned canonical Auth policy.
/// The stable resource intentionally excludes argument and nonce identity:
/// the independent canonical Guard owns those per-invocation checks.
pub fn destination_policy_resource(
    catalogue: &AmfCataloguePin,
    scope: &CanonicalInvocationScope,
    effect: AmfEffect,
) -> Option<DestinationPolicyResource> {
    if catalogue.generation == 0
        || catalogue.policy_revision == 0
        || catalogue.tenant != scope.tenant
        || catalogue.policy_revision != scope.policy_revision
        || scope.expires_at_unix == 0
        || scope.expires_at_unix > catalogue.expires_at_unix
        || scope.nonce == [0; 16]
        || !digest(&scope.argument_digest)
        || !digest(&catalogue.digest)
        || [
            &catalogue.tenant,
            &catalogue.app_router,
            &scope.caller,
            &scope.service,
            &scope.operation,
        ]
        .iter()
        .any(|s| Identifier::parse(s.as_str()).is_err())
    {
        return None;
    }
    let action = match effect {
        AmfEffect::Read => DESTINATION_READ_ACTION,
        AmfEffect::Write => DESTINATION_WRITE_ACTION,
    };
    let bytes = serde_json::to_vec(&(
        "arcum-amf-destination-v1",
        action,
        &catalogue.tenant,
        &catalogue.app_router,
        &scope.caller,
        &scope.service,
        &scope.operation,
        catalogue.generation,
        catalogue.policy_revision,
        &catalogue.digest,
    ))
    .ok()?;
    Some(DestinationPolicyResource {
        action,
        resource: format!("amf.destination.{}", amf_contracts::sha256_digest(&bytes)),
    })
}
