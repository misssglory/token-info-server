use std::sync::{Arc, Weak};
use std::collections::HashMap;
use once_cell::sync::Lazy;
use tokio::sync::Mutex;

// Singleflight across TCP requests and Pons background enrichment.
// Store Weak refs so per-token locks do not accumulate indefinitely.
static INFLIGHT: Lazy<Mutex<HashMap<String, Weak<Mutex<()>>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

async fn token_lock(key: String) -> Arc<Mutex<()>> {
    let mut table = INFLIGHT.lock().await;
    if table.len() > 4096 { table.retain(|_, lock| lock.strong_count() > 0); }
    if let Some(lock) = table.get(&key).and_then(Weak::upgrade) { return lock; }
    let lock = Arc::new(Mutex::new(()));
    table.insert(key, Arc::downgrade(&lock));
    lock
}

use crate::providers::TokenProvider;
use crate::types::TokenInfo;
use crate::cache::PostgresCache;
use crate::tcp_forwarder::TcpForwarder;
use tracing::{info, warn, debug};
use anyhow::Result;

fn with_rpc_context(providers: &[Arc<dyn TokenProvider>], mut info: TokenInfo, actual_rpc: bool) -> TokenInfo {
    if let Some(provider) = providers.iter().find(|p| p.chain() == info.chain && p.rpc_endpoint().is_some()) {
        info.rpc_provider = provider.rpc_endpoint().map(crate::rpc_display::redacted);
        info.rpc_config_source = provider.rpc_config_source().map(str::to_owned);
    }
    // Historical cache entries must never claim that this request made an RPC call.
    if !actual_rpc { info.rpc_provider_used = None; }
    info
}

fn blank(chain: &str, address: &str) -> TokenInfo {
    TokenInfo::basic(chain.into(), address.into(), None, None, 0, "none".into())
}

fn unresolved(chain: &str, address: &str, reason: &str, attempted: &[&str]) -> TokenInfo {
    let mut result = blank(chain, address);
    result.lookup_error = Some(reason.to_owned());
    result.lookup_attempted_chains = Some(attempted.iter().map(|s| (*s).to_owned()).collect());
    result
}

fn native_eth(chain: &str, address: &str) -> TokenInfo {
    TokenInfo::basic(
        chain.to_owned(),
        address.to_owned(),
        Some("ETH".to_owned()),
        Some("Ether".to_owned()),
        18,
        "native-default".to_owned(),
    )
}

fn is_zero_address(address: &str) -> bool {
    is_evm(address) && address[2..].bytes().all(|b| b == b'0')
}

