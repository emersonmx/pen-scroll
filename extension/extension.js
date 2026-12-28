// Tells pen-scroll which application has the focus, by writing its ID to
// $XDG_RUNTIME_DIR/pen-scroll-focused-app.
//
// It also keeps the pen button from sending a middle click where pen-scroll
// scrolls, by changing the button's action in the GNOME settings while
// pen-scroll is running there, in both settings entries that GNOME may use for
// the pen (see backup.js), and restores it otherwise.

import GLib from "gi://GLib";
import Gio from "gi://Gio";
import Shell from "gi://Shell";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

import { ButtonSuppressor } from "./backup.js";
import {
    DEFAULT_RESTORE_INTERVAL,
    isPenScroll,
    parseState,
    scrollActive,
} from "./state.js";

const FOCUSED_APP = "pen-scroll-focused-app";
const STATE = "pen-scroll-state";
const CLICK = "pen-scroll-click";
const BACKUP = "stylus-backup.json";
const DEFAULT_BACKUP = "stylus-default-backup.json";

export default class PenScrollExtension extends Extension {
    enable() {
        const runtime = GLib.get_user_runtime_dir();
        this._path = GLib.build_filenamev([runtime, FOCUSED_APP]);
        this._statePath = GLib.build_filenamev([runtime, STATE]);
        const stateDir = GLib.build_filenamev([
            GLib.get_user_state_dir(),
            "pen-scroll",
        ]);
        this._backup = new ButtonSuppressor({
            backupPath: GLib.build_filenamev([stateDir, BACKUP]),
            defaultBackupPath: GLib.build_filenamev([stateDir, DEFAULT_BACKUP]),
            clickPath: GLib.build_filenamev([runtime, CLICK]),
            log: {
                error: (message) => console.error(message),
                warn: (message) => console.warn(message),
            },
        });
        this._interval = 0;
        this._timeoutId = 0;

        this._tracker = Shell.WindowTracker.get_default();
        this._focusId = this._tracker.connect("notify::focus-app", () => {
            this._write();
            this._evaluate(true);
        });
        // The directory, not the file: the file may not exist yet, and pen-scroll
        // replaces it with a rename, which a monitor of the file can miss.
        this._monitor = Gio.File.new_for_path(runtime).monitor_directory(
            Gio.FileMonitorFlags.NONE,
            null,
        );
        this._monitorId = this._monitor.connect("changed", (_m, file) => {
            if (file?.get_basename() === STATE) this._evaluate(true);
        });

        this._write();
        // Settles what a crash or a logout may have left behind.
        this._evaluate(true);
    }

    disable() {
        this._stopTimer();
        if (this._monitorId) {
            this._monitor.disconnect(this._monitorId);
            this._monitorId = 0;
        }
        this._monitor?.cancel();
        this._monitor = null;
        if (this._focusId) {
            this._tracker.disconnect(this._focusId);
            this._focusId = null;
        }
        this._tracker = null;

        try {
            this._backup.apply(null);
        } catch (error) {
            console.error(
                `pen-scroll: cannot restore the pen button: ${error}`,
            );
        }
        this._backup = null;

        try {
            Gio.File.new_for_path(this._path).delete(null);
        } catch (error) {
            if (!error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND))
                console.error(
                    `pen-scroll: cannot delete ${this._path}: ${error}`,
                );
        }
        this._path = null;
        this._statePath = null;
    }

    // Suppresses the button's click while pen-scroll is alive and scrolls in
    // the focused application, and restores it otherwise. `resuppress` is
    // false for the periodic check, which must not fight a value that the user
    // just changed.
    _evaluate(resuppress) {
        try {
            const state = this._readState();
            const alive = state !== null && this._isAlive(state.pid);
            const wanted =
                alive && scrollActive(state, this._focusedApp())
                    ? {
                          stylus: state.stylus,
                          defaultStylus: state.defaultStylus,
                          button: state.button,
                      }
                    : null;
            const result = this._backup.apply(wanted, { resuppress });
            // The periodic check only runs while a change is in place. It
            // goes on even if the state file is gone, which is what notices
            // that pen-scroll ended.
            this._schedule(
                result.active
                    ? (state?.restoreInterval ??
                          (this._interval || DEFAULT_RESTORE_INTERVAL))
                    : 0,
            );
        } catch (error) {
            console.error(`pen-scroll: ${error}`);
            this._stopTimer();
        }
    }

    // Runs the periodic check every `seconds`, or stops it for 0.
    _schedule(seconds) {
        if (seconds === this._interval) return;
        this._stopTimer();
        if (seconds === 0) return;
        this._interval = seconds;
        this._timeoutId = GLib.timeout_add_seconds(
            GLib.PRIORITY_DEFAULT,
            seconds,
            () => {
                this._evaluate(false);
                return GLib.SOURCE_CONTINUE;
            },
        );
    }

    _stopTimer() {
        if (this._timeoutId) {
            GLib.source_remove(this._timeoutId);
            this._timeoutId = 0;
        }
        this._interval = 0;
    }

    _readState() {
        try {
            const [, bytes] = GLib.file_get_contents(this._statePath);
            return parseState(new TextDecoder().decode(bytes));
        } catch {
            return null;
        }
    }

    _isAlive(pid) {
        try {
            const [, bytes] = GLib.file_get_contents(`/proc/${pid}/comm`);
            return isPenScroll(new TextDecoder().decode(bytes));
        } catch {
            return false;
        }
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
