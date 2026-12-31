#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

status=0

./scripts/lint.sh || status=1
./scripts/test.sh || status=1
cargo audit --deny unsound || status=1
cargo vet --locked || status=1
gitleaks git --redact || status=1

exit "$status"
