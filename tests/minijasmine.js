let currentSuite = null;
let results = [];

export function describe(name, fn) {
    const parent = currentSuite;
    const suite = { name, parent, tests: [], children: [] };
    if (parent)
        parent.children.push(suite);
    else
        results.push(suite);

    currentSuite = suite;
    try {
        fn();
    } finally {
        currentSuite = parent;
    }
}

export function it(name, fn) {
    currentSuite.tests.push({ name, fn });
}

class Expectation {
    constructor(value) {
        this.value = value;
        this.negated = false;
    }

    get not() {
        this.negated = !this.negated;
        return this;
    }

    _check(passed, message) {
        if (this.negated)
            passed = !passed;
        if (!passed)
            throw new Error(message);
    }

    toBe(expected) {
        this._check(this.value === expected, `Expected ${this.value} to be ${expected}`);
    }

    toEqual(expected) {
        const a = JSON.stringify(this.value);
        const b = JSON.stringify(expected);
        this._check(a === b, `Expected ${a} to equal ${b}`);
    }

    toBeGreaterThan(expected) {
        this._check(this.value > expected, `Expected ${this.value} to be greater than ${expected}`);
    }

    toBeLessThan(expected) {
        this._check(this.value < expected, `Expected ${this.value} to be less than ${expected}`);
    }

    toBeNull() {
        this._check(this.value === null, `Expected ${this.value} to be null`);
    }

    toThrow() {
        let threw = false;
        try {
            this.value();
        } catch {
            threw = true;
        }
        this._check(threw, 'Expected function to throw');
    }

    toThrowError(pattern) {
        let threw = false;
        let message = '';
        try {
            this.value();
        } catch (e) {
            threw = true;
            message = e.message ?? String(e);
        }

        if (pattern instanceof RegExp)
            this._check(threw && pattern.test(message), `Expected error matching ${pattern}, got "${message}"`);
        else
            this._check(threw, 'Expected function to throw');
    }
}

export function expect(value) {
    return new Expectation(value);
}

function suiteName(suite) {
    const parts = [];
    let current = suite;
    while (current) {
        parts.unshift(current.name);
        current = current.parent;
    }
    return parts.join(' ');
}

export function runSuites() {
    const lines = ['TAP version 13'];
    let testNum = 0;

    function emit(suite) {
        for (const child of suite.children)
            emit(child);

        for (const test of suite.tests) {
            testNum += 1;
            const fullName = `${suiteName(suite)} ${test.name}`.trim();
            try {
                test.fn();
                lines.push(`ok ${testNum} ${fullName}`);
            } catch (e) {
                lines.push(`not ok ${testNum} ${fullName}`);
                lines.push(`  ${(e.message ?? String(e)).replace(/\n/g, '\n  ')}`);
            }
        }
    }

    for (const suite of results)
        emit(suite);

    lines.splice(1, 0, `1..${testNum}`);
    return lines.join('\n');
}

globalThis.describe = describe;
globalThis.it = it;
globalThis.expect = expect;
