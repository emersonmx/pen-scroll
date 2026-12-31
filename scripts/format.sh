#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

function main() {
    if (($# != 1)); then
        usage
        exit 2
    fi

    local mode="$1"

    case "$mode" in
    --check) check ;;
    --write) write ;;
    *)
        echo "Unknown mode: $mode" >&2
        usage
        exit 2
        ;;
    esac
}

function check() {
    local status=0

    check_rust || status=1
    check_prettier || status=1
    check_vet || status=1

    return "$status"
}

function write() {
    local status=0

    write_rust || status=1
    write_prettier || status=1
    write_vet || status=1

    return "$status"
}

function check_rust() {
    cargo fmt --all --check
}

function write_rust() {
    local status=0

    cargo clippy --workspace --fix --allow-dirty || status=1
    cargo fmt --all || status=1

    return "$status"
}

function check_prettier() {
    run_prettier --check
}

function write_prettier() {
    run_prettier --write
}

function run_prettier() {
    pnpm exec prettier \
        "$1" \
        --no-error-on-unmatched-pattern \
        "**/*.{md,toml,json,yaml,js}"
}

# With --locked, it reports badly formatted files instead of rewriting them.
function check_vet() {
    cargo vet fmt --locked
}

function write_vet() {
    cargo vet fmt
}

function usage() {
    echo "Usage: ./scripts/format.sh <--check|--write>" >&2
}

main "$@"
