// The worker of `worker.test.mjs`.
import { parentPort } from "node:worker_threads";
import { serve } from "../src/worker.js";
import { start } from "./module.mjs";

let kept = null;
const functions = {
  plate(kernel, { width, holes }) {
    const tools = Array.from({ length: holes }, (_, i) => kernel.cylinder(2, 5, [10 * i + 5, 5, 0]));
    const part = kernel.block(width, 10, 5).subtract(...tools);
    return { volume: part.volume, mesh: part.mesh() };
  },
  live: (kernel) => kernel.liveObjects,
  keep(kernel, size) {
    kept?.free();
    kept = kernel.keep(kernel.block(size, size, size));
  },
  volume: () => kept.volume,
  body: (kernel) => kernel.sphere(1),
  wrong: (kernel) => kernel.sphere(-1),
  broken() {
    throw new RangeError("not this");
  },
  /** An error in a timer, which nobody can catch. */
  uncaught: () => void setTimeout(() => {
    throw new Error("in a timer");
  }),
  slow(kernel, number) {
    const end = Date.now() + 30;
    while (Date.now() < end);
    return number;
  },
};
serve(start(), functions, parentPort);
