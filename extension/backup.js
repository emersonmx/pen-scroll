// Replaces the pen button's action in the GNOME settings, and restores it. It
// has no shell imports, so that plain gjs can test it with the memory backend
// of GSettings.
//
// With the action `keybinding` and an empty shortcut, mutter drops the button
// event, so the desktop no longer turns it into a click. The original values
// are saved in a backup file before any change, and everything restores from
// that file alone.

import GLib from "gi://GLib";
import Gio from "gi://Gio";

import { clickFor } from "./state.js";

export const SCHEMA_ID = "org.gnome.desktop.peripherals.tablet.stylus";

const KEYS = {
    button: { action: "button-action", keybinding: "button-keybinding" },
    "secondary-button": {
        action: "secondary-button-action",
        keybinding: "secondary-button-keybinding",
    },
};

const BACKUP_PATH =
    /^\/org\/gnome\/desktop\/peripherals\/stylus\/(?:[0-9a-f]+|default-[0-9a-f]{4}:[0-9a-f]{4})\/$/;

/** The settings path of a stylus, as mutter builds it. */
export function settingsPath(stylus) {
    return `/org/gnome/desktop/peripherals/stylus/${stylus}/`;
}

function defaultCreateSettings(path) {
    return new Gio.Settings({ schema_id: SCHEMA_ID, path });
}

/** The value the user set, or `null` when the key was never set. */
function userValue(settings, key) {
    return settings.get_user_value(key)?.deepUnpack() ?? null;
}

function removeFile(path) {
    try {
        Gio.File.new_for_path(path).delete(null);
    } catch (error) {
        if (!error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND))
            throw error;
    }
}

function exists(path) {
    return GLib.file_test(path, GLib.FileTest.EXISTS);
}

/** Replaces a file atomically and, when `durable`, only after it is on disk. */
function writeFile(path, text, durable) {
    GLib.mkdir_with_parents(GLib.path_get_dirname(path), 0o700);
    const flags = durable
        ? GLib.FileSetContentsFlags.CONSISTENT |
          GLib.FileSetContentsFlags.DURABLE
        : GLib.FileSetContentsFlags.NONE;
    GLib.file_set_contents_full(path, text, flags, 0o600);
}

export class StylusBackup {
    /**
     * @param {object} options
     * @param {string} options.backupPath Where the original values are saved.
     * @param {string} options.clickPath Where the click for pen-scroll goes.
     * @param {(path: string) => Gio.Settings} [options.createSettings]
     * @param {{error: Function, warn: Function}} [options.log]
     */
    constructor({
        backupPath,
        clickPath,
        createSettings = defaultCreateSettings,
        log = { error: console.error, warn: console.warn },
    }) {
        this._backupPath = backupPath;
        this._clickPath = clickPath;
        this._createSettings = createSettings;
        this._log = log;
    }

    /**
     * Makes the settings match what is wanted.
     *
     * @param {{stylus: string, button: string} | null} desired The button to
     *   suppress, or `null` to restore everything.
     * @param {object} [options]
     * @param {boolean} [options.resuppress] Whether to suppress again right
     *   after finding that the user changed the value. A periodic check passes
     *   `false`, so it never fights the user, for example while GNOME Settings
     *   is open.
     * @returns {{active: boolean, userChanged: boolean, error: boolean}}
     *   `active` is true while the settings hold the changed values.
     */
    apply(desired, { resuppress = true } = {}) {
        const target = desired && {
            ...desired,
            path: settingsPath(desired.stylus),
        };
        let userChanged = false;
        const read = this._readBackup();

        if (read.status === "corrupt") {
            this._log.error(
                `pen-scroll: ${this._backupPath} is unusable, so the pen ` +
                    `button is left alone. Fix or delete it: ${read.reason}`,
            );
            return { active: false, userChanged, error: true };
        }

        if (read.status === "ok") {
            const backup = read.backup;
            const settings = this._createSettings(backup.path);
            const state = this._classify(settings, backup);
            const same =
                target &&
                target.path === backup.path &&
                target.button === backup.button;

            if (state === "user") {
                // The user changed it while it was suppressed: respect that.
                userChanged = true;
                this._forget();
                if (!resuppress)
                    return { active: false, userChanged, error: false };
            } else if (state === "original") {
                // Saved, but never changed.
                this._forget();
            } else if (same) {
                return this._enforce(settings, backup);
            } else {
                // Another stylus or button: put it back first.
                this._removeClick();
                if (!this._restoreValues(settings, backup))
                    return { active: true, userChanged, error: true };
                this._removeBackup();
            }
        }

        if (!target) {
            this._removeClick();
            return { active: false, userChanged, error: false };
        }
        return this._suppress(target, userChanged);
    }

    /** Whether a usable backup exists, which means a change is in place. */
    isChanged() {
        return this._readBackup().status === "ok";
    }

    // Reads the backup file: `none`, `ok` with its contents, or `corrupt`.
    _readBackup() {
        if (!exists(this._backupPath)) return { status: "none" };
        let data;
        try {
            const [, bytes] = GLib.file_get_contents(this._backupPath);
            data = JSON.parse(new TextDecoder().decode(bytes));
        } catch (error) {
            return { status: "corrupt", reason: `${error}` };
        }
        const valid =
            data !== null &&
            typeof data === "object" &&
            typeof data.path === "string" &&
            BACKUP_PATH.test(data.path) &&
            Object.hasOwn(KEYS, data.button) &&
            (data.action === null || typeof data.action === "string") &&
            (data.keybinding === null || typeof data.keybinding === "string");
        if (!valid) return { status: "corrupt", reason: "unexpected contents" };
        return {
            status: "ok",
            backup: {
                path: data.path,
                button: data.button,
                action: data.action,
                keybinding: data.keybinding,
            },
        };
    }

