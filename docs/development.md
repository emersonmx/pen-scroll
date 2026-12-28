# Development

## Setup

Install [gitleaks](https://github.com/gitleaks/gitleaks#installing), a Rust
toolchain, [just](https://just.systems) and [pnpm](https://pnpm.io), then run:

```zsh
just setup
```

It enables the git hooks and installs the cargo tools (kache, bacon, nextest,
audit and vet), prettier, which formats the files that are not Rust, and
commitlint, which checks the commit messages.

## Commands

`just` lists every recipe. The most used ones:

| Recipe        | What it does                                                       |
| ------------- | ------------------------------------------------------------------ |
| `just run`    | Runs the program in debug mode                                     |
| `just watch`  | Re-checks the code on every change                                 |
| `just format` | Applies clippy fixes and formats the files                         |
| `just lint`   | Checks the formatting and runs clippy, changing nothing            |
| `just test`   | Runs the Rust tests and the extension's gjs tests                  |
| `just check`  | Runs every check: lint, tests, dependencies and secrets            |
| `just clean`  | Removes build outputs and `node_modules/` (run `just setup` again) |

Stop any running `pen-scroll` before `just run`, or every movement scrolls
twice. To pass options, use `cargo run -- --scroll-axis vertical`.

The scripts run every step even when one fails, so a single run shows all the
problems.

The pre-commit hook always looks for secrets and runs the other checks according
to the staged files. `just check` also covers known vulnerabilities, which need
the network.

The commit-msg hook runs commitlint, configured in `.commitlintrc`: messages
follow [Conventional Commits](https://www.conventionalcommits.org), such as
`feat: add scroll mode and axis options`, with body lines of at most 100
characters.

## Dependencies

`Cargo.lock` is committed, because the project is an executable. Every crate
must be audited or exempted in `supply-chain/`. After changing dependencies:

```zsh
cargo vet regenerate exemptions
```

An exemption only records that nobody reviewed the crate.

## Tests

The logic in `scroll.rs`, `config.rs` and `button_state.rs` is tested with
simulated events and values, without a tablet. `just test` also runs the tests
of the extension in `tests/extension/`, with plain `gjs`, through
`scripts/test-extension.sh`:

- `state.test.js` tests `extension/state.js`, which parses the state file and
  decides;
- `backup.test.js` tests `extension/backup.js`, which changes and restores the
  GNOME settings. It runs with `GSETTINGS_BACKEND=memory` and every directory
  (`HOME`, `XDG_RUNTIME_DIR`, `XDG_STATE_HOME`, the temporary one) under a
  temporary one, and refuses to start with another backend, so the real settings
  are never touched.

`gjs` has to be installed (it comes with GNOME). `extension.js` imports GNOME
Shell modules, so it cannot be tested this way, and it keeps only the glue.

None of that shows that GNOME scrolls or that the click is suppressed. After
changing how it scrolls or clicks, try it with the pen, reinstalling the
extension and logging in again:

- scrolling in both directions and on both axes, in the window under the pen;
- releasing the button over a link at the end of a scroll: it must not open;
- a quick click on a link: it must open once, and the right one;
- the button in an application with `enabled = false`: the middle click works;
- `kill -9` on `pen-scroll`: `button-action` goes back within `restore-interval`
  seconds;
- logging out with the suppression on and in again without `pen-scroll`: the
  value is back;
- drawing, including pressure, with the program running;
- unplugging and replugging the tablet.
