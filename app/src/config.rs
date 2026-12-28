//! The optional configuration file and the precedence of the settings.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, de::Error};

use crate::cli::{
    Args, Button, DEFAULT_ASPECT, DEFAULT_CLICK_DISTANCE, DEFAULT_CLICK_TIMEOUT,
    DEFAULT_MM_PER_NOTCH, DEFAULT_RESTORE_INTERVAL, ScrollAxis, ScrollMode, non_negative, positive,
};
use crate::scroll::Settings;

/// The file's contents. Every value is optional.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Config {
    enabled: Option<bool>,
    button: Option<Button>,
    #[serde(default, deserialize_with = "positive_number")]
    aspect: Option<f64>,
    #[serde(default, deserialize_with = "positive_number")]
    mm_per_notch: Option<f64>,
    scroll_mode: Option<ScrollMode>,
    scroll_axis: Option<ScrollAxis>,
    click_timeout: Option<u32>,
    #[serde(default, deserialize_with = "non_negative_number")]
    click_distance: Option<f64>,
    restore_interval: Option<NonZeroU32>,
    #[serde(default)]
    apps: HashMap<String, AppConfig>,
}

/// Values that an application can override.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct AppConfig {
    enabled: Option<bool>,
    #[serde(default, deserialize_with = "positive_number")]
    mm_per_notch: Option<f64>,
    scroll_mode: Option<ScrollMode>,
    scroll_axis: Option<ScrollAxis>,
    click_timeout: Option<u32>,
    #[serde(default, deserialize_with = "non_negative_number")]
    click_distance: Option<f64>,
}

/// Everything the program needs from the options and the file.
#[derive(Debug, Clone, Copy)]
pub struct Resolved {
    pub settings: Settings,
    pub aspect: f64,
    /// Seconds between the extension's checks that the program is alive.
    pub restore_interval: u32,
}

fn positive_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Option::<f64>::deserialize(deserializer)?
        .map(|value| positive(value).map_err(D::Error::custom))
        .transpose()
}

fn non_negative_number<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<f64>, D::Error> {
    Option::<f64>::deserialize(deserializer)?
        .map(|value| non_negative(value).map_err(D::Error::custom))
        .transpose()
}

/// `$XDG_CONFIG_HOME/pen-scroll/config.toml`, or `~/.config/...` when the
/// variable is unset, empty or not absolute, as the XDG specification says.
fn config_path(xdg_config_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = xdg_config_home
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("pen-scroll").join("config.toml"))
}

impl Config {
    /// Reads the file from the user's configuration directory. A missing file
    /// gives an empty configuration.
    pub fn load() -> Result<Config> {
        let path = config_path(
            std::env::var_os("XDG_CONFIG_HOME"),
            std::env::var_os("HOME"),
        );
        match path {
            Some(path) => Config::load_from(&path),
            None => Ok(Config::default()),
        }
    }

