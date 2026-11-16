# Cross-chain symbol OG + live control (v0.2.5)

Start the server (`cargo run --release`) and query it without starting another Rust process:

```sh
./ctl 0x8aabb9f787a9663922587f94fef207dd6b57c858 --chain elysium
./ctl --query DODO
./ctl --query DODO --limit 25
./ctl 0x8aabb9f787a9663922587f94fef207dd6b57c858 --chain elysium --sources
```

Aliases: `./ctl.sh` and `python3 ctl.py`. The client reads the host/port from `config.toml`; `--host`, `--port`, `--timeout` override them. Socket protocol is one JSON request line, one JSON response line.

Every successful token response (address lookup, sources, and each search result) includes:

- `og`: `true` for the first historically registered token with this symbol, `false` for subsequent tokens with the symbol, `null` when the symbol/registry is unavailable. For tokens not yet in the registry, inferred from the existing symbol matches.
- `og_match_count`: number of other tokens sharing that symbol across **all** chains; `null` when comparison is unavailable.
- `og_matches`: array of `chain`, `address`, `name`, `symbol`, `og` for those matches.
- `og_registry_first`: original stored historical OG flag, if available.

Symbol matching is exact after trim and case folding (`DODO` equals `dodo`), never name-based. The current token (chain+address) is excluded from its own matches. The registry is migrated to historic first-seen-by-symbol OG at startup. Existing registry entries are kept; PostgreSQL cache remains authoritative. No external RPC is used for OG lookup. Search still supports name/symbol discovery, but OG comparisons are **symbol-only**.

The former standalone `--og NAME` mode has been removed; it would bypass the live server and give name-based comparisons. Use the regular lookup/search responses instead.

If PostgreSQL is disabled (`--no-cache` server mode), `og` is `null` and matches are unavailable rather than claiming a symbol is unique.
