# Development

## Setup

Install [gitleaks](https://github.com/gitleaks/gitleaks#installing), a Rust
toolchain, [just](https://just.systems) and [pnpm](https://pnpm.io), then run:

```zsh
just setup
```

It enables the git hooks and installs the cargo tools (kache, bacon, nextest,
audit and vet) and prettier, which formats the files that are not Rust.

## Commands

`just` lists every recipe. The most used ones:

| Recipe        | What it does                                                       |
| ------------- | ------------------------------------------------------------------ |
| `just run`    | Runs the program in debug mode                                     |
| `just watch`  | Re-checks the code on every change                                 |
| `just format` | Applies clippy fixes and formats the files                         |
| `just lint`   | Checks the formatting and runs clippy, changing nothing            |
| `just test`   | Runs the tests                                                     |
| `just check`  | Runs every check: lint, tests, dependencies and secrets            |
| `just clean`  | Removes build outputs and `node_modules/` (run `just setup` again) |

Stop any running `pen-scroll` before `just run`, or every movement scrolls
twice. To pass options, use `cargo run -- --scroll-axis vertical`.

The scripts run every step even when one fails, so a single run shows all the
problems.

The pre-commit hook always looks for secrets and runs the other checks according
to the staged files. `just check` also covers known vulnerabilities, which need
the network.

## Dependencies

`Cargo.lock` is committed, because the project is an executable. Every crate
must be audited or exempted in `supply-chain/`. After changing dependencies:

```zsh
cargo vet regenerate exemptions
```

An exemption only records that nobody reviewed the crate.

## Tests

The logic in `scroll.rs` and `config.rs` is tested with simulated events and
values, without a tablet. That does not show that GNOME scrolls. After changing
how it scrolls, try it with the pen:

- scrolling in both directions and on both axes, in the window under the pen;
- drawing, including pressure, with the program running;
- unplugging and replugging the tablet.
