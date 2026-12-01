# Elysium token resolution and chain detection

`./test-server-answer.sh ADDRESS --chain elysium` calls the **running** TCP server via ctl.py. The request is a JSON line containing `context` and `chain`, not a plain address with shell flags appended. Run `./ctl ADDRESS --chain elysium` directly to compare.

The known Elysium USDC address is `0xb47c4c8f73f009cc0c0d3f92b388d13e293f0b65` (decimals: 6). RPC endpoint `https://rpc.elysium.kinetiq.xyz`; chain ID 99901 / 0x1863d.

Check the endpoint:

```bash
RPC=https://rpc.elysium.kinetiq.xyz
ADDR=0xb47c4c8f73f009cc0c0d3f92b388d13e293f0b65
curl -sS --max-time 10 -H 'Content-Type: application/json' --data '{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}' "$RPC" | jq .
curl -sS --max-time 10 -H 'Content-Type: application/json' --data "$(jq -nc --arg addr "$ADDR" '{jsonrpc:"2.0",id:1,method:"eth_getCode",params:[$addr,"latest"]}')" "$RPC" | jq '{error,code_length:(.result|length)}'
for selector in 0x95d89b41 0x06fdde03 0x313ce567; do
  curl -sS --max-time 10 -H 'Content-Type: application/json' --data "$(jq -nc --arg addr "$ADDR" --arg data "$selector" '{jsonrpc:"2.0",id:1,method:"eth_call",params:[{to:$addr,data:$data},"latest"]}')" "$RPC" | jq .
done
```

This version adds `lookup_provider_errors` on unsuccessful lookups. A 429 or failed eth_getCode is no longer silently classified as missing contract code. A 0x EVM address contains no chain identity: auto mode probes cached records then Robinhood/Ethereum/BSC/Elysium. If multiple chains have a contract at the same address, the first successful result is not proof of uniqueness. Specify `--chain` when known.

Ensure the long-running server is updated and restarted. If your script still returns only `chain/context/decimals/provider`, it may be targeting an old TCP instance or rewriting the JSON. Compare `./ctl` directly.
