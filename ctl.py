#!/usr/bin/env python3
"""Query a running token-info-server through its line-delimited JSON TCP API."""
import argparse
import json
import socket
import sys
from pathlib import Path


def default_endpoint():
    try:
        import tomllib
        with (Path(__file__).resolve().parent / 'config.toml').open('rb') as f:
            server = tomllib.load(f).get('server', {})
        return server.get('host', '127.0.0.1'), server.get('port', 9002)
    except (OSError, ValueError, ImportError):
        return '127.0.0.1', 9002


def main():
    host, port = default_endpoint()
    parser = argparse.ArgumentParser(description='Query running token-info-server (no cargo run / no separate PostgreSQL connection).')
    parser.add_argument('address', nargs='?', help='Token address; omit when using --query')
    parser.add_argument('-q', '--query', help='Search cached tokens by name or symbol')
    parser.add_argument('--chain', help='Chain hint for address lookup; optional filter for search')
    parser.add_argument('--sources', action='store_true', help='Include verified contract sources in address lookup')
    parser.add_argument('--limit', type=int, default=10, help='Maximum search hits (default 10)')
    parser.add_argument('--host', default=host, help='TCP server hostname from config.toml')
    parser.add_argument('--port', type=int, default=port, help='TCP server port from config.toml')
    parser.add_argument('--timeout', type=float, default=60, help='Socket timeout in seconds')
    args = parser.parse_args()
    if bool(args.address) == bool(args.query):
        parser.error('provide exactly one token ADDRESS or --query STRING')
    if args.limit < 1 or args.limit > 100:
        parser.error('--limit must be between 1 and 100')
    if args.port < 1 or args.port > 65535 or args.timeout <= 0:
        parser.error('invalid port or timeout')
    if args.sources and args.query:
        parser.error('--sources requires an address')
    if args.query:
        request = {'type': 'search', 'query': args.query, 'limit': args.limit}
    else:
        request = {'type': 'sources' if args.sources else 'lookup', 'context': args.address}
    if args.chain:
        request['chain'] = args.chain
    try:
        with socket.create_connection((args.host, args.port), timeout=args.timeout) as sock:
            sock.settimeout(args.timeout)
            sock.sendall((json.dumps(request, ensure_ascii=False) + '\n').encode('utf-8'))
            with sock.makefile('rb') as reader:
                response = reader.readline(32 * 1024 * 1024 + 1)
        if not response:
            raise RuntimeError('server closed connection without a response')
        if len(response) > 32 * 1024 * 1024:
            raise RuntimeError('response exceeds 32 MiB')
        result = json.loads(response)
        print(json.dumps(result, indent=2, ensure_ascii=False))
        return 1 if isinstance(result, dict) and (result.get('success') is False or 'error' in result) else 0
    except (OSError, ValueError, RuntimeError) as exc:
        print(f'ctl: {exc}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
