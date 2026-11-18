//! FreeLLMApis-inspired curated provider catalog and idempotent DB seeder.

use serde_json::{json, Value};
use sqlx::{types::Json, PgPool};

pub struct PresetProvider {
    pub key: &'static str,
    pub display_name: &'static str,
    pub base_url: &'static str,
    pub tier: &'static str,
    pub rate_limit_note: &'static str,
    pub signup_url: &'static str,
    pub models: &'static [&'static str],
    /// Protocol the provider speaks: "openai" (default) or "anthropic".
    pub protocol: &'static str,
}

impl PresetProvider {
    pub fn capabilities_json(&self) -> Value {
        json!({
            "base_url": self.base_url,
            "models": self.models,
            "tier": self.tier,
            "rate_limit_note": self.rate_limit_note,
            "signup_url": self.signup_url,
            "protocol": self.protocol,
            "preset": true,
        })
    }
}

pub const PRESET_PROVIDERS: &[PresetProvider] = &[
    // ── Free-tier providers ──────────────────────────────────────────────────
    PresetProvider {
        key: "gemini",
        display_name: "Google AI Studio (Gemini)",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        tier: "free",
        rate_limit_note: "15 RPM · 1,500 RPD · 1M context",
        signup_url: "https://aistudio.google.com/apikey",
        models: &["gemini-2.5-flash", "gemini-2.5-pro", "gemini-2.0-flash"],
        protocol: "openai",
    },
    PresetProvider {
        key: "groq",
        display_name: "Groq Cloud (LPU Free)",
        base_url: "https://api.groq.com/openai/v1",
        tier: "free",
        rate_limit_note: "30 RPM · 14,400 RPD",
        signup_url: "https://console.groq.com/keys",
        models: &[
            "llama-3.3-70b-versatile",
            "llama-3.1-8b-instant",
            "qwen-qwq-32b",
        ],
        protocol: "openai",
    },
    PresetProvider {
        key: "cerebras",
        display_name: "Cerebras Inference",
        base_url: "https://api.cerebras.ai/v1",
        tier: "free",
        rate_limit_note: "30 RPM · 1M tokens/day free",
        signup_url: "https://cloud.cerebras.ai",
        models: &["llama-3.3-70b", "qwen-3-32b"],
        protocol: "openai",
    },
    PresetProvider {
        key: "sambanova",
        display_name: "SambaNova Cloud",
        base_url: "https://api.sambanova.ai/v1",
        tier: "free",
        rate_limit_note: "10 RPM · 400 RPD free",
        signup_url: "https://cloud.sambanova.ai",
        models: &[
            "Meta-Llama-3.3-70B-Instruct",
            "DeepSeek-R1-Distill-Llama-70B",
            "Qwen2.5-72B-Instruct",
        ],
        protocol: "openai",
    },
    PresetProvider {
        key: "cohere",
        display_name: "Cohere (Trial)",
        base_url: "https://api.cohere.com/compatibility/v1",
        tier: "free",
        rate_limit_note: "20 RPM · 1,000 RPD trial",
        signup_url: "https://dashboard.cohere.com/api-keys",
        models: &["command-r-plus-08-2024", "command-r-08-2024"],
        protocol: "openai",
    },
    PresetProvider {
        key: "mistral",
        display_name: "Mistral La Plateforme",
        base_url: "https://api.mistral.ai/v1",
        tier: "free",
        rate_limit_note: "1 RPS · 500K TPM Experiment tier",
        signup_url: "https://console.mistral.ai/api-keys",
        models: &["codestral-latest", "mistral-small-latest"],
        protocol: "openai",
    },
    PresetProvider {
        key: "github-models",
        display_name: "GitHub Models",
        base_url: "https://models.inference.ai.azure.com",
        tier: "free",
        rate_limit_note: "10–15 RPM via GitHub PAT",
        signup_url: "https://github.com/marketplace/models",
        models: &["gpt-4o", "gpt-4o-mini", "DeepSeek-R1"],
        protocol: "openai",
    },
    // ── Freemium providers ───────────────────────────────────────────────────
    PresetProvider {
        key: "openrouter",
        display_name: "OpenRouter (Free & Paid)",
        base_url: "https://openrouter.ai/api/v1",
        tier: "freemium",
        rate_limit_note: "20 RPM · :free models zero-cost",
        signup_url: "https://openrouter.ai/keys",
        models: &[
            "deepseek/deepseek-chat-v3-0324:free",
            "qwen/qwen3-235b-a22b:free",
            "meta-llama/llama-3.3-70b-instruct:free",
        ],
        protocol: "openai",
    },
    PresetProvider {
        key: "nvidia-nim",
        display_name: "NVIDIA NIM",
        base_url: "https://integrate.api.nvidia.com/v1",
        tier: "freemium",
        rate_limit_note: "40 RPM developer credits",
        signup_url: "https://build.nvidia.com",
        models: &["deepseek-ai/deepseek-r1", "meta/llama-3.3-70b-instruct"],
        protocol: "openai",
    },
    PresetProvider {
        key: "cloudflare-ai",
        display_name: "Cloudflare Workers AI",
        base_url: "https://api.cloudflare.com/client/v4/accounts/ACCOUNT_ID/ai/v1",
        tier: "freemium",
        rate_limit_note: "10,000 neurons/day free tier",
        signup_url: "https://dash.cloudflare.com",
        models: &[
            "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
            "@cf/deepseek-ai/deepseek-r1-distill-qwen-32b",
        ],
        protocol: "openai",
    },
    // ── Paid providers ───────────────────────────────────────────────────────
    PresetProvider {
        key: "openai",
        display_name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        tier: "paid",
        rate_limit_note: "Tier-based RPM/TPM",
        signup_url: "https://platform.openai.com/api-keys",
        models: &["gpt-4o", "gpt-4o-mini", "o3-mini"],
        protocol: "openai",
    },
    PresetProvider {
        key: "anthropic",
        display_name: "Anthropic (Direct)",
        base_url: "https://api.anthropic.com/v1",
        tier: "paid",
        rate_limit_note: "Tier-based RPM/TPM",
        signup_url: "https://console.anthropic.com/settings/keys",
        models: &["claude-sonnet-4-5", "claude-haiku-4-5", "claude-opus-4-5"],
        // Note: requests to this provider are proxied through the Anthropic
        // protocol adapter (anthropic.rs). The registry checks capabilities_json
        // "protocol" = "anthropic" to route accordingly.
        protocol: "anthropic",
    },
    PresetProvider {
        key: "deepseek",
        display_name: "DeepSeek",
        base_url: "https://api.deepseek.com/v1",
        tier: "paid",
        rate_limit_note: "No fixed RPM cap · low-cost cache",
        signup_url: "https://platform.deepseek.com/api_keys",
        models: &["deepseek-chat", "deepseek-reasoner"],
        protocol: "openai",
    },
    PresetProvider {
        key: "xai",
        display_name: "xAI Grok",
        base_url: "https://api.x.ai/v1",
        tier: "paid",
        rate_limit_note: "$25 free credits for new accounts",
        signup_url: "https://console.x.ai",
        models: &["grok-3-mini", "grok-3"],
        protocol: "openai",
    },
    // ── Local providers ──────────────────────────────────────────────────────
    PresetProvider {
        key: "ollama",
        display_name: "Ollama / Local vLLM",
        base_url: "http://localhost:11434/v1",
        tier: "local",
        rate_limit_note: "Local hardware · unlimited",
        signup_url: "https://ollama.com",
        models: &["qwen2.5-coder:14b", "llama3.2"],
        protocol: "openai",
    },
    PresetProvider {
        key: "lmstudio",
        display_name: "LM Studio (Local)",
        base_url: "http://localhost:1234/v1",
        tier: "local",
        rate_limit_note: "Local hardware · unlimited",
        signup_url: "https://lmstudio.ai",
        models: &["local-model"],
        protocol: "openai",
    },
];

