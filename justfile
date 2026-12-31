# List available recipes
default:
    just --list

# Check required tools, enable the git hooks and install the dependencies
setup:
    ./scripts/setup.sh

# Build the app in release mode
build:
    ./scripts/build.sh

# Run the app in debug mode
run:
    ./scripts/run.sh

# Run bacon, which re-checks the code on file changes
watch *ARGS:
    bacon {{ ARGS }}

# Apply clippy fixes and format Rust, Markdown, TOML, JSON, YAML, JavaScript and supply-chain/ files
format:
    ./scripts/format.sh --write

# Run every check: lint, tests, dependencies and secrets (needs the network)
check:
    ./scripts/check.sh

# Check formatting and run clippy (no changes made)
lint:
    ./scripts/lint.sh

# Run the Rust tests and the extension's gjs tests
test:
    ./scripts/test.sh

# Check Cargo.lock against RustSec (needs the network)
audit:
    cargo audit --deny unsound

# Check that every crate in Cargo.lock is audited or exempted (supply-chain/)
vet:
    cargo vet --locked

# Scan the whole git history for committed secrets
secrets:
    gitleaks git --redact --verbose

# Remove build outputs, caches and node_modules/
clean:
    ./scripts/clean.sh
