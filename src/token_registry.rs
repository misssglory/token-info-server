//! Durable cross-chain token registry and Pons watcher facts.
//! OG is a historical, write-once property: first occurrence of a symbol across chains.
use crate::types::{TokenInfo, TokenSearchResult};
use anyhow::{bail, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::{PgPool, Row};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PonsEvent {
    pub event: String,
    pub ca: String,
    pub chain: Option<String>,
    pub chain_id: Option<u64>,
    pub name: Option<String>,
    pub symbol: Option<String>,
    pub market_cap_usd: Option<f64>,
    pub market_cap_text: Option<String>,
    pub developer_name: Option<String>,
    pub developer_id: Option<String>,
    pub developer_profile: Option<String>,
    pub observed_at: Option<DateTime<Utc>>,
}

pub fn valid_pons_event(e: &PonsEvent) -> bool {
    matches!(e.event.as_str(), "token_new" | "token_update" | "token_recent")
        && e.chain.as_deref().unwrap_or("robinhood") == "robinhood"
        && e.chain_id.unwrap_or(4663) == 4663
        && e.ca.len() == 42 && e.ca.starts_with("0x")
        && e.ca[2..].bytes().all(|b| b.is_ascii_hexdigit())
        && e.name.as_ref().is_some_and(|n| !n.trim().is_empty() && n.len() <= 512)
        && e.market_cap_usd.is_none_or(|v| v.is_finite() && v >= 0.0)
}

pub async fn init(pool: &PgPool) -> Result<()> {
    sqlx::query(r#"
        CREATE TABLE IF NOT EXISTS token_registry (
          chain TEXT NOT NULL,
          address TEXT NOT NULL,
          name TEXT NOT NULL,
          name_key TEXT NOT NULL,
          symbol TEXT,
          symbol_key TEXT,
          decimals SMALLINT,
          og BOOLEAN NOT NULL,
          market_cap_usd DOUBLE PRECISION,
          market_cap_text TEXT,
          developer_name TEXT,
          developer_id TEXT,
          developer_profile TEXT,
          first_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
          last_pons_seen_at TIMESTAMPTZ,
          PRIMARY KEY (chain, address)
        )
    "#).execute(pool).await?;
    sqlx::query("ALTER TABLE token_registry ADD COLUMN IF NOT EXISTS decimals SMALLINT")
        .execute(pool).await?;
    for statement in [
        "CREATE INDEX IF NOT EXISTS token_registry_name_prefix ON token_registry (name_key text_pattern_ops)",
        "CREATE INDEX IF NOT EXISTS token_registry_symbol_prefix ON token_registry (symbol_key text_pattern_ops)",
        "CREATE INDEX IF NOT EXISTS token_registry_chain_name ON token_registry (chain, name_key)",
    ] { sqlx::query(statement).execute(pool).await?; }
    // One-time deterministic backfill of existing cache entries. No RPC calls.
    // Older records win ties, with (chain,address) as deterministic tie-breaker.
    sqlx::query(r#"
        WITH source AS (
          SELECT chain, lower(address) address,
            left(btrim(nullif(token_info->>'long_label','')),512) name,
            nullif(token_info->>'label','') symbol,
            (token_info->>'decimals')::smallint decimals, created_at
          FROM token_cache
        ), ranked AS (
          SELECT s.*, lower(name) name_key,
            row_number() OVER (PARTITION BY lower(nullif(btrim(symbol),'')) ORDER BY created_at, chain, address) rn
          FROM source s WHERE name IS NOT NULL AND name <> ''
        )
        INSERT INTO token_registry(chain,address,name,name_key,symbol,symbol_key,decimals,og,first_seen_at)
        SELECT chain,address,name,name_key,symbol,lower(symbol),decimals,
          (symbol IS NOT NULL AND btrim(symbol) <> '' AND rn=1 AND NOT EXISTS (SELECT 1 FROM token_registry r WHERE r.symbol_key=lower(btrim(ranked.symbol)))), created_at
        FROM ranked
        WHERE TRUE
        ON CONFLICT (chain,address) DO NOTHING
    "#).execute(pool).await?;
    // Migrate historical name-based OG records exactly once to symbol-based OG.
    // Retain their first_seen_at ordering; NULL/empty symbols cannot be OG.
    sqlx::query("CREATE TABLE IF NOT EXISTS token_registry_schema_migrations (key TEXT PRIMARY KEY)")
        .execute(pool).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('token_registry_symbol_og_v1', 0))")
        .execute(&mut *tx).await?;
    let migrated: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM token_registry_schema_migrations WHERE key='symbol_og_v1')")
        .fetch_one(&mut *tx).await?;
    if !migrated {
        sqlx::query("UPDATE token_registry SET symbol_key=lower(btrim(symbol)) WHERE symbol IS NOT NULL AND symbol_key IS DISTINCT FROM lower(btrim(symbol))")
            .execute(&mut *tx).await?;
        sqlx::query(r#"
            WITH ranked AS (
              SELECT chain,address,
                (symbol_key IS NOT NULL AND btrim(symbol_key) <> '' AND
                 row_number() OVER (PARTITION BY symbol_key ORDER BY first_seen_at,chain,address)=1) AS is_og
              FROM token_registry
            )
            UPDATE token_registry r SET og=ranked.is_og FROM ranked
            WHERE r.chain=ranked.chain AND r.address=ranked.address
              AND r.og IS DISTINCT FROM ranked.is_og
        "#).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO token_registry_schema_migrations(key) VALUES ('symbol_og_v1')")
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Serializes competing first inserts of *the same symbol*, across all chains.
/// The first successful DB transaction wins OG, regardless of chain.
pub async fn register(pool: &PgPool, chain: &str, address: &str, name: &str, symbol: Option<&str>, decimals: Option<u8>) -> Result<()> {
    let name = name.trim();
    if name.is_empty() { return Ok(()); }
    let name = name.chars().take(512).collect::<String>();
    let key = name.to_lowercase();
    let symbol = symbol.map(str::trim).filter(|s| !s.is_empty());
    let symbol_key = symbol.map(str::to_lowercase);
    let address = if chain == "solana" { address.to_owned() } else { address.to_ascii_lowercase() };
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(symbol_key.as_deref().unwrap_or("<missing-symbol>"))
        .execute(&mut *tx).await?;
    let present: bool = if let Some(ref symbol_key) = symbol_key {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM token_registry WHERE symbol_key=$1)")
            .bind(symbol_key).fetch_one(&mut *tx).await?
    } else { true };
    sqlx::query(r#"
        INSERT INTO token_registry(chain,address,name,name_key,symbol,symbol_key,decimals,og)
        VALUES ($1,$2,$3,$4,$5,lower($5),$6,$7)
        ON CONFLICT (chain,address) DO UPDATE SET
          symbol = coalesce(EXCLUDED.symbol, token_registry.symbol),
          symbol_key = coalesce(EXCLUDED.symbol_key, token_registry.symbol_key),
          decimals = coalesce(token_registry.decimals, EXCLUDED.decimals)
    "#)
        .bind(chain).bind(&address).bind(&name).bind(&key).bind(symbol).bind(decimals.map(i16::from)).bind(!present)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

/// Only Pons data is updated here; on-chain metadata and cache TTL are untouched.
/// Handles duplicate/replayed messages using observedAt to prevent stale regression.
pub async fn ingest_pons(pool: &PgPool, e: &PonsEvent) -> Result<bool> {
    if !valid_pons_event(e) { bail!("invalid Pons event or unsupported chain"); }
    let address = e.ca.to_ascii_lowercase();
    let name = e.name.as_ref().unwrap();
    register(pool, "robinhood", &address, name, e.symbol.as_deref(), None).await?;
    let received = e.observed_at.clone().unwrap_or_else(Utc::now);
    let result = sqlx::query(r#"
        UPDATE token_registry SET
          market_cap_usd=coalesce($2,market_cap_usd),
          market_cap_text=coalesce($3,market_cap_text),
          developer_name=coalesce(nullif($4,''),developer_name),
          developer_id=coalesce(nullif($5,''),developer_id),
          developer_profile=coalesce(nullif($6,''),developer_profile),
          last_pons_seen_at=$7
        WHERE chain='robinhood' AND address=$1
          AND (last_pons_seen_at IS NULL OR last_pons_seen_at <= $7)
          AND name_key IS NOT NULL
    "#)
    .bind(&address)
    .bind(e.market_cap_usd).bind(&e.market_cap_text)
    .bind(&e.developer_name).bind(&e.developer_id).bind(&e.developer_profile)
    .bind(received).execute(pool).await?;
    Ok(result.rows_affected() > 0)
}

pub async fn overlay(pool: &PgPool, token: &mut TokenInfo) -> Result<bool> {
    let address = if token.chain == "solana" { token.context.clone() } else { token.context.to_ascii_lowercase() };
    let row = sqlx::query(r#"
        SELECT name,symbol,og,market_cap_usd,market_cap_text,developer_name,developer_id,developer_profile
        FROM token_registry WHERE chain=$1 AND address=$2
    "#).bind(&token.chain).bind(&address).fetch_optional(pool).await?;
    if let Some(row) = row {
        if token.long_label.is_none() { token.long_label = Some(row.get("name")); }
        if token.label.is_none() { token.label = row.try_get("symbol")?; }
        token.og = Some(row.get("og"));
        token.market_cap_usd = row.try_get("market_cap_usd")?;
        token.market_cap_text = row.try_get("market_cap_text")?;
        token.developer_name = row.try_get("developer_name")?;
        token.developer_id = row.try_get("developer_id")?;
        token.developer_profile = row.try_get("developer_profile")?;
        return Ok(true);
    }
    Ok(false)
}

/// Exact case-insensitive symbol matches across ALL indexed chains.
/// Excludes the current token when an address/chain is provided.
#[derive(Debug, serde::Serialize)]
pub struct SymbolOgStatus {
    pub og: Option<bool>,
    pub og_match_count: usize,
    pub og_matches: Vec<OgSymbolMatch>,
}

#[derive(Debug, serde::Serialize)]
pub struct OgSymbolMatch {
    pub chain: String,
    pub address: String,
    pub name: String,
    pub symbol: String,
    pub og: bool,
}

pub async fn check_symbol_og(pool: &PgPool, symbol: &str, exclude: Option<(&str, &str)>) -> Result<SymbolOgStatus> {
    let key = symbol.trim().to_lowercase();
    if key.is_empty() {
        return Ok(SymbolOgStatus { og: None, og_match_count: 0, og_matches: vec![] });
    }
    if key.chars().count() > 512 { bail!("symbol must be at most 512 characters"); }
    let rows = sqlx::query(r#"
        SELECT chain,address,name,symbol,og FROM token_registry
        WHERE symbol_key=$1 AND NOT (chain=$2 AND address=$3)
        ORDER BY first_seen_at ASC, chain ASC, address ASC
    "#).bind(&key).bind(exclude.map(|v| v.0).unwrap_or(""))
      .bind(exclude.map(|v| if v.0 == "solana" { v.1.to_string() } else { v.1.to_ascii_lowercase() }).unwrap_or_default())
      .fetch_all(pool).await?;
    let matches = rows.into_iter().map(|row| Ok(OgSymbolMatch {
        chain: row.try_get("chain")?, address: row.try_get("address")?,
        name: row.try_get("name")?, symbol: row.try_get("symbol")?, og: row.try_get("og")?,
    })).collect::<Result<Vec<_>, sqlx::Error>>()?;
    // Preserve the historical first-seen OG flag for a registered token.
    // For a token not in the registry yet, derive its status from existing matches.
    let own_og: Option<bool> = if let Some((chain, address)) = exclude {
        let normalized = if chain == "solana" { address.to_string() } else { address.to_ascii_lowercase() };
        sqlx::query_scalar("SELECT og FROM token_registry WHERE chain=$1 AND address=$2 AND symbol_key=$3")
            .bind(chain).bind(normalized).bind(&key).fetch_optional(pool).await?
    } else { None };
    Ok(SymbolOgStatus { og: Some(own_og.unwrap_or(matches.is_empty())), og_match_count: matches.len(), og_matches: matches })
}

/// Adds OG and cross-chain matches to any JSON token record.
/// `og` is the historical first-seen symbol flag for a registered token;
/// `og_registry_first` exposes the previously stored value for compatibility.
pub async fn attach_symbol_og(pool: Option<&PgPool>, out: &mut serde_json::Value) -> Result<()> {
    // Native ETH is a synthetic zero-address response, not an indexed token;
    // never treat unrelated ERC-20s named ETH as matches for it.
    if out.get("provider").and_then(|v| v.as_str()) == Some("native-default") {
        out["og"] = serde_json::Value::Null;
        out["og_registry_first"] = serde_json::Value::Null;
        out["og_match_count"] = serde_json::Value::Null;
        out["og_matches"] = serde_json::json!([]);
        return Ok(());
    }
    let symbol = out.get("label").and_then(|v| v.as_str()).map(str::to_owned);
    let chain = out.get("chain").and_then(|v| v.as_str()).map(str::to_owned);
    let address = out.get("context").or_else(|| out.get("address"))
        .and_then(|v| v.as_str()).map(str::to_owned);
    let historic = out.get("og").cloned().unwrap_or(serde_json::Value::Null);
    out["og_registry_first"] = historic;
    match (pool, symbol.as_deref()) {
        (Some(pool), Some(symbol)) if !symbol.trim().is_empty() => {
            let status = check_symbol_og(pool, symbol, chain.as_deref().zip(address.as_deref())).await?;
            out["og"] = serde_json::to_value(status.og)?;
            out["og_match_count"] = serde_json::json!(status.og_match_count);
            out["og_matches"] = serde_json::to_value(status.og_matches)?;
        }
        _ => {
            out["og"] = serde_json::Value::Null;
            out["og_match_count"] = serde_json::Value::Null;
            out["og_matches"] = serde_json::json!([]);
        }
    }
    Ok(())
}

pub async fn search(pool: &PgPool, query: &str, chain: Option<&str>, limit: usize) -> Result<Vec<TokenSearchResult>> {
    let key = query.trim().to_lowercase();
    if key.is_empty() { return Ok(Vec::new()); }
    let prefix = format!("{}%", key.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let rows = sqlx::query(r#"
        SELECT address,chain,name,symbol,decimals,og,market_cap_usd,developer_name,
          CASE WHEN name_key=$1 THEN 1.0
               WHEN symbol_key=$1 THEN 0.95
               WHEN name_key LIKE $2 THEN 0.85
               ELSE 0.75 END::double precision AS score
        FROM token_registry
        WHERE ($3::text IS NULL OR chain=$3)
          AND (name_key LIKE $2 OR symbol_key LIKE $2)
        ORDER BY score DESC, first_seen_at DESC
        LIMIT $4
    "#).bind(&key).bind(&prefix).bind(chain).bind(limit.min(100) as i64)
    .fetch_all(pool).await?;
    rows.into_iter().map(|r| Ok(TokenSearchResult {
        address: r.try_get("address")?, chain: r.try_get("chain")?,
        label: r.try_get::<Option<String>,_>("symbol")?.unwrap_or_else(|| r.get("name")),
        long_label: Some(r.try_get("name")?), decimals: r.try_get::<Option<i16>,_>("decimals")?.unwrap_or(0) as u8,
        provider: "registry".into(), similarity: r.try_get("score")?,
        og: r.try_get("og")?, market_cap_usd: r.try_get("market_cap_usd")?,
        developer_name: r.try_get("developer_name")?,
    })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_chain_and_invalid_ca() {
        let mut e = PonsEvent { event: "token_new".into(), ca:"0x123".into(), chain:None, chain_id:None,
            name:Some("Test".into()), symbol:None, market_cap_usd:None, market_cap_text:None,
            developer_name:None, developer_id:None, developer_profile:None, observed_at:None };
        assert!(!valid_pons_event(&e));
        e.ca = format!("0x{}", "0".repeat(40));
        assert!(valid_pons_event(&e));
        e.chain_id = Some(1);
        assert!(!valid_pons_event(&e));
    }
}
