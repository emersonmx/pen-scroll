#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# The tests change GNOME settings, so they run with the memory backend of
# GSettings and with every directory under a temporary one. The real settings
# and files are never touched.
scratch=""

function main() {
    scratch="$(mktemp -d)"
    trap 'rm -rf "$scratch"' EXIT

    export GSETTINGS_BACKEND=memory
    export TMPDIR="$scratch/tmp"
    export HOME="$scratch/home"
    export XDG_RUNTIME_DIR="$scratch/runtime"
    export XDG_STATE_HOME="$scratch/state"
    export XDG_CONFIG_HOME="$scratch/config"
    export XDG_DATA_HOME="$scratch/data"
    export XDG_CACHE_HOME="$scratch/cache"
    mkdir -p "$TMPDIR" "$HOME" "$XDG_RUNTIME_DIR" "$XDG_STATE_HOME" "$XDG_CONFIG_HOME" \
        "$XDG_DATA_HOME" "$XDG_CACHE_HOME"

    local status=0
    local file
    for file in tests/extension/*.test.js; do
        gjs -m "$file" || status=1
    done
    return "$status"
}

main "$@"
