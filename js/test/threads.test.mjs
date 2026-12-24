// The kernel with threads gives the same bits as the one without. It needs the module that
// `node build.mjs --threads` builds.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { test } from "node:test";
import { loadThreads } from "../src/threads.js";
import { start } from "./module.mjs";

const built = existsSync(new URL("../dist/heartwood-threads.wasm", import.meta.url));

/** Work that is large enough to be shared among threads. */
function results(kernel) {
  const cubes = (n) =>
    Array.from({ length: n ** 3 }, (_, i) =>
      kernel.block(10, 10, 10, [10 * (i % n), 10 * (Math.floor(i / n) % n), 10 * Math.floor(i / n / n)]),
    );
  const holes = Array.from({ length: 400 }, (_, i) =>
    kernel.cylinder(3, 7, [10 * (i % 20) + 5, 10 * Math.floor(i / 20) + 5, -1]),
  );
  const plate = kernel.block(200, 200, 5).subtract(...holes);
  const rays = Float64Array.from({ length: 6 * 5000 }, (_, i) => Math.sin(i * i) * (i % 6 < 3 ? 14 : 1));
  const mesh = plate.mesh();
  return {
    stack: kernel.union(cubes(6)).toNative(),
    plate: plate.toNative(),
    mass: plate.mass,
    ...mesh,
    hits: kernel.torus(10, 3).firstHits(rays),
    message: (() => {
      try {
        kernel.sphere(-1);
      } catch (error) {
        return error.message;
      }
    })(),
  };
}

test("threads do not change a bit", { skip: !built && "build it first", timeout: 60_000 }, async () => {
  const one = results(await start());
  assert.match(one.message, /radius/);
  for (const threads of [1, 3]) {
    const kernel = await loadThreads(threads);
    for (let i = 0; i < 3; i++) {
      const many = results(kernel);
      for (const [name, value] of Object.entries(one)) assert.deepEqual(many[name], value, name);
    }
    kernel.close();
    assert.throws(() => kernel.sphere(1), { kind: "internal", message: /closed/ });
  }
  await assert.rejects(loadThreads(0), RangeError);
});
