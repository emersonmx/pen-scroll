// Replaces the pen button's action in the GNOME settings, and restores it. It
// has no shell imports, so that plain gjs can test it with the memory backend
// of GSettings.
//
// With the action `keybinding` and an empty shortcut, mutter drops the button
// event, so the desktop no longer turns it into a click. The original values
// are saved in a backup file before any change, and everything restores from
// that file alone.
//
// Mutter may read the button from either of two entries: the stylus's serial,
// or the default entry of the tablet (when it sees no serial). `StylusBackup`
// handles one entry, and `ButtonSuppressor` handles both, together with the
// click file that tells pen-scroll which click to send.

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

/** What `StylusBackup.settle` found; the fields left out are the defaults. */
function settled(fields = {}) {
    return {
        // A backup in place, for the wanted entry, with our values.
        held: false,
        backup: null,
        userChanged: false,
        // The user changed it, and the check must not suppress it again.
        skip: false,
        error: false,
        // The backup file is unusable, so which entry it holds is unknown.
        corrupt: false,
        // The path whose values could not be put back.
        stuckPath: null,
        ...fields,
    };
}

/** One settings entry of a stylus, with its own backup file. */
export class StylusBackup {
    /**
     * @param {object} options
     * @param {string} options.backupPath Where the original values are saved.
     * @param {(path: string) => Gio.Settings} [options.createSettings]
     * @param {{error: Function, warn: Function}} [options.log]
     */
    constructor({
        backupPath,
        createSettings = defaultCreateSettings,
        log = { error: console.error, warn: console.warn },
    }) {
        this._backupPath = backupPath;
        this._createSettings = createSettings;
        this._log = log;
    }

    /**
     * Puts the backup in place, if any, in line with what is wanted: restores
     * it when it is for another entry or button, and drops it when it is
     * pointless or the user changed the values since.
     *
     * @param {{path: string, button: string} | null} target The entry to
     *   suppress, or `null` when this one is not wanted.
     * @param {boolean} resuppress Whether to suppress again right after
     *   finding that the user changed the value. A periodic check passes
     *   `false`, so it never fights the user, for example while GNOME Settings
     *   is open.
     */
    settle(target, resuppress) {
        const read = this._readBackup();
        if (read.status === "none") return settled();
        if (read.status === "corrupt") {
            this._log.error(
                `pen-scroll: ${this._backupPath} is unusable, so the pen ` +
                    `button is left alone. Fix or delete it: ${read.reason}`,
            );
            return settled({ error: true, corrupt: true });
        }

        const backup = read.backup;
        const settings = this._createSettings(backup.path);
        const state = this._classify(settings, backup);
        if (state === "user") {
            // The user changed it while it was suppressed: respect that.
            this._removeBackup();
            return settled({
                userChanged: true,
                skip: target !== null && !resuppress,
            });
        }
        if (state === "original") {
            // Saved, but never changed.
            this._removeBackup();
            return settled();
        }
        if (
            target &&
            target.path === backup.path &&
            target.button === backup.button
        )
            return settled({ held: true, backup });

        // Another stylus or button, or no longer wanted: put it back.
        if (!this._restoreValues(settings, backup))
            return settled({ error: true, stuckPath: backup.path });
        this._removeBackup();
        return settled();
    }

    /** Whether a usable backup exists, which means a change is in place. */
    isChanged() {
        return this._readBackup().status === "ok";
    }

    /** Whether a backup file exists, usable or not. */
    hasBackupFile() {
        return exists(this._backupPath);
    }

    /**
     * The backup, when the settings hold exactly our values for `target`, or
     * `null`.
     */
    heldFor(target) {
        const read = this._readBackup();
        if (read.status !== "ok") return null;
        const backup = read.backup;
        if (backup.path !== target.path || backup.button !== target.button)
            return null;
        const settings = this._createSettings(backup.path);
        return this._classify(settings, backup) === "ours" ? backup : null;
    }

    /**
     * What the click and the keys are for `target`. The original action comes
     * from `backup` when there is one, because the settings already hold the
     * changed value, and from the settings otherwise. A key the user never set
     * has the schema's default.
     *
     * @returns {{click: string | null, explicit: boolean, writable: boolean}}
     *   `explicit` is whether the user set the action.
     */
    inspect(target, backup) {
        const keys = KEYS[target.button];
        const settings = this._createSettings(target.path);
        const action = backup
            ? backup.action
            : userValue(settings, keys.action);
        const effective =
            action ?? settings.get_default_value(keys.action).deepUnpack();
        return {
            click: clickFor(effective),
            explicit: action !== null,
            writable:
                backup !== null ||
                (settings.is_writable(keys.action) &&
                    settings.is_writable(keys.keybinding)),
        };
    }

