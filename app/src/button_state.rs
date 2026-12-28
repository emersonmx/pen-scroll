//! The state the extension needs to suppress the pen button's click: which
//! button and stylus, whether the scroll is on, and for which applications it
//! is the opposite.

use std::fs;
use std::io;
use std::path::Path;

use evdev::KeyCode;
use tracing::warn;

use crate::focus::runtime_file;

const FILE_NAME: &str = "pen-scroll-state";

/// What goes in the state file.
#[derive(Debug)]
pub struct State<'a> {
    /// The button that scrolls.
    pub button: KeyCode,
    /// The stylus, as GNOME names it in its settings; see `stylus_id`.
    pub stylus: String,
    /// The entry that GNOME uses for a stylus without a serial, which mutter
    /// may read instead of `stylus`; see `default_stylus_id`.
    pub default_stylus: String,
    /// Whether the scroll is on, apart from the applications in `except`.
    pub enabled: bool,
    /// Seconds between the extension's checks that the program is alive.
    pub restore_interval: u32,
    /// The applications where `enabled` is the opposite.
    pub except: &'a [String],
}

/// The name that GNOME's mutter gives a stylus without a serial in its
/// settings: the tablet's vendor and product.
pub fn default_stylus_id(vendor: u16, product: u16) -> String {
    format!("default-{vendor:04x}:{product:04x}")
}

/// The name that the kernel's serial leads to in GNOME's settings: the tool's
/// serial in lower-case hexadecimal, or, when it has none (0 or 1), the
/// default entry. The serial is a signed number in evdev and an unsigned one
/// in mutter. Mutter may still see another serial than the kernel's (on one
/// machine it sees 0 where the kernel reports a real one), which is why the
/// state file also carries `default_stylus_id`.
pub fn stylus_id(serial: i32, vendor: u16, product: u16) -> String {
    let serial = serial as u32;
    if serial <= 1 {
        default_stylus_id(vendor, product)
    } else {
        format!("{serial:x}")
    }
}

/// The name of the button in the GNOME settings (`button-action` and the like).
fn button_name(button: KeyCode) -> &'static str {
    if button == KeyCode::BTN_STYLUS2 {
        "secondary-button"
    } else {
        "button"
    }
}

fn render(pid: u32, state: &State) -> String {
    let mut text = format!(
        "pid={pid}\nbutton={}\nstylus={}\ndefault-stylus={}\nenabled={}\n\
         restore-interval={}\n",
        button_name(state.button),
        state.stylus,
        state.default_stylus,
        state.enabled,
        state.restore_interval,
    );
    for app in state.except {
        // The file has one entry per line, so an ID with a line break would
        // corrupt it.
        if app.contains(['\n', '\r']) {
            warn!(app = %app.escape_debug(), "skipping an application ID with a line break");
        } else if !app.is_empty() {
            text.push_str(&format!("except={app}\n"));
        }
    }
    text
}

/// Replaces the file with the contents, so a reader never sees half of them.
fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let result = fs::write(&temporary, contents).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Writes `$XDG_RUNTIME_DIR/pen-scroll-state`. A failure is only a warning,
/// because the scroll works without it.
pub fn publish(state: &State) {
    let Some(path) = runtime_file(FILE_NAME) else {
        warn!("XDG_RUNTIME_DIR is not usable, so the click cannot be suppressed");
        return;
    };
    if let Err(error) = write_atomic(&path, &render(std::process::id(), state)) {
        warn!(path = %path.display(), %error, "cannot write the state file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(except: &[String]) -> State<'_> {
        State {
            button: KeyCode::BTN_STYLUS,
            stylus: "178128ad".into(),
            default_stylus: "default-056a:0392".into(),
            enabled: true,
            restore_interval: 2,
            except,
        }
    }

    #[test]
    fn the_file_has_one_key_per_line() {
        let except = ["org.kde.krita".to_owned(), "blender".to_owned()];
        assert_eq!(
            render(3563, &state(&except)),
            "pid=3563\nbutton=button\nstylus=178128ad\ndefault-stylus=default-056a:0392\n\
             enabled=true\nrestore-interval=2\nexcept=org.kde.krita\nexcept=blender\n"
        );
    }

    #[test]
    fn the_upper_button_is_the_secondary_one() {
        let mut upper = state(&[]);
        upper.button = KeyCode::BTN_STYLUS2;
        upper.enabled = false;
        assert_eq!(
            render(1, &upper),
            "pid=1\nbutton=secondary-button\nstylus=178128ad\ndefault-stylus=default-056a:0392\n\
             enabled=false\nrestore-interval=2\n"
        );
    }

    #[test]
    fn a_normal_serial_is_lower_case_hex_without_padding() {
        assert_eq!(stylus_id(0x178128ad, 0x056a, 0x0392), "178128ad");
        assert_eq!(stylus_id(0xabc, 0x056a, 0x0392), "abc");
        assert_eq!(stylus_id(2, 0x056a, 0x0392), "2");
    }

    #[test]
    fn a_serial_of_0_or_1_uses_the_vendor_and_product() {
        assert_eq!(stylus_id(0, 0x056a, 0x0392), "default-056a:0392");
        assert_eq!(stylus_id(1, 0x056a, 0x0392), "default-056a:0392");
        assert_eq!(stylus_id(1, 0x1, 0x2), "default-0001:0002");
    }

    #[test]
    fn the_default_entry_is_published_even_when_it_is_the_stylus() {
        let mut same = state(&[]);
        same.stylus = stylus_id(0, 0x056a, 0x0392);
        same.default_stylus = default_stylus_id(0x056a, 0x0392);
        let text = render(1, &same);
        assert!(
            text.contains("stylus=default-056a:0392\ndefault-stylus=default-056a:0392\n"),
            "{text}"
        );
    }

    #[test]
    fn the_serial_is_read_as_unsigned() {
        assert_eq!(stylus_id(-1, 0x056a, 0x0392), "ffffffff");
        assert_eq!(stylus_id(i32::MIN, 0x056a, 0x0392), "80000000");
    }

    #[test]
    fn an_id_with_a_line_break_is_skipped() {
        let except = [
            "bad\nenabled=false".to_owned(),
            "bad\r".to_owned(),
            "good".to_owned(),
            String::new(),
        ];
        let text = render(1, &state(&except));
        assert!(
            text.ends_with("restore-interval=2\nexcept=good\n"),
            "{text}"
        );
        assert_eq!(text.lines().count(), 7);
    }

    #[test]
    fn writing_replaces_the_file_and_leaves_no_temporary() {
        let dir = std::env::temp_dir().join(format!("pen-scroll-state-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pen-scroll-state");
        write_atomic(&path, "one\n").unwrap();
        write_atomic(&path, "two\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        // A failure cleans up too: the directory does not exist.
        assert!(write_atomic(&dir.join("missing").join("file"), "x").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
