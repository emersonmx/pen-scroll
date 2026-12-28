// A minimal test runner for plain gjs: `test(name, fn)` and `run()`.

import System from "system";

const tests = [];

export function test(name, fn) {
    tests.push({ name, fn });
}

export function assert(condition, message = "assertion failed") {
    if (!condition) throw new Error(message);
}

export function assertEquals(actual, expected, message = "") {
    const a = JSON.stringify(actual);
    const e = JSON.stringify(expected);
    if (a !== e)
        throw new Error(`${message}\n    expected ${e}\n    actual   ${a}`);
}

/** Runs every test, prints the result and exits with 1 if any failed. */
export function run(suite) {
    let failed = 0;
    for (const { name, fn } of tests) {
        try {
            fn();
            print(`  ok   ${suite}: ${name}`);
        } catch (error) {
            failed += 1;
            print(`  FAIL ${suite}: ${name}\n    ${error.message ?? error}`);
        }
    }
    print(`${suite}: ${tests.length - failed}/${tests.length} passed`);
    System.exit(failed === 0 ? 0 : 1);
}
