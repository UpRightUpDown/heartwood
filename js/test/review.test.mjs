// What the review of the package found. `docs/research/review-js.md` explains each one.
//
// Two faults are still there, marked with `todo`. They are in the reader for STEP files and in
// the mesher, and `limits.test.mjs` tests what a page can do about them. One test needs 4 GB
// of memory, so it runs only with `HEARTWOOD_LARGE=1`.

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { MessageChannel, Worker } from "node:worker_threads";
import { load, out, Thing, types } from "../src/index.js";
import { connect, serve } from "../src/worker.js";
import { start } from "./module.mjs";

const large = !process.env.HEARTWOOD_LARGE && "needs 4 GB of memory: set HEARTWOOD_LARGE=1";
const near = (a, b, by = 1e-9) =>
  assert.ok(Math.abs(a - b) <= by * Math.max(1, Math.abs(b)), `${a} is not ${b}`);

/** What comes of a promise, or that nothing has come of it after some time. */
const within = (promise, ms = 1000) => {
  let timer;
  const late = new Promise((resolve) => (timer = setTimeout(resolve, ms, "no answer")));
  const said = promise.then(
    (value) => ({ value }),
    (error) => ({ error }),
  );
  return Promise.race([said, late]).finally(() => clearTimeout(timer));
};

/** Runs lines of code in a thread of their own, which is stopped when they take too long. */
async function apart(code, ms) {
  const src = new URL("../src/", import.meta.url);
  const text = `
    import { parentPort } from "node:worker_threads";
    import { readFileSync } from "node:fs";
    import { load } from ${JSON.stringify(new URL("index.js", src).href)};
    import { loadThreads } from ${JSON.stringify(new URL("threads.js", src).href)};
    import { start } from ${JSON.stringify(new URL("module.mjs", import.meta.url).href)};
    const answer = await (async () => { ${code} })().catch((e) => ({ kind: e.kind, message: e.message }));
    parentPort.postMessage(answer);`;
  const worker = new Worker(new URL(`data:text/javascript,${encodeURIComponent(text)}`));
  const answer = new Promise((resolve, reject) => {
    worker.once("message", resolve);
    worker.once("error", reject);
  });
  const got = await within(answer, ms);
  await worker.terminate();
  return got;
}

// ------------------------------------------------------------------ arguments

test("a number in a string is that number, or an error", async () => {
  const kernel = await start();
  // `input.value` of a slider is a string.
  const calls = {
    block: () => kernel.block("40", 30, 10).volume - 12000,
    cylinder: () => kernel.cylinder("5", 10).volume - 250 * Math.PI,
    sphere: () => kernel.sphere("not a number").volume,
    list: () => kernel.sphere([3]).volume - 36 * Math.PI,
    translate: () => kernel.block(1, 1, 1).translate(["5", 0, 0]).bounds.min[0] - 5,
    rotate: () => kernel.block(1, 1, 1).rotate([0, 0, 1], "0").bounds.min[0],
    extrude: () => kernel.extrude(kernel.profile().circle([0, 0], 1), { height: "5" }).volume - 5 * Math.PI,
    closerThan: () => Number(kernel.block(1, 1, 1).closerThan(kernel.block(1, 1, 1, [100, 0, 0]), "5")),
  };
  const wrong = [];
  for (const [name, call] of Object.entries(calls)) {
    let off = 0;
    try {
      off = call();
    } catch (error) {
      if (error.kind !== "argument") wrong.push(`${name}: ${error}`);
    }
    if (Math.abs(off) > 1e-9) wrong.push(`${name} is off by ${off}`);
  }
  assert.deepEqual(wrong, []);
});

test("only a whole number names a face", async () => {
  const block = (await start()).block(1, 2, 3);
  for (const id of [NaN, null, undefined, 1.9, 2 ** 32, "2"])
    assert.throws(() => block.faceArea(id), { name: "HeartwoodError" }, `face ${id}`);
});

