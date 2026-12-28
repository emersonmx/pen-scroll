// Tests the GSettings logic against the memory backend. The script that runs
// them sets it, and the first thing here refuses to go on without it, so the
// real settings can never be touched.

import GLib from "gi://GLib";
import Gio from "gi://Gio";

import {
    ButtonSuppressor,
    SCHEMA_ID,
    settingsPath,
} from "../../extension/backup.js";
import { assert, assertEquals, run, test } from "./harness.js";

const backendName = Gio.SettingsBackend.get_default().constructor.$gtype.name;
if (backendName !== "GMemorySettingsBackend")
    throw new Error(`refusing to run with the ${backendName} backend`);

const STYLUS = "178128ad";
const OTHER_STYLUS = "default-056a:0392";
// A binary that does not publish the default entry: only the serial's.
const LOWER = { stylus: STYLUS, defaultStylus: null, button: "button" };
const UPPER = { ...LOWER, button: "secondary-button" };
// Both entries, and a tool that mutter sees without a serial.
const BOTH = { stylus: STYLUS, defaultStylus: OTHER_STYLUS, button: "button" };
const ZERO = { ...BOTH, stylus: OTHER_STYLUS };

let counter = 0;
const root = GLib.dir_make_tmp("pen-scroll-test-XXXXXX");

function settings(stylus = STYLUS) {
    return new Gio.Settings({
        schema_id: SCHEMA_ID,
        path: settingsPath(stylus),
    });
}

/** A fresh environment: files in a new directory, settings all unset. */
function setup() {
    counter += 1;
    for (const stylus of [STYLUS, OTHER_STYLUS]) {
        const s = settings(stylus);
        for (const key of s.list_keys()) s.reset(key);
    }
    Gio.Settings.sync();
    const dir = GLib.build_filenamev([root, `case${counter}`]);
    GLib.mkdir_with_parents(dir, 0o700);
    const logged = [];
    const paths = {
        backupPath: GLib.build_filenamev([dir, "state", "stylus-backup.json"]),
        defaultBackupPath: GLib.build_filenamev([
            dir,
            "state",
            "stylus-default-backup.json",
        ]),
        clickPath: GLib.build_filenamev([dir, "pen-scroll-click"]),
    };
    const log = {
        error: (message) => logged.push(`error: ${message}`),
        warn: (message) => logged.push(`warn: ${message}`),
    };
    return {
        ...paths,
        logged,
        backup: new ButtonSuppressor({ ...paths, log }),
        // Another instance over the same files: the extension after a restart.
        another: (options = {}) =>
            new ButtonSuppressor({ ...paths, log, ...options }),
    };
}

function user(key, stylus = STYLUS) {
    return settings(stylus).get_user_value(key)?.deepUnpack() ?? null;
}

function set(key, value, stylus = STYLUS) {
    settings(stylus).set_string(key, value);
    Gio.Settings.sync();
}

function read(path) {
    try {
        const [, bytes] = GLib.file_get_contents(path);
        return new TextDecoder().decode(bytes);
    } catch {
        return null;
    }
}

function readJson(path) {
    const text = read(path);
    return text === null ? null : JSON.parse(text);
}

/** Every value the tests care about, to compare before and after. */
function values(stylus = STYLUS) {
    return [
        "button-action",
        "button-keybinding",
        "secondary-button-action",
        "secondary-button-keybinding",
    ].map((key) => user(key, stylus));
}

test("suppresses a button that has values set, and restores them", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-keybinding", "<Control>x");

    const result = t.backup.apply(LOWER);
    assertEquals(result, { active: true, userChanged: false, error: false });
    assertEquals(user("button-action"), "keybinding");
    assertEquals(user("button-keybinding"), "");
    assertEquals(read(t.clickPath), "middle\n");
    assertEquals(readJson(t.backupPath), {
        path: settingsPath(STYLUS),
        button: "button",
        action: "middle",
        keybinding: "<Control>x",
    });

    assertEquals(t.backup.apply(null).active, false);
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-keybinding"), "<Control>x");
    assertEquals(read(t.clickPath), null);
    assertEquals(read(t.backupPath), null);
    assertEquals(t.logged, []);
});

