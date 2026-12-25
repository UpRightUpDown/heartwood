// The worker of `limits.test.mjs`. Its kernel may use 64 MB.
import { parentPort } from "node:worker_threads";
import { serve } from "../src/worker.js";
import { start } from "./module.mjs";

let calls = 0;
const functions = {
  /** Counts the calls that this worker has answered. */
  count: () => ++calls,
  volume: (kernel, size) => Math.round(kernel.block(size, size, size).volume * 1e9) / 1e9,
  endless() {
    for (;;);
  },
  sleep: (_, ms) => new Promise((resolve) => setTimeout(resolve, ms, ms)),
  fill(kernel) {
    for (;;) kernel.block(1, 2, 3);
  },
  /** Triangles of a file of a stranger. */
  view: (kernel, file) =>
    kernel.read(file, { maxBodies: 1000 }).parts.map(({ body }) => body.mesh({ chord: 0.1 }).indices.length),
  async later(kernel, size) {
    const body = kernel.sphere(size);
    await null;
    const both = body.union(kernel.tidy(() => kernel.block(size, size, size)));
    await new Promise((resolve) => setTimeout(resolve, 5));
    return { volume: both.volume, live: kernel.liveObjects };
  },
  live: (kernel) => kernel.liveObjects,
  end: () => process.exit(3),
};
// Messages that a page sends before `serve` are lost in a browser.
await new Promise((resolve) => setTimeout(resolve, 100));
serve(start({ memory: 2 ** 26 }), functions, parentPort);