test("a tag that does not fit is refused", async () => {
  const block = (await start()).block(1, 2, 3);
  assert.throws(() => block.tag(2n ** 64n + 5n), { kind: "argument" });
});

test("a mistake in an argument does not end the kernel", async () => {
  const mistakes = {
    bigint: (k) => k.sphere(5n),
    name: (k) => k.call("hw_spere", 5),
    tag: (k) => k.call("hw_tag_faces", k.block(1, 1, 1), null, 0, 5, out(types.Counts)),
    time: (k) => k.sphere(1).toSTEP({ time: Date.now() }),
  };
  const lost = [];
  for (const [name, mistake] of Object.entries(mistakes)) {
    const kernel = await start();
    try {
      mistake(kernel);
    } catch {}
    try {
      kernel.block(1, 1, 1);
    } catch {
      lost.push(name);
    }
  }
  assert.deepEqual(lost, []);
});

test("a lost kernel does not blame an earlier mistake", async () => {
  const kernel = await start();
  assert.throws(() => kernel.sphere(-1), /radius/);
  // Stands for running out of memory or stack, which leave no sentence either.
  assert.throws(
    () => kernel.call("hw_spere", 5),
    (error) => !/radius/.test(error.message),
  );
});

test("a list of tools is understood, or the error says what is wrong", async () => {
  const kernel = await start();
  const [block, ball] = [kernel.block(9, 9, 9), kernel.sphere(1)];
  near(block.subtract([ball]).volume, 729 - Math.PI / 6);
  near(block.union([ball, [ball.translate([9, 0, 0])]]).volume, 729 + (14 / 6) * Math.PI);
  near(kernel.union(block, ball).volume, 729 + (7 / 6) * Math.PI);
  for (const wrong of [() => block.subtract(5), () => block.union("ball"), () => block.intersect([null])])
    assert.throws(wrong, { kind: "argument", message: /must be bodies, not/ });
});

// --------------------------------------------------------------------- memory

test("arguments longer than the desk are given back, also after an error", async () => {
  const kernel = await start();
  const block = kernel.block(1, 1, 1);
  const points = new Float64Array(3 * 5000).fill(0.5);
  const wrong = points.with(14999, NaN);
  block.locate(points);
  const before = kernel.memoryUsed;
  for (let i = 0; i < 300; i++) {
    assert.equal(block.locate(points).length, 5000);
    assert.throws(() => block.locate(wrong), { kind: "argument" });
    // The first body goes on the desk before the second one is refused.
    assert.throws(() => kernel.union([block, {}]), { kind: "argument" });
  }
  assert.equal(kernel.memoryUsed, before);
});

test("the memory does not grow over many calls", async () => {
  const kernel = await start();
  const [block, tool] = [kernel.block(40, 30, 10), kernel.cylinder(5, 10, [20, 15, 0])];
  const step = block.subtract(tool).toSTEP();
  const work = () => {
    for (let i = 0; i < 5000; i++) block.subtract(tool).free();
    for (let i = 0; i < 100; i++) kernel.tidy(() => (kernel.read(step), null));
    for (let i = 0; i < 1000; i++) block.mesh();
  };
  work();
  const before = [kernel.memoryUsed, kernel.liveObjects];
  work();
  assert.deepEqual([kernel.memoryUsed, kernel.liveObjects], before);
});

test("nobody can take the memory of the kernel away", async () => {
  const kernel = await start();
  const ball = kernel.sphere(3);
  ball.viewMesh({}, ({ positions: { buffer } }) =>
    assert.throws(() => structuredClone(buffer, { transfer: [buffer] })),
  );
  near(ball.volume, 36 * Math.PI);
});

test("a recursion without end in the page does not end the kernel", async () => {
  const kernel = await start();
  const block = kernel.block(1, 1, 1);
  const deep = () => {
    block.counts;
    deep();
  };
  assert.throws(deep, RangeError);
  near(kernel.block(1, 2, 3).volume, 6);
});

