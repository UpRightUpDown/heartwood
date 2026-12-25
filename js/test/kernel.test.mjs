import assert from "node:assert/strict";
import { test } from "node:test";
import { Body, HeartwoodError, Kernel, out, pack, types } from "../src/index.js";
import { start } from "./module.mjs";

const kernel = await start();
const { PI } = Math;
const near = (a, b, by = 1e-9) =>
  assert.ok(Math.abs(a - b) <= by * Math.max(1, Math.abs(b)), `${a} is not ${b}`);
const refused = (kind, message = /./) => ({ name: "HeartwoodError", kind, message });

test("solids have the volumes that formulas give", () => {
  near(kernel.block(2, 3, 4).volume, 24);
  near(kernel.cylinder(2, 5, { origin: [9, 9, 9], z: [1, 1, 1] }).volume, 20 * PI);
  near(kernel.cone(3, 1, 6).volume, 26 * PI);
  near(kernel.sphere(3, [1, 2, 3]).volume, 36 * PI);
  near(kernel.torus(5, 2).volume, 40 * PI * PI);
  near(kernel.prism([[0, 0], [4, 0], [0, 3]], 2).volume, 12);
  assert.equal(kernel.empty().counts.faces, 0);
});

test("booleans take one tool or many", () => {
  const block = kernel.block(10, 10, 10);
  const pins = [2, 5, 8].map((x) => kernel.cylinder(1, 12, [x, 5, -1]));
  near(block.subtract(...pins).volume, 1000 - 30 * PI);
  near(block.subtract(pins[0]).volume, 1000 - 10 * PI);
  near(block.subtract().volume, 1000);
  near(block.union(...pins).volume, 1000 + 6 * PI);
  near(block.union(pins[0]).volume, 1000 + 2 * PI);
  near(kernel.union(pins).volume, 36 * PI);
  near(block.intersect(kernel.sphere(3)).volume, (36 * PI) / 8);
});

test("moves keep the size and change the place", () => {
  const block = kernel.block(1, 2, 3);
  const at = (body) => body.bounds.min.map((v) => Math.round(v * 1e9) / 1e9 + 0);
  assert.deepEqual(at(block.translate([5, 6, 7])), [5, 6, 7]);
  assert.deepEqual(at(block.rotate([0, 0, 1], PI / 2)), [-2, 0, 0]);
  assert.deepEqual(at(block.mirror({ origin: [4, 0, 0], normal: [1, 0, 0] })), [7, 0, 0]);
  assert.deepEqual(at(block.place({ origin: [1, 1, 1], z: [1, 0, 0], x: [0, 1, 0] })), [1, 1, 1]);
  assert.deepEqual(at(block.transform([1, 0, 0, 3, 0, 1, 0, 4, 0, 0, 1, 5])), [3, 4, 5]);
  near(block.scale(2, [1, 1, 1]).volume, 48);
  near(block.copy().volume, 6);
});

test("profiles are extruded, turned and moved along paths", () => {
  const plate = kernel.profile().rectangle([-20, -10], [20, 10], 4).circle([0, 0], 5);
  const area = 800 - (4 - PI) * 16 - 25 * PI;
  near(plate.area, area);
  near(kernel.extrude(plate, 3).volume, 3 * area);
  near(kernel.extrude(plate, { from: -2, to: 2 }).volume, 4 * area);
  const square = kernel.profile().polygon([[0, 0], [10, 0], [10, 10], [0, 10]]);
  near(kernel.extrude(square, [1, 0, 3]).volume, 300);
  // A round wall at a slant is something that the kernel does not have.
  assert.throws(() => kernel.extrude(plate, [1, 0, 3]), refused("sweep"));
  const lean = Math.atan(0.1);
  near(kernel.extrude(square, { height: 10, draft: lean }).volume, (10 / 3) * (100 + 80 + 64));
  const ring = kernel.profile({ z: [0, 1, 0], x: [1, 0, 0] }).circle([8, 0], 2);
  near(kernel.revolve(ring, [0, 0, 1]).volume, 64 * PI * PI);
  near(kernel.revolve(ring, [0, 0, 1], PI / 2).volume, 16 * PI * PI);
  const path = kernel.path([0, 0, 0]).lineTo([0, 0, 20]).tangentArcTo([10, 0, 30]);
  near(path.length, 20 + 5 * PI);
  near(kernel.pipe(kernel.profile(path.startFrame).circle([0, 0], 2), path).volume, 4 * PI * path.length);
  const pipe = kernel.roundedPath([[0, 0, 0], [0, 0, 30], [30, 0, 30]], 10);
  near(pipe.length, 40 + 5 * PI);
  const slot = kernel.profile().slot([0, 0], [10, 0], 3).ellipse([0, 20], [4, 2]);
  near(slot.area, 60 + 9 * PI + 8 * PI);
  const drop = kernel.profile().moveTo(0, 0).lineTo(4, 0).arcThrough([2, 2], [0, 0]).close();
  near(drop.area, 2 * PI);
  assert.throws(() => kernel.profile().moveTo(0, 0).lineTo(1, 1).close().area, refused("profile"));
  // A drawing can go on after its first use.
  near(square.circle([5, 5], 1).area, 100 - PI);
});

