import assert from "node:assert/strict";
import { after, test } from "node:test";
import { Worker } from "node:worker_threads";
import { connect } from "../src/worker.js";

const remote = connect(new Worker(new URL("part.worker.mjs", import.meta.url)));
after(() => remote.close());

test("a worker makes a part and hands over its triangles", async () => {
  const { volume, mesh } = await remote.plate({ width: 30, holes: 3 });
  assert.ok(Math.abs(volume - (1500 - 60 * Math.PI)) < 1e-9);
  assert.ok(mesh.positions instanceof Float32Array && mesh.indices.length > 100);
  assert.equal(await remote.live(), 0);
});

test("a worker keeps what it is told to keep", async () => {
  for (const size of [2, 3]) await remote.keep(size);
  assert.equal(await remote.volume(), 27);
  await assert.rejects(remote.body(), /cannot leave its worker/);
  assert.equal(await remote.live(), 1);
});

test("errors keep their kind", async () => {
  await assert.rejects(remote.wrong(), { name: "HeartwoodError", kind: "argument", message: /radius/ });
  await assert.rejects(remote.broken(), { name: "Error", message: "not this" });
  await assert.rejects(remote.nothing(), { message: /has no "nothing"/ });
  assert.equal(await remote.live(), 1);
});

test("while one call runs, only the newest of the others waits", async () => {
  const answers = await Promise.all([1, 2, 3, 4].map((n) => remote.latest.slow(n)));
  assert.deepEqual(answers, [1, undefined, undefined, 4]);
  assert.equal(await remote.latest.slow(5), 5);
});

test("calls of a closed worker are rejected", async () => {
  const other = connect(new Worker(new URL("part.worker.mjs", import.meta.url)));
  const waiting = other.slow(1);
  other.close();
  await assert.rejects(waiting, /closed/);
  await assert.rejects(other.slow(2), /closed/);
});

test("an error that nobody caught ends a worker of Node, and not one of a page", async () => {
  const other = connect(new Worker(new URL("part.worker.mjs", import.meta.url)));
  await other.uncaught();
  await new Promise((resolve) => setTimeout(resolve, 200));
  if (globalThis.process) await assert.rejects(other.live(), /in a timer/);
  else assert.equal(await other.live(), 0);
  other.close();
});