// The collector gives bodies back between two tasks, so a long loop that frees nothing keeps
// all of them. About a million blocks fill 4 GB.
test("4 GB of memory can be used up", { skip: large }, async () => {
  const kernel = await start();
  const ball = kernel.sphere(1000);
  const meshes = [];
  const fill = () => {
    for (;;) meshes.push(kernel.make(Thing, "hw_mesh", ball, Float64Array.of(0.01, 0.5)));
  };
  assert.throws(fill, { kind: "too-large" });
});

const built = existsSync(new URL("../dist/heartwood-threads.wasm", import.meta.url));
test("a trap in a thread is an error", { skip: !built && "build it first" }, async () => {
  const got = await apart(
    `const k = await loadThreads(4, undefined, { memory: 2 ** 25 });
     const cubes = Array.from({ length: 216 }, (_, i) =>
       k.block(10, 10, 10, [10 * (i % 6), 10 * (Math.floor(i / 6) % 6), 10 * Math.floor(i / 36)]));
     k.union(cubes).free();
     // Fills the memory. The address that comes back looks like the number of an error.
     const take = (size) => {
       try { k.call("hw_alloc", size); return false; }
       catch (e) { if (k.lost) throw e; return true; }
     };
     // It leaves some room, so that the first to ask for more is a thread.
     for (const size of [2 ** 22, 2 ** 20, 2 ** 17]) while (take(size));
     for (let i = 0; i < 30; i++) k.union(cubes).free();
     return "enough memory";`,
    15_000,
  );
  assert.equal(got.value?.kind, "too-large", JSON.stringify(got));
});

// ---------------------------------------------------------------------- tidy

test("tidy keeps what `read` returns", async () => {
  const kernel = await start();
  const file = kernel.block(1, 2, 3).toSTEP();
  const { parts } = kernel.tidy(() => kernel.read(file));
  near(parts[0].body.volume, 6);
});

test("tidy keeps a drawing in an object", async () => {
  const kernel = await start();
  const corner = [[0, 0, 0], [0, 0, 30], [30, 0, 30]];
  const { path } = kernel.tidy(() => ({ path: kernel.roundedPath(corner, 10) }));
  near(path.length, 40 + 5 * Math.PI);
});

// -------------------------------------------------------------------- worker

const other = (functions) =>
  connect(
    new Worker(
      new URL(
        `data:text/javascript,${encodeURIComponent(`
          import { parentPort } from "node:worker_threads";
          import { serve } from ${JSON.stringify(new URL("../src/worker.js", import.meta.url).href)};
          import { start } from ${JSON.stringify(new URL("module.mjs", import.meta.url).href)};
          serve(start(), ${functions}, parentPort);`)}`,
      ),
    ),
  );

test("closing a worker in the middle of a call rejects it and those that wait", async () => {
  const remote = other(`{ busy(k, ms) { const end = Date.now() + ms; while (Date.now() < end); return ms; } }`);
  await remote.busy(1);
  const calls = [remote.busy(5000), remote.latest.busy(1), remote.latest.busy(2)];
  await new Promise((resolve) => setTimeout(resolve, 50));
  remote.close();
  for (const call of calls) assert.match((await within(call)).error.message, /closed/);
});

test("a worker that ends rejects its calls", async () => {
  const remote = other("{ end() { process.exit(1); } }");
  const got = await within(remote.end());
  remote.close();
  assert.ok(got.error, got);
});

test("an async function in a worker works, or the error says why not", async () => {
  const remote = other("{ async size(k) { const b = k.block(1, 2, 3); await null; return b.volume; } }");
  const { value, error } = await within(remote.size());
  remote.close();
  assert.ok(value === 6 || /async|promise|wait/i.test(error.message.replace("#<Promise>", "")), error?.message);
});

test("a function that throws null rejects its call", async () => {
  const kernel = await start();
  const port = { postMessage: (message) => port.said(message), on: (_, hear) => (port.hear = hear) };
  serve(kernel, { wrong() { throw null; } }, port);
  const said = new Promise((resolve) => (port.said = resolve));
  // The handler is an async function, whose failure nobody hears of in a page.
  port.hear({ call: 1, name: "wrong", values: [] }).catch(() => {});
  assert.ok((await within(said, 200)).value?.error);
});

