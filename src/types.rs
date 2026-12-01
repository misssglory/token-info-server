use serde::{Deserialize, Serialize};
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TokenInfo {
    pub chain: String,
    pub context: String,
    pub decimals: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub long_label: Option<String>,
    pub provider: String,
    /// Effective configured RPC endpoint for the resolved EVM chain (redacted if keyed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpc_provider: Option<String>,
    /// Where the effective RPC setting came from: shell_env, dotenv, config.toml, or fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpc_config_source: Option<String>,
    /// RPC endpoint actually contacted during THIS lookup. Null on cache/known/native hits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpc_provider_used: Option<String>,
    /// All EVM RPC endpoints attempted during a failed automatic chain lookup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rpc_providers_attempted: Vec<String>,
    /// Populated only when no token metadata could be resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup_attempted_chains: Option<Vec<String>>,
    /// Per-provider errors for an unsuccessful lookup, including RPC failures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lookup_provider_errors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub twitter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub telegram: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_cap_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_cap_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer_profile: Option<String>,
}

// Add a helper method to create basic TokenInfo
impl TokenInfo {
    pub fn basic(
        chain: String,
        context: String,
        label: Option<String>,
        long_label: Option<String>,
        decimals: u8,
        provider: String,
    ) -> Self {
        Self {
            chain,
            context,
            decimals,
            label,
            long_label,
            provider,
            rpc_provider: None,
            rpc_config_source: None,
            rpc_provider_used: None,
            rpc_providers_attempted: Vec::new(),
            lookup_error: None,
            lookup_attempted_chains: None,
            lookup_provider_errors: Vec::new(),
            description: None,
            image_base64: None,
            image_url: None,
            website: None,
            twitter: None,
            telegram: None,
            og: None,
            market_cap_usd: None,
            market_cap_text: None,
            developer_name: None,
            developer_id: None,
            developer_profile: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TokenSearchRequest {
    pub query: String,
    pub chain: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TokenSearchResult {
    pub address: String,
    pub chain: String,
    pub label: String,
    pub long_label: Option<String>,
    pub decimals: u8,
    pub provider: String,
    pub similarity: Option<f64>,
    #[serde(default)]
    pub og: Option<bool>,
    #[serde(default)]
    pub market_cap_usd: Option<f64>,
    #[serde(default)]
    pub developer_name: Option<String>,
}

// TG Command for TCP endpoint
#[derive(Debug, Serialize, Deserialize)]
pub struct TgCommand {
    pub command: String,
    pub params: TgCommandParams,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TgCommandParams {
    pub mint: String,
    pub symbol: Option<String>,
    pub chain: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("HTTP request failed: {0}")]
    HttpError(String),
    #[error("Invalid address format: {0}")]
    InvalidAddress(String),
    #[error("Token not found")]
    NotFound,
    #[error("Chain error: {0}")]
    ChainError(String),
    #[error("Provider not configured for chain: {0}")]
    NotConfigured(String),
}

#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub name: String,
    pub chain: String,
    pub priority: u8,
    pub enabled: bool,
}
