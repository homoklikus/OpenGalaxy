#!/usr/bin/env bash
# Privacy check run before every commit and push (git hooks: pre-commit, pre-push).
# Blocks the operation when staged changes or commits about to be pushed contain:
# the GOG user id from ~/.config/opengalaxy/konto.json, tokens/JWTs, local home paths and user name,
# private keys, or recordings/prefix files that must never leave the machine.
# Install: tools/privacy-check.sh --install
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"

if [[ "${1:-}" == "--install" ]]; then
  for hook in pre-commit pre-push; do
    printf '#!/bin/sh\nexec "%s/tools/privacy-check.sh" %s "$@"\n' "$ROOT" "$hook" > ".git/hooks/$hook"
    chmod +x ".git/hooks/$hook"
  done
  echo "Installed pre-commit and pre-push privacy hooks."
  exit 0
fi

mode="${1:-pre-commit}"
patterns=(
  'eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{10,}'         # JWT (certificates, id tokens)
  '"(access|refresh)_token"[[:space:]]*:[[:space:]]*"[A-Za-z0-9_-]{8,}'
  '(access|refresh)_token=[A-Za-z0-9_-]{16,}'
  'Bearer [A-Za-z0-9_-]{30,}'
  'gh[pousr]_[A-Za-z0-9]{20,}'                        # GitHub tokens
  'token=nva=[0-9]{6,}'                               # signed CDN links
  '-----BEGIN [A-Z ]*PRIVATE KEY-----'
  "/home/${USER}/"
  "/media/${USER}/"
  "/run/user/[0-9]+/"
)
konto="${XDG_CONFIG_HOME:-$HOME/.config}/opengalaxy/konto.json"
if [[ -f "$konto" ]]; then
  uid="$(python3 -c "import json,sys;print(json.load(open(sys.argv[1])).get('user_id',''))" "$konto" 2>/dev/null || true)"
  [[ -n "$uid" ]] && patterns+=("$uid")
fi
[[ -n "${OPENGALAXY_PRIVATE_WORDS:-}" ]] && IFS=',' read -r -a extra <<< "$OPENGALAXY_PRIVATE_WORDS" && patterns+=("${extra[@]}")

case "$mode" in
  pre-commit)
    diff="$(git diff --cached -U0 --no-color | grep '^+' || true)"
    files="$(git diff --cached --name-only --diff-filter=AM)"
    ;;
  pre-push)
    remote_ref="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null || true)"
    range="${remote_ref:+$remote_ref..}HEAD"
    diff="$(git log -p --no-color "$range" | grep '^+' || true)"
    diff+=$'\n'"$(git log --format='%an %ae %cn %ce%n%B' "$range")"
    files="$(git log --name-only --format= "$range" | sort -u)"
    ;;
  *) echo "usage: $0 [pre-commit|pre-push|--install]"; exit 2 ;;
esac

fail=0
for p in "${patterns[@]}"; do
  if grep -E -q -- "$p" <<< "$diff"; then
    echo "privacy-check: found pattern: $p" >&2
    grep -E -n -m3 -- "$p" <<< "$diff" | cut -c1-160 >&2
    fail=1
  fi
done
if grep -E -q '(^|/)(lab/prefix|lab/mcp/siec|analysis/api/probki|analysis/extracted)/|\.jsonl$|konto\.json$|\.og-part$' <<< "$files"; then
  echo "privacy-check: recordings, prefixes or account files must not be committed:" >&2
  grep -E '(^|/)(lab/prefix|lab/mcp/siec|analysis/api/probki|analysis/extracted)/|\.jsonl$|konto\.json$|\.og-part$' <<< "$files" >&2
  fail=1
fi
if [[ "$mode" == pre-push ]] && git log --format='%ae %ce' "$range" | grep -q -v 'users.noreply.github.com'; then
  echo "privacy-check: a commit uses an e-mail other than the GitHub noreply address" >&2
  fail=1
fi
if (( fail )); then
  echo "privacy-check: blocked. Remove the data (or amend the commits) and try again." >&2
  exit 1
fi
echo "privacy-check: OK ($mode)"
