# Design

## Why it runs outside GNOME

GNOME has no scroll action for stylus buttons. On X11, tools such as Easystroke
could do it, but Wayland does not let a program intercept another one's input.
So `pen-scroll` works below the compositor: it reads the pen from the kernel
through evdev and scrolls with a virtual mouse created through uinput. To GNOME
it looks like a regular mouse with a wheel.

## Flow

1. Find the pen: a device with the Wacom vendor ID (`0x056a`) and
   `BTN_TOOL_PEN`. `BTN_STYLUS` does not identify it, because the tablet's Pad
   device also advertises that button.
2. Read its events without grabbing it.
3. When the button is pressed with the pen in range, move the virtual mouse to
   the pen, so the wheel events reach the window under it. Nothing scrolls yet.
4. While the button is held, turn pen movement into wheel events.
5. Stop when the button is released or the pen leaves range. The next press
   starts from the pen's new position, without a jump.

If the pen disconnects, the program looks for it again every 2 seconds. If the
virtual mouse fails, the program ends.

## Modules

| File in `app/src/`       | Role                                                         |
| ------------------------ | ------------------------------------------------------------ |
| `main.rs`                | Main loop; finds the pen again after a disconnect            |
| `cli.rs`                 | Command-line options                                         |
| `config.rs`              | Configuration file and the precedence of the values          |
| Settings per application | no                                                           | yes |
| `device.rs`              | Finds and reads the pen, creates the virtual mouse           |
| `focus.rs`               | Reads the focused application                                |
| `scroll.rs`              | Pen events in, mouse events out; no I/O, so it can be tested |

## From millimeters to wheel events

The tablet reports positions in steps and its resolution in steps per
millimeter. The kernel defines a wheel notch as 120 high-resolution units:

```text
units = steps × 120 / (mm-per-notch × resolution)
```

Movement is held until it reaches 4 units (about 0.17 mm of pen travel at the
default 5 mm per notch). Then all its whole units are emitted as
`REL_WHEEL_HI_RES`, plus one `REL_WHEEL` for each full notch, for programs that
only understand notches. The horizontal axis does the same with
`REL_HWHEEL_HI_RES` and `REL_HWHEEL`. What is not emitted carries over to the
next movement, so slow movements are not lost, and is dropped on a new press.

Each movement is sent as two frames, one `SYN_REPORT` each: the first has 1 unit
in the movement's direction, the second the remaining units and the notch, if
any. With both axes, the first frame has 1 unit of each axis that emits and the
second the rest of both. The total is the same as in one frame. Moving the mouse
to the pen on a press is a single frame.

Each frame must end with one `SYN_REPORT`. The evdev crate's
`VirtualDevice::emit` adds it, so the code does not send its own: each frame is
one call.

## From tablet to screen

GNOME's `keep-aspect` setting crops the tablet area to the monitor's shape. The
program applies the same crop before converting the position to the virtual
mouse's range (0 to 65535), which is why it needs the monitor's aspect ratio. It
assumes the setting is on and that the crop starts at the top left corner; the
latter was not confirmed.

## Decisions

### The pen is never grabbed

Grabbing would hide the button from GNOME and allow stopping the cursor, but
every stroke would have to go through a virtual tablet that preserves pressure,
tilt and mapping. A bug would then affect drawing, not only scrolling.

### The focused application comes from a file

Wayland does not tell a program which application has the focus, and GNOME
restricts that information to its own components. A small GNOME Shell extension,
in `extension/`, writes the application's ID to
`$XDG_RUNTIME_DIR/pen-scroll-focused-app` on every focus change, and
`pen-scroll` reads it when the scroll button is pressed.

Only the current value matters, not each change, so a file is enough. A socket
or D-Bus would need another thread and handling for either side starting first.
The file is in memory and replaced atomically, so reading it is fast and never
gives a partial ID. If it is missing, the general settings apply.

The ID is the name of the application's `.desktop` file, or the window's class
when there is none.

### Middle click

GNOME turns the lower button into a middle click, which may paste text or open
links. `pen-scroll` only reads the pen, so it cannot prevent that. The ways out
found so far, none of them in the project:

- changing the button's action in the GNOME settings, which was ruled out;
- a libinput quirk that hides the button from the desktop, which was tried and
  removed;
- grabbing the pen, with the cost described above.

### Two cursors

GNOME draws a cursor for the pen and another for the mouse. An input device
cannot choose its cursor's look, so `pen-scroll` cannot change it. The mouse
cursor stays where the last scroll started.

### Each movement is two frames

Xwayland shows the pen and the mouse to X11 clients as two devices of the same
master pointer. The pen is not grabbed, so its motion and the wheel events
alternate, and each alternation sends the client a device change. Chromium 126
(the Steam client's interface, for one) reacts by discarding the next scroll
event of the device, which only records the valuator's position. With pen motion
between all wheel frames, every one was discarded and nothing scrolled. Newer
Chromium no longer does that, and native Wayland applications are not affected.

So each movement is sent as two frames: the first, with 1 unit, is what old
Chromium discards, and the second scrolls. Other applications get the same total
as before. That is why movement waits for 4 units (a single unit would be lost
entirely), and why no frame ever has a zero unit or one against the direction,
since libinput restarts its accumulation when the direction changes. Not
confirmed with the pen yet.

### Lost events

When the kernel drops events (`SYN_DROPPED`), the evdev crate compares the
device's state and reports what changed. A button release lost that way still
arrives, so scrolling does not get stuck.

## The Python prototype

The project started as [`handle_scroll.py`](history/handle_scroll.py), kept as
history and no longer updated. With the same simulated pen path, the first Rust
version emitted exactly the same events. Differences since then:

|                      | Prototype           | `pen-scroll`                          |
| -------------------- | ------------------- | ------------------------------------- |
| Direction            | `--natural`, off    | `--scroll-mode`, `natural` by default |
| Axes                 | `--horizontal`, off | `--scroll-axis`, `both` by default    |
| Horizontal only      | no                  | yes                                   |
| Configuration file   | no                  | yes                                   |
| After `SYN_DROPPED`  | stops scrolling     | continues if the button is still held |
| Virtual mouse errors | retries forever     | ends the program                      |

To get the prototype's defaults, use
`--scroll-mode follow-pen --scroll-axis vertical`.
