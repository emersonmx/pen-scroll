//! Pen-to-wheel conversion. Pure logic: no devices, no I/O.

use evdev::{
    AbsInfo, AbsoluteAxisCode, EventType, InputEvent, KeyCode, RelativeAxisCode,
    SynchronizationCode,
};
use thiserror::Error;

/// High-resolution wheel units per notch, as defined by the kernel.
pub const UNITS_PER_NOTCH: i32 = 120;
/// Maximum of the virtual mouse's absolute axes.
pub const ABS_MAX: i32 = 65535;

/// Turns pen travel into high-resolution and regular wheel events.
#[derive(Debug)]
pub struct Axis {
    hi_res_code: RelativeAxisCode,
    code: RelativeAxisCode,
    units_per_step: f64,
    pending: f64,
    notch: i32,
}

impl Axis {
    pub fn new(hi_res_code: RelativeAxisCode, code: RelativeAxisCode, units_per_step: f64) -> Self {
        Self {
            hi_res_code,
            code,
            units_per_step,
            pending: 0.0,
            notch: 0,
        }
    }

    /// Forgets the fractions carried over from earlier movement.
    pub fn reset(&mut self) {
        self.pending = 0.0;
        self.notch = 0;
    }

    /// Adds pen travel (in device steps) and returns the wheel events it
    /// produces: one high-resolution event, plus one regular event when a full
    /// notch was completed. Fractions are carried over to the next call.
    pub fn feed(&mut self, steps: i32) -> Vec<InputEvent> {
        self.pending += f64::from(steps) * self.units_per_step;
        // Truncates toward zero, like Python's `int()`.
        let units = self.pending as i32;
        if units == 0 {
            return Vec::new();
        }
        self.pending -= f64::from(units);
        self.notch += units;
        let notches = self.notch / UNITS_PER_NOTCH;
        self.notch -= notches * UNITS_PER_NOTCH;
        let mut events = vec![relative(self.hi_res_code, units)];
        if notches != 0 {
            events.push(relative(self.code, notches));
        }
        events
    }
}

/// The part of the tablet that maps to the monitor, and its resolutions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub width: f64,
    pub height: f64,
    pub x_resolution: f64,
    pub y_resolution: f64,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum GeometryError {
    #[error("the pen reports a resolution of zero or less on its {0} axis")]
    InvalidResolution(&'static str),
    #[error("the pen reports a maximum of zero or less on its {0} axis")]
    InvalidMaximum(&'static str),
}

impl Geometry {
    /// Builds the geometry from the pen's X and Y axes. GNOME's `keep-aspect`
    /// crops the tablet area to the monitor's aspect ratio, anchored at the
    /// top left.
    pub fn new(x: &AbsInfo, y: &AbsInfo, aspect: f64) -> Result<Self, GeometryError> {
        for (name, info) in [("X", x), ("Y", y)] {
            if info.resolution() <= 0 {
                return Err(GeometryError::InvalidResolution(name));
            }
            if info.maximum() <= 0 {
                return Err(GeometryError::InvalidMaximum(name));
            }
        }
        let x_resolution = f64::from(x.resolution());
        let y_resolution = f64::from(y.resolution());
        let ratio =
            (f64::from(x.maximum()) / x_resolution) / (f64::from(y.maximum()) / y_resolution);
        let height = f64::from(y.maximum()) * (ratio / aspect).min(1.0);
        let width = f64::from(x.maximum()) * (aspect / ratio).min(1.0);
        Ok(Self {
            width,
            height,
            x_resolution,
            y_resolution,
        })
    }
}

/// How the scroller behaves.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub button: KeyCode,
    pub mm_per_notch: f64,
    pub natural: bool,
    pub vertical: bool,
    pub horizontal: bool,
    /// When false, presses of the button are ignored.
    pub enabled: bool,
}

/// Pen state when the scroller starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenState {
    pub x: i32,
    pub y: i32,
    pub in_range: bool,
}

