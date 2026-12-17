#!/bin/bash
# usage: run_trial.sh <id> <rust-pptx binary> <model> <prompt-file> [seed store.db]
# Runs one headless Claude Code trial with only the rust-pptx MCP server (no CLAUDE.md, skills, plugins or settings).
id=$1; bin=$2; model=$3; pf=$4
d=${EXP_DIR:-/tmp/deck-guide-exp}/runs/$id; rm -rf $d; mkdir -p $d/work
[ -n "$5" ] && cp "$5" $d/store.db
cat > $d/mcp.json <<J
{"mcpServers":{"rust-pptx":{"type":"stdio","command":"$bin","args":["--db","$d/store.db","stdio","--no-web"]}}}
J
pf=$(realpath $pf); cd $d/work
timeout 1500 claude -p "$(cat $pf)" --model $model --output-format stream-json --verbose \
  --mcp-config $d/mcp.json --strict-mcp-config --setting-sources "" --disable-slash-commands \
  --allowedTools "mcp__rust-pptx__*" --disallowedTools WebSearch WebFetch Agent \
  --no-session-persistence --max-budget-usd 6 < /dev/null > $d/stream.jsonl 2> $d/stderr.txt
echo "exit=$?" > $d/exit.txt
