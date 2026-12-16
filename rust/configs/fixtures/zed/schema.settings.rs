// EXCERPT of crates/language_models/src/settings.rs and
// crates/language_models/src/provider/open_ai_compatible.rs from
// github.com/zed-industries/zed.
//
// This is the struct surface Zed deserializes settings.json into: the
// `language_models` root key holds a map of provider id -> settings, and an
// openai_compatible entry carries `api_url` plus `available_models`. There is
// no JSON Schema file in the repository; the structs are the schema of record
// (they are what `settings::from_settings` fills).

#[derive(Debug, RegisterSetting)]
pub struct AllLanguageModelSettings {
    pub openai_compatible: HashMap<Arc<str>, OpenAiCompatibleSettings>,
    // ... the other eleven provider families (anthropic, bedrock, google,
    // ollama, openai, ...) are omitted from this excerpt: they are not the
    // surface a custom OpenAI-compatible endpoint is registered under.
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct OpenAiCompatibleSettings {
    pub api_url: String,
    pub available_models: Vec<AvailableModel>,
    pub custom_headers: CustomHeaders,
}

// From crates/language_models/src/provider/open_ai_compatible.rs:
pub use settings::OpenAiCompatibleAvailableModel as AvailableModel;
pub use settings::OpenAiCompatibleModelCapabilities as ModelCapabilities;
