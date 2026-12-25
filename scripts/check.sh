#!/usr/bin/env bash

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

status=0

./scripts/lint.sh || status=1
cargo nextest run --workspace --no-tests pass || status=1
cargo audit --deny unsound || status=1
cargo vet --locked || status=1
gitleaks git --redact || status=1

exit "$status"
