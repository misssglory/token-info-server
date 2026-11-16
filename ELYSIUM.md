# Kinetiq Elysium mainnet support (chain ID 99901)

This is **Kinetiq Elysium** (HYPE), *not* the unrelated Elysium chain with ID 1339.

- Default JSON-RPC: `https://rpc.elysium.kinetiq.xyz`
- Set `ELYSIUM_RPC` to override the default (including a provider-specific API token when required).
- In `config.toml`, set `[rpc].elysium` to change the configured endpoint. `ELYSIUM_RPC` takes precedence.
- CLI: `cargo run -- --no-cache --chain elysium 0xYOUR_ERC20_TOKEN_ADDRESS`
- Other accepted hints: `el`, `99901`. TCP/HTTP requests can use the same chain hints.
- With no chain hint, Elysium is probed **after** Robinhood, Ethereum and BSC to preserve previous discovery preference. Always pass a chain hint when the address is known to be on Elysium.
- Elysium ERC-20 `name`, `symbol` and `decimals` are read from on-chain `eth_call`; source-code enrichment is best-effort via the configured Etherscan V2 API key and may be unavailable if Etherscan doesn't support this chain.
- Existing `config.toml` files without an `elysium` entry remain valid; the default RPC is used.

- `./test.sh TOKEN_ADDRESS --chain elysium` invokes the current Rust CLI and forwards all arguments (the earlier archive did not include `test.sh`).