test("a body answers questions about its parts", () => {
  const body = kernel.block(40, 30, 10).subtract(kernel.cylinder(5, 10, [20, 15, 0]));
  assert.deepEqual(body.counts, { faces: 7, edges: 14, vertices: 8 });
  const hole = [...body.faces].find((f) => body.face(f).kind === "cylinder");
  const face = body.face(hole);
  assert.deepEqual([face.radius, face.outward, face.loops], [5, false, 2]);
  near(body.faceArea(hole), 100 * PI);
  assert.deepEqual(body.faceNormal(hole, [24, 15, 5]).map((v) => Math.round(v) + 0), [-1, 0, 0]);
  const rims = body.faceEdges(hole).map(({ edge }) => body.edge(edge));
  assert.deepEqual(rims.map((e) => [e.kind, e.radius, e.vertices[0]]), [
    ["circle", 5, null],
    ["circle", 5, null],
  ]);
  near(body.edgeLength(rims[0].id), 10 * PI);
  near(body.edgePoint(rims[0].id, 0.25).point[0], 20);
  const top = body.findFace({ facing: [0, 0, 1] });
  assert.deepEqual(body.facePoint(top).normal, [0, 0, 1]);
  assert.equal(body.findFace({ point: [25, 15, 5] }), hole);
  assert.equal(body.edge(body.findEdge({ point: [0, 0, 4] })).kind, "line");
  assert.equal(body.vertices.length, 8);
  assert.equal(new Set(body.shells).size, 1);

  assert.deepEqual(body.firstHit([1, 1, -5], [0, 0, 1]), {
    t: 5,
    point: [1, 1, 0],
    face: body.findFace({ facing: [0, 0, -1] }),
    enters: true,
  });
  assert.equal(body.firstHit([20, 15, -5], [0, 0, 1]), null);
  const sides = body.locate([[1, 1, 1], [20, 15, 5], [25, 15, 5]]);
  assert.deepEqual(sides.map((s) => s.side), ["inside", "outside", "boundary"]);
  assert.equal(sides[2].face, hole);
  near(body.closest([[20, 15, 5]])[0].distance, 5);

  const tagged = body.tag(7, [hole]).subtract(kernel.block(9, 9, 9, [20, 15, 5]));
  const tags = [...tagged.faces].map((f) => tagged.face(f).tag);
  assert.ok(tags.includes(7) && tags.includes(0));
  assert.equal(body.tag(2n ** 60n).face(0).tag, 2n ** 60n);
  body.check();
  body.audit();
});

