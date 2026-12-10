#!/usr/bin/env bash
# Checks IDraft's MCP server with the official MCP Inspector (CLI mode):
# starts `idraft --headless` on a free port with a throwaway token and asks
# the Inspector for the tool list. Fails if `project_new` is not listed.
# Usage: scripts/mcp-inspector-check.sh [path/to/idraft]
set -euo pipefail

idraft=${1:-target/debug/idraft}
data=$(mktemp -d)
trap 'kill "${pid:-0}" 2>/dev/null || true; rm -rf "$data"' EXIT

port=$(node -e "const s=require('net').createServer().listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})")
token=inspector-check-$RANDOM$RANDOM
printf '{"enabled":true,"port":%s,"token":"%s"}\n' "$port" "$token" > "$data/mcp.json"

IDRAFT_DATA_DIR=$data "$idraft" --headless --idle-exit 120 &
pid=$!
for _ in $(seq 1 100); do
  node -e "require('net').connect($port,'127.0.0.1').on('connect',()=>process.exit(0)).on('error',()=>process.exit(1))" && break
  sleep 0.2
done

out=$(npx -y @modelcontextprotocol/inspector --cli "http://127.0.0.1:$port/mcp" \
  --transport http --header "Authorization: Bearer $token" --method tools/list)
# No pipe: `head` closing early would kill `echo` (SIGPIPE) under pipefail.
printf '%s\n' "${out:0:2000}"
if ! grep -q '"name": *"project_new"' <<<"$out"; then
  echo "MCP Inspector did not list project_new" >&2
  exit 1
fi
echo "MCP Inspector: OK"
