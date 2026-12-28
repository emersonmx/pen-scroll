# pen-scroll

Scroll by holding a Wacom pen button and moving the pen, on GNOME/Wayland.

## Index

- `docs/usage.md`: installing, options, configuration file, troubleshooting.
- `docs/design.md`: how it works, modules, decisions and limitations. Read it
  before changing the code.
- `docs/development.md`: setup, commands, dependencies and tests.
- `docs/history/`: the original Python prototype. Do not update it.
- `app/`: the Rust crate, which builds the `pen-scroll` binary.
- `extension/`: the GNOME Shell extension that reports the focused application
  and changes the pen button's action in the GNOME settings, to keep it from
  clicking where pen-scroll scrolls.
- `tests/extension/`: gjs tests of the extension, run by `just test`.
- `justfile` and `scripts/`: every project command; `just check` runs all
  checks.

## Rules

- Never install or download anything, including crates, without the user's
  explicit confirmation.
- Never change GNOME settings or add a systemd service unless the user asks. The
  one exception is the extension's change of the pen button's action, which is
  the product itself: it must always save a backup first and restore it. Tests
  of it use `GSETTINGS_BACKEND=memory` and temporary directories, never the real
  settings, and nobody runs `gsettings set` or `dconf write` on the user's real
  ones.
- Prefer a configuration option to a fixed value whenever it is a preference.
  Only the names of the files shared with the extension and kernel or GNOME
  codes stay fixed.
- Never grab the pen; drawing must stay unaffected.
- Before running the program, check `pgrep -a pen-scroll`: two instances scroll
  twice. Ask the user before stopping theirs.
- Tests use simulated events. Only the user can confirm that it scrolls, with
  the physical pen; say so instead of reporting it as working.