test("bodies are compared, cut and split", () => {
  const [a, b] = [kernel.block(2, 2, 2), kernel.block(2, 2, 2, [5, 0, 0])];
  assert.equal(a.distance(b).distance, 3);
  assert.equal(a.closerThan(b, 4), true);
  assert.equal(a.closerThan(b, 2), false);
  assert.equal(a.clash(b.translate([-4, 0, 0])), "overlap");
  const group = kernel.group([a, b, kernel.sphere(1, [0, 0, 9])]);
  assert.deepEqual(group.clashes(3.5).map((p) => [p.a, p.b, p.distance]), [[0, 1, 3]]);
  assert.equal(group.closest([0, 0, 7]).index, 2);
  assert.equal(group.nearest(kernel.sphere(1, [9, 1, 1])).index, 1);
  const tube = kernel.cylinder(5, 10).subtract(kernel.cylinder(3, 10));
  const cut = tube.section({ origin: [0, 0, 4], normal: [0, 0, 1] });
  near(cut.area, 16 * PI);
  assert.deepEqual(cut.curves.map((c) => [c.kind, c.radius, c.hole]), [
    ["circle", 5, false],
    ["circle", 3, true],
  ]);
  near(kernel.extrude(cut.profile(), 1).volume, 16 * PI);
  assert.equal(cut.lines().length % 6, 0);
  const { below, above } = tube.split({ origin: [0, 0, 4], normal: [0, 0, 1] });
  near(below.volume, 64 * PI);
  near(above.volume, 96 * PI);
});

const volumeOf = ({ positions: p, indices }) => {
  let six = 0;
  for (let i = 0; i < indices.length; i += 3) {
    const [a, b, c] = [0, 1, 2].map((k) => p.subarray(3 * indices[i + k], 3 * indices[i + k] + 3));
    six += a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]);
    six += a[2] * (b[0] * c[1] - b[1] * c[0]);
  }
  return six / 6;
};

test("meshes are closed and their arrays belong to the caller", () => {
  const ball = kernel.sphere(5);
  const mesh = ball.mesh({ chord: 0.001 });
  near(volumeOf(mesh), ball.volume, 1e-3);
  assert.equal(mesh.positions.length, 3 * mesh.faces.length);
  assert.equal(mesh.positions.length, mesh.normals.length);
  assert.equal(mesh.positions.buffer.byteLength, mesh.positions.byteLength);
  const seen = ball.viewMesh({ chord: 0.001 }, (view) => {
    assert.notEqual(view.positions.buffer.byteLength, view.positions.byteLength);
    return volumeOf(view);
  });
  assert.equal(seen, volumeOf(mesh));
  const block = kernel.block(1, 1, 1);
  assert.equal(block.lines().length, 12 * 6);
  // More points on one edge than fit on the desk.
  const fine = kernel.cylinder(100, 1).lines({ chord: 1, angle: 0.0005 });
  assert.ok(fine.length > 2 * 6 * 12000);
});

test("files come back", () => {
  const part = kernel.block(9, 9, 9).subtract(kernel.sphere(4));
  const step = part.toSTEP({ name: "Würfel", time: "2026-01-31T12:00:00", unit: "in" });
  const text = new TextDecoder().decode(step);
  assert.ok(text.startsWith("ISO-10303-21;") && text.includes("2026-01-31T12:00:00"));
  assert.ok(part.toSTEP().length > 0);
  for (const file of [step, step.buffer, text]) {
    const { parts, warnings } = kernel.read(file);
    assert.deepEqual([parts.length, parts[0].name, warnings], [1, "Würfel", []]);
    near(parts[0].body.volume, part.volume);
  }
  const both = kernel.toSTEP([part, kernel.sphere(1)], { name: "Set", names: ["Cube", "Ball"] });
  assert.deepEqual(kernel.read(both).parts.map((p) => p.name).sort(), ["Ball", "Cube"]);
  const [again] = kernel.read(part.toNative()).parts;
  assert.deepEqual(again.body.toNative(), part.toNative());
  const stl = part.toMeshFile("stl");
  assert.equal(stl.length, 84 + 50 * new DataView(stl.buffer).getUint32(80, true));
  for (const kind of ["stl-text", "obj", "ply", "glb"]) assert.ok(part.toMeshFile(kind).length);
  // Longer than the desk.
  const plate = kernel.block(100, 100, 5).subtract(
    ...Array.from({ length: 81 }, (_, i) => kernel.cylinder(3, 5, [10 + 10 * (i % 9), 10 + 10 * Math.floor(i / 9), 0])),
  );
  near(kernel.read(plate.toSTEP()).parts[0].body.volume, plate.volume);
});

