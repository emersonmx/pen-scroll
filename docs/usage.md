# Usage

Hold the scroll button on the pen, keep the pen in range of the tablet and move
it. The window under the pen scrolls until you release the button.

## Requirements

- Linux with GNOME on Wayland and a single monitor.
- A Wacom tablet. Only the Intuos Pro S (PTH-460) over USB was tried.
- Read access to `/dev/input/event*` and write access to `/dev/uinput`.
- A Rust toolchain, to build it.

## Installing

GNOME only finds programs in its own `PATH`, which usually includes
`~/.local/bin` but not directories added by a shell or a version manager:

```zsh
cargo install --locked --path app --root ~/.local
install -Dm644 desktop/pen-scroll.desktop ~/.local/share/applications/pen-scroll.desktop
```

**Pen Scroll** then shows up in the applications. If it does not, check that
GNOME can find the binary: the desktop entry stays hidden when it cannot.

To start it at login:

```zsh
install -Dm644 desktop/pen-scroll.desktop ~/.config/autostart/pen-scroll.desktop
```

### GNOME Shell extension

Needed for settings per application and to keep the pen button from clicking
where it scrolls (see [Middle click](#middle-click)). Without it, the scroll
works, but the button also sends its middle click. It supports GNOME Shell 51.

The files are copied, not linked, so copy them again after every update, then
log out and back in. All the `.js` files are needed, not only `extension.js`:

```zsh
mkdir -p ~/.local/share/gnome-shell/extensions
cp -rT extension ~/.local/share/gnome-shell/extensions/pen-scroll@emersonmx
```

After the first install, enable it:

```zsh
gnome-extensions enable pen-scroll@emersonmx
```

### Uninstalling

The package is named `app`:

```zsh
cargo uninstall --root ~/.local app
rm -f ~/.local/share/applications/pen-scroll.desktop ~/.config/autostart/pen-scroll.desktop
gnome-extensions uninstall pen-scroll@emersonmx
```

## Starting and stopping

It has no window. Start it from the applications or by running `pen-scroll`.
Stop it with the **Stop** action in the icon's context menu, with Ctrl+C in the
terminal, or with `pkill -x pen-scroll`.

Messages go to stderr, at `info` level and above. Set `RUST_LOG`, for example
`RUST_LOG=warn`, to change it; an unset, empty or invalid value means `info`.

Only one instance runs: a second one fails with `pen-scroll is already running`,
because two would scroll and click twice. The lock is
`$XDG_RUNTIME_DIR/pen-scroll-lock`, and it is released when the program ends,
even after a crash. Without a usable `XDG_RUNTIME_DIR`, or if the file cannot be
locked, it only warns and starts anyway, so `pgrep -a pen-scroll` shows whether
there are two.

## Options

| Option               | Values                                  | Default   | Meaning                                                   |
| -------------------- | --------------------------------------- | --------- | --------------------------------------------------------- |
| `--button`           | `lower`, `upper`                        | `lower`   | Pen button that scrolls                                   |
| `--mm-per-notch`     | number greater than 0                   | `5`       | Pen travel for one wheel notch; lower is faster           |
| `--scroll-mode`      | `natural`, `follow-pen`                 | `natural` | Which way the content scrolls                             |
| `--scroll-axis`      | `vertical`, `horizontal`, `both`        | `both`    | Which axes scroll                                         |
| `--aspect`           | number greater than 0                   | 16/9      | Monitor aspect ratio                                      |
| `--click-timeout`    | whole number of milliseconds, 0 or more | `300`     | How long the button may be held and still click           |
| `--click-distance`   | number of millimeters, 0 or more        | `1`       | How far the pen may move and still click                  |
| `--restore-interval` | whole number of seconds, 1 or more      | `2`       | How often the extension checks that `pen-scroll` is alive |

- `natural`: the content moves with the pen, as if dragged.
- `follow-pen`: the view moves with the pen, so moving down scrolls down.

`--aspect` takes a decimal number: use `1.6` for a 16:10 monitor.

The last three are explained in [Click and scroll](#click-and-scroll).

## Configuration file

The same options can go in `~/.config/pen-scroll/config.toml` (or
`$XDG_CONFIG_HOME/pen-scroll/config.toml`). The file and every value in it are
optional:

```toml
button = "lower"
mm-per-notch = 5
scroll-mode = "natural"
scroll-axis = "both"
click-timeout = 300
click-distance = 1
restore-interval = 2

[apps."org.kde.krita"]
mm-per-notch = 3
scroll-axis = "vertical"
click-timeout = 0
```

It is read once, at startup, so restart `pen-scroll` after changing it. An
invalid value or an unknown key stops the program with an error that shows the
file and the line.

`aspect` and `restore-interval` are also accepted at the top of the file.

Each value is chosen on its own, from the first place that sets it:

1. the command line;
2. the application's section;
3. the top of the file;
4. the default.

An option on the command line therefore applies to every application, while the
values it does not set still come from the file.

### Settings per application

An `[apps."<id>"]` section applies while that application has the focus. It
accepts `enabled`, `mm-per-notch`, `scroll-mode`, `scroll-axis`, `click-timeout`
and `click-distance`; `button`, `aspect` and `restore-interval` are the same for
every application. This needs the
[GNOME Shell extension](#gnome-shell-extension). Without it, only the top of the
file is used.

With `enabled = false`, the button does nothing in `pen-scroll`, and with the
extension GNOME handles it as usual, middle click included. It is also accepted
at the top of the file, to scroll only in chosen applications:

```toml
enabled = false

[apps."org.gnome.TextEditor"]
enabled = true
```

To find an application's ID, run this and focus its window within 3 seconds:

```zsh
sleep 3; cat $XDG_RUNTIME_DIR/pen-scroll-focused-app
```

`pen-scroll` also logs `focused application changed app="<id>"` when the button
is pressed in a different application. Copy the ID exactly, inside quotes.

The settings are chosen when the button is pressed and kept until the next
press. The focused application counts, not the window under the pen: a press on
a window without the focus may use the settings of the previous application.

## Click and scroll

Pressing the button does not scroll at once, so that a quick press, without
dragging, can still be a click: the pen has to move `click-distance` from where
it was pressed, or the button has to be held for `click-timeout`. The movement
until then is not lost: it scrolls as soon as the scroll starts. If the button
is released before, `pen-scroll` clicks at the point where it was pressed.
Leaving the range of the tablet cancels the click.

- `click-timeout`: with `0`, the scroll starts at once and nothing clicks, as
  before this existed.
- `click-distance`: with `0`, any movement already scrolls. The 1 mm default is
  above the hand's tremor.

The scroll therefore starts a little after the press. Both can be set for an
application. Nothing clicks where `enabled = false`.

## Middle click

By default GNOME turns the lower button into a middle click, which opens a link
when you release it over one, at the end of a scroll. With the extension, while
`pen-scroll` is running and scrolls in the focused application, the extension
changes the button's action in the GNOME settings so that it does nothing, and
`pen-scroll` makes the middle click itself when you press and release quickly.
So a quick click on a link still opens it, and a scroll that ends over one does
not. The details and their limits are in [Middle click](design.md#middle-click).

It only changes a button whose action is middle click, right click or the
default. When `pen-scroll` ends, when the extension is disabled, when the
application has `enabled = false` and at the next login after a crash, the
original value is restored. The original is saved before any change in
`~/.local/state/pen-scroll/stylus-backup.json` and `stylus-default-backup.json`
(or under `$XDG_STATE_HOME`): GNOME may read the button from the entry of the
pen's serial or from the tablet's default entry, so both are changed.

If you change the button's action yourself, in GNOME Settings, the new value is
kept.

Limits:

- It is the focused application that counts, not the one under the pen.
- If the focus changes while the button is held, an application may receive only
  half of a click.
- Without the extension, the middle click stays, even at the end of a scroll.
- The quick click is made when the button is released, by the virtual mouse. How
  precisely it hits a link depends on `--aspect` and on how the pen maps to the
  screen: check it on small links.

### Restoring the pen button by hand

If the extension was removed after a crash, and the button still does nothing,
read the backups and restore the values they hold. There are up to two, one for
each entry that was changed. This prints them:

```zsh
cat ~/.local/state/pen-scroll/stylus-backup.json
cat ~/.local/state/pen-scroll/stylus-default-backup.json
```

Each has the `path` of the stylus, the `button` (`button` or
`secondary-button`), and the `action` and `keybinding` to restore, where `null`
means the key was never set. Then, for each file that exists, for the lower
button (use the `secondary-` keys for the other), with the `path` from that
file:

```zsh
schema=org.gnome.desktop.peripherals.tablet.stylus:/org/gnome/desktop/peripherals/stylus/178128ad/
gsettings set $schema button-action middle
gsettings reset $schema button-keybinding
rm ~/.local/state/pen-scroll/stylus-backup.json
```

For the other file, the path ends in `default-056a:0392/` (with your tablet's
vendor and product) and the file to remove is `stylus-default-backup.json`. Use
`gsettings set $schema button-keybinding '<value>'` instead of `reset` when
`keybinding` is not `null`, and `reset` instead of `set` for the action when it
is `null`. Remove `$XDG_RUNTIME_DIR/pen-scroll-click` too, if it exists.

## Troubleshooting

**`pen-scroll is already running`.** Another instance holds the lock. Look for
it with `pgrep -a pen-scroll`, and stop it (for example with
`pkill -x pen-scroll`) if you want to start another.

**It scrolls twice as much as it should.** Two instances are running, which
happens only if the lock could not be taken (a warning at startup says so). Stop
one.

**`cannot create the virtual mouse`.** Check the write access to `/dev/uinput`.
With `No such device`, the kernel was probably updated without a reboot, and its
modules can no longer be loaded: reboot.

**Nothing happens, and no `using pen` message is logged.** No pen was found.
Check that the tablet is connected and that you can read `/dev/input/event*`.
The program keeps looking every 2 seconds.

**Scrolling reaches the wrong place.** Set `--aspect` to the monitor's ratio.
Several monitors are not supported.

**The settings of an application are not used.** Check that the extension is
active with `gnome-extensions info pen-scroll@emersonmx`, that the ID matches,
and that `pen-scroll` was restarted after the file changed.

**The button also pastes text or opens links.** The GNOME Shell extension has to
be installed, enabled (after logging out and in) and have the right files: check
with `gnome-extensions info pen-scroll@emersonmx` and that `state.js` and
`backup.js` are next to `extension.js`. `pen-scroll` has to be running, and the
scroll has to be on in the focused application. The button's action has to be
middle click, right click or the default; the extension leaves other actions
alone. After a pen is first used, `$XDG_RUNTIME_DIR/pen-scroll-state` appears
when it comes into range. Errors of the extension are in
`journalctl --user -b /usr/bin/gnome-shell | grep pen-scroll`. See
[Middle click](#middle-click).

**A quick click does nothing, or clicks twice.** It does nothing when the
extension is not suppressing the button; it clicks twice if both GNOME and
`pen-scroll` click, which means that `pen-scroll-click` exists while GNOME still
handles the button. Check with
`dconf dump /org/gnome/desktop/peripherals/stylus/` that both `button-action`
entries (the serial's and `default-<vendor>:<product>`) are `'keybinding'` while
`pen-scroll` scrolls; the extension needs a `pen-scroll` that publishes
`default-stylus`, so install both from the same version. Restart the extension
(log out and in). Two running instances of `pen-scroll` also click twice, which
the lock prevents.

**It scrolls late, or a click scrolls.** Adjust `click-timeout` and
`click-distance`. `--click-timeout 0` scrolls at once.

**Two cursors show on the screen.** One belongs to the pen and the other to the
virtual mouse, which has to be over the window that scrolls.
