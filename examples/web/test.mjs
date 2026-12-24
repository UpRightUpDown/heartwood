// Tests of the wrapper and the part on the page: `node examples/web/test.mjs`.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { flange } from "./flange.js";
import { Body, HeartwoodError, Kernel, room, start } from "./heartwood.js";

const place = "../../target/wasm32-unknown-unknown/web/heartwood_capi.wasm";
const bytes = await readFile(new URL(process.argv[2] ?? place, import.meta.url));
assert.deepEqual(WebAssembly.Module.imports(new WebAssembly.Module(bytes)), []);
const kernel = await start(bytes);
const near = (a, b) => assert.ok(Math.abs(a - b) <= 1e-9 * Math.abs(b), `${a} is not ${b}`);
const { PI } = Math;

// Volumes that are known.
const [block, ball] = [kernel.block(4, 4, 4), kernel.sphere(1, [4, 4, 4])];
near(block.union(ball).mass.volume, 64 + (7 / 6) * PI);
near(block.intersect(ball).mass.volume, PI / 6);
near(block.subtract(ball).mass.volume, 64 - PI / 6);
near(kernel.cylinder(1, 5, { origin: [1, 2, 3], z: [1, 1, 0], x: [0, 0, 1] }).mass.volume, 5 * PI);
assert.equal(block.firstHit([2, 2, -9], [0, 0, 1]) !== null, true);
assert.equal(block.firstHit([9, 9, -9], [0, 0, 1]), null);

// The part with sizes from all over the sliders.
const ends = { bolts: [3, 6, 16], hole: [2, 4.5, 7], bore: [6, 15, 22], thickness: [4, 10, 20] };
let count = 0;
for (const bolts of ends.bolts)
  for (const hole of ends.hole)
    for (const bore of ends.bore)
      for (const thickness of ends.thickness) {
        const part = flange(kernel, { bolts, hole, bore, thickness });
        const disc = 50 ** 2 * thickness + (bore + 6) ** 2 * (28 - thickness);
        near(part.mass.volume, PI * (disc - bore ** 2 * 28 - bolts * hole ** 2 * thickness));
        kernel.call("hw_audit", part);
        const kinds = [...part.faces].map((face) => part.face(face).kind);
        assert.equal(kinds.filter((kind) => kind === "cylinder").length, bolts + 3);

        const { positions, normals, faces, indices } = part.drawing(0.05);
        assert.equal(positions.length, normals.length);
        assert.equal(positions.length, 3 * faces.length);
        let volume = 0;
        for (let i = 0; i < indices.length; i += 3) {
          const [a, b, c] = [0, 1, 2].map((k) => {
            const at = 3 * indices[i + k];
            return positions.subarray(at, at + 3);
          });
          volume +=
            (a[0] * (b[1] * c[2] - b[2] * c[1]) +
              a[1] * (b[2] * c[0] - b[0] * c[2]) +
              a[2] * (b[0] * c[1] - b[1] * c[0])) /
            6;
        }
        assert.ok(Math.abs(volume / part.mass.volume - 1) < 0.01);
        assert.equal(part.lines(0.05).length % 6, 0);
        part.free();
        count++;
      }

// Files.
const part = flange(kernel, { bolts: 6, hole: 4.5, bore: 15, thickness: 10 });
const step = part.toSTEP("Flänge");
const text = new TextDecoder().decode(step);
assert.ok(text.startsWith("ISO-10303-21;") && text.includes(`'${new Date().getUTCFullYear()}-`));
const out = room(4);
kernel.call("hw_import_read", step, step.length, out);
const [bodies, warnings] = [room(4), room(4)];
kernel.call("hw_import_counts", out.number(), bodies, warnings);
assert.deepEqual([bodies.number(), warnings.number()], [1, 0]);
const stl = part.toSTL(0.05);
assert.equal(stl.length, 84 + 50 * new DataView(stl.buffer).getUint32(80, true));

// Mistakes.
assert.throws(() => kernel.sphere(-1), { name: "HeartwoodError", status: 1, message: /radius/ });
assert.throws(() => part.face(999), { status: 3 });
assert.throws(() => block.union(null), { status: 1 });
ball.free();
assert.throws(() => block.union(ball), HeartwoodError);

// The examples of the README, with the module that is loaded already.
const readme = await readFile(new URL("README.md", import.meta.url), "utf8");
const examples = [...readme.matchAll(/^```js\n(.*?)^```/gms)].map(([, code]) => code);
assert.equal(examples.length, 2);
const code = examples.join("").replace(/^import .*/gm, "").replace(/^const kernel = .*/m, "");
const printed = [];
const print = { log: (value) => printed.push(String(value)) };
const example = new Function("kernel", "Body", "console", `${code}; return cone;`);
const cone = example(kernel, Body, print);
const promised = [...code.matchAll(/console\.log.* \/\/ (.*)/g)];
assert.deepEqual(printed, promised.map(([, value]) => value));
near(cone.mass.volume, (PI / 3) * 20 * (100 + 40 + 16));

// Nothing leaks.
const before = kernel.liveObjects();
for (let i = 0; i < 300; i++) {
  const again = flange(kernel, { bolts: 12, hole: 3, bore: 10, thickness: 8 });
  again.drawing(0.05);
  again.free();
}
assert.equal(kernel.liveObjects(), before);

// After a trap the kernel says why, and refuses further work.
const memory = new WebAssembly.Memory({ initial: 1 });
new Uint8Array(memory.buffer).set(new TextEncoder().encode("a mistake\0"), 64);
const broken = new Kernel({
  memory,
  hw_last_error: () => 64,
  hw_trap() {
    throw new WebAssembly.RuntimeError("unreachable");
  },
});
for (let i = 0; i < 2; i++) {
  assert.throws(() => broken.call("hw_trap"), { status: 12, message: "a mistake" });
}

console.log(`all is well: ${count} flanges`);
