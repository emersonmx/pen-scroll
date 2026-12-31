#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

function main() {
    echo "Setting up the project..."

    check_tools
    setup_git_hooks
    install_dependencies

    echo "Setup complete!"
}

function check_tools() {
    echo "Checking required tools..."

    local missing=0
    check_tool gitleaks "https://github.com/gitleaks/gitleaks#installing" || missing=1
    check_tool cargo "https://www.rust-lang.org/tools/install" || missing=1
    check_tool pnpm "https://pnpm.io/installation" || missing=1

    if ((missing)); then
        exit 1
    fi
}

function check_tool() {
    local name="$1"
    local url="$2"

    if ! command -v "$name" &>/dev/null; then
        echo "$name not found, install it, see:" >&2
        echo "    $url" >&2
        return 1
    fi
}

function setup_git_hooks() {
    echo "Setting up Git hooks..."

    git config core.hooksPath .githooks
    git config blame.ignoreRevsFile .git-blame-ignore-revs
}

function install_dependencies() {
    echo "Installing dependencies..."

    # Cargo builds here go through kache (.env), so it is
    # installed first and without the wrapper it does not have yet.
    RUSTC_WRAPPER='' install_cargo_tool kache
    install_cargo_tool bacon
    install_cargo_tool cargo-nextest
    install_cargo_tool cargo-audit
    install_cargo_tool cargo-vet

    pnpm install --frozen-lockfile
}

function install_cargo_tool() {
    local name="$1"

    if ! command -v "$name" &>/dev/null; then
        echo "$name not found, installing..."
        cargo install --locked "$name"
    fi
}

main
