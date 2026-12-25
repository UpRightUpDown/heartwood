// What a page can do about files of strangers, long work and a kernel that is lost.

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { after, test } from "node:test";
import { MessageChannel, Worker } from "node:worker_threads";
import { compile, load, out, types } from "../src/index.js";
import { imports, share, stop } from "../src/wasi.js";
import { loadThreads } from "../src/threads.js";
import { connect, serve } from "../src/worker.js";
import { start } from "./module.mjs";

const lost = (kind, message = /This kernel is lost/) => ({ name: "HeartwoodError", kind, message });
const remotes = [];
// A worker that is left would keep this program alive.
after(() => remotes.forEach((remote) => remote.close()));
/** A connection that starts a new worker when it has to, and how many it has started. */
function open(timeLimit) {
  let started = 0;
  const remote = connect(() => (started++, new Worker(new URL("limits.worker.mjs", import.meta.url))), { timeLimit });
  remotes.push(remote);
  return { remote, started: () => started };
}

// -------------------------------------------------------------------- memory

test("a kernel uses no more memory than it may, and says so", async () => {
  const kernel = await start({ memory: 2 ** 24 });
  assert.equal(kernel.lost, false);
  // An error that was caught before is not to blame.
  assert.throws(() => kernel.sphere(-1), /radius/);
  const block = kernel.block(1, 1, 1);
  assert.throws(() => {
    for (;;) kernel.block(1, 2, 3);
  }, lost("too-large", /no more memory/));
  assert.ok(kernel.memoryUsed < 2 ** 25, `${kernel.memoryUsed}`);
  assert.equal(kernel.lost, true);
  assert.throws(() => kernel.block(1, 1, 1), lost("internal", /no more memory/));
  block.free();
  // Another kernel has memory of its own.
  assert.ok((await start()).block(1, 1, 1).volume);
});

test("memory that is given back can be used again below the limit", async () => {
  const kernel = await start({ memory: 2 ** 24 });
  for (let i = 0; i < 20_000; i++) kernel.block(1, 2, 3).free();
  const ball = kernel.sphere(20);
  for (let i = 0; i < 40; i++) ball.mesh();
  assert.equal(kernel.liveObjects, 1);
});

test("a file that is too large for the limit is an error, and the kernel goes on", async () => {
  const kernel = await start({ memory: 2 ** 24 });
  assert.throws(() => kernel.read(new Uint8Array(2 ** 25)), { kind: "too-large" });
  assert.equal(kernel.lost, false);
  assert.equal(kernel.block(1, 2, 3).counts.faces, 6);
});

test("a limit on memory has to be a sensible number", async () => {
  for (const memory of ["1 GB", 0, NaN, 1000]) await assert.rejects(start({ memory }), { kind: "argument" });
  await assert.rejects(load(undefined, { memroy: 2 ** 30 }), /no "memroy"/);
  await assert.rejects(loadThreads(1, undefined, { memory: 2 ** 20 }), { kind: "argument" });
});

test("bytes that are no module are named", async () => {
  await assert.rejects(compile(new TextEncoder().encode("<!doctype html>")), /no WebAssembly module/);
  const page = new Response("<!doctype html>", { headers: { "content-type": "text/html" } });
  await assert.rejects(load(page), /no WebAssembly module.*text\/html/);
});

test("a trap that nobody explains is not explained by an earlier error", async () => {
  const kernel = await start();
  assert.throws(() => kernel.sphere(-1), /radius/);
  assert.throws(() => kernel.call("hw_mass", kernel.block(1, 1, 1), 0xfffffff0), (error) => {
    assert.equal(error.kind, "internal");
    assert.doesNotMatch(error.message, /radius/);
    assert.match(error.message, /RuntimeError.*This kernel is lost/);
    return true;
  });
  assert.equal(kernel.lost, true);
});