test("serve and connect start a port", async () => {
  const kernel = await start();
  let started = false;
  serve(kernel, {}, { addEventListener() {}, postMessage() {}, start: () => (started = true) });
  assert.ok(started);
});

test("close works with a port", async () => {
  const kernel = await start();
  const { port1, port2 } = new MessageChannel();
  serve(kernel, { size: (k) => k.block(1, 2, 3).volume }, port2);
  const remote = connect(port1);
  near(await remote.size(), 6);
  try {
    remote.close();
  } finally {
    port1.close();
  }
});

// --------------------------------------------------------------------- files

const DATA = new URL("../../crates/heartwood-step/tests/data/", import.meta.url);
/** A file with another number in one entity. */
function changed(name, id, from, to) {
  const text = readFileSync(new URL(name, DATA), "utf8");
  const at = text.search(new RegExp(`^#${id}\\s*=`, "m"));
  const place = text.indexOf(from, at);
  assert.ok(at >= 0 && place > at && place - at < 200);
  return text.slice(0, place) + to + text.slice(place + from.length);
}

const inverted = "read accepts a solid that is inside out: only audit looks at the sign of the volume";
test("a file with one wrong number gives no solid with a negative volume", { todo: inverted }, async () => {
  const kernel = await start();
  const files = [
    changed("rational.step", 75, "5.", "-1.E7"),
    changed("loose.step", 673, "-9.994582209033675", "1.E7"),
    changed("turned.step", 151, "(0.,-1.,0.)", "(0.,-1.,1.)"),
  ];
  const wrong = files.flatMap((file) => {
    const { parts, warnings } = kernel.read(file);
    const said = warnings.some((w) => !w.includes("check it with that tolerance"));
    return said ? [] : parts.map(({ body }) => body.volume).filter((v) => v < 0);
  });
  assert.deepEqual(wrong, []);
});

const endless = "mesh/rows.rs adds millions of points in a face that `points` in heartwood-io took for small";
test("the mesh of a body from a file ends or is refused", { todo: endless }, async () => {
  const file = changed("rational.step", 75, "5.", "-1.E7");
  const got = await apart(
    `const k = await start();
     return k.read(${JSON.stringify(file)}).parts[0].body.mesh({ chord: 0.1 }).indices.length;`,
    8000,
  );
  assert.ok(got !== "no answer" && got.value.kind !== "internal", JSON.stringify(got));
});

test("read says how often a solid is placed", async () => {
  const kernel = await start();
  const ball = kernel.sphere(1);
  const { parts } = kernel.read(kernel.toSTEP([ball, ball.translate([9, 0, 0])], { names: ["a", "a"] }));
  // A viewer needs to know that both are one solid, to draw its triangles twice.
  assert.deepEqual(parts.map((part) => part.first), [0, 0]);
  assert.equal(Math.abs(parts[1].at[3]), 9);
});

// ------------------------------------------------------------------- package

test("the package lists its licences", async () => {
  const { files } = JSON.parse(await readFile(new URL("../package.json", import.meta.url)));
  assert.ok(files.some((name) => name.startsWith("LICENSE")));
});

test("nothing runs when the package is installed", async () => {
  const { scripts, dependencies } = JSON.parse(await readFile(new URL("../package.json", import.meta.url)));
  for (const name of ["preinstall", "install", "postinstall", "prepare"]) assert.ok(!(name in scripts), name);
  assert.equal(dependencies, undefined);
});

const typescript = existsSync(new URL("../node_modules/typescript", import.meta.url));
test("the types compile with the library ES2023", { skip: !typescript && "run npm install" }, async () => {
  const { default: ts } = await import("typescript");
  const program = ts.createProgram([fileURLToPath(new URL("../src/index.d.ts", import.meta.url))], {
    strict: true,
    noEmit: true,
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    lib: ["lib.es2023.d.ts", "lib.dom.d.ts"],
    types: [],
  });
  const wrong = ts.getPreEmitDiagnostics(program).map((d) => ts.flattenDiagnosticMessageText(d.messageText, " "));
  assert.deepEqual(wrong, []);
});

