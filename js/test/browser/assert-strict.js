// What the tests use of `node:assert/strict`.

const show = (value) => {
  try {
    return typeof value === "string" ? JSON.stringify(value) : (JSON.stringify(value) ?? String(value)).slice(0, 300);
  } catch {
    return String(value);
  }
};
const fail = (text, more) => {
  throw new Error(more ? `${more}: ${text}` : text);
};

function same(a, b) {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
  if (a instanceof Set) return a.size === b.size && [...a].every((x) => b.has(x));
  if (ArrayBuffer.isView(a)) return a.length === b.length && a.every((x, i) => Object.is(x, b[i]));
  const [p, q] = [Object.keys(a), Object.keys(b)];
  return p.length === q.length && p.every((name) => Object.hasOwn(b, name) && same(a[name], b[name]));
}

/** Whether an error is the one that was asked for. */
function fits(error, wanted, more) {
  if (wanted === undefined || typeof wanted === "string") return;
  if (wanted instanceof RegExp) {
    if (!wanted.test(String(error))) fail(`the error is ${error}, not ${wanted}`, more);
  } else if (typeof wanted === "function") {
    if (wanted.prototype && error instanceof wanted) return;
    if (wanted.prototype instanceof Error || wanted === Error || wanted(error) !== true) fail(`the error is ${error}`, more);
  } else {
    for (const [name, value] of Object.entries(wanted)) {
      const good = value instanceof RegExp && typeof error?.[name] === "string" ? value.test(error[name]) : same(error?.[name], value);
      if (!good) fail(`${name} of the error is ${show(error?.[name])}, not ${value}. ${error}`, more);
    }
  }
}

const ok = (value, more) => value || fail(`${show(value)} is not true`, more);
const assert = Object.assign((value, more) => ok(value, more), {
  ok,
  equal: (a, b, more) => Object.is(a, b) || fail(`${show(a)} is not ${show(b)}`, more),
  notEqual: (a, b, more) => !Object.is(a, b) || fail(`both are ${show(a)}`, more),
  deepEqual: (a, b, more) => same(a, b) || fail(`${show(a)} is not ${show(b)}`, more),
  notDeepEqual: (a, b, more) => !same(a, b) || fail(`both are ${show(a)}`, more),
  match: (text, by, more) => by.test(text) || fail(`${show(text)} does not match ${by}`, more),
  doesNotMatch: (text, by, more) => !by.test(text) || fail(`${show(text)} matches ${by}`, more),
  throws(work, wanted, more) {
    try {
      work();
    } catch (error) {
      return fits(error, wanted, more);
    }
    fail("nothing was thrown", more);
  },
  async rejects(work, wanted, more) {
    try {
      await (typeof work === "function" ? work() : work);
    } catch (error) {
      return fits(error, wanted, more);
    }
    fail("nothing was rejected", more);
  },
});
export default assert;