test("keys the user never set go back to unset, not to a copy of the default", () => {
    const t = setup();
    t.backup.apply(LOWER);
    // The default of button-action is 'right', and that is the click.
    assertEquals(readJson(t.backupPath).action, null);
    assertEquals(readJson(t.backupPath).keybinding, null);
    assertEquals(read(t.clickPath), "right\n");
    assertEquals(user("button-action"), "keybinding");

    t.backup.apply(null);
    assertEquals(user("button-action"), null);
    assertEquals(user("button-keybinding"), null);
});

test("the secondary button uses its own keys and default", () => {
    const t = setup();
    set("button-action", "back");
    t.backup.apply(UPPER);
    assertEquals(read(t.clickPath), "middle\n");
    assertEquals(user("secondary-button-action"), "keybinding");
    assertEquals(user("secondary-button-keybinding"), "");
    // The other button is untouched.
    assertEquals(user("button-action"), "back");
    t.backup.apply(null);
    assertEquals(values(), ["back", null, null, null]);
});

test("the click is the default one when the action is the default", () => {
    const t = setup();
    set("button-action", "default");
    t.backup.apply(LOWER);
    assertEquals(read(t.clickPath), "default\n");
});

test("actions other than middle, right and default are left alone", () => {
    for (const action of ["back", "forward", "switch-monitor", "keybinding"]) {
        const t = setup();
        set("button-action", action);
        const before = values();
        const result = t.backup.apply(LOWER);
        assertEquals(result.active, false, action);
        assertEquals(values(), before, action);
        assertEquals(read(t.backupPath), null, action);
        assertEquals(read(t.clickPath), null, action);
    }
});

test("many cycles never lose the original", () => {
    const t = setup();
    set("button-action", "right");
    set("button-keybinding", "<Alt>a");
    for (let i = 0; i < 5; i += 1) {
        t.backup.apply(LOWER);
        assertEquals(user("button-action"), "keybinding");
        // Asking again changes nothing, and the backup is not overwritten.
        t.backup.apply(LOWER);
        assertEquals(readJson(t.backupPath).action, "right");
        assertEquals(read(t.clickPath), "right\n");
        t.backup.apply(null);
        assertEquals(user("button-action"), "right");
        assertEquals(user("button-keybinding"), "<Alt>a");
        assertEquals(read(t.backupPath), null);
    }
});

test("the click comes from the backup, not from the changed value", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    // Lose the click file: the next check brings it back as `middle`, not as
    // `keybinding`, which is what the settings hold now.
    Gio.File.new_for_path(t.clickPath).delete(null);
    t.backup.apply(LOWER);
    assertEquals(read(t.clickPath), "middle\n");
});

test("an existing backup is never overwritten", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    const saved = read(t.backupPath);
    // Something else changes the settings to another clickable value.
    t.backup.apply(LOWER);
    assertEquals(read(t.backupPath), saved);
    assertEquals(readJson(t.backupPath).action, "middle");
});

test("the change is written in the right order: shortcut, then action", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-keybinding", "<Control>x");
    const order = [];
    const observer = settings();
    observer.connect("changed", (_s, key) => order.push(key));

    t.backup.apply(LOWER);
    const context = GLib.MainContext.default();
    while (context.pending()) context.iteration(false);
    assertEquals(order, ["button-keybinding", "button-action"]);

    order.length = 0;
    t.backup.apply(null);
    while (context.pending()) context.iteration(false);
    assertEquals(order, ["button-action", "button-keybinding"]);
});

test("a value changed by the user is respected, and the backup is dropped", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    // The user picks another action in GNOME Settings.
    set("button-action", "forward");

    const result = t.backup.apply(null);
    assertEquals(result, { active: false, userChanged: true, error: false });
    assertEquals(user("button-action"), "forward");
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.clickPath), null);
});

