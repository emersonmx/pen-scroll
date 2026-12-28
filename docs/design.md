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
   the pen, so the wheel events reach the window under it. Nothing scrolls yet:
   the gesture is undecided.
4. It becomes a scroll when the pen moves `click-distance` from where it was
   pressed, or the button has been held for `click-timeout`. The movement held
   back until then is scrolled at once, so none of it is lost. From then on, pen
   movement becomes wheel events while the button is held.
5. If the button is released before that, it was a quick click: the virtual
   mouse clicks at the press position, in two frames (press, release), but only
   while the extension is suppressing the button's own click. Leaving the range
   cancels it.
6. Stop when the button is released or the pen leaves range. The next press
   starts from the pen's new position, without a jump.

If the pen disconnects, the program looks for it again every 2 seconds. If the
virtual mouse fails, the program ends.

### A single instance

Two instances would scroll twice, and each would click, so the second one is
refused. Before creating the virtual mouse, `main` takes an exclusive lock
(`File::try_lock` of the standard library, no new dependency) on
`$XDG_RUNTIME_DIR/pen-scroll-lock` and holds it until it ends; the kernel
releases it even after a crash, so a leftover file does no harm. The file is
never truncated or deleted, because the lock is on the file itself. If another
process holds the lock, the program fails with `pen-scroll is already running`.
If there is no runtime directory, or the file cannot be opened or locked for
another reason, it warns and goes on: the scroll works without the lock.

## Modules

| File in `app/src/` | Role                                                         |
| ------------------ | ------------------------------------------------------------ |
| `main.rs`          | Main loop; finds the pen again after a disconnect            |
| `cli.rs`           | Command-line options                                         |
| `config.rs`        | Configuration file and the precedence of the values          |
| `device.rs`        | Finds and reads the pen, creates the virtual mouse           |
| `focus.rs`         | Reads the focused application; paths in `$XDG_RUNTIME_DIR`   |
| `button_state.rs`  | Writes the state file that the extension reads               |
| `click.rs`         | Reads which click to emit, as written by the extension       |
| `instance.rs`      | The lock that allows a single instance                       |
| `scroll.rs`        | Pen events in, mouse events out; no I/O, so it can be tested |

| File in `extension/` | Role                                                            |
| -------------------- | --------------------------------------------------------------- |
| `extension.js`       | Focus, file monitor, timer; the only one that needs GNOME Shell |
| `state.js`           | Reads the state file and decides; no imports                    |
| `backup.js`          | Changes and restores the GNOME settings; no Shell imports       |

`state.js` and `backup.js` can be run by plain `gjs`, which is how
`tests/extension/` tests them.

## From millimeters to wheel events

The tablet reports positions in steps and its resolution in steps per
millimeter. The kernel defines a wheel notch as 120 high-resolution units:

```text
units = steps × 120 / (mm-per-notch × resolution)
```

