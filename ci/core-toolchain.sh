# Sourced by the core and reproducibility checks. SSDB/Terminal use their own pin.
check_core_toolchain() {
    expected=1.85.0
    cargo_banner=$(cargo --version) || return 1
    rustc_banner=$("${RUSTC:-rustc}" --version) || return 1
    case "$cargo_banner" in
        "cargo $expected"|"cargo $expected "*) ;;
        *) printf '%s\n' "Expected Cargo $expected; found: $cargo_banner" >&2; return 1 ;;
    esac
    case "$rustc_banner" in
        "rustc $expected"|"rustc $expected "*) ;;
        *) printf '%s\n' "Expected Rust $expected; found: $rustc_banner" >&2; return 1 ;;
    esac
}
