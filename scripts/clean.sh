#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

cargo clean
rm -rf node_modules/
find . -type d \( -name "__pycache__" -o -name ".ruff_cache" \) -prune -exec rm -r "{}" +
