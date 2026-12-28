//! Mini Horizon V2's initial execution vocabulary. No operation is executed by
//! this foundation; a target is not an authorization decision.

/// A requested placement. Remote requests are not actionable in Build 0.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Placement {
    /// The runtime's own host, not a worker catalogue entry.
    #[default]
    NativeHost,
}

#[cfg(test)]
mod tests {
    use super::Placement;

    #[test]
    fn default_placement_is_native_host() {
        assert_eq!(Placement::default(), Placement::NativeHost);
    }
}

pub mod amf_adapter;
pub mod amf_client;
pub mod bindings;
pub mod bootstrap;
pub mod contracts;
pub mod local_runtime;
pub mod native_host;
pub mod provider_package;
pub mod provider_wire;
pub mod recovery;
pub mod registry;
pub mod tasks;