/// Idempotently seed the curated FreeLLMApis / OmniRoute preset providers into `ai_hub_providers`.
/// New providers are inserted; existing ones (matched by key) are left untouched so manual
/// edits to the catalog are preserved across reseeds.
pub async fn seed_preset_providers(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let mut inserted = 0u64;
    for preset in PRESET_PROVIDERS {
        let caps = preset.capabilities_json();
        let res = sqlx::query(
            "INSERT INTO ai_hub_providers (key, display_name, enabled, capabilities_json) \
             VALUES ($1, $2, TRUE, $3) \
             ON CONFLICT (key) DO NOTHING",
        )
        .bind(preset.key)
        .bind(preset.display_name)
        .bind(Json(caps))
        .execute(pool)
        .await?;
        inserted += res.rows_affected();
    }
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_expose_valid_base_urls_and_models() {
        for p in PRESET_PROVIDERS {
            assert!(!p.key.is_empty(), "empty key: {}", p.key);
            assert!(p.base_url.starts_with("http"), "bad base_url: {}", p.key);
            assert!(!p.models.is_empty(), "no models: {}", p.key);
            assert!(
                p.protocol == "openai" || p.protocol == "anthropic",
                "unknown protocol '{}' for {}",
                p.protocol,
                p.key
            );
            let caps = p.capabilities_json();
            assert_eq!(caps["base_url"], p.base_url);
            assert_eq!(caps["tier"], p.tier);
            assert_eq!(caps["protocol"], p.protocol);
        }
    }

    #[test]
    fn preset_count_matches_catalog() {
        // 7 free + 3 freemium + 4 paid + 2 local = 16
        assert_eq!(PRESET_PROVIDERS.len(), 16);
    }

    #[test]
    fn all_keys_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for p in PRESET_PROVIDERS {
            assert!(seen.insert(p.key), "duplicate key: {}", p.key);
        }
    }
}