test("suppressing again after a user change backs up the new value", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    set("button-action", "right");
    set("button-keybinding", "<Shift>q");

    const result = t.backup.apply(LOWER);
    assertEquals(result, { active: true, userChanged: true, error: false });
    assertEquals(readJson(t.backupPath).action, "right");
    assertEquals(readJson(t.backupPath).keybinding, "<Shift>q");
    assertEquals(read(t.clickPath), "right\n");

    t.backup.apply(null);
    assertEquals(user("button-action"), "right");
    assertEquals(user("button-keybinding"), "<Shift>q");
});

test("the periodic check does not suppress again over a user change", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    set("button-action", "right");

    const result = t.backup.apply(LOWER, { resuppress: false });
    assertEquals(result, { active: false, userChanged: true, error: false });
    assertEquals(user("button-action"), "right");
    assertEquals(read(t.backupPath), null);
    // And it stays that way, with nothing to fight over, until something
    // else asks for a change.
    assertEquals(t.backup.apply(null).active, false);
    assertEquals(user("button-action"), "right");
});

test("a backup for another stylus is restored before the new one", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "right", OTHER_STYLUS);
    t.backup.apply(LOWER);

    const result = t.backup.apply({ ...LOWER, stylus: OTHER_STYLUS });
    assertEquals(result.active, true);
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-keybinding"), null);
    assertEquals(user("button-action", OTHER_STYLUS), "keybinding");
    assertEquals(readJson(t.backupPath).path, settingsPath(OTHER_STYLUS));
    assertEquals(read(t.clickPath), "right\n");
});

test("a backup for another button is restored before the new one", () => {
    const t = setup();
    set("button-action", "right");
    set("secondary-button-action", "middle");
    t.backup.apply(LOWER);
    t.backup.apply(UPPER);
    assertEquals(user("button-action"), "right");
    assertEquals(user("button-keybinding"), null);
    assertEquals(user("secondary-button-action"), "keybinding");
    assertEquals(readJson(t.backupPath).button, "secondary-button");
    assertEquals(read(t.clickPath), "middle\n");
});

test("a corrupt backup is not overwritten and nothing is suppressed", () => {
    for (const contents of [
        "not json",
        "",
        "[]",
        "null",
        JSON.stringify({
            path: "/evil/",
            button: "button",
            action: null,
            keybinding: null,
        }),
        JSON.stringify({
            path: settingsPath(STYLUS),
            button: "nope",
            action: null,
            keybinding: null,
        }),
        JSON.stringify({
            path: settingsPath(STYLUS),
            button: "button",
            action: 3,
            keybinding: null,
        }),
        JSON.stringify({ path: settingsPath(STYLUS), button: "button" }),
    ]) {
        const t = setup();
        set("button-action", "middle");
        GLib.mkdir_with_parents(GLib.path_get_dirname(t.backupPath), 0o700);
        GLib.file_set_contents(t.backupPath, contents);
        const before = values();

        for (const wanted of [LOWER, null]) {
            const result = t.backup.apply(wanted);
            assertEquals(result.active, false, contents);
            assertEquals(result.error, true, contents);
        }
        assertEquals(values(), before, contents);
        assertEquals(read(t.backupPath), contents);
        assertEquals(read(t.clickPath), null, contents);
        assert(
            t.logged.some((line) => line.startsWith("error:")),
            contents,
        );
    }
});

test("an unreadable backup counts as corrupt", () => {
    const t = setup();
    set("button-action", "middle");
    // A directory where the file should be.
    GLib.mkdir_with_parents(t.backupPath, 0o700);
    const result = t.backup.apply(LOWER);
    assertEquals(result.error, true);
    assertEquals(user("button-action"), "middle");
    assert(t.logged.some((line) => line.startsWith("error:")));
});

