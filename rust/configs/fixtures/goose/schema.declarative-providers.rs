// EXCERPT of the vendored goose fixtures omega/tests/clientconf/goose/
// (declarative_providers.rs, provider-types-base.rs), which were fetched from
// github.com/aaif-goose/goose main and pinned in omega/tests/clientconf/.pin.
//
// A goose custom provider is one JSON file per provider under
// <config dir>/custom_providers/. Its shape is DeclarativeProviderConfig, which
// lives in the oi_kit_providers crate (oi-kit-providers/src/declarative.rs) and
// is re-exported here; the model metadata and the credential-key description
// below come from oi-kit-provider-types/src/base.rs and are the part a writer
// has to get right.

pub use oi_kit_providers::declarative::*;

// Path resolution: the custom_providers directory is the config directory plus
// "custom_providers", so on Linux and macOS it is ~/.config/goose/custom_providers
// (documentation/docs/guides/config-files.md records ~/.config/goose for
// config.yaml on macOS/Linux and %APPDATA%\Block\goose\config on Windows).
pub fn custom_providers_dir() -> std::path::PathBuf {
    Paths::config_dir().join("custom_providers")
}

pub struct LoadedProvider {
    pub config: DeclarativeProviderConfig,
}

// oi-kit-provider-types/src/base.rs -- CredentialKey / ConfigKey: goose reads
// the *name* of an environment variable, never a literal key.
pub struct ConfigKey {
    pub name: String,
    pub required: bool,
    pub secret: bool,
    pub default: Option<String>,
    pub oauth_flow: bool,
    pub device_code_flow: bool,
    pub primary: bool,
}

// oi-kit-provider-types/src/base.rs -- ModelInfo: the per-model metadata a
// custom provider file carries.
pub struct ModelInfo {
    pub name: String,
    pub resolved_model: Option<String>,
    pub context_limit: Option<usize>,
    pub input_token_cost: Option<f64>,
    pub output_token_cost: Option<f64>,
    pub currency: Option<String>,
    pub supports_cache_control: Option<bool>,
    #[serde(default)]
    pub reasoning: bool,
    pub supports_vision: Option<bool>,
}
