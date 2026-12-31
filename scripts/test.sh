#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

status=0

cargo nextest run --workspace --no-tests pass || status=1
./scripts/test-extension.sh || status=1

exit "$status"
