import {
    clickFor,
    DEFAULT_RESTORE_INTERVAL,
    isPenScroll,
    parseState,
    scrollActive,
} from "../../extension/state.js";
import { assert, assertEquals, run, test } from "./harness.js";

const FILE =
    "pid=3563\nbutton=button\nstylus=178128ad\n" +
    "default-stylus=default-056a:0392\nenabled=true\n" +
    "restore-interval=2\nexcept=org.kde.krita\nexcept=blender\n";

function without(key) {
    return FILE.split("\n")
        .filter((line) => !line.startsWith(`${key}=`))
        .join("\n");
}

test("parses a valid file", () => {
    assertEquals(parseState(FILE), {
        pid: 3563,
        button: "button",
        stylus: "178128ad",
        defaultStylus: "default-056a:0392",
        enabled: true,
        restoreInterval: 2,
        except: ["org.kde.krita", "blender"],
    });
});

test("parses the secondary button, a default stylus and enabled=false", () => {
    const state = parseState(
        "pid=1\nbutton=secondary-button\nstylus=default-056a:0392\n" +
            "enabled=false\nrestore-interval=7\n",
    );
    assertEquals(state.button, "secondary-button");
    assertEquals(state.stylus, "default-056a:0392");
    assertEquals(state.enabled, false);
    assertEquals(state.restoreInterval, 7);
    assertEquals(state.except, []);
});

test("the default stylus is null when it is missing or invalid", () => {
    const files = [
        without("default-stylus"),
        FILE.replace("default-stylus=default-056a:0392", "default-stylus="),
        FILE.replace("default-056a:0392", "default-56a:392"),
        FILE.replace("default-056a:0392", "178128ad"),
        FILE.replace("default-056a:0392", "default-056A:0392"),
    ];
    for (const file of files) {
        const state = parseState(file);
        assertEquals(state.defaultStylus, null, file);
        // The rest of the file is still valid.
        assertEquals(state.stylus, "178128ad", file);
    }
});

test("the default stylus may equal the stylus", () => {
    const state = parseState(
        FILE.replace("stylus=178128ad", "stylus=default-056a:0392"),
    );
    assertEquals(state.stylus, "default-056a:0392");
    assertEquals(state.defaultStylus, "default-056a:0392");
});

test("restore-interval falls back to the default", () => {
    const files = [
        without("restore-interval"),
        FILE.replace("restore-interval=2", "restore-interval=0"),
        FILE.replace("restore-interval=2", "restore-interval=x"),
    ];
    for (const file of files)
        assertEquals(
            parseState(file).restoreInterval,
            DEFAULT_RESTORE_INTERVAL,
        );
});

test("rejects a file missing a required key", () => {
    for (const key of ["pid", "button", "stylus", "enabled"])
        assertEquals(parseState(without(key)), null, key);
    assertEquals(parseState(""), null);
});

test("rejects invalid values", () => {
    const bad = [
        ["pid=3563", "pid=0"],
        ["pid=3563", "pid=-5"],
        ["pid=3563", "pid=abc"],
        ["button=button", "button=tertiary-button"],
        ["stylus=178128ad", "stylus=../etc"],
        ["stylus=178128ad", "stylus=178128AD"],
        ["stylus=178128ad", "stylus=default-56a:392"],
        ["stylus=178128ad", "stylus="],
        ["enabled=true", "enabled=yes"],
    ];
    for (const [from, to] of bad)
        assertEquals(parseState(FILE.replace(from, to)), null, to);
});

test("ignores unknown keys, blank lines and empty exceptions", () => {
    const state = parseState(`${FILE}\nfuture=1\nexcept=\nnoequals\n`);
    assertEquals(state.except, ["org.kde.krita", "blender"]);
});

test("scroll is active by the general value, flipped for exceptions", () => {
    const on = parseState(FILE);
    assert(scrollActive(on, "firefox"));
    assert(!scrollActive(on, "blender"));
    assert(!scrollActive(on, "org.kde.krita"));
    const off = parseState(FILE.replace("enabled=true", "enabled=false"));
    assert(!scrollActive(off, "firefox"));
    assert(scrollActive(off, "blender"));
});

test("no application means the general value", () => {
    const on = parseState(FILE);
    assert(scrollActive(on, ""));
    assert(scrollActive(on, null));
    assert(scrollActive(on, undefined));
    const off = parseState(FILE.replace("enabled=true", "enabled=false"));
    assert(!scrollActive(off, ""));
});

test("pen-scroll is recognized by its process name", () => {
    assert(isPenScroll("pen-scroll\n"));
    assert(isPenScroll("pen-scroll"));
    assert(!isPenScroll("pen-scroll-x\n"));
    assert(!isPenScroll("bash\n"));
    assert(!isPenScroll(""));
});

test("only the middle, right and default actions have a click", () => {
    assertEquals(clickFor("middle"), "middle");
    assertEquals(clickFor("right"), "right");
    assertEquals(clickFor("default"), "default");
    for (const action of [
        "back",
        "forward",
        "switch-monitor",
        "keybinding",
        "",
        "toString",
        "__proto__",
    ])
        assertEquals(clickFor(action), null, action);
});

run("state.js");
