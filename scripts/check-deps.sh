#!/usr/bin/env bash
# Enforces the hexagonal dependency rule (ARCHITECTURE §3) on normal dependencies.
set -euo pipefail
fail=0
check() { # crate, forbidden-regex
  local deps
  deps=$(cargo tree -p "$1" -e normal --prefix none --format '{p}' | awk '{print $1}' | sort -u)
  if echo "$deps" | grep -Eq "^($2)$"; then
    echo "✗ $1 must not depend on: $(echo "$deps" | grep -E "^($2)$" | tr '\n' ' ')"; fail=1
  else
    echo "✓ $1"
  fi
}
# libc / windows-sys are not listed: they are OS glue that std-level crates
# (uuid -> getrandom) pull in on every platform, not infrastructure.
infra='sqlx|sqlx-sqlite|bollard|axum|sysinfo|reqwest|hyper|tower-http'
check lpm-domain "tokio|$infra"
check lpm-application "$infra"
check lpm-api "lpm-adapters|sqlx|bollard|sysinfo"
check lpm-adapters "lpm-api|axum"
check lpm-tui "lpm-domain|lpm-application|lpm-adapters|lpm-api|sqlx|bollard|axum|tokio"
exit $fail
