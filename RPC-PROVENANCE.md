# RPC provenance (v0.2.8)

The CLI (`./test.sh`) and the running TCP service (`./ctl`) share `lookup_token()` and return these fields for EVM lookups:

- `rpc_provider`: **effective configured** RPC URL for the resolved chain (even if this lookup was served by cache or a known-token provider).
- `rpc_config_source`: origin of the effective RPC value: `shell_env`, `dotenv`, or `config.toml`.
- `rpc_provider_used`: URL actually contacted to obtain token metadata in **this** lookup. Absent for cache, known-token, and native-default results. For a failed explicit-chain EVM lookup, this indicates the last attempted RPC.
- `rpc_providers_attempted`: on unresolved automatic-chain EVM lookups, a list of configured endpoints attempted, e.g. `ethereum: https://eth.drpc.org`. This is diagnostic provenance, not proof each RPC responded successfully.

URLs containing login credentials, query arguments, or `/v2/<api-key>` paths are redacted in returned fields. No secrets are intentionally exposed.

## Why editing config.toml did not work

`src/main.rs` calls `dotenv()` *before* choosing RPC URLs. `dotenv()` imports variables from `.env` **into the Rust process**, even though `printenv ETHEREUM_RPC` in your interactive shell can be empty. Later, `std::env::var("ETHEREUM_RPC")` takes precedence over `[rpc].ethereum` in `config.toml`.

In v0.2.7, bundled `.env` had `ETHEREUM_RPC=https://eth-mainnet.g.alchemy.com/v2/demo`; this overrode the dRPC URL you set in `config.toml`. Running `ETHEREUM_RPC=https://eth.drpc.org ./test.sh ...` explicitly supplied an inherited environment variable, so it won over `.env` and the test succeeded.

For v0.2.8, bundled `.env` RPC overrides are commented out and `config.toml` defaults Ethereum to `https://eth.drpc.org`. **When updating an existing checkout, check your existing local `.env`: un-commented lines remain active and will continue to override TOML.**

To use config.toml, comment out the conflicting `ETHEREUM_RPC=` line in `.env` and unset any inherited variable:

```bash
sed -i 's/^ETHEREUM_RPC=/# ETHEREUM_RPC=/' .env
unset ETHEREUM_RPC
./test.sh 0x231b1e6d55f163a55629c4ada2dfe714349ae237 --chain ethereum --no-cache
```

The running `token-info-server` uses the config/environment it had **when it started**. Restart after changing configuration, and use `./ctl` to test it.

`./test.sh` is intentionally unchanged: it starts the CLI via Cargo, while `./ctl` sends commands to the already running TCP service. Both now include the new fields via the shared Rust lookup path.

## Example successful response (illustrative)

```json
{
  "chain": "ethereum",
  "context": "0x231b1e6d55f163a55629c4ada2dfe714349ae237",
  "label": "COOLDOG",
  "long_label": "COOLDOG",
  "decimals": 9,
  "provider": "evm-rpc",
  "rpc_provider": "https://eth.drpc.org",
  "rpc_config_source": "config.toml",
  "rpc_provider_used": "https://eth.drpc.org"
}
```

For a cache hit the response has `rpc_provider` and `rpc_config_source`, but **not** `rpc_provider_used`, because no metadata RPC was contacted during that lookup.

## Validation

- Check Bash syntax with `bash -n test.sh ctl.sh ctl`.
- Check TOML via Python `tomllib`.
- Run `cargo test` and test a live CLI lookup and `./ctl` from NixOS. Rust toolchain unavailable in packaging environment.
