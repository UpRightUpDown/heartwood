// Tests of the part on the page and of the package that it uses:
//
//   node examples/web/test.mjs [MODULE]
//
// MODULE is a WebAssembly module, and the one that `cargo build` makes unless given.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readdir, readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import * as heartwood from "../../js/src/index.js";
import { drill, plate, plateVolume, WALL } from "./part.js";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const built = here("../../target/wasm32-unknown-unknown/web/heartwood_capi.wasm");
const file = process.argv[2] ? resolve(process.argv[2]) : built;
// A page can load the module without any tools.
const module = await heartwood.compile(pathToFileURL(file));
assert.deepEqual(WebAssembly.Module.imports(module), []);

const kernel = await heartwood.load(module);
const near = (a, b, by = 1e-9) => assert.ok(Math.abs(a - b) <= by * Math.abs(b), `${a} is not ${b}`);

// The plate for some places of the slider, with the large hole all over it.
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

// The examples in the README of the package print what they say.
const readme = await readFile(here("../../js/README.md"), "utf8");
const examples = [...readme.matchAll(/^```js\n(.*?)^```/gms)].map(([, code]) => code);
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
  assert.deepEqual(printed, [...code.matchAll(/console\.log.* \/\/ (.*)/g)].map(([, value]) => value));
}

// The package with this module.
const tests = (await readdir(here("../../js/test"))).filter((name) => name.endsWith(".test.mjs"));
const { status } = spawnSync(
  process.execPath,
  ["--expose-gc", "--test", ...tests.map((name) => here(`../../js/test/${name}`))],
  { env: { ...process.env, HEARTWOOD_WASM: file }, stdio: "inherit" },
);
assert.equal(status, 0);
console.log(`all is well: ${cuts} cuts, ${refused} refused`);
