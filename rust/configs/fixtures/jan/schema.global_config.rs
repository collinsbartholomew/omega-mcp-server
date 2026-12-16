// EXCERPT of src-tauri/src/core/agent/global_config.rs from github.com/janhq/jan
// (Apache-2.0).
//
// The struct is the schema of record for ~/.jan/config.toml: a flat settings
// header, then a map of provider tables. A missing file is an empty provider
// set, not an error.

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct GlobalConfigToml {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    smol_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sandbox: Option<bool>,
    #[serde(default)]
    providers: HashMap<String, GlobalProviderEntry>,
}

// The template the file ships with, recording the provider table's keys:
// [providers.my-provider]
// api_key = "sk-..."
// base_url = "https://api.example.com/v1"
// models = ["my-model"]
// headers = { "X-Team" = "infra" }
