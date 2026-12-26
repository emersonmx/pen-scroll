// Writes the focused application's ID to $XDG_RUNTIME_DIR/pen-scroll-focused-app,
// for pen-scroll to apply that application's settings.

import GLib from "gi://GLib";
import Gio from "gi://Gio";
import Shell from "gi://Shell";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

export default class PenScrollExtension extends Extension {
    enable() {
        this._path = GLib.build_filenamev([
            GLib.get_user_runtime_dir(),
            "pen-scroll-focused-app",
        ]);
        this._tracker = Shell.WindowTracker.get_default();
        this._focusId = this._tracker.connect("notify::focus-app", () =>
            this._write(),
        );
        this._write();
    }

    disable() {
        if (this._focusId) {
            this._tracker.disconnect(this._focusId);
            this._focusId = null;
        }
        this._tracker = null;
        try {
            Gio.File.new_for_path(this._path).delete(null);
        } catch (error) {
            if (!error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND))
                console.error(
                    `pen-scroll: cannot delete ${this._path}: ${error}`,
                );
        }
        this._path = null;
    }

    _write() {
        try {
            // Replaces the file atomically, even with empty contents.
            GLib.file_set_contents(this._path, this._focusedApp());
        } catch (error) {
            console.error(`pen-scroll: cannot write ${this._path}: ${error}`);
        }
    }

    _focusedApp() {
        const app = this._tracker.focus_app;
        if (!app) return "";
        // A window without a .desktop file has an ID like "window:3", which
        // cannot go in a configuration file. Its WM class can.
        if (app.is_window_backed())
            return app.get_windows()[0]?.get_wm_class() ?? "";
        return app.get_id().replace(/\.desktop$/, "");
    }
}