// --------------------------------- what the other tests let pass when it is broken

test("defaults are those that the types promise", async () => {
  const kernel = await start();
  const ball = kernel.sphere(5);
  const said = new TextDecoder().decode(ball.toSTEP());
  assert.ok(said.includes("SI_UNIT(.MILLI.,.METRE.)"));
  near(kernel.read(said).parts[0].body.volume, ball.volume);
  assert.deepEqual(ball.mesh(), ball.mesh({ chord: 0.01, angle: 0.5 }));
  assert.notEqual(ball.mesh().indices.length, ball.mesh({ chord: 0.1 }).indices.length);
});

test("a frame without x is right-handed and has its z", async () => {
  const kernel = await start();
  for (const z of [[1, 0, 0], [0, -2, 0], [1, 2, 3], [-3, 0.1, 0.2], [0, 0, -1]]) {
    const { origin, z: up, x } = kernel.path([1, 2, 3]).lineTo([1 + z[0], 2 + z[1], 3 + z[2]]).startFrame;
    const long = Math.hypot(...z);
    const box = kernel.block(1, 2, 3, { origin, z });
    const top = box.findFace({ facing: z });
    const { point } = box.facePoint(top);
    // The top lies three along z, whichever way the sides look.
    near(point.reduce((sum, v, i) => sum + ((v - origin[i]) * z[i]) / long, 0), 3);
    near(up.reduce((sum, v, i) => sum + v * z[i], 0), long);
    near(up.reduce((sum, v, i) => sum + v * x[i], 0), 0);
  }
});

test("points in one array come in threes", async () => {
  const block = (await start()).block(1, 1, 1);
  assert.throws(() => block.locate(new Float64Array(4)), { kind: "argument" });
  assert.throws(() => block.firstHits(new Float64Array(7)), { kind: "argument" });
  assert.throws(() => block.firstHits([[0, 0, 0]]), { kind: "argument" });
});

test("a tag goes to the faces that are named", async () => {
  const block = (await start()).block(1, 1, 1).tag(9, [2, 4]);
  assert.deepEqual([...block.faces].filter((id) => block.face(id).tag === 9), [2, 4]);
});

test("locate uses the tolerance that it gets", async () => {
  const block = (await start()).block(1, 1, 1);
  assert.equal(block.locate([[0.5, 0.5, 1.01]])[0].side, "outside");
  assert.equal(block.locate([[0.5, 0.5, 1.01]], 0.1)[0].side, "boundary");
});

test("what an inner tidy returns belongs to the outer one", async () => {
  const kernel = await start();
  kernel.tidy(() => {
    kernel.tidy(() => kernel.sphere(1));
    return null;
  });
  assert.equal(kernel.liveObjects, 0);
});

test("a kernel stays lost after a trap", async () => {
  const kernel = await start();
  const block = kernel.block(1, 1, 1);
  // An address far outside of the memory, which only a wrong call can give.
  assert.throws(() => kernel.call("hw_mass", block, 0xfffffff0), { kind: "internal" });
  assert.throws(() => kernel.block(1, 1, 1), { kind: "internal" });
  assert.throws(() => block.volume, { kind: "internal" });
  // Freeing is still allowed, because `finally` and `using` do it.
  block.free();
});

test("a worker that cannot start rejects its calls", async () => {
  const remote = connect(new Worker(new URL("data:text/javascript,import 'nothing-here'")));
  assert.ok((await within(remote.anything(), 5000)).error);
  assert.ok((await within(remote.anything(), 5000)).error);
});

test("a missing module is named", async () => {
  const answer = new Response("", { status: 404 });
  await assert.rejects(load(answer), /404/);
});
