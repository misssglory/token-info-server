# Native ETH zero-address mapping (v0.2.7)

The sentinel `0x0000000000000000000000000000000000000000` is returned as **ETH** on every EVM network supported by token-info-server. No ERC-20 RPC call or PostgreSQL token lookup is performed for this sentinel.

- `label`: `ETH`
- `long_label`: `Ether`
- `decimals`: `18`
- `provider`: `native-default`
- `chain`: normalized explicit chain if provided; `ethereum` when omitted
- `og`: `null`, `og_match_count`: `null`, `og_matches`: `[]` — native assets are not indexed ERC-20 contracts

Examples:

```bash
./test.sh 0x0000000000000000000000000000000000000000
./test.sh 0x0000000000000000000000000000000000000000 --chain elysium
./ctl 0x0000000000000000000000000000000000000000 --chain robinhood
```

This is a deliberate application-level default, **not a claim that every chain's native currency is actually ETH**. Use a nonzero address for normal token metadata lookups.
