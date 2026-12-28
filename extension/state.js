// Pure logic, with no GNOME imports, so that plain gjs can test it: reading
// pen-scroll's state file and deciding whether to suppress the pen button.

export const DEFAULT_RESTORE_INTERVAL = 2;

const BUTTONS = ["button", "secondary-button"];
// A serial in lower-case hexadecimal, or `default-<vendor>:<product>`. Anything
// else could not come from pen-scroll and must not end up in a settings path.
const STYLUS = /^(?:[0-9a-f]+|default-[0-9a-f]{4}:[0-9a-f]{4})$/;
const DEFAULT_STYLUS = /^default-[0-9a-f]{4}:[0-9a-f]{4}$/;

// The mouse button that a GNOME button action stands for, as pen-scroll's
// virtual mouse must emit it. Any other action (back, forward, a shortcut, ...)
// has no entry: it is left alone.
const CLICKS = { middle: "middle", right: "right", default: "default" };

/**
 * Parses `$XDG_RUNTIME_DIR/pen-scroll-state`.
 *
 * @param {string} text The contents of the file.
 * @returns {{pid: number, button: string, stylus: string,
 *   defaultStylus: string | null, enabled: boolean, restoreInterval: number,
 *   except: string[]} | null} `null` when the file is not valid.
 *   `restoreInterval` falls back to the default. `defaultStylus`, the tablet's
 *   default entry, is `null` when it is missing or invalid, as with a binary
 *   that does not publish it.
 */
export function parseState(text) {
    const values = new Map();
    const except = [];
    for (const line of text.split("\n")) {
        const separator = line.indexOf("=");
        if (separator < 0) continue;
        const key = line.slice(0, separator);
        const value = line.slice(separator + 1);
        if (key === "except") {
            if (value !== "") except.push(value);
        } else {
            values.set(key, value);
        }
    }

    const pid = positiveInteger(values.get("pid"));
    const button = values.get("button");
    const stylus = values.get("stylus");
    const defaultStylus = values.get("default-stylus") ?? "";
    const enabled = values.get("enabled");
    if (
        pid === null ||
        !BUTTONS.includes(button) ||
        !STYLUS.test(stylus ?? "") ||
        (enabled !== "true" && enabled !== "false")
    )
        return null;

    return {
        pid,
        button,
        stylus,
        defaultStylus: DEFAULT_STYLUS.test(defaultStylus)
            ? defaultStylus
            : null,
        enabled: enabled === "true",
        restoreInterval:
            positiveInteger(values.get("restore-interval")) ??
            DEFAULT_RESTORE_INTERVAL,
        except,
    };
}

function positiveInteger(text) {
    if (text === undefined || !/^[0-9]+$/.test(text)) return null;
    const number = Number(text);
    return Number.isSafeInteger(number) && number > 0 ? number : null;
}

/**
 * Whether the scroll is on in the application. An empty or missing ID means no
 * application, so the general value applies.
 */
export function scrollActive(state, app) {
    const listed = Boolean(app) && state.except.includes(app);
    return state.enabled !== listed;
}

/** Whether a process is pen-scroll, from its `/proc/<pid>/comm`. */
export function isPenScroll(comm) {
    return comm.trim() === "pen-scroll";
}

/**
 * The click that pen-scroll must emit for a button action, written to the
 * `pen-scroll-click` file, or `null` when the action must not be changed.
 */
export function clickFor(action) {
    return Object.hasOwn(CLICKS, action) ? CLICKS[action] : null;
}
