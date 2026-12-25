//! Command-line options.

use clap::{Parser, ValueEnum};
use evdev::KeyCode;

const DEFAULT_MM_PER_NOTCH: f64 = 5.0;
const DEFAULT_ASPECT: f64 = 16.0 / 9.0;

/// Which pen button scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Button {
    Lower,
    Upper,
}

impl Button {
    pub fn key_code(self) -> KeyCode {
        match self {
            Button::Lower => KeyCode::BTN_STYLUS,
            Button::Upper => KeyCode::BTN_STYLUS2,
        }
    }
}

/// Which way the content scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ScrollMode {
    /// The content moves with the pen, as if dragged.
    Natural,
    /// The view moves with the pen: moving down scrolls down.
    FollowPen,
}

/// Which axes scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
    Both,
}

impl ScrollAxis {
    pub fn vertical(self) -> bool {
        self != ScrollAxis::Horizontal
    }

    pub fn horizontal(self) -> bool {
        self != ScrollAxis::Vertical
    }
}

/// Scroll by holding a Wacom pen button and moving the pen (Wayland).
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Args {
    /// Pen button that scrolls.
    #[arg(long, value_enum, default_value_t = Button::Lower)]
    pub button: Button,

    /// Pen travel for one wheel notch; lower is faster.
    #[arg(
        long,
        value_parser = positive_float,
        default_value_t = DEFAULT_MM_PER_NOTCH,
        value_name = "MM"
    )]
    pub mm_per_notch: f64,

    /// Which way the content scrolls.
    #[arg(long, value_enum, default_value_t = ScrollMode::Natural)]
    pub scroll_mode: ScrollMode,

    /// Which axes scroll.
    #[arg(long, value_enum, default_value_t = ScrollAxis::Both)]
    pub scroll_axis: ScrollAxis,

    /// Monitor aspect ratio.
    #[arg(
        long,
        value_parser = positive_float,
        default_value_t = DEFAULT_ASPECT,
        hide_default_value = true,
        help = "Monitor aspect ratio [default: 16/9]",
        value_name = "RATIO"
    )]
    pub aspect: f64,
}

fn positive_float(text: &str) -> Result<f64, String> {
    let value: f64 = text.parse().map_err(|error| format!("{error}"))?;
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err("must be a finite number greater than zero".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, clap::Error> {
        Args::try_parse_from(std::iter::once("pen-scroll").chain(args.iter().copied()))
    }

    #[test]
    fn uses_the_expected_defaults() {
        let args = parse(&[]).unwrap();
        assert_eq!(args.button, Button::Lower);
        assert_eq!(args.mm_per_notch, 5.0);
        assert_eq!(args.scroll_mode, ScrollMode::Natural);
        assert_eq!(args.scroll_axis, ScrollAxis::Both);
        assert_eq!(args.aspect, 16.0 / 9.0);
    }

    #[test]
    fn accepts_every_option() {
        let args = parse(&[
            "--button",
            "upper",
            "--mm-per-notch",
            "2.5",
            "--scroll-mode",
            "follow-pen",
            "--scroll-axis",
            "vertical",
            "--aspect",
            "1.6",
        ])
        .unwrap();
        assert_eq!(args.button, Button::Upper);
        assert_eq!(args.mm_per_notch, 2.5);
        assert_eq!(args.scroll_mode, ScrollMode::FollowPen);
        assert_eq!(args.scroll_axis, ScrollAxis::Vertical);
        assert_eq!(args.aspect, 1.6);
    }

    #[test]
    fn buttons_map_to_stylus_keys() {
        assert_eq!(Button::Lower.key_code(), KeyCode::BTN_STYLUS);
        assert_eq!(Button::Upper.key_code(), KeyCode::BTN_STYLUS2);
    }

    #[test]
    fn rejects_unknown_button() {
        assert!(parse(&["--button", "middle"]).is_err());
    }

    #[test]
    fn scroll_axis_selects_the_axes() {
        let axes = |axis: ScrollAxis| (axis.vertical(), axis.horizontal());
        assert_eq!(axes(ScrollAxis::Vertical), (true, false));
        assert_eq!(axes(ScrollAxis::Horizontal), (false, true));
        assert_eq!(axes(ScrollAxis::Both), (true, true));
    }

    #[test]
    fn rejects_unknown_scroll_axis() {
        assert!(parse(&["--scroll-axis", "diagonal"]).is_err());
    }

    #[test]
    fn rejects_unknown_scroll_mode() {
        assert!(parse(&["--scroll-mode", "sideways"]).is_err());
    }

    #[test]
    fn rejects_values_that_are_not_positive_and_finite() {
        for bad in ["0", "-1", "-0.5", "nan", "inf", "-inf", "abc"] {
            assert!(
                parse(&["--mm-per-notch", bad]).is_err(),
                "mm-per-notch {bad}"
            );
            assert!(parse(&["--aspect", bad]).is_err(), "aspect {bad}");
        }
    }
}
