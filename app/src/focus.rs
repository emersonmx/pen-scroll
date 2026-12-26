//! The focused application, as written by the GNOME Shell extension.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "pen-scroll-focused-app";

/// `$XDG_RUNTIME_DIR/pen-scroll-focused-app`, or `None` when the variable is
/// unset, empty or not absolute.
fn focus_path(xdg_runtime_dir: Option<OsString>) -> Option<PathBuf> {
    let dir = PathBuf::from(xdg_runtime_dir?);
    dir.is_absolute().then(|| dir.join(FILE_NAME))
}

/// The ID of the focused application. A missing, empty or unreadable file
/// means no application, as when the extension is not enabled.
pub fn focused_app() -> Option<String> {
    read_app(&focus_path(std::env::var_os("XDG_RUNTIME_DIR"))?)
}

fn read_app(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let app = text.trim();
    (!app.is_empty()).then(|| app.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_in_the_runtime_directory() {
        assert_eq!(
            focus_path(Some("/run/user/1000".into())),
            Some(PathBuf::from("/run/user/1000/pen-scroll-focused-app"))
        );
    }

    #[test]
    fn an_unusable_runtime_directory_gives_no_path() {
        assert_eq!(focus_path(None), None);
        assert_eq!(focus_path(Some("".into())), None);
        assert_eq!(focus_path(Some("relative/dir".into())), None);
    }

    fn read(name: &str, contents: Option<&str>) -> Option<String> {
        let dir = std::env::temp_dir().join(format!("pen-scroll-focus-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        if let Some(contents) = contents {
            fs::write(&path, contents).unwrap();
        }
        let app = read_app(&path);
        fs::remove_dir_all(&dir).unwrap();
        app
    }

    #[test]
    fn reads_the_application() {
        assert_eq!(
            read("present", Some("org.kde.krita")),
            Some("org.kde.krita".into())
        );
    }

    #[test]
    fn ignores_a_trailing_newline() {
        assert_eq!(
            read("newline", Some("org.kde.krita\n")),
            Some("org.kde.krita".into())
        );
    }

    #[test]
    fn a_missing_file_means_no_application() {
        assert_eq!(read("missing", None), None);
    }

    #[test]
    fn an_empty_file_means_no_application() {
        assert_eq!(read("empty", Some("")), None);
        assert_eq!(read("blank", Some("\n")), None);
    }
}
