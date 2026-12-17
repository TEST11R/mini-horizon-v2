use mini_horizon_v2::contracts::{
    CapabilityDescriptor, CapabilityId, ClientDescriptor, ClientId, DescriptorError,
    ProviderDescriptor, ProviderId, PublisherId, SupportedVersions, TenantId, Version,
};
use mini_horizon_v2::registry::{Catalogues, RegistryError};
use std::num::{NonZeroU32, NonZeroU64};

fn ver(major: u32, minor: u32) -> Version {
    Version {
        major: NonZeroU32::new(major).unwrap(),
        minor,
        patch: 0,
    }
}

fn client() -> ClientDescriptor {
    ClientDescriptor {
        id: ClientId::new("test.client").unwrap(),
        publisher: PublisherId::new("test.publisher").unwrap(),
        manifest_version: ver(1, 0),
    }
}

fn provider(id: &str, capability: &CapabilityId, major: u32) -> ProviderDescriptor {
    ProviderDescriptor {
        id: ProviderId::new(id).unwrap(),
        implementation_version: ver(1, 0),
        capability: capability.clone(),
        supports: SupportedVersions::new(ver(major, 0).major, 0, 2).unwrap(),
    }
}

#[test]
fn rejects_malformed_ids_and_reversed_ranges() {
    for bad in ["", "A", "a..b", "a-", "9a", "a/b", "a b", "é"] {
        assert_eq!(ClientId::new(bad), Err(DescriptorError::InvalidId), "{bad}");
    }
    assert_eq!(
        ClientId::new(&"x".repeat(129)),
        Err(DescriptorError::InvalidId)
    );
    assert_eq!(
        SupportedVersions::new(ver(1, 0).major, 2, 1),
        Err(DescriptorError::InvalidVersionRange)
    );
}

#[test]
fn client_registration_is_scoped_and_duplicates_are_rejected() {
    let mut catalogues = Catalogues::default();
    let a = TenantId::new("a").unwrap();
    let b = TenantId::new("b").unwrap();
    let d = client();
    catalogues.register_client(&a, d.clone()).unwrap();
    assert!(catalogues.client(&b, &d.id).is_none());
    assert_eq!(
        catalogues.register_client(&a, d.clone()),
        Err(RegistryError::Duplicate)
    );
    assert!(catalogues.register_client(&b, d).is_ok());
}

#[test]
fn app_catalogue_caps_new_records_without_blocking_scoped_replacements() {
    let mut catalogues = Catalogues::default();
    let tenant = TenantId::new("tenant.a").unwrap();
    let neighbor = TenantId::new("tenant.b").unwrap();
    let make = |n| ClientDescriptor {
        id: ClientId::new(&format!("fixture.app{n}")).unwrap(),
        ..client()
    };
    for n in 0..256 {
        catalogues.register_client(&tenant, make(n)).unwrap();
    }
    assert_eq!(
        catalogues.register_client(&tenant, make(256)),
        Err(RegistryError::LimitReached)
    );
    assert!(catalogues.client(&tenant, &make(256).id).is_none());
    assert_eq!(
        catalogues.register_client(&tenant, make(0)),
        Err(RegistryError::Duplicate)
    );
    let mut replacement = make(0);
    replacement.manifest_version = ver(1, 2);
    assert_eq!(
        catalogues.update_client(&tenant, NonZeroU64::MIN, replacement.clone()),
        Ok(NonZeroU64::new(2).unwrap())
    );
    assert_eq!(
        catalogues
            .client(&tenant, &replacement.id)
            .unwrap()
            .descriptor,
        replacement
    );
    catalogues.register_client(&neighbor, make(0)).unwrap();
    assert_eq!(
        catalogues.client(&neighbor, &make(0).id).unwrap().revision,
        NonZeroU64::MIN
    );

    // Fill the remaining global allowance without borrowing the first
    // tenant's quota. An unseen tenant can use a slot until the total cap.
    for t in 0..14 {
        let scope = TenantId::new(&format!("fixture.tenant{t}")).unwrap();
        for n in 0..256 {
            catalogues.register_client(&scope, make(n)).unwrap();
        }
    }
    for n in 1..256 {
        catalogues.register_client(&neighbor, make(n)).unwrap();
    }
    let unseen = TenantId::new("fixture.extra").unwrap();
    assert_eq!(
        catalogues.register_client(&unseen, make(0)),
        Err(RegistryError::LimitReached)
    );
    assert!(catalogues.client(&unseen, &make(0).id).is_none());
    assert_eq!(
        catalogues.register_client(&neighbor, make(0)),
        Err(RegistryError::Duplicate)
    );
}