test("an endless recursion around calls leaves the kernel or loses it with a reason", async () => {
  const kernel = await start();
  const deep = (body) => deep(body.union(kernel.sphere(1)));
  assert.throws(() => deep(kernel.block(1, 1, 1)), (error) => error instanceof RangeError || /no more stack/.test(error.message));
});

// ---------------------------------------------------------------------- time

test("a call that takes too long is stopped, and the next one goes to a new worker", async () => {
  const { remote, started } = open(300);
  assert.equal(await remote.count(), 1);
  assert.equal(await remote.count(), 2);
  const [late, waiting] = [remote.endless(), remote.count()];
  await assert.rejects(late, { kind: "time", message: /"endless" took longer than 300 ms/ });
  await assert.rejects(waiting, { kind: "lost", message: /"endless" took longer/ });
  // The new worker takes a while to start, which does not count.
  assert.equal(await remote.count(), 1);
  assert.equal(started(), 2);
  remote.close();
  await assert.rejects(remote.count(), /closed/);
  assert.equal(started(), 2);
});

test("the time that a call waits for others does not count", async () => {
  const { remote, started } = open(400);
  const all = await Promise.all([1, 2, 3, 4].map(() => remote.sleep(150)));
  assert.deepEqual([all.length, started()], [4, 1]);
  // Nothing runs, so nothing takes too long.
  await new Promise((resolve) => setTimeout(resolve, 500));
  assert.equal(await remote.volume(2), 8);
  assert.equal(started(), 1);
  remote.close();
});

test("a slider goes on after one of its calls was stopped", async () => {
  const { remote } = open(300);
  await remote.count();
  const stuck = remote.latest.endless();
  const [between, newest] = [remote.latest.endless(), remote.latest.endless()];
  await assert.rejects(stuck, { kind: "time" });
  assert.equal(await between, undefined);
  await assert.rejects(newest, { kind: "time" });
  assert.equal(await remote.latest.volume(3), 27);
  remote.close();
});

test("a worker that is given itself is not started again", async () => {
  const remote = connect(new Worker(new URL("limits.worker.mjs", import.meta.url)), { timeLimit: 300 });
  await assert.rejects(remote.endless(), { kind: "time" });
  await assert.rejects(remote.count(), { kind: "lost" });
  remote.close();
});

test("a limit on time has to be a sensible number", () => {
  for (const timeLimit of ["5", 0, -1, NaN]) assert.throws(() => connect(() => {}, { timeLimit }), { kind: "argument" });
  assert.throws(() => connect("part.worker.js"), { kind: "argument", message: /a worker or a function/ });
});

// ------------------------------------------------------------- lost and found

test("a lost kernel ends its worker, and the next call goes to a new one", async () => {
  const { remote, started } = open();
  const [full, waiting] = [remote.fill(), remote.count()];
  await assert.rejects(full, lost("too-large", /no more memory/));
  await assert.rejects(waiting, { kind: "lost" });
  assert.equal(await remote.volume(3), 27);
  assert.equal(started(), 2);
  // An ordinary mistake ends nothing.
  await assert.rejects(remote.volume(-1), { kind: "argument" });
  assert.equal(await remote.volume(2), 8);
  // A worker of a page cannot end like this.
  if (globalThis.process) {
    await assert.rejects(remote.end(), /ended with 3/);
    assert.equal(await remote.volume(1), 1);
    assert.equal(started(), 3);
  }
  remote.close();
});

