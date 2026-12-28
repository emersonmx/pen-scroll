#!/usr/bin/env bash

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

status=0

cargo nextest run --workspace --no-tests pass || status=1
./scripts/test-extension.sh || status=1

exit "$status"