    // What the values in the settings are, compared to the backup: `ours`
    // (suppressed), `partial` (interrupted between the two writes), `original`
    // (never changed) or `user` (someone else changed them).
    _classify(settings, backup) {
        const keys = KEYS[backup.button];
        const action = userValue(settings, keys.action);
        const keybinding = userValue(settings, keys.keybinding);
        if (action === "keybinding" && keybinding === "") return "ours";
        if (action === backup.action && keybinding === backup.keybinding)
            return "original";
        if (
            keybinding === "" &&
            action === backup.action &&
            backup.keybinding !== ""
        )
            return "partial";
        return "user";
    }

    // Backup in place and settings are ours or interrupted: finish the change.
    // The click always comes from the backup, never from the settings, which
    // already hold the changed value.
    _enforce(settings, backup) {
        const keys = KEYS[backup.button];
        try {
            if (userValue(settings, keys.keybinding) !== "")
                settings.set_string(keys.keybinding, "");
            if (userValue(settings, keys.action) !== "keybinding")
                settings.set_string(keys.action, "keybinding");
            Gio.Settings.sync();
            this._writeClick(this._clickOf(settings, backup));
        } catch (error) {
            this._log.error(`pen-scroll: cannot change the settings: ${error}`);
            return { active: true, userChanged: false, error: true };
        }
        return { active: true, userChanged: false, error: false };
    }

    _suppress(target, userChanged) {
        const keys = KEYS[target.button];
        const settings = this._createSettings(target.path);
        const none = (error) => ({ active: false, userChanged, error });

        const action = userValue(settings, keys.action);
        const effective =
            action ?? settings.get_default_value(keys.action).deepUnpack();
        const click = clickFor(effective);
        if (click === null) {
            // Back, forward, a shortcut...: not ours to change.
            this._removeClick();
            return none(false);
        }
        if (
            !settings.is_writable(keys.action) ||
            !settings.is_writable(keys.keybinding)
        ) {
            this._log.warn("pen-scroll: the button settings are locked");
            return none(false);
        }

        const backup = {
            path: target.path,
            button: target.button,
            action,
            keybinding: userValue(settings, keys.keybinding),
        };
        // Never overwrite a backup: it holds the only copy of the original.
        if (exists(this._backupPath)) {
            this._log.error(`pen-scroll: ${this._backupPath} already exists`);
            return none(true);
        }
        try {
            writeFile(this._backupPath, JSON.stringify(backup, null, 2), true);
        } catch (error) {
            this._log.error(
                `pen-scroll: cannot save ${this._backupPath}, so the pen ` +
                    `button is left alone: ${error}`,
            );
            return none(true);
        }

        try {
            // The shortcut first: while the action is still the original, an
            // empty shortcut does nothing.
            settings.set_string(keys.keybinding, "");
            settings.set_string(keys.action, "keybinding");
            Gio.Settings.sync();
            this._writeClick(this._clickOf(settings, backup));
        } catch (error) {
            this._log.error(`pen-scroll: cannot change the settings: ${error}`);
            // The backup stays, and the next evaluation restores from it.
            return { active: true, userChanged, error: true };
        }
        return { active: true, userChanged, error: false };
    }

    // The click of the original action. A key the user never set has the
    // schema's default.
    _clickOf(settings, backup) {
        const keys = KEYS[backup.button];
        const action =
            backup.action ??
            settings.get_default_value(keys.action).deepUnpack();
        return clickFor(action);
    }

    // The action goes first, so the button is back to what it was before the
    // empty shortcut stops mattering. `null` means the user never set the key.
    _restoreValues(settings, backup) {
        const keys = KEYS[backup.button];
        try {
            for (const [key, value] of [
                [keys.action, backup.action],
                [keys.keybinding, backup.keybinding],
            ]) {
                if (value === null) settings.reset(key);
                else settings.set_string(key, value);
            }
            Gio.Settings.sync();
            return true;
        } catch (error) {
            this._log.error(
                `pen-scroll: cannot restore the settings: ${error}`,
            );
            return false;
        }
    }

    // Drops the backup and the click without touching the settings.
    _forget() {
        this._removeClick();
        this._removeBackup();
    }

    _writeClick(click) {
        if (click === null) this._removeClick();
        else if (this._readClick() !== click)
            writeFile(this._clickPath, `${click}\n`, false);
    }

    _readClick() {
        try {
            const [, bytes] = GLib.file_get_contents(this._clickPath);
            return new TextDecoder().decode(bytes).trim();
        } catch {
            return null;
        }
    }

    _removeClick() {
        try {
            removeFile(this._clickPath);
        } catch (error) {
            this._log.warn(
                `pen-scroll: cannot delete ${this._clickPath}: ${error}`,
            );
        }
    }

    _removeBackup() {
        try {
            removeFile(this._backupPath);
        } catch (error) {
            this._log.error(
                `pen-scroll: cannot delete ${this._backupPath}: ${error}`,
            );
        }
    }
}
