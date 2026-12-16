use mini_horizon_v2::Placement;

#[test]
fn public_api_selects_the_native_host_by_default() {
    assert!(matches!(Placement::default(), Placement::NativeHost));
}
