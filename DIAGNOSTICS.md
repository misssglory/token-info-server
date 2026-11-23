# Lookup diagnostics (v0.2.7)

An EVM address alone does not identify a chain. With no `--chain`, the lookup probes Robinhood, Ethereum, BSC, and Elysium in order, returning the first match or a previously cached match. If nothing is resolved, `chain: "unknown"` is intentional.

The zero address `0x0000000000000000000000000000000000000000` is not an ERC-20 token. Responses now include `lookup_error: "zero_address_is_not_a_token_contract"` and `lookup_attempted_chains: []` for this input.

Other unresolved addresses include `lookup_error: "token_metadata_not_found_or_rpc_unavailable"` and the list of attempted chains. This is deliberately **not** interpreted as proof that a token does not exist: a timeout, unavailable RPC, or incompatible token contract may produce the same outcome. Use `--verbose` for per-provider debug details.

Example commands:

```bash
./test.sh 0xA0b86991c6218b36c1d19d4a2e9eb0ce3606eb48 --chain ethereum --verbose
./ctl 0xA0b86991c6218b36c1d19d4a2e9eb0ce3606eb48 --chain ethereum
```

If you are investigating an unresolved lookup, supply the **actual nonzero token contract address**, full command, and `--verbose` output. A source or default/zero placeholder address cannot establish a network.