test("a damaged file costs a page one call at most", async () => {
  const text = readFileSync(new URL("../../crates/heartwood-step/tests/data/rational.step", import.meta.url), "utf8");
  // `#75` gets an x of -1e7 in place of 5, as in `review.test.mjs`.
  const wrong = text.replace(/^(#75\s*=[^;]*?)5\./m, "$1-1.E7");
  assert.notEqual(wrong, text);
  const { remote } = open(3000);
  // The mesh of this one had no end once. Whatever the kernel makes of it, an answer comes.
  await remote.view(wrong).catch((error) => assert.ok(error.kind, String(error)));
  assert.ok((await remote.view(text))[0] > 100);
  remote.close();
});

test("a worker whose module is missing says so at each call", async () => {
  const { port1, port2 } = new MessageChannel();
  serve(Promise.reject(new Error("no module at nowhere")), {}, port2);
  const remote = connect(port1);
  for (let i = 0; i < 2; i++) await assert.rejects(remote.anything(), /no module at nowhere/);
  remote.close();
});

// --------------------------------------------------------------------- async

test("async functions of a worker run one after the other and free what they made", async () => {
  const { remote } = open();
  const all = await Promise.all([1, 2, 3].map((size) => remote.later(size)));
  all.forEach(({ volume, live }, i) => {
    const size = i + 1;
    const exact = size ** 3 * (1 + (7 / 6) * Math.PI);
    assert.ok(Math.abs(volume - exact) < 1e-9 * exact);
    // The ball, the block and both together. Nothing of another call is among them.
    assert.equal(live, 3);
  });
  assert.equal(await remote.live(), 0);
  remote.close();
});

test("tidyAsync keeps what it returns, and only one runs at a time", async () => {
  const kernel = await start();
  const first = kernel.tidyAsync(async (k) => {
    k.sphere(1);
    await null;
    return { body: k.block(1, 2, 3) };
  });
  await assert.rejects(kernel.tidyAsync(async () => {}), /still running/);
  assert.equal((await first).body.counts.faces, 6);
  assert.equal(kernel.liveObjects, 1);
  await assert.rejects(kernel.tidyAsync(async (k) => (k.sphere(1), k.sphere(-1))), /radius/);
  assert.equal(kernel.liveObjects, 1);
});

test("tidy and keep find objects however deep they are", async () => {
  const kernel = await start();
  const made = kernel.tidy((k) => {
    k.sphere(9);
    const loop = { map: new Map([["a", k.sphere(1)]]), set: new Set([[k.sphere(2)]]) };
    loop.self = loop;
    return loop;
  });
  assert.equal(kernel.liveObjects, 2);
  assert.ok(made.map.get("a").volume);
  kernel.tidy((k) => {
    made.kept = k.keep([{ body: k.sphere(3) }]);
  });
  assert.equal(kernel.liveObjects, 3);
});

// ------------------------------------------------------------------- threads

test("a thread that stops wakes the kernel that waits for it", () => {
  const memory = new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true });
  const shared = share(1);
  const [kernel, thread] = [true, false].map((kernel) => imports(memory, shared, {}, { kernel }).heartwood.wait);
  const words = new Int32Array(memory.buffer);
  words[2] = 7;
  assert.equal(kernel(8, 6, -1n), 1);
  const before = performance.now();
  assert.equal(kernel(8, 7, 250_000_000n), 2);
  assert.ok(performance.now() - before >= 249);
  stop(shared, "a mistake in a thread, with ü");
  stop(shared, "what came of it");
  assert.throws(() => kernel(8, 7, -1n), (error) =>
    error instanceof WebAssembly.RuntimeError && /a thread of the kernel stopped: a mistake in a thread, with ü$/.test(error.message));
  // Threads of the pool may sleep on. `close` ends them.
  assert.equal(thread(8, 7, 1000n), 2);
});

const built = existsSync(new URL("../dist/heartwood-threads.wasm", import.meta.url));
test("a kernel with threads has a limit on memory as well", { skip: !built && "build it first" }, async () => {
  const kernel = await loadThreads(2, undefined, { memory: 2 ** 25 });
  assert.throws(() => {
    const ball = kernel.sphere(1000);
    for (const meshes = []; ; ) meshes.push(kernel.call("hw_mesh", ball, Float64Array.of(0.01, 0.5), out(types.Counts.fields.faces)));
  }, lost("too-large", /no more memory/));
  assert.ok(kernel.memoryUsed <= 2 ** 25);
  assert.equal(kernel.lost, true);
});
