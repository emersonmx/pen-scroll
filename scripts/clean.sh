#!/usr/bin/env bash

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

cargo clean
rm -rf node_modules/
find . -type d \( -name "__pycache__" -o -name ".ruff_cache" \) -prune -exec rm -r "{}" +
