# pen-scroll

Scroll by holding a Wacom pen button and moving the pen, on GNOME/Wayland.

## Index

- `docs/usage.md`: installing, options, configuration file, troubleshooting.
- `docs/design.md`: how it works, modules, decisions and limitations. Read it
  before changing the code.
- `docs/development.md`: setup, commands, dependencies and tests.
- `docs/history/`: the original Python prototype. Do not update it.
- `app/`: the Rust crate, which builds the `pen-scroll` binary.
- `extension/`: the GNOME Shell extension that reports the focused application.
- `justfile` and `scripts/`: every project command; `just check` runs all
  checks.

## Rules

- Never install or download anything, including crates, without the user's
  explicit confirmation.
- Never change GNOME settings or add a systemd service unless the user asks.
- Never grab the pen; drawing must stay unaffected.
- Before running the program, check `pgrep -a pen-scroll`: two instances scroll
  twice. Ask the user before stopping theirs.
- Tests use simulated events. Only the user can confirm that it scrolls, with
  the physical pen; say so instead of reporting it as working.