    fn load_from(path: &Path) -> Result<Config> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", path.display()));
            }
        };
        toml::from_str(&text)
            .with_context(|| format!("invalid configuration in {}", path.display()))
    }

    /// Picks each value from the first place that sets it: the command line,
    /// the application's section, the top of the file, the built-in default.
    pub fn resolve(&self, args: &Args, app: Option<&str>) -> Resolved {
        let section = app.and_then(|app| self.apps.get(app));
        let mm_per_notch = args
            .mm_per_notch
            .or(section.and_then(|section| section.mm_per_notch))
            .or(self.mm_per_notch)
            .unwrap_or(DEFAULT_MM_PER_NOTCH);
        let scroll_mode = args
            .scroll_mode
            .or(section.and_then(|section| section.scroll_mode))
            .or(self.scroll_mode)
            .unwrap_or(ScrollMode::Natural);
        let scroll_axis = args
            .scroll_axis
            .or(section.and_then(|section| section.scroll_axis))
            .or(self.scroll_axis)
            .unwrap_or(ScrollAxis::Both);
        let click_timeout = args
            .click_timeout
            .or(section.and_then(|section| section.click_timeout))
            .or(self.click_timeout)
            .unwrap_or(DEFAULT_CLICK_TIMEOUT);
        let click_distance = args
            .click_distance
            .or(section.and_then(|section| section.click_distance))
            .or(self.click_distance)
            .unwrap_or(DEFAULT_CLICK_DISTANCE);
        let restore_interval = args
            .restore_interval
            .or(self.restore_interval.map(NonZeroU32::get))
            .unwrap_or(DEFAULT_RESTORE_INTERVAL);
        let enabled = section
            .and_then(|section| section.enabled)
            .or(self.enabled)
            .unwrap_or(true);
        let button = args.button.or(self.button).unwrap_or(Button::Lower);

        Resolved {
            settings: Settings {
                button: button.key_code(),
                mm_per_notch,
                natural: scroll_mode == ScrollMode::Natural,
                vertical: scroll_axis.vertical(),
                horizontal: scroll_axis.horizontal(),
                enabled,
                click_timeout: Duration::from_millis(click_timeout.into()),
                click_distance,
            },
            aspect: args.aspect.or(self.aspect).unwrap_or(DEFAULT_ASPECT),
            restore_interval,
        }
    }

    /// Whether the scroll is enabled in general, and the applications where
    /// that is the opposite, sorted. They come from `resolve`, so the command
    /// line counts too.
    pub fn enabled_overview(&self, args: &Args) -> (bool, Vec<String>) {
        let general = self.resolve(args, None).settings.enabled;
        let mut except: Vec<String> = self
            .apps
            .keys()
            .filter(|app| self.resolve(args, Some(app.as_str())).settings.enabled != general)
            .cloned()
            .collect();
        except.sort();
        (general, except)
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use evdev::KeyCode;

    use super::*;

    fn parse(text: &str) -> Result<Config, toml::de::Error> {
        toml::from_str(text)
    }

    fn args(options: &[&str]) -> Args {
        Args::try_parse_from(std::iter::once("pen-scroll").chain(options.iter().copied())).unwrap()
    }

    const FULL: &str = r#"
        button = "upper"
        aspect = 1.6
        mm-per-notch = 4
        scroll-mode = "follow-pen"
        scroll-axis = "vertical"

        [apps."org.kde.krita"]
        mm-per-notch = 2.5
        scroll-axis = "horizontal"

        [apps."empty"]
    "#;

    #[test]
    fn empty_config_resolves_to_the_defaults() {
        let resolved = Config::default().resolve(&args(&[]), None);
        assert_eq!(resolved.settings.button, KeyCode::BTN_STYLUS);
        assert_eq!(resolved.settings.mm_per_notch, 5.0);
        assert!(resolved.settings.natural);
        assert!(resolved.settings.vertical && resolved.settings.horizontal);
        assert_eq!(resolved.aspect, 16.0 / 9.0);
    }

    #[test]
    fn the_top_of_the_file_overrides_the_defaults() {
        let resolved = parse(FULL).unwrap().resolve(&args(&[]), None);
        assert_eq!(resolved.settings.button, KeyCode::BTN_STYLUS2);
        assert_eq!(resolved.settings.mm_per_notch, 4.0);
        assert!(!resolved.settings.natural);
        assert!(resolved.settings.vertical && !resolved.settings.horizontal);
        assert_eq!(resolved.aspect, 1.6);
    }

    #[test]
    fn an_app_section_overrides_the_top_and_keeps_the_rest() {
        let resolved = parse(FULL)
            .unwrap()
            .resolve(&args(&[]), Some("org.kde.krita"));
        assert_eq!(resolved.settings.mm_per_notch, 2.5);
        assert!(!resolved.settings.vertical && resolved.settings.horizontal);
        // Not set in the section, so the top of the file applies.
        assert!(!resolved.settings.natural);
        assert_eq!(resolved.settings.button, KeyCode::BTN_STYLUS2);
    }

    #[test]
    fn an_unknown_app_or_an_empty_section_uses_the_top() {
        let config = parse(FULL).unwrap();
        for app in ["other", "empty"] {
            let resolved = config.resolve(&args(&[]), Some(app));
            assert_eq!(resolved.settings.mm_per_notch, 4.0, "{app}");
            assert!(resolved.settings.vertical && !resolved.settings.horizontal);
        }
    }

    #[test]
    fn the_command_line_overrides_every_level() {
        let resolved = parse(FULL).unwrap().resolve(
            &args(&[
                "--button",
                "lower",
                "--mm-per-notch",
                "9",
                "--scroll-mode",
                "natural",
                "--scroll-axis",
                "both",
                "--aspect",
                "2",
            ]),
            Some("org.kde.krita"),
        );
        assert_eq!(resolved.settings.button, KeyCode::BTN_STYLUS);
        assert_eq!(resolved.settings.mm_per_notch, 9.0);
        assert!(resolved.settings.natural);
        assert!(resolved.settings.vertical && resolved.settings.horizontal);
        assert_eq!(resolved.aspect, 2.0);
    }

    #[test]
    fn a_partial_command_line_leaves_the_other_levels_alone() {
        let resolved = parse(FULL)
            .unwrap()
            .resolve(&args(&["--scroll-mode", "natural"]), Some("org.kde.krita"));
        assert!(resolved.settings.natural);
        assert_eq!(resolved.settings.mm_per_notch, 2.5);
    }

    #[test]
    fn integers_are_accepted_for_numbers() {
        let config = parse("mm-per-notch = 5\naspect = 2").unwrap();
        let resolved = config.resolve(&args(&[]), None);
        assert_eq!(resolved.settings.mm_per_notch, 5.0);
        assert_eq!(resolved.aspect, 2.0);
    }

    #[test]
    fn enabled_defaults_to_true_and_follows_the_precedence() {
        let enabled = |text: &str, app: Option<&str>| {
            parse(text)
                .unwrap()
                .resolve(&args(&[]), app)
                .settings
                .enabled
        };
        assert!(enabled("", None));
        assert!(!enabled("enabled = false", None));
        let top_true = "enabled = true\n[apps.a]\nenabled = false";
        assert!(enabled(top_true, None));
        assert!(!enabled(top_true, Some("a")));
        let top_false = "enabled = false\n[apps.a]\nenabled = true";
        assert!(!enabled(top_false, None));
        assert!(enabled(top_false, Some("a")));
        assert!(!enabled(top_false, Some("other")));
    }

    #[test]
    fn the_click_settings_default_to_300_ms_1_mm_and_2_seconds() {
        let resolved = Config::default().resolve(&args(&[]), None);
        assert_eq!(resolved.settings.click_timeout, Duration::from_millis(300));
        assert_eq!(resolved.settings.click_distance, 1.0);
        assert_eq!(resolved.restore_interval, 2);
    }

    const CLICK: &str = r#"
        click-timeout = 200
        click-distance = 0.5
        restore-interval = 4

        [apps.a]
        click-timeout = 0
        click-distance = 0

        [apps.b]
        click-timeout = 500
    "#;

    #[test]
    fn the_click_settings_follow_the_precedence() {
        let config = parse(CLICK).unwrap();
        let timeout =
            |options: &[&str], app| config.resolve(&args(options), app).settings.click_timeout;
        let distance =
            |options: &[&str], app| config.resolve(&args(options), app).settings.click_distance;
        let ms = Duration::from_millis;
        assert_eq!(timeout(&[], None), ms(200));
        assert_eq!(timeout(&[], Some("a")), ms(0));
        assert_eq!(timeout(&[], Some("b")), ms(500));
        assert_eq!(timeout(&[], Some("other")), ms(200));
        assert_eq!(timeout(&["--click-timeout", "10"], Some("a")), ms(10));
        assert_eq!(distance(&[], None), 0.5);
        assert_eq!(distance(&[], Some("a")), 0.0);
        // Not set in the section, so the top of the file applies.
        assert_eq!(distance(&[], Some("b")), 0.5);
        assert_eq!(distance(&["--click-distance", "3"], Some("a")), 3.0);
    }

    #[test]
    fn restore_interval_is_global_and_follows_the_command_line() {
        let config = parse(CLICK).unwrap();
        assert_eq!(config.resolve(&args(&[]), Some("a")).restore_interval, 4);
        let resolved = config.resolve(&args(&["--restore-interval", "9"]), None);
        assert_eq!(resolved.restore_interval, 9);
        assert!(parse("[apps.x]\nrestore-interval = 3").is_err());
    }

    #[test]
    fn rejects_invalid_click_values() {
        for bad in ["-1", "1.5", "\"5\""] {
            assert!(parse(&format!("click-timeout = {bad}")).is_err(), "{bad}");
            assert!(
                parse(&format!("[apps.x]\nclick-timeout = {bad}")).is_err(),
                "section {bad}"
            );
        }
        for bad in ["-1", "-0.5", "nan", "inf", "-inf", "\"1\""] {
            assert!(parse(&format!("click-distance = {bad}")).is_err(), "{bad}");
            assert!(
                parse(&format!("[apps.x]\nclick-distance = {bad}")).is_err(),
                "section {bad}"
            );
        }
        for bad in ["0", "-1", "1.5", "\"2\""] {
            assert!(
                parse(&format!("restore-interval = {bad}")).is_err(),
                "{bad}"
            );
        }
        assert!(parse("click-timeout = 0\nclick-distance = 0").is_ok());
    }

    #[test]
    fn the_overview_lists_the_apps_that_differ_from_the_general_value() {
        let overview =
            |text: &str, options: &[&str]| parse(text).unwrap().enabled_overview(&args(options));
        assert_eq!(overview("", &[]), (true, vec![]));
        let off = "enabled = false\n[apps.b]\nenabled = true\n[apps.a]\nenabled = true\n[apps.c]\nenabled = false\n[apps.d]";
        assert_eq!(overview(off, &[]), (false, vec!["a".into(), "b".into()]));
        let on = "[apps.krita]\nenabled = false\n[apps.x]\nenabled = true\n[apps.y]\nscroll-axis = \"both\"";
        assert_eq!(overview(on, &[]), (true, vec!["krita".into()]));
    }

    #[test]
    fn rejects_a_non_boolean_enabled() {
        assert!(parse("enabled = \"no\"").is_err());
        assert!(parse("[apps.a]\nenabled = 0").is_err());
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(parse("speed = 1").is_err());
        assert!(parse("[apps.x]\nspeed = 1").is_err());
        assert!(parse("[colors]\nx = 1").is_err());
    }

    #[test]
    fn button_and_aspect_are_global_only() {
        assert!(parse("[apps.x]\nbutton = \"upper\"").is_err());
        assert!(parse("[apps.x]\naspect = 2").is_err());
    }

    #[test]
    fn rejects_numbers_that_are_not_positive_and_finite() {
        for bad in ["0", "-1", "-0.5", "nan", "inf", "-inf"] {
            for key in ["mm-per-notch", "aspect"] {
                assert!(parse(&format!("{key} = {bad}")).is_err(), "{key} {bad}");
            }
            let section = format!("[apps.x]\nmm-per-notch = {bad}");
            assert!(parse(&section).is_err(), "section {bad}");
        }
        assert!(parse("mm-per-notch = \"5\"").is_err());
    }

    #[test]
    fn rejects_unknown_enum_values() {
        assert!(parse("button = \"middle\"").is_err());
        assert!(parse("scroll-mode = \"sideways\"").is_err());
        assert!(parse("[apps.x]\nscroll-axis = \"diagonal\"").is_err());
    }

    #[test]
    fn rejects_malformed_toml() {
        assert!(parse("button = ").is_err());
    }

    #[test]
    fn xdg_config_home_wins_when_absolute() {
        let path = config_path(Some("/xdg".into()), Some("/home/user".into()));
        assert_eq!(path, Some(PathBuf::from("/xdg/pen-scroll/config.toml")));
    }

    #[test]
    fn falls_back_to_home_when_xdg_config_home_is_unusable() {
        let expected = Some(PathBuf::from("/home/user/.config/pen-scroll/config.toml"));
        for xdg in [None, Some(""), Some("relative/dir")] {
            let path = config_path(xdg.map(OsString::from), Some("/home/user".into()));
            assert_eq!(path, expected, "{xdg:?}");
        }
    }

    #[test]
    fn has_no_path_without_xdg_config_home_and_home() {
        assert_eq!(config_path(None, None), None);
    }

    #[test]
    fn a_missing_file_is_an_empty_config() {
        let config = Config::load_from(Path::new("/nonexistent/pen-scroll/config.toml")).unwrap();
        assert!(config.apps.is_empty() && config.button.is_none());
    }

    #[test]
    fn errors_name_the_file() {
        // A directory exists but cannot be read as a file.
        let error = Config::load_from(Path::new("/")).unwrap_err();
        assert!(format!("{error:#}").contains("cannot read /"), "{error:#}");
    }

    #[test]
    fn an_invalid_file_is_an_error_naming_it() {
        let dir = std::env::temp_dir().join(format!("pen-scroll-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(&path, "speed = 1\n").unwrap();

        let error = Config::load_from(&path).unwrap_err();
        fs::remove_dir_all(&dir).unwrap();
        assert!(
            format!("{error:#}").contains(&path.display().to_string()),
            "{error:#}"
        );
    }
}
