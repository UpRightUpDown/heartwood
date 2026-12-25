// A large hole in 160 places of a plate with up to 800 holes, and the examples in the README.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import * as heartwood from "../src/index.js";
import { module, start } from "./module.mjs";
import { drill, plate, plateVolume, WALL } from "./plate.mjs";

const near = (a, b, by = 1e-9) => assert.ok(Math.abs(a - b) <= by * Math.abs(b), `${a} is not ${b}`);

test("a page can load the module without any tools", () => {
  assert.deepEqual(WebAssembly.Module.imports(module), []);
});

test("a hole goes through a plate wherever it is", async () => {
  const kernel = await start();
  let [cuts, refused] = [0, 0];
  for (const count of [50, 200, 450, 800]) {
    const before = kernel.liveObjects;
    const base = plate(kernel, count);
    assert.equal(kernel.liveObjects, before + 1);
    near(base.volume, plateVolume(count));
    base.check();
    const old = new Set(base.faces);
    for (let i = 0; i < 40; i++) {
      kernel.tidy(() => {
        const tool = drill(kernel, { x: 4.1 * i - 80, y: 30 * Math.sin(i), radius: 4 + i / 2, tilt: i });
        let part;
        try {
          part = base.subtract(tool);
        } catch (error) {
          assert.equal(error.kind, "boolean");
          refused++;
          return;
        }
        cuts++;
        near(part.volume + base.intersect(tool).volume, base.volume);
        const mesh = part.mesh({ chord: 0.03, angle: 0.35 });
        assert.equal(mesh.positions.length, 3 * mesh.faces.length);
        const walls = [...part.faces].filter((f) => part.face(f).tag === WALL);
        assert.ok(walls.every((f) => !old.has(f) && part.face(f).kind === "cylinder"));
      });
    }
    base.free();
  }
  assert.ok(cuts > 150, `${refused} cuts were refused`);
});

test("the examples in the README print what they say", async () => {
  const kernel = await start();
  const readme = await readFile(new URL("../README.md", import.meta.url), "utf8");
  const examples = [...readme.matchAll(/^```js\r?\n(.*?)^```/gms)].map(([, code]) => code);
  const run = examples.filter((code) => code.includes("console.log"));
  assert.ok(run.length >= 3);
  for (const code of run) {
    const printed = [];
    const body = code.replace(/^(import|const kernel =) .*;/gm, "");
    const names = Object.keys(heartwood);
    new Function("kernel", "console", ...names, body)(
      kernel,
      { log: (value) => printed.push(String(value)) },
      ...names.map((name) => heartwood[name]),
    );
    const said = [...code.matchAll(/console\.log.* \/\/ (.*)/g)].map(([, value]) => value.trim());
    assert.deepEqual(printed, said);
  }
});