fn is_evm(address: &str) -> bool {
    address.len() == 42 && address.starts_with("0x") && address[2..].chars().all(|c| c.is_ascii_hexdigit())
}
fn is_solana(address: &str) -> bool {
    (32..=44).contains(&address.len()) && !address.starts_with("0x") &&
    address.bytes().all(|b| matches!(b, b'1'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P'..=b'Z' | b'a'..=b'k' | b'm'..=b'z'))
}

pub async fn lookup_token(
    providers: &[Arc<dyn TokenProvider>],
    address: &str,
    chain_hint: Option<&str>,
    cache: Option<&PostgresCache>,
    forwarder: Option<&TcpForwarder>,
) -> Result<TokenInfo> {
    let chain_hint = chain_hint.map(|s| s.to_ascii_lowercase());
    // The zero address is the native-asset sentinel used by callers across EVM
    // chains, not a contract to probe via ERC-20 RPC. Resolve it consistently
    // even when automatic chain detection would otherwise return "unknown".
    if is_zero_address(address) {
        let chain = match chain_hint.as_deref() {
            Some("eth" | "1" | "ethereum") => "ethereum",
            Some("bnb" | "56" | "bsc") => "bsc",
            Some("robinhood" | "robinhood-chain" | "4663") => "robinhood",
            Some("elysium" | "el" | "99901") => "elysium",
            Some(other) => other,
            None => "ethereum",
        };
        return Ok(with_rpc_context(providers, native_eth(chain, address), false));
    }
    let chains: Vec<&str> = match chain_hint.as_deref() {
        Some("robinhood" | "robinhood-chain" | "4663") if is_evm(address) => vec!["robinhood"],
        Some("ethereum" | "eth" | "1") if is_evm(address) => vec!["ethereum"],
        Some("bsc" | "bnb" | "56") if is_evm(address) => vec!["bsc"],
        Some("elysium" | "el" | "99901") if is_evm(address) => vec!["elysium"],
        Some("solana") if is_solana(address) => vec!["solana"],
        Some(_) => return Ok(unresolved("unknown", address, "unsupported_chain_or_invalid_address", &[])),
        None if is_solana(address) => vec!["solana"],
        // There is no unique chain encoded in an EVM address. Probe networks.
        // Prefer Robinhood for previously unseen 0x addresses.
        None if is_evm(address) => vec!["robinhood", "ethereum", "bsc", "elysium"],
        None => return Ok(unresolved("unknown", address, "invalid_token_address", &[])),
    };
    // The first caller resolves the token; others wait asynchronously and use its
    // cached result. This protects RPC budgets during simultaneous watcher/UI reads.
    let flight_key = format!("{}:{}", chain_hint.as_deref().unwrap_or("auto"),
        if is_evm(address) { address.to_ascii_lowercase() } else { address.to_owned() });
    let flight = token_lock(flight_key).await;
    let _flight_guard = flight.lock().await;
    let explicit = chain_hint.is_some();
    // Cache-first across *all* candidate chains, before any provider/RPC call.
    // Otherwise an auto lookup probes Robinhood even if Ethereum/BSC is cached.
    if let Some(cache) = cache {
        for chain in &chains {
            if let Some(cached) = cache.get(address, chain).await? {
                if cached.label.is_some() || cached.long_label.is_some() {
                    let mut cached = cached;
                    crate::token_registry::overlay(cache.pool(), &mut cached).await?;
                    info!("Cache hit for {} on {} (no RPC)", address, chain);
                    return Ok(with_rpc_context(providers, cached, false));
                }
            }
        }
    }
    let mut provider_errors = Vec::new();
    for chain in &chains {
        let mut candidates: Vec<_> = providers.iter()
            .filter(|p| p.chain() == *chain && p.supports_address(address))
            .collect();
        candidates.sort_by_key(|p| p.priority());
        for provider in candidates {
            debug!("Probing {} through {}", chain, provider.name());
            match provider.get_token_info(address).await {
                Ok(mut result) if result.label.is_some() || result.long_label.is_some() => {
                    result.chain = (*chain).to_string();
                    if let Some(cache) = cache {
                        if let Err(e) = cache.set(address, chain, &result).await {
                            warn!("Cannot cache token {} on {}: {}", address, chain, e);
                        }
                    }
                    if *chain == "solana" {
                        if let Some(forwarder) = forwarder {
                            let _ = forwarder.send_token_address(address, chain).await;
                        }
                    }
                    if let Some(cache) = cache {
                        crate::token_registry::overlay(cache.pool(), &mut result).await?;
                    }
                    return Ok(with_rpc_context(providers, result, provider.rpc_endpoint().is_some()));
                },
                Ok(_) => debug!("{} did not identify {}", provider.name(), address),
                Err(e) => {
                    debug!("{} lookup failed: {}", provider.name(), e);
                    // Redact the configured endpoint if reqwest includes it in an error.
                    let mut summary = e.to_string();
                    if let Some(raw_url) = provider.rpc_endpoint() {
                        summary = summary.replace(raw_url, &crate::rpc_display::redacted(raw_url));
                    }
                    provider_errors.push(format!("{} / {}: {}", chain, provider.name(), summary));
                },
            }
        }
    }
    // Never guess that an unknown EVM contract belongs to Ethereum.
    if let Some(cache) = cache {
        // Ingested Pons token may exist before RPC metadata is available.
        // Return its watcher facts without claiming on-chain verification.
        for chain in &chains {
            let mut fallback = blank(chain, address);
            if crate::token_registry::overlay(cache.pool(), &mut fallback).await? {
                fallback.provider = "pons-watcher".into();
                return Ok(with_rpc_context(providers, fallback, false));
            }
        }
    }
    warn!("No token metadata for {} on attempted chains {:?}; run with --verbose to inspect per-provider errors", address, chains);
    let mut missing = unresolved(if explicit { chains[0] } else { "unknown" }, address,
        "token_metadata_not_found_or_rpc_unavailable", &chains);
    missing.lookup_provider_errors = provider_errors;
    missing.rpc_providers_attempted = chains.iter().filter_map(|chain| {
        providers.iter().find(|p| p.chain() == *chain && p.rpc_endpoint().is_some())
            .and_then(|p| p.rpc_endpoint().map(|url| format!("{}: {}", chain, crate::rpc_display::redacted(url))))
    }).collect();
    // Explicit-chain failures did contact the configured RPC; expose the last attempted endpoint.
    if explicit {
        missing.rpc_provider_used = missing.rpc_providers_attempted.last()
            .and_then(|item| item.split_once(": ").map(|(_, url)| url.to_owned()));
    }
    Ok(with_rpc_context(providers, missing, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn zero_address_defaults_to_eth() {
        let address = "0x0000000000000000000000000000000000000000";
        assert!(is_zero_address(address));
        assert!(!is_zero_address("0x0000000000000000000000000000000000000001"));
        for chain in ["ethereum", "bsc", "robinhood", "elysium"] {
            let info = native_eth(chain, address);
            assert_eq!(info.chain, chain);
            assert_eq!(info.context, address);
            assert_eq!(info.label.as_deref(), Some("ETH"));
            assert_eq!(info.long_label.as_deref(), Some("Ether"));
            assert_eq!(info.decimals, 18);
            assert_eq!(info.provider, "native-default");
            assert_eq!(info.lookup_error, None);
        }
    }
    #[test] fn evm_validation() {
        assert!(is_evm("0x0000000000000000000000000000000000000001"));
        assert!(!is_evm("0x000000000000000000000000000000000000000Z"));
    }
    #[test] fn elysium_is_valid_evm_address() {
        assert!(is_evm("0x0000000000000000000000000000000000000001"));
    }
    #[test] fn solana_validation() {
        assert!(is_solana("So11111111111111111111111111111111111111112"));
        assert!(!is_solana("0x0000000000000000000000000000000000000001"));
    }
}