A press scrolls nothing until the gesture is decided (see [Flow](#flow)); the
movement since the press is then converted as below, as if it had been scrolled
all along. The distance that decides is straight, in millimeters, using the
resolution of each axis, and the time comes from the events' timestamps, so the
module needs no clock. So the scroll starts a little late: after
`click-distance` of pen travel or `click-timeout`, whichever comes first. With
`click-timeout = 0` it starts at once, as it did before the click existed.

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
to the pen on a press is a single frame, and so is the press of a click, which
also moves the mouse to the press position, because the real pen has moved the
cursor since.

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
gives a partial ID. If it is missing, the general settings apply. The other
files shared with the extension work the same way, and are described under
[Middle click](#middle-click).

The ID is the name of the application's `.desktop` file, or the window's class
when there is none.

### Middle click

GNOME turns the lower button into a middle click (`button-action='middle'`),
which may paste text or open links. Releasing it over a link at the end of a
scroll opened the link. `pen-scroll` only reads the pen, so it cannot prevent
that. The ways out considered:

- Filtering the event in the extension does not work: mutter registers its own
  handler first, and delivers the event to the application before an extension
  could drop it.
- A libinput quirk that hides the button from the desktop was tried and removed.
- Grabbing the pen has the cost described above.
- Changing the button's action in the GNOME settings works, and is what the
  extension does. In mutter 51.2, with the action `keybinding` and an empty
  shortcut, the button event is dropped. evdev is not affected, so the scroll
  continues.

The settings are `button-action` and `button-keybinding` (`secondary-` for the
upper button) of `org.gnome.desktop.peripherals.tablet.stylus`, at
`/org/gnome/desktop/peripherals/stylus/<id>/`. The `<id>` is the tool's serial
(`MSC_SERIAL`, read as unsigned) in lower-case hexadecimal, or
`default-<vendor>:<product>` when the serial is 0 or 1, like mutter's
`lookup_tool_settings`. Only `pen-scroll` can see the serial, so it publishes
it.

There are two entries, though, and both are suppressed. On one machine the
kernel's serial was `178128ad`, but mutter 51.2 saw the tool with serial 0 (it
announces `hardware_serial(0, 0)` on Wayland), so it read `default-056a:0392`,
and the middle click still reached the applications next to `pen-scroll`'s own.
Why mutter sees 0 is not known. Since `pen-scroll` cannot tell which entry
mutter reads, it publishes both (`stylus` and `default-stylus`) and the
extension suppresses both. mutter drops a button whose action is `keybinding`,
so suppressing the entry it reads is enough, and the other one is harmless. When
`stylus` is itself the default entry, there is only one.

Since GNOME decides without knowing whether the pen moved, it suppresses the
click always, and `pen-scroll` clicks by itself when the gesture is a quick
click, from the virtual mouse, which already has the three buttons. So a quick
click on a link still opens it, and only the click at the end of a scroll is
gone. The suppression is per application: it is on where the scroll is, and off
where `enabled = false`, for example in a drawing program that uses the button.

#### Files

| File                                                    | Who writes it | What for                                                                             |
| ------------------------------------------------------- | ------------- | ------------------------------------------------------------------------------------ |
| `$XDG_RUNTIME_DIR/pen-scroll-focused-app`               | extension     | The focused application, read on each press                                          |
| `$XDG_RUNTIME_DIR/pen-scroll-state`                     | pen-scroll    | `pid`, `button`, `stylus`, `default-stylus`, `enabled`, `restore-interval`, `except` |
| `$XDG_RUNTIME_DIR/pen-scroll-click`                     | extension     | `middle`, `right` or `default`: the click to emit; absent if off                     |
| `$XDG_STATE_HOME/pen-scroll/stylus-backup.json`         | extension     | The original values of the serial's entry (`~/.local/state` by default)              |
| `$XDG_STATE_HOME/pen-scroll/stylus-default-backup.json` | extension     | The original values of the default entry                                             |

The state file has one `key=value` per line. `default-stylus` is always there,
even when equal to `stylus`; an extension that finds it missing or invalid uses
only `stylus`. `enabled` is the general value, and there is an `except` line for
each application where it is the opposite; both come from the same resolution as
the scroll itself, so command-line options count. An application ID with a line
break is skipped with a warning. The file is written when the stylus is first
known, and again when it changes, and it outlives the program: a process is
`pen-scroll` when `/proc/<pid>/comm` says so. When it restarts it replaces the
file, which the extension notices.

#### What the extension does

It evaluates when the focus or the state file changes, and every
`restore-interval` seconds while a change is in place, to notice that
`pen-scroll` ended. It suppresses when `pen-scroll` is alive and has the scroll
on in the focused application, and restores otherwise. Only the actions
`middle`, `right` and `default` are touched; with any other (back, forward,
shortcut, switch monitor) nothing changes.

Suppressing: save the backups, write the empty shortcut, then the action, then
write `pen-scroll-click`. Restoring: delete `pen-scroll-click`, write the action
back, then the shortcut, apply, and only then delete the backup. A value that
was never set (`null` in the backup) is reset, not copied. Each entry has its
own backup, in the same format and with the same rules; `StylusBackup` handles
one entry, and `ButtonSuppressor` coordinates the two and the click.

- The backup holds the user's values, is written atomically and durably before
  any change, and is never overwritten while it exists. If it cannot be written,
  nothing changes. If it cannot be read or does not make sense, nothing is
  suppressed and an error is logged, so the only copy of the original is not
  lost.
- `pen-scroll-click` comes from the backups, never from the settings, which
  already hold the changed value. `pen-scroll` clicks only while it exists,
  because otherwise GNOME would also click, and the click would be doubled.
- All or nothing: the original action of each wanted entry (from its backup, or
  else from the settings, or else the schema's default) has to be `middle`,
  `right` or `default`, and its keys writable. Otherwise no entry is suppressed,
  and any already suppressed is restored, since mutter's entry is unknown. This
  is checked before anything is written.
- `pen-scroll-click` exists only while every wanted entry is suppressed without
  error. It is deleted before anything is restored or left half-done, and
  written last: a missing click is better than a doubled one. If the originals
  differ, the one the user set explicitly wins over one left unset, and the
  serial's wins if both are set.
- A backup of the serial's file that holds the default entry (from a version
  that knew only one) is restored before the default slot suppresses it;
  otherwise it would save the suppressed values as the original. If that restore
  fails, the path is not suppressed from the other slot. A backup that cannot be
  read, in either file, stops all new suppression.
- A backup for another stylus or button is restored before the new one is
  suppressed.
- If the settings are no longer the extension's, the user changed them, for
  example in GNOME Settings. The new value is respected: the backup is dropped
  and nothing is restored. The next suppression backs up the new value. The
  periodic check does not suppress again by itself, which avoids a fight while
  GNOME Settings is open. When the user changed only one entry, the click is
  gone, so the periodic check restores the other entry too and stops, instead of
  flapping every `restore-interval` seconds; the next focus or state change
  suppresses both again.

| Failure                                 | Who restores                                                    |
| --------------------------------------- | --------------------------------------------------------------- |
| `pen-scroll` exits, fails or is killed  | The extension, in `restore-interval` seconds                    |
| The extension is disabled, session lock | `disable()`                                                     |
| GNOME Shell crashes, or the power fails | `enable()`, at the next login                                   |
| The extension was removed after a crash | By hand: see [Usage](usage.md#restoring-the-pen-button-by-hand) |

`enable()` finds the backups left behind and adopts them if the suppression is
still wanted, or restores them. A backup of the serial's file from a version
with one entry is adopted unchanged. `disable()` restores both entries, and a
failure in one does not stop the other.

#### Limits

- The focused application counts, not the one under the pen, as with the other
  per-application settings.
- If the focus changes while the button is held, the application may receive
  only half of a click.
- Without the extension, the middle click stays, including at the end of a
  scroll.
- The quick click comes out on release, from the virtual mouse. Its accuracy
  depends on how the pen maps to the screen (`--aspect`), which is not confirmed
  (see above): on small links, check.
- Confirmed by hand with the pen on GNOME Shell 51.2: a quick click clicks once,
  and the end of a scroll does not click. The automated tests use simulated
  events and the memory backend of GSettings.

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
