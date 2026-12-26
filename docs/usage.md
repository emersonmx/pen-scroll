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

To uninstall (the package is named `app`):

```zsh
cargo uninstall --root ~/.local app
rm -f ~/.local/share/applications/pen-scroll.desktop ~/.config/autostart/pen-scroll.desktop
```

## Starting and stopping

It has no window. Start it from the applications or by running `pen-scroll`.
Stop it with the **Stop** action in the icon's context menu, with Ctrl+C in the
terminal, or with `pkill -x pen-scroll`.

Run only one instance: with two, every movement scrolls twice. Nothing prevents
a second one from starting. `pgrep -a pen-scroll` lists them.

## Options

| Option           | Values                           | Default   | Meaning                                         |
| ---------------- | -------------------------------- | --------- | ----------------------------------------------- |
| `--button`       | `lower`, `upper`                 | `lower`   | Pen button that scrolls                         |
| `--mm-per-notch` | number greater than 0            | `5`       | Pen travel for one wheel notch; lower is faster |
| `--scroll-mode`  | `natural`, `follow-pen`          | `natural` | Which way the content scrolls                   |
| `--scroll-axis`  | `vertical`, `horizontal`, `both` | `both`    | Which axes scroll                               |
| `--aspect`       | number greater than 0            | 16/9      | Monitor aspect ratio                            |

- `natural`: the content moves with the pen, as if dragged.
- `follow-pen`: the view moves with the pen, so moving down scrolls down.

`--aspect` takes a decimal number: use `1.6` for a 16:10 monitor.

## Configuration file

The same options can go in `~/.config/pen-scroll/config.toml` (or
`$XDG_CONFIG_HOME/pen-scroll/config.toml`). The file and every value in it are
optional:

```toml
button = "lower"
mm-per-notch = 5
scroll-mode = "natural"
scroll-axis = "both"

[apps."org.kde.krita"]
mm-per-notch = 3
scroll-axis = "vertical"
```

It is read once, at startup, so restart `pen-scroll` after changing it. An
invalid value or an unknown key stops the program with an error that shows the
file and the line.

`aspect` is also accepted at the top of the file.

An `[apps."<id>"]` section accepts `mm-per-notch`, `scroll-mode` and
`scroll-axis`. **Sections are checked but have no effect yet:** switching by
focused application is still being developed.

Each value is chosen on its own, from the first place that sets it:

1. the command line;
2. the application's section;
3. the top of the file;
4. the default.

An option on the command line therefore applies to every application, while the
values it does not set still come from the file.

## Troubleshooting

**It scrolls twice as much as it should.** Two instances are running. Stop one.

**`cannot create the virtual mouse`.** Check the write access to `/dev/uinput`.
With `No such device`, the kernel was probably updated without a reboot, and its
modules can no longer be loaded: reboot.

**Nothing happens, and no `Using ...` line is printed.** No pen was found. Check
that the tablet is connected and that you can read `/dev/input/event*`. The
program keeps looking every 2 seconds.

**Scrolling reaches the wrong place.** Set `--aspect` to the monitor's ratio.
Several monitors are not supported.

**The button also pastes text or opens links.** GNOME maps the button to a
middle click by itself, and `pen-scroll` does not block it. See
[Middle click](design.md#middle-click).

**Two cursors show on the screen.** One belongs to the pen and the other to the
virtual mouse, which has to be over the window that scrolls.
