//! Provider registry: builds live [`LlmProvider`] instances from DB config.

use crate::credentials;
use crate::openai::OpenAiCompatibleProvider;
use crate::provider::LlmProvider;
use crate::repo::{self, Provider};
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;

pub type ProviderRegistry = HashMap<String, Arc<dyn LlmProvider>>;

/// Resolve a stored credential reference (`env://VAR`, `secret://NAME`, or
/// `secret://enc:v1:...`) into a usable secret.
pub fn resolve_secret(secret_ref: &str) -> Option<String> {
    credentials::resolve_secret(secret_ref)
}

/// Build an OpenAI-compatible provider instance for `provider` using `account_id`.
pub async fn build_provider(
    pool: &PgPool,
    provider: &Provider,
    account_id: i32,
) -> Option<Arc<dyn LlmProvider>> {
    let credential = repo::get_credential(pool, account_id).await.ok()??;
    let api_key = credentials::resolve_secret_with_pool(pool, &credential.secret_ref).await?;
    let base_url = provider
        .base_url()
        .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
    Some(Arc::new(OpenAiCompatibleProvider::new(
        provider.key.clone(),
        base_url,
        api_key,
    )))
}

/// Build a registry of provider key -> live client from enabled providers that
/// have at least one account with a resolvable credential.
pub async fn build_registry(pool: &PgPool) -> ProviderRegistry {
    let mut registry = ProviderRegistry::new();
    let providers = match repo::list_enabled_providers(pool).await {
        Ok(providers) => providers,
        Err(err) => {
            tracing::warn!("ai_hub: failed to list providers: {err}");
            return registry;
        }
    };
    for provider in providers {
        let accounts: Vec<(i32,)> = match sqlx::query_as(
            "SELECT id FROM ai_hub_provider_accounts WHERE provider_id = $1 AND enabled = TRUE ORDER BY id ASC",
        )
        .bind(provider.id)
        .fetch_all(pool)
        .await
        {
            Ok(rows) => rows,
            Err(_) => continue,
        };
        for (account_id,) in accounts {
            if let Some(client) = build_provider(pool, &provider, account_id).await {
                registry.insert(provider.key.clone(), client);
                break;
            }
        }
    }
    registry
}