#[test]
fn stale_client_revision_cannot_overwrite_current_metadata() {
    let mut catalogues = Catalogues::default();
    let tenant = TenantId::new("a").unwrap();
    let original = client();
    catalogues
        .register_client(&tenant, original.clone())
        .unwrap();
    let mut new = original.clone();
    new.manifest_version = ver(1, 1);
    let revision = catalogues
        .update_client(&tenant, NonZeroU64::MIN, new.clone())
        .unwrap();
    assert_eq!(revision.get(), 2);
    assert_eq!(
        catalogues.update_client(&tenant, NonZeroU64::MIN, original),
        Err(RegistryError::StaleRevision)
    );
    assert_eq!(catalogues.client(&tenant, &new.id).unwrap().descriptor, new);
}

#[test]
fn scoped_provider_index_excludes_rejected_aliases_and_preserves_order() {
    let mut catalogues = Catalogues::default();
    let a = TenantId::new("tenant.a").unwrap();
    let b = TenantId::new("tenant.b").unwrap();
    let one = CapabilityId::new("fixture.one").unwrap();
    let two = CapabilityId::new("fixture.two").unwrap();
    for scope in [&a, &b] {
        for capability in [&one, &two] {
            catalogues
                .register_capability(
                    scope,
                    CapabilityDescriptor {
                        id: capability.clone(),
                        contract_version: ver(1, 1),
                        dependencies: Default::default(),
                    },
                )
                .unwrap();
        }
    }
    catalogues
        .register_provider(&a, provider("p.shared", &one, 1))
        .unwrap();
    catalogues
        .register_provider(&a, provider("p.first", &one, 1))
        .unwrap();
    catalogues
        .register_provider(&b, provider("p.shared", &two, 1))
        .unwrap();
    assert_eq!(
        catalogues.register_provider(&a, provider("p.shared", &two, 1)),
        Err(RegistryError::Duplicate)
    );
    assert_eq!(
        catalogues.register_provider(&a, provider("p.refused", &two, 2)),
        Err(RegistryError::IncompatibleContract)
    );
    assert_eq!(catalogues.providers_for(&a, &two).count(), 0);
    catalogues
        .register_provider(&a, provider("p.local", &two, 1))
        .unwrap();
    let ids = |scope, capability| {
        catalogues
            .providers_for(scope, capability)
            .map(|record| record.descriptor.id.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&a, &one), ["p.first", "p.shared"]);
    assert_eq!(ids(&a, &two), ["p.local"]);
    assert!(ids(&b, &one).is_empty());
    assert_eq!(ids(&b, &two), ["p.shared"]);
}

#[test]
fn provider_discovery_checks_catalogue_scope_and_compatibility() {
    let mut catalogues = Catalogues::default();
    let a = TenantId::new("a").unwrap();
    let b = TenantId::new("b").unwrap();
    let id = CapabilityId::new("test.echo").unwrap();
    catalogues
        .register_capability(
            &a,
            CapabilityDescriptor {
                id: id.clone(),
                contract_version: ver(1, 2),
                dependencies: Default::default(),
            },
        )
        .unwrap();
    assert_eq!(
        catalogues.register_provider(&b, provider("p.cross", &id, 1)),
        Err(RegistryError::Missing)
    );
    assert_eq!(
        catalogues.register_provider(&a, provider("p.incompatible", &id, 2)),
        Err(RegistryError::IncompatibleContract)
    );
    for name in ["p.z", "p.a"] {
        catalogues
            .register_provider(&a, provider(name, &id, 1))
            .unwrap();
    }
    assert_eq!(
        catalogues.register_provider(&a, provider("p.a", &id, 1)),
        Err(RegistryError::Duplicate)
    );
    assert_eq!(catalogues.providers_for(&b, &id).count(), 0);
    assert_eq!(
        catalogues
            .providers_for(&a, &id)
            .map(|p| p.descriptor.id.as_str())
            .collect::<Vec<_>>(),
        ["p.a", "p.z"]
    );
}
