//! Side-by-side provider-config parity: the same personal store fixture that the
//! TypeScript provider runtime read (`legacy/packages/services/test/providerConfigParity.test.ts`,
//! archived 2026-11-10) must resolve to the same provider, model, endpoint and API
//! key in the native host.
//!
//! This is the Rust half of a shared fixture, not a hand-written mock: both readers
//! parse `tests/fixtures/provider-config-parity.json`. The archived TypeScript test
//! is the frozen expectation; it is not executed from this crate.

use std::path::PathBuf;

use nc_code_host::provider_handoff::{resolve_from_files, ProviderHandoff};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("provider-config-parity.json")
}

#[test]
fn native_host_reads_the_shared_typescript_provider_store() {
    match resolve_from_files(Some(&fixture()), None) {
        ProviderHandoff::Resolved(config) => {
            assert_eq!(config.provider_id.as_deref(), Some("parity-provider"));
            assert_eq!(config.kind, "openai-compatible");
            assert_eq!(config.base_url, "https://provider.example/v1");
            assert_eq!(config.api_key, "test-only-key");
            assert_eq!(config.model, "parity-model");
            assert_eq!(config.auth_style.as_deref(), Some("bearer"));
        }
        ProviderHandoff::Unavailable(reason) => {
            panic!("shared provider fixture did not resolve: {reason}")
        }
    }
}

#[test]
fn missing_store_is_a_named_unavailable_not_a_silent_default() {
    let missing = fixture().with_file_name("provider-config-parity-missing.json");
    assert!(!missing.exists());
    match resolve_from_files(Some(&missing), None) {
        ProviderHandoff::Unavailable(reason) => assert!(reason.contains("no provider entries")),
        ProviderHandoff::Resolved(config) => panic!("missing store resolved to {config:?}"),
    }
}