test("nothing is changed when the backup cannot be written", () => {
    const t = setup();
    set("button-action", "middle");
    // The state directory's parent is a regular file.
    const blocker = GLib.build_filenamev([root, `blocker${counter}`]);
    GLib.file_set_contents(blocker, "x");
    const failing = t.another({
        backupPath: GLib.build_filenamev([blocker, "sub", "backup.json"]),
    });

    const result = failing.apply(LOWER);
    assertEquals(result, { active: false, userChanged: false, error: true });
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-keybinding"), null);
    assertEquals(read(t.clickPath), null);
    assert(t.logged.length > 0);
});

test("a leftover backup is adopted when the change is still wanted", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-keybinding", "<Control>x");
    t.backup.apply(LOWER);
    const saved = read(t.backupPath);
    // The click file is lost with the session; the extension starts again.
    Gio.File.new_for_path(t.clickPath).delete(null);

    const result = t.another().apply(LOWER);
    assertEquals(result.active, true);
    assertEquals(read(t.backupPath), saved);
    assertEquals(read(t.clickPath), "middle\n");
    assertEquals(user("button-action"), "keybinding");

    t.another().apply(null);
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-keybinding"), "<Control>x");
});

test("a leftover backup is restored when the change is no longer wanted", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    const result = t.another().apply(null);
    assertEquals(result.active, false);
    assertEquals(user("button-action"), "middle");
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.clickPath), null);
});

test("an interrupted change is finished or undone from the backup", () => {
    // The backup and the shortcut were written, but not the action.
    for (const wanted of [LOWER, null]) {
        const t = setup();
        set("button-action", "middle");
        set("button-keybinding", "<Control>x");
        t.backup.apply(LOWER);
        set("button-action", "middle");

        const result = t.another().apply(wanted);
        if (wanted) {
            assertEquals(result.active, true);
            assertEquals(user("button-action"), "keybinding");
            assertEquals(user("button-keybinding"), "");
            assertEquals(read(t.clickPath), "middle\n");
        } else {
            assertEquals(result.active, false);
            assertEquals(user("button-action"), "middle");
            assertEquals(user("button-keybinding"), "<Control>x");
        }
    }
});

test("a backup written before any change is replaced by a fresh one", () => {
    const t = setup();
    set("button-action", "middle");
    GLib.mkdir_with_parents(GLib.path_get_dirname(t.backupPath), 0o700);
    GLib.file_set_contents(
        t.backupPath,
        JSON.stringify({
            path: settingsPath(STYLUS),
            button: "button",
            action: "middle",
            keybinding: null,
        }),
    );
    const result = t.backup.apply(LOWER);
    assertEquals(result.active, true);
    assertEquals(user("button-action"), "keybinding");
    assertEquals(readJson(t.backupPath).action, "middle");
    t.backup.apply(null);
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-keybinding"), null);
});

test("asking to restore with nothing changed does nothing", () => {
    const t = setup();
    set("button-action", "forward");
    assertEquals(t.backup.apply(null), {
        active: false,
        userChanged: false,
        error: false,
    });
    assertEquals(user("button-action"), "forward");
    assertEquals(t.backup.isChanged(), false);
});

test("isChanged tells whether a backup is in place", () => {
    const t = setup();
    assertEquals(t.backup.isChanged(), false);
    t.backup.apply(LOWER);
    assertEquals(t.backup.isChanged(), true);
    t.backup.apply(null);
    assertEquals(t.backup.isChanged(), false);
});

function entry(stylus) {
    return {
        action: user("button-action", stylus),
        keybinding: user("button-keybinding", stylus),
    };
}

/** Settings whose writes fail, for the entries at `paths`. */
function failingSettings(paths) {
    return (path) => {
        const real = new Gio.Settings({ schema_id: SCHEMA_ID, path });
        if (!paths.includes(path)) return real;
        return new Proxy(real, {
            get(target, key) {
                if (key === "set_string" || key === "reset")
                    return () => {
                        throw new Error("cannot write");
                    };
                const value = target[key];
                return typeof value === "function" ? value.bind(target) : value;
            },
        });
    };
}