/// Tracks the pen and emits virtual mouse events once per `SYN_REPORT`.
#[derive(Debug)]
pub struct PenScroller {
    button: KeyCode,
    geometry: Geometry,
    vertical: Axis,
    horizontal: Axis,
    use_vertical: bool,
    use_horizontal: bool,
    enabled: bool,
    x: i32,
    y: i32,
    held: bool,
    in_range: bool,
    last: Option<(i32, i32)>,
}

impl PenScroller {
    pub fn new(geometry: Geometry, settings: Settings, state: PenState) -> Self {
        let (vertical, horizontal) = axes(&geometry, &settings);
        Self {
            button: settings.button,
            vertical,
            horizontal,
            use_vertical: settings.vertical,
            use_horizontal: settings.horizontal,
            enabled: settings.enabled,
            geometry,
            x: state.x,
            y: state.y,
            held: false,
            in_range: state.in_range,
            last: None,
        }
    }

    /// Applies new settings to the axes, dropping any movement carried over.
    /// The button is kept, since it is the same for every application.
    pub fn configure(&mut self, settings: Settings) {
        (self.vertical, self.horizontal) = axes(&self.geometry, &settings);
        self.use_vertical = settings.vertical;
        self.use_horizontal = settings.horizontal;
        self.enabled = settings.enabled;
    }

    /// Feeds one pen event and returns the events to send to the virtual
    /// mouse. The result is empty except on a `SYN_REPORT` that has something
    /// to emit.
    pub fn handle(&mut self, event: InputEvent) -> Vec<InputEvent> {
        let (code, value) = (event.code(), event.value());
        match event.event_type() {
            EventType::ABSOLUTE => {
                if code == AbsoluteAxisCode::ABS_X.0 {
                    self.x = value;
                } else if code == AbsoluteAxisCode::ABS_Y.0 {
                    self.y = value;
                }
            }
            EventType::KEY => {
                if code == self.button.0 {
                    self.held = value != 0;
                } else if code == KeyCode::BTN_TOOL_PEN.0 {
                    self.in_range = value != 0;
                }
            }
            EventType::SYNCHRONIZATION if code == SynchronizationCode::SYN_REPORT.0 => {
                return self.frame();
            }
            _ => {}
        }
        Vec::new()
    }

    fn frame(&mut self) -> Vec<InputEvent> {
        if !(self.enabled && self.held && self.in_range) {
            self.last = None;
            return Vec::new();
        }
        let events = match self.last {
            None => {
                self.vertical.reset();
                self.horizontal.reset();
                self.mouse_to_pen()
            }
            Some((last_x, last_y)) => self.scroll(self.x - last_x, self.y - last_y),
        };
        self.last = Some((self.x, self.y));
        events
    }

    fn mouse_to_pen(&self) -> Vec<InputEvent> {
        [
            (AbsoluteAxisCode::ABS_X, self.x, self.geometry.width),
            (AbsoluteAxisCode::ABS_Y, self.y, self.geometry.height),
        ]
        .into_iter()
        .map(|(code, value, size)| {
            let position = (f64::from(value) / size).min(1.0) * f64::from(ABS_MAX);
            // Ties to even, like Python's `round()`.
            InputEvent::new(
                EventType::ABSOLUTE.0,
                code.0,
                position.round_ties_even() as i32,
            )
        })
        .collect()
    }

    fn scroll(&mut self, dx: i32, dy: i32) -> Vec<InputEvent> {
        let mut events = Vec::new();
        if self.use_vertical {
            events.extend(self.vertical.feed(dy));
        }
        if self.use_horizontal {
            events.extend(self.horizontal.feed(dx));
        }
        events
    }
}

