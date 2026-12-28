//! Application-side AMF SDK checks over a trusted embedding transport.
//! All actual authority/effects stay with the existing runtime, Guard and
//! independent destination. No second router, issuer, socket or retry.
//! AI work, NOT RELEASE, not independently reviewed by a human specialist.
use crate::{
    bindings::BindRequest,
    contracts::{
        ClientAmfCatalogue, ClientAmfError, ClientAmfInvocation, ClientAmfPin, ClientAmfPort,
        ClientAmfProjection, ClientAmfProposal, ClientAmfWorkflow,
    },
    local_runtime::LocalClient,
};
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, ClientAmfError>;

fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| ClientAmfError::Unavailable)
}
fn same_pin(a: &ClientAmfPin, b: &ClientAmfPin) -> bool {
    a.tenant == b.tenant
        && a.app_router == b.app_router
        && a.generation == b.generation
        && a.policy_revision == b.policy_revision
        && a.digest == b.digest
}
fn digest_ok(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn validate(view: &ClientAmfCatalogue, tenant: &str, at: u64) -> Result<()> {
    let pin = &view.pin;
    if pin.tenant != tenant
        || pin.app_router.is_empty()
        || pin.generation == 0
        || pin.policy_revision == 0
        || !digest_ok(&pin.digest)
        || pin.expires_at_unix <= at
        || view.services.len() > crate::amf_adapter::MAX_AMF_SERVICES
        || view.services.len() != view.projections.len()
    {
        return Err(ClientAmfError::Stale);
    }
    let mut services = BTreeSet::new();
    let mut capabilities = BTreeSet::new();
    let mut providers = BTreeSet::new();
    for service in &view.services {
        if !services.insert(service.service_id.as_str())
            || !digest_ok(&service.metadata_digest)
            || service.operations.is_empty()
            || service.operations.len() > crate::amf_adapter::MAX_AMF_OPERATIONS_PER_SERVICE
        {
            return Err(ClientAmfError::Invalid);
        }
        let mut matching = view
            .projections
            .iter()
            .filter(|p| p.service_id == service.service_id);
        let p = matching.next().ok_or(ClientAmfError::Missing)?;
        let expected = crate::amf_adapter::projection_for(
            pin,
            &service.service_id,
            &service.metadata_digest,
            &service.operations,
        )
        .map_err(|_| ClientAmfError::Invalid)?;
        if matching.next().is_some()
            || *p != expected
            || p.tenant != pin.tenant
            || p.app_router != pin.app_router
            || p.catalogue_digest != pin.digest
            || p.catalogue_generation != pin.generation
            || p.metadata_digest != service.metadata_digest
            || p.operation_ids.len() != service.operations.len()
            || !capabilities.insert(&p.capability)
            || !providers.insert(&p.provider)
        {
            return Err(ClientAmfError::Stale);
        }
        let mut ids = BTreeSet::new();
        for op in &service.operations {
            let id = p
                .operation_ids
                .get(&op.name)
                .ok_or(ClientAmfError::Missing)?;
            if !ids.insert(id) {
                return Err(ClientAmfError::Invalid);
            }
        }
    }
    Ok(())
}
fn selected<'a>(
    view: &'a ClientAmfCatalogue,
    service: &str,
    op: &str,
) -> Result<&'a ClientAmfProjection> {
    view.projections
        .iter()
        .find(|p| p.service_id == service && p.operation_ids.contains_key(op))
        .ok_or(ClientAmfError::Missing)
}