test("both entries are suppressed with the same click, and restored", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "middle", OTHER_STYLUS);
    set("button-keybinding", "<Control>x", OTHER_STYLUS);

    const result = t.backup.apply(BOTH);
    assertEquals(result, { active: true, userChanged: false, error: false });
    for (const stylus of [STYLUS, OTHER_STYLUS]) {
        assertEquals(entry(stylus), { action: "keybinding", keybinding: "" });
    }
    assertEquals(read(t.clickPath), "middle\n");
    assertEquals(readJson(t.backupPath).path, settingsPath(STYLUS));
    assertEquals(readJson(t.defaultBackupPath), {
        path: settingsPath(OTHER_STYLUS),
        button: "button",
        action: "middle",
        keybinding: "<Control>x",
    });

    assertEquals(t.backup.apply(null).active, false);
    assertEquals(entry(STYLUS), { action: "middle", keybinding: null });
    assertEquals(entry(OTHER_STYLUS), {
        action: "middle",
        keybinding: "<Control>x",
    });
    for (const path of [t.backupPath, t.defaultBackupPath, t.clickPath])
        assertEquals(read(path), null);
    assertEquals(t.logged, []);
});

test("a stylus without a serial uses the default entry only", () => {
    const t = setup();
    set("button-action", "middle", OTHER_STYLUS);
    const result = t.backup.apply(ZERO);
    assertEquals(result.active, true);
    assertEquals(user("button-action", OTHER_STYLUS), "keybinding");
    assertEquals(read(t.backupPath), null);
    assertEquals(readJson(t.defaultBackupPath).action, "middle");
    assertEquals(read(t.clickPath), "middle\n");
    assertEquals(values(), [null, null, null, null]);

    t.backup.apply(null);
    assertEquals(user("button-action", OTHER_STYLUS), "middle");
});

test("a backup of the current version is adopted unchanged", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-keybinding", "<Alt>a");
    set("button-action", "middle", OTHER_STYLUS);
    t.backup.apply(LOWER);
    const saved = read(t.backupPath);

    const result = t.another().apply(BOTH);
    assertEquals(result, { active: true, userChanged: false, error: false });
    assertEquals(read(t.backupPath), saved);
    assertEquals(readJson(t.defaultBackupPath).action, "middle");
    assertEquals(user("button-action", OTHER_STYLUS), "keybinding");
    assertEquals(read(t.clickPath), "middle\n");

    t.another().apply(null);
    assertEquals(entry(STYLUS), { action: "middle", keybinding: "<Alt>a" });
    assertEquals(entry(OTHER_STYLUS), { action: "middle", keybinding: null });
});

test("an old backup of the default entry is restored before suppressing it", () => {
    const t = setup();
    set("button-action", "middle", OTHER_STYLUS);
    // The previous version knew only this entry, in the serial's file.
    t.backup.apply({ ...LOWER, stylus: OTHER_STYLUS });
    assertEquals(readJson(t.backupPath).path, settingsPath(OTHER_STYLUS));

    const result = t.another().apply(ZERO);
    assertEquals(result.active, true);
    assertEquals(read(t.backupPath), null);
    // The original is what the user had, not the suppressed values.
    assertEquals(readJson(t.defaultBackupPath).action, "middle");
    assertEquals(user("button-action", OTHER_STYLUS), "keybinding");
    assertEquals(read(t.clickPath), "middle\n");

    t.another().apply(null);
    assertEquals(entry(OTHER_STYLUS), { action: "middle", keybinding: null });
});

test("the path of an old backup that cannot be restored is not suppressed again", () => {
    const t = setup();
    set("button-action", "middle", OTHER_STYLUS);
    t.backup.apply({ ...LOWER, stylus: OTHER_STYLUS });

    const stuck = t.another({
        createSettings: failingSettings([settingsPath(OTHER_STYLUS)]),
    });
    const result = stuck.apply(ZERO);
    assertEquals(result, { active: true, userChanged: false, error: true });
    assertEquals(read(t.defaultBackupPath), null);
    assertEquals(read(t.clickPath), null);
    assertEquals(readJson(t.backupPath).action, "middle");
    assert(t.logged.some((line) => line.startsWith("error:")));
});