fn axes(geometry: &Geometry, settings: &Settings) -> (Axis, Axis) {
    // Wheel up is positive, while the tablet's Y axis grows downwards.
    let sign = if settings.natural { -1 } else { 1 };
    let scale = f64::from(sign * UNITS_PER_NOTCH) / settings.mm_per_notch;
    (
        Axis::new(
            RelativeAxisCode::REL_WHEEL_HI_RES,
            RelativeAxisCode::REL_WHEEL,
            -scale / geometry.y_resolution,
        ),
        Axis::new(
            RelativeAxisCode::REL_HWHEEL_HI_RES,
            RelativeAxisCode::REL_HWHEEL,
            scale / geometry.x_resolution,
        ),
    )
}

fn relative(code: RelativeAxisCode, value: i32) -> InputEvent {
    InputEvent::new(EventType::RELATIVE.0, code.0, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEEL_HI: u16 = RelativeAxisCode::REL_WHEEL_HI_RES.0;
    const WHEEL: u16 = RelativeAxisCode::REL_WHEEL.0;
    const HWHEEL_HI: u16 = RelativeAxisCode::REL_HWHEEL_HI_RES.0;
    const HWHEEL: u16 = RelativeAxisCode::REL_HWHEEL.0;
    const ABS_X: u16 = AbsoluteAxisCode::ABS_X.0;
    const ABS_Y: u16 = AbsoluteAxisCode::ABS_Y.0;

    fn summary(events: &[InputEvent]) -> Vec<(u16, i32)> {
        events.iter().map(|e| (e.code(), e.value())).collect()
    }

    fn axis(units_per_step: f64) -> Axis {
        Axis::new(
            RelativeAxisCode::REL_WHEEL_HI_RES,
            RelativeAxisCode::REL_WHEEL,
            units_per_step,
        )
    }

    // A 16:9 tablet of 1600x900 steps at 10 steps/mm, so geometry is exact.
    fn tablet() -> Geometry {
        let x = AbsInfo::new(0, 0, 1600, 0, 0, 10);
        let y = AbsInfo::new(0, 0, 900, 0, 0, 10);
        Geometry::new(&x, &y, 16.0 / 9.0).unwrap()
    }

    fn settings() -> Settings {
        Settings {
            button: KeyCode::BTN_STYLUS,
            mm_per_notch: 5.0,
            natural: false,
            vertical: true,
            horizontal: false,
            enabled: true,
        }
    }

    fn scroller(settings: Settings) -> PenScroller {
        PenScroller::new(
            tablet(),
            settings,
            PenState {
                x: 800,
                y: 450,
                in_range: true,
            },
        )
    }

    fn key(code: KeyCode, value: i32) -> InputEvent {
        InputEvent::new(EventType::KEY.0, code.0, value)
    }

    fn abs(code: u16, value: i32) -> InputEvent {
        InputEvent::new(EventType::ABSOLUTE.0, code, value)
    }

    fn syn() -> InputEvent {
        InputEvent::new(
            EventType::SYNCHRONIZATION.0,
            SynchronizationCode::SYN_REPORT.0,
            0,
        )
    }

    /// Sends the events followed by a `SYN_REPORT` and returns what came out.
    fn frame(scroller: &mut PenScroller, events: &[InputEvent]) -> Vec<InputEvent> {
        for event in events {
            assert!(scroller.handle(*event).is_empty());
        }
        scroller.handle(syn())
    }

    /// Presses the button and positions the pen.
    fn press(scroller: &mut PenScroller) {
        let out = frame(scroller, &[key(KeyCode::BTN_STYLUS, 1)]);
        assert_eq!(out.len(), 2);
    }

    // 12 units per step: one notch every 10 steps.
    const FAST: f64 = 12.0;

    #[test]
    fn axis_emits_nothing_below_one_unit() {
        let mut axis = axis(0.4);
        assert!(axis.feed(1).is_empty());
        assert!(axis.feed(1).is_empty());
    }

    #[test]
    fn axis_carries_fractions_over() {
        let mut axis = axis(0.4);
        assert!(axis.feed(1).is_empty()); // 0.4
        assert!(axis.feed(1).is_empty()); // 0.8
        assert_eq!(summary(&axis.feed(1)), [(WHEEL_HI, 1)]); // 1.2 -> 1, 0.2 left
        assert!(axis.feed(1).is_empty()); // 0.6
        assert_eq!(summary(&axis.feed(1)), [(WHEEL_HI, 1)]); // 1.0
    }

    #[test]
    fn axis_emits_a_notch_after_120_units() {
        let mut axis = axis(FAST);
        assert_eq!(summary(&axis.feed(9)), [(WHEEL_HI, 108)]);
        assert_eq!(summary(&axis.feed(1)), [(WHEEL_HI, 12), (WHEEL, 1)]);
        assert_eq!(summary(&axis.feed(1)), [(WHEEL_HI, 12)]);
    }

    #[test]
    fn axis_emits_several_notches_at_once() {
        let mut axis = axis(FAST);
        assert_eq!(summary(&axis.feed(25)), [(WHEEL_HI, 300), (WHEEL, 2)]);
    }

    #[test]
    fn axis_negative_direction_truncates_toward_zero() {
        let mut axis = axis(FAST);
        assert_eq!(summary(&axis.feed(-9)), [(WHEEL_HI, -108)]);
        assert_eq!(summary(&axis.feed(-1)), [(WHEEL_HI, -12), (WHEEL, -1)]);
        let mut axis = self::axis(0.4);
        assert!(axis.feed(-1).is_empty());
        assert!(axis.feed(-1).is_empty());
        assert_eq!(summary(&axis.feed(-1)), [(WHEEL_HI, -1)]);
    }

    #[test]
    fn axis_reset_drops_carried_remainders() {
        let mut axis = axis(0.4);
        axis.feed(2);
        axis.reset();
        assert!(axis.feed(1).is_empty());
        assert!(axis.feed(1).is_empty());

        let mut axis = self::axis(FAST);
        axis.feed(9);
        axis.reset();
        assert_eq!(summary(&axis.feed(9)), [(WHEEL_HI, 108)]);
    }

    #[test]
    fn first_frame_only_moves_the_mouse() {
        let mut s = scroller(settings());
        let out = frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]);
        // 800/1600 and 450/900 of the range, rounded half to even.
        assert_eq!(summary(&out), [(ABS_X, 32768), (ABS_Y, 32768)]);
    }

    #[test]
    fn moving_down_scrolls_down_with_the_default_sign() {
        let mut s = scroller(settings());
        press(&mut s);
        // 5 mm per notch at 10 steps/mm: 50 steps per notch.
        let out = frame(&mut s, &[abs(ABS_Y, 500)]);
        assert_eq!(summary(&out), [(WHEEL_HI, -120), (WHEEL, -1)]);
    }

    #[test]
    fn moving_up_scrolls_up() {
        let mut s = scroller(settings());
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_Y, 400)]);
        assert_eq!(summary(&out), [(WHEEL_HI, 120), (WHEEL, 1)]);
    }

    #[test]
    fn natural_inverts_the_direction() {
        let mut s = scroller(Settings {
            natural: true,
            ..settings()
        });
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_Y, 500)]);
        assert_eq!(summary(&out), [(WHEEL_HI, 120), (WHEEL, 1)]);
    }

    #[test]
    fn horizontal_movement_is_ignored_when_off() {
        let mut s = scroller(settings());
        press(&mut s);
        assert!(frame(&mut s, &[abs(ABS_X, 900)]).is_empty());
    }

    #[test]
    fn horizontal_movement_scrolls_when_on() {
        let mut s = scroller(Settings {
            horizontal: true,
            ..settings()
        });
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_X, 850)]);
        assert_eq!(summary(&out), [(HWHEEL_HI, 120), (HWHEEL, 1)]);
        let out = frame(&mut s, &[abs(ABS_X, 800)]);
        assert_eq!(summary(&out), [(HWHEEL_HI, -120), (HWHEEL, -1)]);
    }

    #[test]
    fn vertical_movement_is_ignored_when_off() {
        let mut s = scroller(Settings {
            vertical: false,
            horizontal: true,
            ..settings()
        });
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_X, 850), abs(ABS_Y, 400)]);
        assert_eq!(summary(&out), [(HWHEEL_HI, 120), (HWHEEL, 1)]);
    }

    #[test]
    fn both_axes_can_scroll_in_one_frame() {
        let mut s = scroller(Settings {
            horizontal: true,
            ..settings()
        });
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_X, 850), abs(ABS_Y, 400)]);
        assert_eq!(
            summary(&out),
            [(WHEEL_HI, 120), (WHEEL, 1), (HWHEEL_HI, 120), (HWHEEL, 1)]
        );
    }

    #[test]
    fn slow_movement_carries_fractions_across_frames() {
        let mut s = scroller(settings());
        press(&mut s);
        // 2.4 units per step: 2.4 -> 2, 2.8 -> 2, 3.2 -> 3.
        let mut units = Vec::new();
        for y in [449, 448, 447, 446] {
            let out = frame(&mut s, &[abs(ABS_Y, y)]);
            units.push(out.first().map(|e| e.value()));
        }
        assert_eq!(units, [Some(2), Some(2), Some(3), Some(2)]);
    }

    #[test]
    fn movement_without_the_button_does_nothing() {
        let mut s = scroller(settings());
        assert!(frame(&mut s, &[abs(ABS_Y, 400)]).is_empty());
        assert!(frame(&mut s, &[abs(ABS_Y, 300)]).is_empty());
    }

    #[test]
    fn stops_on_release() {
        let mut s = scroller(settings());
        press(&mut s);
        assert!(frame(&mut s, &[key(KeyCode::BTN_STYLUS, 0), abs(ABS_Y, 300)]).is_empty());
        assert!(frame(&mut s, &[abs(ABS_Y, 200)]).is_empty());
    }

    #[test]
    fn stops_when_the_pen_leaves_range() {
        let mut s = scroller(settings());
        press(&mut s);
        assert!(frame(&mut s, &[key(KeyCode::BTN_TOOL_PEN, 0), abs(ABS_Y, 300)]).is_empty());
        assert!(frame(&mut s, &[abs(ABS_Y, 200)]).is_empty());
    }

    #[test]
    fn pressing_again_does_not_jump() {
        let mut s = scroller(settings());
        press(&mut s);
        frame(&mut s, &[key(KeyCode::BTN_STYLUS, 0)]);
        frame(&mut s, &[abs(ABS_Y, 100), abs(ABS_X, 100)]);
        // The first frame after pressing only repositions the mouse.
        let out = frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|e| e.event_type() == EventType::ABSOLUTE));
        // The next one scrolls relative to that position.
        let out = frame(&mut s, &[abs(ABS_Y, 50)]);
        assert_eq!(summary(&out), [(WHEEL_HI, 120), (WHEEL, 1)]);
    }

    #[test]
    fn coming_back_into_range_does_not_jump() {
        let mut s = scroller(settings());
        press(&mut s);
        frame(&mut s, &[key(KeyCode::BTN_TOOL_PEN, 0)]);
        frame(&mut s, &[abs(ABS_Y, 100)]);
        let out = frame(&mut s, &[key(KeyCode::BTN_TOOL_PEN, 1)]);
        assert!(out.iter().all(|e| e.event_type() == EventType::ABSOLUTE));
    }

    #[test]
    fn remainders_do_not_survive_a_new_press() {
        let mut s = scroller(settings());
        press(&mut s);
        frame(&mut s, &[abs(ABS_Y, 449)]); // 2.4 units pending
        frame(&mut s, &[key(KeyCode::BTN_STYLUS, 0)]);
        press(&mut s);
        // One step from the new origin: 2.4 units again, not 4.8.
        let out = frame(&mut s, &[abs(ABS_Y, 448)]);
        assert_eq!(summary(&out), [(WHEEL_HI, 2)]);
    }

    #[test]
    fn the_other_button_is_ignored() {
        let mut s = scroller(settings());
        assert!(frame(&mut s, &[key(KeyCode::BTN_STYLUS2, 1)]).is_empty());
        assert!(frame(&mut s, &[abs(ABS_Y, 300)]).is_empty());

        let mut s = scroller(Settings {
            button: KeyCode::BTN_STYLUS2,
            ..settings()
        });
        assert!(frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]).is_empty());
        assert!(frame(&mut s, &[abs(ABS_Y, 300)]).is_empty());
        assert_eq!(frame(&mut s, &[key(KeyCode::BTN_STYLUS2, 1)]).len(), 2);
    }

    #[test]
    fn pen_not_in_range_at_start_waits_for_proximity() {
        let mut s = PenScroller::new(
            tablet(),
            settings(),
            PenState {
                x: 0,
                y: 0,
                in_range: false,
            },
        );
        assert!(frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]).is_empty());
        assert_eq!(frame(&mut s, &[key(KeyCode::BTN_TOOL_PEN, 1)]).len(), 2);
    }

    #[test]
    fn mouse_position_is_clamped_at_the_far_edge() {
        let x = AbsInfo::new(0, 0, 1000, 0, 0, 10);
        let y = AbsInfo::new(0, 0, 1000, 0, 0, 10);
        // Square tablet on a 16:9 monitor: the full width but only the top
        // 9/16 of the height maps to the screen.
        let geometry = Geometry::new(&x, &y, 16.0 / 9.0).unwrap();
        let mut s = PenScroller::new(
            geometry,
            settings(),
            PenState {
                x: 1000,
                y: 900,
                in_range: true,
            },
        );
        let out = frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]);
        assert_eq!(summary(&out), [(ABS_X, 65535), (ABS_Y, 65535)]);
    }

    #[test]
    fn mouse_position_inside_the_area_is_proportional() {
        let mut s = PenScroller::new(
            tablet(),
            settings(),
            PenState {
                x: 400,
                y: 225,
                in_range: true,
            },
        );
        let out = frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]);
        assert_eq!(summary(&out), [(ABS_X, 16384), (ABS_Y, 16384)]);
    }

    #[test]
    fn geometry_crops_a_tablet_wider_than_the_monitor() {
        // 2:1 tablet, 16:9 monitor: full height, width cropped.
        let x = AbsInfo::new(0, 0, 2000, 0, 0, 10);
        let y = AbsInfo::new(0, 0, 1000, 0, 0, 10);
        let g = Geometry::new(&x, &y, 16.0 / 9.0).unwrap();
        assert_eq!(g.height, 1000.0);
        assert!((g.width - 2000.0 * (16.0 / 9.0) / 2.0).abs() < 1e-9);
        assert_eq!((g.x_resolution, g.y_resolution), (10.0, 10.0));
    }

    #[test]
    fn geometry_crops_a_tablet_narrower_than_the_monitor() {
        // 4:3 tablet, 16:9 monitor: full width, height cropped.
        let x = AbsInfo::new(0, 0, 1600, 0, 0, 10);
        let y = AbsInfo::new(0, 0, 1200, 0, 0, 10);
        let g = Geometry::new(&x, &y, 16.0 / 9.0).unwrap();
        assert_eq!(g.width, 1600.0);
        assert!((g.height - 900.0).abs() < 1e-9);
    }

    #[test]
    fn geometry_accounts_for_different_resolutions() {
        // Same step counts, but X has twice the resolution: the physical
        // ratio is 1:1 instead of 2:1.
        let x = AbsInfo::new(0, 0, 2000, 0, 0, 20);
        let y = AbsInfo::new(0, 0, 1000, 0, 0, 10);
        let g = Geometry::new(&x, &y, 1.0).unwrap();
        assert_eq!((g.width, g.height), (2000.0, 1000.0));
    }

    #[test]
    fn geometry_rejects_zero_resolution() {
        let ok = AbsInfo::new(0, 0, 1000, 0, 0, 10);
        let zero = AbsInfo::new(0, 0, 1000, 0, 0, 0);
        assert_eq!(
            Geometry::new(&zero, &ok, 1.0),
            Err(GeometryError::InvalidResolution("X"))
        );
        assert_eq!(
            Geometry::new(&ok, &zero, 1.0),
            Err(GeometryError::InvalidResolution("Y"))
        );
    }

    #[test]
    fn geometry_rejects_zero_maximum() {
        let ok = AbsInfo::new(0, 0, 1000, 0, 0, 10);
        let zero = AbsInfo::new(0, 0, 0, 0, 0, 10);
        assert_eq!(
            Geometry::new(&zero, &ok, 1.0),
            Err(GeometryError::InvalidMaximum("X"))
        );
        assert_eq!(
            Geometry::new(&ok, &zero, 1.0),
            Err(GeometryError::InvalidMaximum("Y"))
        );
    }

    #[test]
    fn configure_changes_the_speed() {
        let mut s = scroller(settings());
        s.configure(Settings {
            mm_per_notch: 10.0,
            ..settings()
        });
        press(&mut s);
        // 100 steps per notch now.
        assert_eq!(
            summary(&frame(&mut s, &[abs(ABS_Y, 400)])),
            [(WHEEL_HI, 60)]
        );
    }

    #[test]
    fn configure_changes_the_direction() {
        let mut s = scroller(settings());
        s.configure(Settings {
            natural: true,
            ..settings()
        });
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_Y, 500)]);
        assert_eq!(summary(&out), [(WHEEL_HI, 120), (WHEEL, 1)]);
    }

    #[test]
    fn configure_changes_the_axes() {
        let mut s = scroller(settings());
        s.configure(Settings {
            vertical: false,
            horizontal: true,
            ..settings()
        });
        press(&mut s);
        let out = frame(&mut s, &[abs(ABS_X, 850), abs(ABS_Y, 400)]);
        assert_eq!(summary(&out), [(HWHEEL_HI, 120), (HWHEEL, 1)]);
    }

    #[test]
    fn configure_drops_movement_from_the_previous_settings() {
        let mut s = scroller(settings());
        press(&mut s);
        // 48 units of vertical movement carried over.
        assert_eq!(
            summary(&frame(&mut s, &[abs(ABS_Y, 430)])),
            [(WHEEL_HI, 48)]
        );
        s.configure(settings());
        // 72 more would complete a notch if the old 48 were still there.
        assert_eq!(
            summary(&frame(&mut s, &[abs(ABS_Y, 400)])),
            [(WHEEL_HI, 72)]
        );
    }

    #[test]
    fn a_disabled_press_emits_nothing() {
        let mut s = scroller(Settings {
            enabled: false,
            ..settings()
        });
        assert!(frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]).is_empty());
        assert!(frame(&mut s, &[abs(ABS_Y, 400)]).is_empty());
    }

    #[test]
    fn the_next_press_works_again_without_leftover_movement() {
        let mut s = scroller(Settings {
            enabled: false,
            ..settings()
        });
        frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]);
        frame(&mut s, &[abs(ABS_Y, 400)]);
        frame(&mut s, &[key(KeyCode::BTN_STYLUS, 0)]);
        s.configure(settings());
        // The pen is at y = 400 now: the mouse goes there, with no scroll.
        let out = frame(&mut s, &[key(KeyCode::BTN_STYLUS, 1)]);
        assert_eq!(summary(&out), [(ABS_X, 32768), (ABS_Y, 29127)]);
        // 20 steps is 48 units, with nothing carried over.
        assert_eq!(
            summary(&frame(&mut s, &[abs(ABS_Y, 380)])),
            [(WHEEL_HI, 48)]
        );
    }
}