impl LocalClient<'_, '_, '_> {
    /// Discover only the current registered app's projected catalogue.
    /// The embedding must authenticate that application's session/router.
    pub fn discover_amf(&self, port: &mut dyn ClientAmfPort) -> Result<ClientAmfCatalogue> {
        let registration = self.registration().map_err(|_| ClientAmfError::Identity)?;
        let view = port.discover()?;
        if view.application != registration.identity
            || view.deployment_revision != registration.deployment_revision
        {
            return Err(ClientAmfError::Identity);
        }
        validate(&view, registration.identity.tenant.as_str(), now()?)?;
        if self.registration().map_err(|_| ClientAmfError::Identity)? != registration {
            return Err(ClientAmfError::Stale);
        }
        Ok(view)
    }

    /// Proposal only. Each named service and operation is checked against
    /// the fresh signed observation; no binding or Guard grant is minted.
    pub fn plan_amf(
        &self,
        port: &mut dyn ClientAmfPort,
        request: &ClientAmfWorkflow<'_>,
    ) -> Result<ClientAmfProposal> {
        let view = self.discover_amf(port)?;
        if !same_pin(&view.pin, request.pin) || request.pin.expires_at_unix <= now()? {
            return Err(ClientAmfError::Stale);
        }
        if request.steps.is_empty() || request.steps.len() > 64 || request.revision == 0 {
            return Err(ClientAmfError::Invalid);
        }
        for step in request.steps {
            selected(&view, &step.service_id, &step.operation)?;
            let service = view
                .services
                .iter()
                .find(|s| s.service_id == step.service_id)
                .ok_or(ClientAmfError::Missing)?;
            if !service
                .operations
                .iter()
                .any(|o| o.name == step.operation && o.effect == step.effect)
            {
                return Err(ClientAmfError::Invalid);
            }
        }
        let definition = crate::amf_adapter::AmfWorkflowDefinition {
            tenant: request.pin.tenant.clone(),
            app_router: request.pin.app_router.clone(),
            workflow_id: request.workflow_id.into(),
            revision: request.revision,
            trigger_event: request.trigger_event.into(),
            steps: request.steps.to_vec(),
        };
        let proposal = port.plan(request)?;
        let plan = proposal.plan();
        // A trusted transport can still return the wrong cached proposal.
        // Require the same digest the canonical per-step Gate consumes.
        if !proposal.matches_definition(&definition)
            || !same_pin(proposal.catalogue_pin(), request.pin)
            || plan.tenant != request.pin.tenant
            || plan.app_router != request.pin.app_router
            || plan.workflow_id != request.workflow_id
            || plan.revision != request.revision
            || plan.trigger_event != request.trigger_event
            || request.pin.expires_at_unix <= now()?
        {
            return Err(ClientAmfError::Stale);
        }
        // Planning may have outlived the app/session or catalogue. A plan
        // never creates a grant; refuse even advisory stale output.
        let after = self.discover_amf(port).map_err(|_| ClientAmfError::Stale)?;
        if !same_pin(&after.pin, request.pin) || request.pin.expires_at_unix <= now()? {
            return Err(ClientAmfError::Stale);
        }
        Ok(proposal)
    }

    /// Invoke a single specific operation through an independently trusted
    /// port. The local scoped binding is freshly obtained and checked, and
    /// a stale grant or catalogue following execution withholds the result.
    /// Canonical Guard and independent destination authority still belong
    /// to the platform. A missing/failed effect is never automatically tried again.
    pub fn invoke_amf(
        &self,
        port: &mut dyn ClientAmfPort,
        request: &ClientAmfInvocation<'_>,
    ) -> Result<Vec<u8>> {
        let view = self.discover_amf(port)?;
        if !same_pin(&view.pin, request.pin)
            || request.expires_at_unix > request.pin.expires_at_unix
            || request.expires_at_unix > view.pin.expires_at_unix
            || request.expires_at_unix <= now()?
        {
            return Err(ClientAmfError::Stale);
        }
        if request.nonce == [0; 16] || request.payload.len() > 65_536 {
            return Err(ClientAmfError::Invalid);
        }
        let p = selected(&view, request.service, request.operation)?;
        let operation = p
            .operation_ids
            .get(request.operation)
            .ok_or(ClientAmfError::Missing)?;
        let binding = self
            .bind(BindRequest {
                capability: &p.capability,
                operation,
            })
            .map_err(|_| ClientAmfError::Binding)?;
        if binding.scope().provider != p.provider
            || binding.scope().operation != *operation
            || binding.scope().resource.is_some()
        {
            return Err(ClientAmfError::Binding);
        }
        self.revalidate_amf_binding(&binding)
            .map_err(|_| ClientAmfError::Binding)?;
        let result = port.invoke(&binding, request).map_err(|e| match e {
            ClientAmfError::Denied => ClientAmfError::Denied,
            _ => ClientAmfError::OutcomeWithheld,
        })?;
        self.revalidate_amf_binding(&binding)
            .map_err(|_| ClientAmfError::OutcomeWithheld)?;
        let after = self
            .discover_amf(port)
            .map_err(|_| ClientAmfError::OutcomeWithheld)?;
        if !same_pin(&after.pin, request.pin)
            || now().map_err(|_| ClientAmfError::OutcomeWithheld)? >= request.expires_at_unix
            || result.len() > 65_536
        {
            return Err(ClientAmfError::OutcomeWithheld);
        }
        Ok(result)
    }
}
