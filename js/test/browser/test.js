// What the tests use of `node:test`.

const tests = [];
const last = [];

export function test(name, options, work) {
  tests.push(typeof options === "function" ? { name, work: options } : { name, work, ...options });
}
export const after = (work) => last.push(work);

/** Tells the server what a test said. */
export const say = (what) => fetch("/", { method: "POST", body: JSON.stringify(what) });

export async function run(file) {
  for (const { name, work, skip } of tests) {
    if (skip) {
      await say({ file, name, state: "skipped" });
      continue;
    }
    try {
      await work();
      await say({ file, name, state: "passed" });
    } catch (error) {
      await say({ file, name, state: "failed", text: String(error?.stack ?? error) });
    }
  }
  for (const work of last) await work();
}