    /**
     * Saves the original values of `target`, without changing the settings.
     *
     * @returns The backup, or `null` when it could not be saved.
     */
    prepare(target) {
        const keys = KEYS[target.button];
        const settings = this._createSettings(target.path);
        const backup = {
            path: target.path,
            button: target.button,
            action: userValue(settings, keys.action),
            keybinding: userValue(settings, keys.keybinding),
        };
        // Never overwrite a backup: it holds the only copy of the original.
        if (exists(this._backupPath)) {
            this._log.error(`pen-scroll: ${this._backupPath} already exists`);
            return null;
        }
        try {
            writeFile(this._backupPath, JSON.stringify(backup, null, 2), true);
        } catch (error) {
            this._log.error(
                `pen-scroll: cannot save ${this._backupPath}, so the pen ` +
                    `button is left alone: ${error}`,
            );
            return null;
        }
        return backup;
    }

    /**
     * Suppresses the button: backup in place and settings are ours or
     * interrupted, so this finishes the change. The backup stays if it fails,
     * and the next evaluation restores from it.
     *
     * @returns {boolean} Whether the settings are changed.
     */
    enforce(backup) {
        const keys = KEYS[backup.button];
        const settings = this._createSettings(backup.path);
        try {
            // The shortcut first: while the action is still the original, an
            // empty shortcut does nothing.
            if (userValue(settings, keys.keybinding) !== "")
                settings.set_string(keys.keybinding, "");
            if (userValue(settings, keys.action) !== "keybinding")
                settings.set_string(keys.action, "keybinding");
            Gio.Settings.sync();
        } catch (error) {
            this._log.error(`pen-scroll: cannot change the settings: ${error}`);
            return false;
        }
        return true;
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

    /** Drops the backup, without touching the settings. */
    discard() {
        this._removeBackup();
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

/**
 * Suppresses the pen button in both entries that mutter may read, and tells
 * pen-scroll which click to send in their place.
 *
 * The click file exists only while every wanted entry is suppressed without
 * error, because a click that nothing else produces is better than two. It is
 * removed before anything is restored or left half-done, and written last.
 * Either every wanted entry is suppressed or none is: mutter's choice of entry
 * is not known, and the one it does not read must not hold back the other.
 */
export class ButtonSuppressor {
    /**
     * @param {object} options
     * @param {string} options.backupPath Backup of the serial's entry.
     * @param {string} options.defaultBackupPath Backup of the default entry.
     * @param {string} options.clickPath Where the click for pen-scroll goes.
     * @param {(path: string) => Gio.Settings} [options.createSettings]
     * @param {{error: Function, warn: Function}} [options.log]
     */
    constructor({
        backupPath,
        defaultBackupPath,
        clickPath,
        createSettings = defaultCreateSettings,
        log = { error: console.error, warn: console.warn },
    }) {
        const options = { createSettings, log };
        // The serial's entry first: it wins when the originals differ.
        this._slots = [
            new StylusBackup({ backupPath, ...options }),
            new StylusBackup({ backupPath: defaultBackupPath, ...options }),
        ];
        this._clickPath = clickPath;
        this._log = log;
    }

    /**
     * Makes the settings match what is wanted.
     *
     * @param {{stylus: string, defaultStylus: string | null, button: string}
     *   | null} desired The button to suppress, or `null` to restore
     *   everything.
     * @param {object} [options]
     * @param {boolean} [options.resuppress] Whether to suppress again right
     *   after finding that the user changed a value; see `StylusBackup.settle`.
     *   When the user changed only one entry, a periodic check restores the
     *   other, so that nothing is suppressed without its click, and the check
     *   stops until something else asks for a change.
     * @returns {{active: boolean, userChanged: boolean, error: boolean}}
     *   `active` is true while any entry holds the changed values.
     */
    apply(desired, { resuppress = true } = {}) {
        const wants = this._wants(desired);
        const indexes = [0, 1].filter((i) => wants[i]);

        // Everything is in place already: only the click may be missing.
        const click = this._steadyClick(wants, indexes);
        if (click !== null) return this._publish(click);

        this._removeClick();
        return this._change(wants, indexes, resuppress);
    }

    /** Whether any entry holds changed values. */
    isChanged() {
        return this._slots.some((slot) => slot.isChanged());
    }

    // The entries to suppress, in the order of `_slots`, or `null` for the
    // ones that are not wanted. A serial that is the default entry has only
    // the default slot.
    _wants(desired) {
        if (!desired) return [null, null];
        const target = (stylus) =>
            stylus
                ? {
                      stylus,
                      button: desired.button,
                      path: settingsPath(stylus),
                  }
                : null;
        const fallback = desired.defaultStylus ?? null;
        if (fallback && desired.stylus === fallback)
            return [null, target(fallback)];
        return [target(desired.stylus), target(fallback)];
    }

    // The click, when every wanted entry is suppressed and no other holds a
    // backup, so there is nothing to change. `null` otherwise.
    _steadyClick(wants, indexes) {
        if (indexes.length === 0) return null;
        const held = indexes.map((i) => this._slots[i].heldFor(wants[i]));
        const unwantedClear = [0, 1].every(
            (i) => wants[i] || !this._slots[i].hasBackupFile(),
        );
        if (!unwantedClear || !held.every(Boolean)) return null;
        return this._chooseClick(
            indexes.map((i, k) => this._slots[i].inspect(wants[i], held[k])),
        );
    }

    _change(wants, indexes, resuppress) {
        const settles = this._slots.map((slot, i) =>
            this._settle(slot, wants[i], resuppress),
        );
        const flags = {
            userChanged: settles.some((s) => s.userChanged),
            error: settles.some((s) => s.error),
        };
        const backups = [null, null];
        const prepared = [];
        let click = null;

        let ok = indexes.length > 0 && this._mayChange(wants, indexes, settles);
        if (ok) {
            const infos = indexes.map((i) =>
                this._slots[i].inspect(wants[i], settles[i].backup),
            );
            click = this._chooseClick(infos);
            if (infos.some((info) => !info.writable)) {
                this._log.warn("pen-scroll: the button settings are locked");
                ok = false;
            } else if (click === null) {
                // Back, forward, a shortcut...: not ours to change.
                ok = false;
            }
        }
        if (ok) {
            for (const i of indexes) {
                backups[i] = settles[i].backup;
                if (backups[i]) continue;
                backups[i] = this._slots[i].prepare(wants[i]);
                if (!backups[i]) {
                    flags.error = true;
                    ok = false;
                    break;
                }
                prepared.push(i);
            }
        }
        if (ok) {
            for (const i of indexes) {
                if (this._slots[i].enforce(backups[i])) continue;
                flags.error = true;
                ok = false;
                break;
            }
        }
        if (ok) {
            try {
                this._writeClick(click);
            } catch (error) {
                this._log.error(`pen-scroll: cannot write the click: ${error}`);
                flags.error = true;
            }
        } else {
            this._rollBack(settles, prepared, flags);
        }
        return { active: this.isChanged(), ...flags };
    }

    // Whether the entries may be suppressed, after settling the backups. A
    // path that could not be restored is not suppressed from the other slot,
    // which would save the suppressed values as the original.
    _mayChange(wants, indexes, settles) {
        if (settles.some((s) => s.corrupt)) return false;
        return indexes.every((i) => {
            const { error, skip } = settles[i];
            const stuck = settles.some((s) => s.stuckPath === wants[i].path);
            return !error && !skip && !stuck;
        });
    }

    // Puts back what is suppressed, which is what is left of a change that
    // could not be completed.
    _rollBack(settles, prepared, flags) {
        for (const [i, slot] of this._slots.entries()) {
            if (!settles[i].held && !prepared.includes(i)) continue;
            const result = this._settle(slot, null, true);
            flags.error ||= result.error;
            flags.userChanged ||= result.userChanged;
        }
    }

    // `StylusBackup.settle`, where a failure of one entry never stops the other.
    _settle(slot, target, resuppress) {
        try {
            return slot.settle(target, resuppress);
        } catch (error) {
            this._log.error(
                `pen-scroll: cannot restore the pen button: ${error}`,
            );
            return settled({ error: true, corrupt: true });
        }
    }

    // The click to send, from what the wanted entries had before. If they
    // differ, the one the user set explicitly wins over the one left unset, and
    // the serial's wins over the default entry's.
    _chooseClick(infos) {
        if (infos.some((info) => info.click === null)) return null;
        const [first, second] = infos;
        if (second && second.explicit && !first.explicit) return second.click;
        return first.click;
    }

    _publish(click) {
        try {
            this._writeClick(click);
        } catch (error) {
            this._log.error(`pen-scroll: cannot write the click: ${error}`);
            return { active: true, userChanged: false, error: true };
        }
        return { active: true, userChanged: false, error: false };
    }

    _writeClick(click) {
        if (this._readClick() !== click)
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
}