test("mistakes are errors with a kind", () => {
  const block = kernel.block(1, 1, 1);
  assert.throws(() => kernel.sphere(-1), refused("argument", /radius/));
  assert.throws(() => kernel.sphere(NaN), refused("argument"));
  assert.throws(() => kernel.sphere(1, [1, 2]), refused("argument"));
  assert.throws(() => block.face(999), refused("not-found"));
  assert.throws(() => block.union(null), refused("argument"));
  assert.throws(() => block.toMeshFile("doc"), refused("argument", /stl/));
  assert.throws(() => block.tag(1.5), refused("argument"));
  assert.throws(() => block.toSTEP({ unit: "mile" }), refused("argument", /`unit` must be one of mm/));
  assert.throws(() => kernel.read("nothing"), refused("step"));
  assert.throws(() => block.mesh({ chord: -1 }), HeartwoodError);
  // After all of these the kernel still works.
  near(block.volume, 1);
});

test("objects are freed by hand, by `using`, and with a scope", () => {
  const before = kernel.liveObjects;
  const block = kernel.block(1, 1, 1);
  assert.equal(kernel.liveObjects, before + 1);
  block.free();
  block.free();
  assert.ok(block.freed);
  assert.throws(() => block.faces, refused("freed"));
  block[Symbol.dispose]?.();
  assert.equal(kernel.liveObjects, before);

  const kept = kernel.tidy((k) => {
    const profile = k.profile().circle([0, 0], 1);
    const rod = k.extrude(profile, 5);
    const inner = k.tidy(() => k.sphere(1).union(rod));
    return { part: inner, volume: rod.volume };
  });
  assert.equal(kernel.liveObjects, before + 1);
  near(kept.volume, 5 * PI);
  near(kept.part.volume, 5 * PI + (2 / 3) * PI);
  kept.part.free();
  assert.throws(() => kernel.tidy((k) => (k.block(1, 1, 1), k.sphere(-1))), refused("argument"));
  assert.throws(() => kernel.tidy(async () => {}), refused("argument"));
  assert.equal(kernel.liveObjects, before);

  const ball = kernel.sphere(3);
  ball.mesh();
  ball.toSTEP();
  ball.toMeshFile("glb");
  ball.free();
  assert.equal(kernel.liveObjects, before);
});

test("lost objects are freed by the garbage collector", { skip: !globalThis.gc }, async () => {
  const other = await start();
  (() => {
    for (let i = 0; i < 100; i++) other.block(1, 1, 1);
  })();
  for (let i = 0; i < 20 && other.liveObjects; i++) {
    globalThis.gc();
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.equal(other.liveObjects, 0);
});

test("kernels do not share objects", async () => {
  const other = await start();
  assert.throws(() => kernel.block(1, 1, 1).union(other.block(1, 1, 1)), refused("argument", /another/));
});

test("functions without a method are called by name", () => {
  const block = kernel.block(2, 3, 4);
  assert.deepEqual(kernel.call("hw_mass", block, out(types.Mass)), block.mass);
  near(kernel.make(Body, "hw_cone", null, 3, 1, 6).volume, 26 * PI);
  assert.equal(kernel.list(types.Vertex, "hw_vertices", block).length, 8);
});

test("a number in a structure is not taken for the address of a text", () => {
  const block = kernel.block(1, 1, 1);
  const write = (name) => kernel.call("hw_step_bytes", [block], 1, pack(types.StepOptions, { name, schema: "AP214", unit: "mm" }), out(types.Counts.fields.faces), null);
  for (const name of [64, 64n, true]) assert.throws(() => write(name), refused("argument", /a text or a list is needed/));
  assert.ok(write("Part"));
});

test("after a trap the kernel says why, and refuses further work", () => {
  const memory = new WebAssembly.Memory({ initial: 4 });
  new Uint8Array(memory.buffer).set(new TextEncoder().encode("a mistake\0"), 64);
  const broken = new Kernel({
    memory,
    hw_alloc: () => 1024,
    hw_last_error: () => 64,
    hw_block() {
      throw new WebAssembly.RuntimeError("unreachable");
    },
  });
  for (let i = 0; i < 2; i++) assert.throws(() => broken.block(1, 1, 1), refused("internal", /a mistake/));
});
