use super::ProviderKind;

/// Whose mark a model wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brand {
    OpenAi,
    Claude,
    Gemini,
    OpenRouter,
    X,
    DeepSeek,
    Qwen,
    Mistral,
    Meta,
    Kimi,
    MiniMax,
    Perplexity,
    Zai,
    /// The marks of three installed commands; no model id leads to them.
    Grok,
    Cursor,
    OpenCode,
}

/// The first hit wins: the `vendor/` prefix of a router's id, or the family name of a bare one.
const NEEDLES: &[(Brand, &[&str])] = &[
    (Brand::Claude, &["anthropic", "claude"]),
    (Brand::OpenAi, &["openai", "gpt", "chatgpt", "codex"]),
    (Brand::Gemini, &["google", "gemini", "gemma"]),
    (Brand::X, &["x-ai", "xai", "grok"]),
    (Brand::DeepSeek, &["deepseek"]),
    (Brand::Qwen, &["qwen", "qwq", "alibaba"]),
    (Brand::Mistral, &["mistral", "mixtral", "codestral", "magistral", "devstral", "ministral"]),
    (Brand::Meta, &["meta-llama", "meta/", "llama"]),
    (Brand::Kimi, &["moonshot", "kimi"]),
    (Brand::MiniMax, &["minimax"]),
    (Brand::Perplexity, &["perplexity", "sonar"]),
    (Brand::Zai, &["z-ai", "zai", "zhipu", "glm"]),
    (Brand::OpenRouter, &["openrouter"]),
];

impl Brand {
    pub fn raw(self) -> &'static str {
        [
            "openai", "claude", "gemini", "openrouter", "x", "deepseek", "qwen", "mistral", "meta", "kimi", "minimax",
            "perplexity", "zai", "grok", "cursor", "opencode",
        ][self as usize]
    }
    /// A vendor's endpoint names the brand; a router only knows it by the model's id.
    pub fn of(provider: ProviderKind, model: &str) -> Option<Self> {
        match provider {
            ProviderKind::OpenAi => Some(Self::OpenAi),
            ProviderKind::Anthropic => Some(Self::Claude),
            ProviderKind::Gemini => Some(Self::Gemini),
            ProviderKind::OpenRouter | ProviderKind::Compatible => Self::of_model(model),
        }
    }
    pub fn of_model(model: &str) -> Option<Self> {
        let id = model.to_lowercase();
        if let Some((brand, _)) = NEEDLES.iter().find(|(_, hits)| hits.iter().any(|h| id.contains(h))) {
            return Some(*brand);
        }
        // The o-series (`o3`, `o4-mini`, `openai/o1`) is too short to search for inside a name.
        let family = id.rsplit('/').next().unwrap_or(&id);
        let rest = ["o1", "o3", "o4"].iter().find_map(|o| family.strip_prefix(o))?;
        (rest.is_empty() || rest.starts_with('-')).then_some(Self::OpenAi)
    }
}