test("an action that is not clickable in one entry changes neither", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "back", OTHER_STYLUS);
    const before = [values(), values(OTHER_STYLUS)];

    const result = t.backup.apply(BOTH);
    assertEquals(result, { active: false, userChanged: false, error: false });
    assertEquals([values(), values(OTHER_STYLUS)], before);
    for (const path of [t.backupPath, t.defaultBackupPath, t.clickPath])
        assertEquals(read(path), null);
});

test("an entry that turns unclickable restores the one already suppressed", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(LOWER);
    set("button-action", "back", OTHER_STYLUS);

    const result = t.backup.apply(BOTH);
    assertEquals(result.active, false);
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-keybinding"), null);
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.clickPath), null);
});

test("locked keys in one entry suppress neither", () => {
    const t = setup();
    set("button-action", "middle");
    const locked = t.another({
        createSettings: (path) => {
            const real = new Gio.Settings({ schema_id: SCHEMA_ID, path });
            if (path !== settingsPath(OTHER_STYLUS)) return real;
            return new Proxy(real, {
                get: (target, key) =>
                    key === "is_writable"
                        ? () => false
                        : typeof target[key] === "function"
                          ? target[key].bind(target)
                          : target[key],
            });
        },
    });
    assertEquals(locked.apply(BOTH).active, false);
    assertEquals(user("button-action"), "middle");
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.clickPath), null);
});

test("with different originals, the one the user set wins, then the serial's", () => {
    const cases = [
        // [serial's action, default entry's action, click]
        [null, "middle", "middle\n"],
        ["middle", null, "middle\n"],
        ["right", "middle", "right\n"],
        ["middle", "right", "middle\n"],
        [null, null, "right\n"],
    ];
    for (const [serial, other, click] of cases) {
        const t = setup();
        if (serial) set("button-action", serial);
        if (other) set("button-action", other, OTHER_STYLUS);
        t.backup.apply(BOTH);
        assertEquals(read(t.clickPath), click, `${serial} ${other}`);
        // The click does not change when the check comes again.
        t.backup.apply(BOTH, { resuppress: false });
        assertEquals(read(t.clickPath), click, `${serial} ${other}`);
    }
});

test("a user change of one entry removes the click, and the check stops", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "middle", OTHER_STYLUS);
    t.backup.apply(BOTH);
    set("button-action", "forward", OTHER_STYLUS);

    // The periodic check: nothing is suppressed again.
    const result = t.backup.apply(BOTH, { resuppress: false });
    assertEquals(result, { active: false, userChanged: true, error: false });
    assertEquals(read(t.clickPath), null);
    // What the user set is left as it is.
    assertEquals(user("button-action", OTHER_STYLUS), "forward");
    assertEquals(entry(STYLUS), { action: "middle", keybinding: null });
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.defaultBackupPath), null);
});

test("a user change of one entry is backed up when suppressing again", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "middle", OTHER_STYLUS);
    t.backup.apply(BOTH);
    set("button-action", "right", OTHER_STYLUS);

    const result = t.backup.apply(BOTH);
    assertEquals(result, { active: true, userChanged: true, error: false });
    assertEquals(readJson(t.defaultBackupPath).action, "right");
    assertEquals(readJson(t.backupPath).action, "middle");
    // Both are explicit, so the serial's click wins.
    assertEquals(read(t.clickPath), "middle\n");
});

test("the periodic check keeps both entries and the click in place", () => {
    const t = setup();
    set("button-action", "middle");
    t.backup.apply(BOTH);
    Gio.File.new_for_path(t.clickPath).delete(null);

    const result = t.backup.apply(BOTH, { resuppress: false });
    assertEquals(result, { active: true, userChanged: false, error: false });
    assertEquals(read(t.clickPath), "middle\n");
    assertEquals(user("button-action"), "keybinding");
    assertEquals(user("button-action", OTHER_STYLUS), "keybinding");
});

