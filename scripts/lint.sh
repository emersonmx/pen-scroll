#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

status=0

./scripts/format.sh --check || status=1
cargo clippy --workspace --all-targets -- -D warnings || status=1

exit "$status"
