#!/usr/bin/env bash
# Diagnose why HuggingFace downloads are slow. Runs three curl tests
# that together pinpoint whether the bottleneck is auth, IPv6 routing,
# or the HF connection itself.
set -uo pipefail

HF_URL="https://huggingface.co/unsloth/gemma-4-e4b-it-unsloth-bnb-4bit/resolve/main/config.json"
TOKEN_FILE="$HOME/.cache/huggingface/token"

echo "=== 1. Baseline: Google (anonymous, dual-stack) ==="
curl -s -o /dev/null https://www.google.com \
    -w "google:        %{speed_download} B/s\n"

echo
echo "=== 2. HF with token (auth header from $TOKEN_FILE) ==="
if [[ -f "$TOKEN_FILE" ]]; then
    TOKEN=$(cat "$TOKEN_FILE")
    curl -s -o /dev/null "$HF_URL" \
        -H "Authorization: Bearer $TOKEN" \
        -w "hf w/ token:  %{speed_download} B/s\n"
else
    echo "Token file not found at $TOKEN_FILE — skipping."
fi

echo
echo "=== 3. HF via IPv4 only (no token, isolates IPv6 issue) ==="
curl -s -4 -o /dev/null "$HF_URL" \
    -w "hf ipv4:      %{speed_download} B/s\n"

echo
echo "Interpretation:"
echo "  Test 2 fast, Test 3 slow         -> auth is the fix"
echo "                                       (export HF_TOKEN before run.sh)"
echo "  Test 2 slow, Test 3 fast         -> IPv6 route is broken"
echo "                                       (force IPv4 in /etc/gai.conf)"
echo "  Both fast                        -> network is fine,"
echo "                                       problem is in Python/Unsloth"
echo "  Both slow                        -> HF is rate-limiting your IP"
echo "                                       (try a VPN or another network)"
