#!/usr/bin/env -S uv --quiet run --script
# /// script
# requires-python = ">=3.15"
# dependencies = [
#     "evdev-binary>=2.0.0",
# ]
# ///
"""Scroll by holding a Wacom pen button and moving the pen (Wayland).

The pen is only read, never grabbed, so drawing is unaffected. Scrolling is
emitted by a virtual absolute mouse, which is first placed where the pen is.
Assumes a single monitor.
"""

import argparse
import time

import evdev
from evdev import AbsInfo, InputDevice, UInput
from evdev import ecodes as e

WACOM_VENDOR = 0x056A
BUTTONS = {"lower": e.BTN_STYLUS, "upper": e.BTN_STYLUS2}
UNITS_PER_NOTCH = 120
ABS_MAX = 65535
RETRY_SECONDS = 2


class Axis:
    """Turns pen travel into high-resolution and regular wheel events."""

    def __init__(self, hi_res_code: int, code: int, units_per_step: float) -> None:
        self.hi_res_code = hi_res_code
        self.code = code
        self.units_per_step = units_per_step
        self.reset()

    def reset(self) -> None:
        self.pending = 0.0
        self.notch = 0

    def feed(self, steps: int) -> list[tuple[int, int]]:
        self.pending += steps * self.units_per_step
        units = int(self.pending)
        if not units:
            return []
        self.pending -= units
        self.notch += units
        notches = int(self.notch / UNITS_PER_NOTCH)
        self.notch -= notches * UNITS_PER_NOTCH
        events = [(self.hi_res_code, units)]
        if notches:
            events.append((self.code, notches))
        return events


class PenScroller:
    def __init__(self, pen, mouse, args: argparse.Namespace) -> None:
        self.pen = pen
        self.mouse = mouse
        self.button = BUTTONS[args.button]
        x_info, y_info = pen.absinfo(e.ABS_X), pen.absinfo(e.ABS_Y)
        self.width = x_info.max
        # GNOME's keep-aspect crops the tablet area to the monitor's ratio.
        ratio = (x_info.max / x_info.resolution) / (y_info.max / y_info.resolution)
        self.height = y_info.max * min(1, ratio / args.aspect)
        self.width *= min(1, args.aspect / ratio)

        # Wheel up is positive, while the tablet's Y axis grows downwards.
        sign = -1 if args.natural else 1
        scale = sign * UNITS_PER_NOTCH / args.mm_per_notch
        self.vertical = Axis(
            e.REL_WHEEL_HI_RES, e.REL_WHEEL, -scale / y_info.resolution
        )
        self.horizontal = Axis(
            e.REL_HWHEEL_HI_RES, e.REL_HWHEEL, scale / x_info.resolution
        )
        self.use_horizontal = args.horizontal
        self.sync()

    def sync(self) -> None:
        """Reload the pen state from the kernel and stop scrolling."""
        self.x = self.pen.absinfo(e.ABS_X).value
        self.y = self.pen.absinfo(e.ABS_Y).value
        self.held = False
        self.in_range = e.BTN_TOOL_PEN in self.pen.active_keys()
        self.last = None

    def handle(self, event) -> None:
        if event.type == e.EV_ABS:
            if event.code == e.ABS_X:
                self.x = event.value
            elif event.code == e.ABS_Y:
                self.y = event.value
        elif event.type == e.EV_KEY:
            if event.code == self.button:
                self.held = bool(event.value)
            elif event.code == e.BTN_TOOL_PEN:
                self.in_range = bool(event.value)
        elif event.type == e.EV_SYN:
            if event.code == e.SYN_DROPPED:
                self.sync()
            elif event.code == e.SYN_REPORT:
                self.frame()

    def frame(self) -> None:
        if not (self.held and self.in_range):
            self.last = None
            return
        if self.last is None:
            self.vertical.reset()
            self.horizontal.reset()
            self.move_mouse_to_pen()
        else:
            self.scroll(self.x - self.last[0], self.y - self.last[1])
        self.last = (self.x, self.y)

    def move_mouse_to_pen(self) -> None:
        for code, value, size in (
            (e.ABS_X, self.x, self.width),
            (e.ABS_Y, self.y, self.height),
        ):
            self.mouse.write(e.EV_ABS, code, round(min(1, value / size) * ABS_MAX))
        self.mouse.syn()

    def scroll(self, dx: int, dy: int) -> None:
        events = self.vertical.feed(dy)
        if self.use_horizontal:
            events += self.horizontal.feed(dx)
        for code, value in events:
            self.mouse.write(e.EV_REL, code, value)
        if events:
            self.mouse.syn()


def find_pen() -> InputDevice | None:
    for path in evdev.list_devices():
        try:
            device = InputDevice(path)
        except OSError:
            continue
        keys = device.capabilities().get(e.EV_KEY, [])
        if device.info.vendor == WACOM_VENDOR and e.BTN_TOOL_PEN in keys:
            return device
        device.close()
    return None


def create_mouse() -> UInput:
    axis = AbsInfo(value=0, min=0, max=ABS_MAX, fuzz=0, flat=0, resolution=0)
    return UInput(
        {
            e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT, e.BTN_MIDDLE],
            e.EV_ABS: [(e.ABS_X, axis), (e.ABS_Y, axis)],
            e.EV_REL: [
                e.REL_WHEEL,
                e.REL_HWHEEL,
                e.REL_WHEEL_HI_RES,
                e.REL_HWHEEL_HI_RES,
            ],
        },
        name="Pen Scroll Virtual Mouse",
    )


def positive_float(text: str) -> float:
    value = float(text)
    if value <= 0:
        raise argparse.ArgumentTypeError("must be greater than zero")
    return value


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--button", choices=BUTTONS, default="lower")
    parser.add_argument(
        "--mm-per-notch",
        type=positive_float,
        default=5.0,
        help="pen travel for one wheel notch; lower is faster (default: 5)",
    )
    parser.add_argument(
        "--natural", action="store_true", help="drag the content with the pen"
    )
    parser.add_argument(
        "--horizontal", action="store_true", help="also scroll sideways"
    )
    parser.add_argument(
        "--aspect",
        type=positive_float,
        default=16 / 9,
        help="monitor aspect ratio (default: 16/9)",
    )
    return parser.parse_args(argv)


def main() -> int:
    args = parse_args()
    with create_mouse() as mouse:
        try:
            while True:
                pen = find_pen()
                if pen is None:
                    time.sleep(RETRY_SECONDS)
                    continue
                print(f"Using {pen.name} ({pen.path})", flush=True)
                try:
                    scroller = PenScroller(pen, mouse, args)
                    for event in pen.read_loop():
                        scroller.handle(event)
                except OSError as error:
                    print(f"Pen lost: {error}", flush=True)
                    time.sleep(RETRY_SECONDS)
                finally:
                    pen.close()
        except KeyboardInterrupt:
            return 0


if __name__ == "__main__":
    raise SystemExit(main())
