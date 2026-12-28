//! Command-line options.

use clap::{Parser, ValueEnum};
use evdev::KeyCode;
use serde::Deserialize;

pub const DEFAULT_MM_PER_NOTCH: f64 = 5.0;
pub const DEFAULT_ASPECT: f64 = 16.0 / 9.0;
/// Milliseconds.
pub const DEFAULT_CLICK_TIMEOUT: u32 = 300;
/// Millimeters.
pub const DEFAULT_CLICK_DISTANCE: f64 = 1.0;
/// Seconds.
pub const DEFAULT_RESTORE_INTERVAL: u32 = 2;

/// Which pen button scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "kebab-case")]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollMode {
    /// The content moves with the pen, as if dragged.
    Natural,
    /// The view moves with the pen: moving down scrolls down.
    FollowPen,
}

/// Which axes scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "kebab-case")]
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
    #[arg(long, value_enum, help = "Pen button that scrolls [default: lower]")]
    pub button: Option<Button>,

    #[arg(
        long,
        value_parser = positive_float,
        help = "Pen travel for one wheel notch; lower is faster [default: 5]",
        value_name = "MM"
    )]
    pub mm_per_notch: Option<f64>,

    #[arg(
        long,
        value_enum,
        help = "Which way the content scrolls [default: natural]"
    )]
    pub scroll_mode: Option<ScrollMode>,

    #[arg(long, value_enum, help = "Which axes scroll [default: both]")]
    pub scroll_axis: Option<ScrollAxis>,

    #[arg(
        long,
        value_parser = positive_float,
        help = "Monitor aspect ratio [default: 16/9]",
        value_name = "RATIO"
    )]
    pub aspect: Option<f64>,

    #[arg(
        long,
        help = "Longest press, in milliseconds, that still clicks; 0 never clicks [default: 300]",
        value_name = "MS"
    )]
    pub click_timeout: Option<u32>,

    #[arg(
        long,
        value_parser = non_negative_float,
        help = "Farthest the pen may move, in millimeters, in a click; 0 means any movement scrolls [default: 1]",
        value_name = "MM"
    )]
    pub click_distance: Option<f64>,

    #[arg(
        long,
        value_parser = clap::value_parser!(u32).range(1..),
        help = "Seconds between the extension's checks that pen-scroll is alive [default: 2]",
        value_name = "SECONDS"
    )]
    pub restore_interval: Option<u32>,
}

/// Checks a number that must be finite and greater than zero. Shared by the
/// command line and the configuration file.
pub fn positive(value: f64) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err("must be a finite number greater than zero".to_owned())
    }
}

/// Checks a number that must be finite and not negative.
pub fn non_negative(value: f64) -> Result<f64, String> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err("must be a finite number, zero or greater".to_owned())
    }
}

fn non_negative_float(text: &str) -> Result<f64, String> {
    non_negative(text.parse().map_err(|error| format!("{error}"))?)
}

fn positive_float(text: &str) -> Result<f64, String> {
    positive(text.parse().map_err(|error| format!("{error}"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, clap::Error> {
        Args::try_parse_from(std::iter::once("pen-scroll").chain(args.iter().copied()))
    }

    #[test]
    fn leaves_unset_options_empty() {
        let args = parse(&[]).unwrap();
        assert_eq!(args.button, None);
        assert_eq!(args.mm_per_notch, None);
        assert_eq!(args.scroll_mode, None);
        assert_eq!(args.scroll_axis, None);
        assert_eq!(args.aspect, None);
        assert_eq!(args.click_timeout, None);
        assert_eq!(args.click_distance, None);
        assert_eq!(args.restore_interval, None);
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
            "--click-timeout",
            "250",
            "--click-distance",
            "0.5",
            "--restore-interval",
            "5",
        ])
        .unwrap();
        assert_eq!(args.button, Some(Button::Upper));
        assert_eq!(args.mm_per_notch, Some(2.5));
        assert_eq!(args.scroll_mode, Some(ScrollMode::FollowPen));
        assert_eq!(args.scroll_axis, Some(ScrollAxis::Vertical));
        assert_eq!(args.aspect, Some(1.6));
        assert_eq!(args.click_timeout, Some(250));
        assert_eq!(args.click_distance, Some(0.5));
        assert_eq!(args.restore_interval, Some(5));
    }

    #[test]
    fn zero_disables_the_click_limits() {
        let args = parse(&["--click-timeout", "0", "--click-distance", "0"]).unwrap();
        assert_eq!(args.click_timeout, Some(0));
        assert_eq!(args.click_distance, Some(0.0));
    }

    #[test]
    fn rejects_invalid_click_options() {
        for bad in ["-1", "1.5", "abc", ""] {
            assert!(
                parse(&["--click-timeout", bad]).is_err(),
                "click-timeout {bad}"
            );
        }
        for bad in ["-1", "-0.5", "nan", "inf", "-inf", "abc"] {
            assert!(
                parse(&["--click-distance", bad]).is_err(),
                "click-distance {bad}"
            );
        }
    }

    #[test]
    fn restore_interval_must_be_a_positive_integer() {
        for bad in ["0", "-1", "1.5", "abc"] {
            assert!(
                parse(&["--restore-interval", bad]).is_err(),
                "restore-interval {bad}"
            );
        }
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