test("an interrupted change of the default entry is finished", () => {
    const t = setup();
    set("button-action", "middle", OTHER_STYLUS);
    set("button-keybinding", "<Control>x", OTHER_STYLUS);
    t.backup.apply(BOTH);
    set("button-action", "middle", OTHER_STYLUS);

    const result = t.another().apply(BOTH);
    assertEquals(result.active, true);
    assertEquals(user("button-action", OTHER_STYLUS), "keybinding");
    assertEquals(user("button-keybinding", OTHER_STYLUS), "");
    assertEquals(read(t.clickPath), "middle\n");
});

test("a corrupt backup of one entry leaves no click and suppresses nothing new", () => {
    const t = setup();
    set("button-action", "middle");
    GLib.mkdir_with_parents(GLib.path_get_dirname(t.backupPath), 0o700);
    GLib.file_set_contents(t.defaultBackupPath, "not json");

    const result = t.backup.apply(BOTH);
    assertEquals(result, { active: false, userChanged: false, error: true });
    assertEquals(user("button-action"), "middle");
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.defaultBackupPath), "not json");
    assertEquals(read(t.clickPath), null);

    // One already suppressed: it is restored, since its click is gone.
    const u = setup();
    set("button-action", "middle");
    u.backup.apply(LOWER);
    GLib.file_set_contents(u.defaultBackupPath, "not json");
    const again = u.backup.apply(BOTH);
    assertEquals(again.error, true);
    assertEquals(user("button-action"), "middle");
    assertEquals(read(u.clickPath), null);
});

test("nothing is suppressed when the backup of one entry cannot be written", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "middle", OTHER_STYLUS);
    const blocker = GLib.build_filenamev([root, `blocker${counter}`]);
    GLib.file_set_contents(blocker, "x");
    const failing = t.another({
        defaultBackupPath: GLib.build_filenamev([blocker, "sub", "b.json"]),
    });

    const result = failing.apply(BOTH);
    assertEquals(result, { active: false, userChanged: false, error: true });
    assertEquals(user("button-action"), "middle");
    assertEquals(user("button-action", OTHER_STYLUS), "middle");
    assertEquals(read(t.backupPath), null);
    assertEquals(read(t.clickPath), null);
});

test("restoring both goes on when one entry fails", () => {
    for (const broken of ["corrupt", "throws"]) {
        const t = setup();
        set("button-action", "middle");
        set("button-action", "middle", OTHER_STYLUS);
        t.backup.apply(BOTH);

        let backup = t.backup;
        if (broken === "corrupt") {
            GLib.file_set_contents(t.backupPath, "not json");
        } else {
            backup = t.another({
                createSettings: failingSettings([settingsPath(STYLUS)]),
            });
        }
        const result = backup.apply(null);
        assertEquals(result.error, true, broken);
        // The other entry is back to what it was, and the click is gone.
        assertEquals(user("button-action", OTHER_STYLUS), "middle", broken);
        assertEquals(read(t.defaultBackupPath), null, broken);
        assertEquals(read(t.clickPath), null, broken);
        // The entry that failed keeps what it needs to be restored later.
        assertEquals(user("button-action"), "keybinding", broken);
        assert(read(t.backupPath) !== null, broken);
    }
});

test("an exception in one entry does not stop the other from restoring", () => {
    const t = setup();
    set("button-action", "middle");
    set("button-action", "middle", OTHER_STYLUS);
    t.backup.apply(BOTH);
    const throwing = t.another({
        createSettings: (path) => {
            if (path === settingsPath(STYLUS)) throw new Error("boom");
            return new Gio.Settings({ schema_id: SCHEMA_ID, path });
        },
    });
    const result = throwing.apply(null);
    assertEquals(result.error, true);
    assertEquals(user("button-action", OTHER_STYLUS), "middle");
    assertEquals(read(t.defaultBackupPath), null);
});

run("backup.js");
