// The methods for what the C interface has besides solids, booleans and files.

import assert from "node:assert/strict";
import { test } from "node:test";
import { start } from "./module.mjs";

const kernel = await start();
const { PI } = Math;
const near = (a, b, by = 1e-9) =>
  assert.ok(Math.abs(a - b) <= by * Math.max(1, Math.abs(b)), `${a} is not ${b}`);
const refused = (message, kind = "argument") => ({ name: "HeartwoodError", kind, message });

test("a tube is a cylinder without another one", () => {
  const tube = kernel.tube(5, 3, 10, [1, 2, 3]);
  near(tube.volume, 160 * PI);
  assert.deepEqual(tube.bounds.min, [-4, -3, 3]);
  assert.throws(() => kernel.tube(3, 5, 10), refused(/radius/));
});

test("holes have a depth, a counterbore or a countersink", () => {
  const plate = kernel.block(60, 40, 10);
  const lost = (body) => plate.volume - body.volume;
  near(lost(plate.hole([10, 10], { diameter: 6 })), 90 * PI);
  near(lost(plate.hole([10, 10, 10], { radius: 3, depth: 4 })), 36 * PI);
  // In a list, through all, and in one call.
  const screws = [[10, 10], [50, 10], [10, 30], [50, 30]];
  const bored = plate.hole(screws, { diameter: 5.5, counterbore: [10, 5.4] });
  near(lost(bored), 4 * PI * (25 * 5.4 + 2.75 ** 2 * 4.6));
  assert.equal(bored.faces.length, 6 + 4 * 3);
  // A quarter turn, and a cone whose half angle has the tangent 1/2.
  const cone = (r, height, slope) => (PI * height * (r * r + r * (r - height * slope) + (r - height * slope) ** 2)) / 3;
  const sunk = plate.hole([30, 20], { diameter: 4, countersink: 8 });
  near(lost(sunk), cone(4, 2, 1) + 4 * PI * 8);
  const steep = plate.hole([30, 20], { diameter: 4, countersink: [8, 2 * Math.atan(0.5)] });
  near(lost(steep), cone(4, 4, 0.5) + 4 * PI * 6);
  // From the side, against the z axis of a frame.
  const side = plate.hole({ origin: [0, 20, 5], z: [-1, 0, 0] }, { diameter: 4, depth: 12 });
  near(lost(side), 48 * PI);
  assert.equal(side.findFaces({ axis: [1, 0, 0] }).length, 1);
  near(plate.hole(new Float64Array([30, 20, 10]), { diameter: 2 }).volume, 24000 - 10 * PI);

  assert.throws(() => plate.hole([1, 1], {}), refused(/radius or a diameter/));
  assert.throws(() => plate.hole([1, 1], { radius: 1, diameter: 2 }), refused(/a radius and a diameter/));
  assert.throws(() => plate.hole([1, 1], { radius: 1, depth: 0 }), refused(/depth/));
  assert.throws(() => plate.hole([1, 1], { radius: 1, depht: 1 }), refused(/no "depht"/));
  assert.throws(() => plate.hole(null, { radius: 1 }), refused(/place/));
});

test("a cut that did nothing says so", () => {
  const block = kernel.block(10, 10, 10);
  const [ball, miss] = [kernel.sphere(1), kernel.sphere(1, [50, 0, 0])];
  assert.deepEqual(block.subtract(ball).notes, []);
  assert.deepEqual(block.notes, []);
  const some = block.subtract(ball, miss);
  assert.equal(some.notes.length, 1);
  assert.match(some.notes[0], /tool 1 of 2.* cut nothing/);
  assert.match(block.subtract(miss).notes[0], /changed nothing/);
  assert.match(block.intersect(miss).notes[0], /left nothing/);
  assert.match(ball.subtract(kernel.block(9, 9, 9, [-4, -4, -4])).notes[0], /left nothing/);
  assert.match(block.hole([99, 99], { radius: 1 }).notes[0], /hole/);
  // The texts are freed.
  const before = kernel.liveObjects;
  block.subtract(miss).free();
  assert.equal(kernel.liveObjects, before);
});

test("an intersection takes many bodies", () => {
  const cubes = [0, 1, 2].map((x) => kernel.block(5, 5, 5, [x, 0, 0]));
  near(cubes[0].intersect(cubes[1], cubes[2]).volume, 75);
  near(cubes[0].intersect(cubes).volume, 75);
});

test("faces and edges are found by what they are like", () => {
  const plate = kernel.block(30, 10, 5).hole([[5, 5], [25, 5]], { diameter: 4 });
  const part = plate.union(kernel.cylinder(3, 9, [15, 5, 0]));
  const kinds = (list) => [...list].map((f) => part.face(f).kind);
  assert.equal(part.findFaces().length, part.faces.length);
  assert.deepEqual(kinds(part.findFaces({ kind: "cylinder", outward: false })), ["cylinder", "cylinder"]);
  assert.equal(part.findFaces({ diameter: 4 }).length, 2);
  assert.equal(part.findFaces({ radius: 3, outward: true }).length, 1);
  assert.equal(part.findFaces({ normal: [0, 0, 2] }).length, 2);
  assert.equal(part.findFaces({ axis: [0, 0, -1] }).length, 3);
  assert.deepEqual(part.findFaces({ touching: [15, 5, 9] }), part.findFaces({ normal: [0, 0, 1], touching: [15, 5, 9] }));
  const tagged = part.tag(2n ** 60n, part.findFaces({ radius: 2 }));
  assert.equal(tagged.findFaces({ tag: 2n ** 60n }).length, 2);
  assert.equal(tagged.findFaces({ tag: 0 }).length, part.faces.length - 2);

  const top = part.findFace({ point: [1, 1, 5] });
  assert.equal(part.findEdges({ parallel: [0, 0, 1] }).length, 4);
  assert.equal(part.findEdges({ of: top }).length, 7);
  assert.deepEqual(part.findEdges({ of: top }), part.findEdges({ of: [top] }));
  assert.equal(part.findEdges({ of: [] }).length, 0);
  assert.equal(part.findEdges({ kind: "circle", radius: 2, axis: [0, 0, 1] }).length, 4);
  const [foot, ...more] = part.findEdges({ bend: "concave" });
  assert.deepEqual([more.length, part.edge(foot).radius], [0, 3]);
  const pin = part.findFaces({ radius: 3 })[0];
  assert.deepEqual([...part.findEdges({ between: [top, pin] })], [foot]);
  assert.equal(part.findEdges({ touching: [0, 0, 2] }).length, 1);
  assert.equal(part.findEdges({ bend: "smooth" }).length, 0);

  assert.throws(() => part.findFaces({ kind: "plan" }), refused(/`kind` must be one of plane/));
  assert.throws(() => part.findFaces({ color: 1 }), refused(/no "color"/));
  assert.throws(() => part.findFaces({ normal: [0, 0, 0] }), refused(/no length/));
  assert.throws(() => part.findFaces({ radius: 0 }), refused(/radius/));
  assert.throws(() => part.findEdges({ of: 1, between: [1] }), refused(/not both/));
  assert.throws(() => part.findEdges({ of: 1.5 }), refused(/whole number/));
});

test("a body tells what is new since an earlier version", () => {
  const plate = kernel.block(40, 10, 5);
  const once = plate.hole([10, 5], { diameter: 4 });
  const twice = once.hole([30, 5], { diameter: 4 });
  assert.deepEqual([...once.facesSince(plate)], [...once.findFaces({ kind: "cylinder" })]);
  assert.equal(twice.facesSince(plate).length, 2);
  assert.equal(twice.facesSince(once).length, 1);
  assert.equal(once.facesSince(once).length, 0);
  assert.equal(once.translate([1, 1, 1]).facesSince(once).length, 7);
  assert.throws(() => once.facesSince(null), refused(/earlier version/));
});

test("corners of a drawing are round where it says so", () => {
  const round = (r) => (4 - PI) * r * r;
  const square = [[0, 0], [10, 0], [10, 10], [0, 10]];
  near(kernel.profile().polygon(square, 2).area, 100 - round(2));
  near(kernel.profile().polygon([[0, 0], [10, 0, 2], [10, 10], [0, 10]]).area, 100 - round(2) / 4);
  near(kernel.profile().polygon([[0, 0, 0], [10, 0], [10, 10], [0, 10]], 1).area, 100 - (3 * round(1)) / 4);
  const hook = kernel.profile().moveTo(0, 0).lineTo(10, 0, { radius: 2 }).lineTo(10, 10).lineTo(0, 10).close();
  near(hook.area, 100 - round(2) / 4);
  assert.throws(() => kernel.profile().lineTo(1, 2, 3), refused(/object/));
});

test("an arc can have a radius in place of a centre", () => {
  const arc = (by) => kernel.profile().moveTo(5, 0).arcTo([0, 5], by).lineTo(0, 0).close().area;
  near(arc({ radius: 5 }), (25 * PI) / 4);
  near(arc({ radius: 5 }), kernel.profile().moveTo(5, 0).arcTo([0, 0], [0, 5]).lineTo(0, 0).close().area);
  // The other arc that goes against the clock is around (5, 5).
  near(arc({ radius: 5, large: true }), 25 + (75 * PI) / 4);
  near(arc({ radius: 5, clockwise: true }), 25 - (25 * PI) / 4);
  assert.throws(() => kernel.profile().moveTo(5, 0).arcTo([0, 5]), refused(/radius/));
});

test("regular polygons are as wide as they say", () => {
  const hexagon = (by) => kernel.profile().regularPolygon([3, 4], 6, by);
  near(hexagon({ acrossFlats: 18 }).area, 162 * Math.sqrt(3));
  near(hexagon({ acrossCorners: 20 }).area, 150 * Math.sqrt(3));
  const { min, max } = kernel.extrude(hexagon({ acrossCorners: 20 }), 1).bounds;
  near(max[0] - min[0], 20);
  const turned = kernel.extrude(hexagon({ acrossCorners: 20, tilt: PI / 2 }), 1).bounds;
  near(turned.max[1] - turned.min[1], 20);
  assert.ok(hexagon({ acrossFlats: 18, radius: 2 }).area < 162 * Math.sqrt(3) - 0.5);
  assert.throws(() => hexagon({}), refused(/one of them/));
  assert.throws(() => hexagon({ acrossFlats: 1, acrossCorners: 2 }), refused(/one of them/));
});

test("points share a circle", () => {
  const points = kernel.roundPoints(4, 10, { center: [1, 2], start: PI / 2 });
  [[1, 12], [-9, 2], [1, -8], [11, 2]].forEach((p, i) => p.forEach((v, k) => near(points[i][k], v)));
  assert.deepEqual(kernel.roundPoints(1, 5, { center: [0, 0, 7] }), [[5, 0, 7]]);
  assert.deepEqual(kernel.roundPoints(0, 5), []);
  const flange = kernel.cylinder(100, 20).hole(kernel.roundPoints(8, 80), { diameter: 18 });
  near(flange.volume, 20 * PI * (10000 - 8 * 81));
  assert.throws(() => kernel.roundPoints(1.5, 5), refused(/whole number/));
});

/** The size and the pixels of an image in the format PNG with eight bits and four colours. */
async function pixels(png) {
  const view = new DataView(png.buffer, png.byteOffset);
  assert.equal(view.getUint32(0), 0x89504e47);
  const [width, height] = [view.getUint32(16), view.getUint32(20)];
  const parts = [];
  for (let at = 8; at < png.length; at += 12 + view.getUint32(at)) {
    const name = String.fromCharCode(...png.subarray(at + 4, at + 8));
    if (name === "IDAT") parts.push(png.subarray(at + 8, at + 8 + view.getUint32(at)));
  }
  const stream = new Blob(parts).stream().pipeThrough(new DecompressionStream("deflate"));
  return { width, height, bytes: new Uint8Array(await new Response(stream).arrayBuffer()) };
}

test("images are PNG files of the size that was asked for", async () => {
  const wheel = [kernel.torus(20, 3), kernel.cylinder(4, 10, [0, 0, -5])];
  const { width, height, bytes } = await pixels(kernel.image(wheel, { width: 32, height: 24 }));
  assert.deepEqual([width, height], [32, 24]);
  assert.ok(bytes.some((b) => b > 0));
  assert.equal((await pixels(wheel[0].image())).width, 640);
  const seen = (options) => wheel[1].image({ width: 40, height: 40, ...options });
  assert.notDeepEqual(seen({ eye: [0, 0, 1] }), seen({ eye: [1, 0, 0] }));
  assert.notDeepEqual(seen({ eye: [1, 0, 0] }), seen({ eye: [1, 0, 0], up: [0, 1, 0] }));
  assert.throws(() => seen({ width: 0 }), refused(/width/));
  assert.throws(() => seen({ eye: [0, 0, 0] }), refused(/no length/));
});

test("drawings have visible and hidden lines", () => {
  const plate = kernel.block(40, 30, 10).hole([20, 15], { diameter: 8, depth: 5 });
  const front = plate.draw({ view: "front" });
  const hidden = front.lines.filter((line) => !line.visible);
  assert.ok(hidden.length >= 3);
  assert.ok(hidden.every((line) => line.shape === "line"));
  assert.ok(plate.draw({ view: "front", hidden: false }).lines.every((line) => line.visible));
  const top = plate.draw({ view: [0, 0, -1], up: [0, 1, 0] });
  const [circle] = top.lines.filter((line) => line.shape === "circle");
  assert.deepEqual([circle.radius, circle.center, circle.kind, circle.on, circle.body], [4, [20, 15], "sharp", "edge", 0]);
  near(Math.abs(circle.turn), 2 * PI);
  assert.equal(plate.edge(circle.id).radius, 4);
  const points = top.points(top.lines.indexOf(circle));
  assert.ok(points.length > 8 && points.every(([x, y]) => Math.abs(Math.hypot(x - 20, y - 15) - 4) < 1e-9));
  assert.match(top.toSVG(), /^<svg [^]*<\/svg>\s*$/);
  assert.match(top.toDXF(), /EOF\s*$/);
  // A ball has an outline, which is no edge.
  const both = kernel.draw([plate, kernel.sphere(3, [90, 0, 0])], { view: "top" });
  const outline = both.lines.find((line) => line.kind === "outline");
  assert.deepEqual([outline.body, outline.on, outline.radius], [1, "face", 3]);
  assert.throws(() => plate.draw({ view: "side" }), refused(/no view "side"/));
  assert.throws(() => plate.draw({ hidden: 0 }), refused(/`hidden`/));
});

test("copies of one solid are named, also after a file", () => {
  const apply = (m, p) => [0, 4, 8].map((i) => m[i] * p[0] + m[i + 1] * p[1] + m[i + 2] * p[2] + m[i + 3]);
  const same = (a, b) => a.forEach((v, i) => near(v, b[i], 1e-9));
  const bolt = kernel.cylinder(2, 9).union(kernel.block(3, 4, 5));
  const plate = kernel.block(50, 50, 5);
  const moves = [
    (b) => b.translate([100, 0, 0]),
    (b) => b.rotate({ origin: [5, 5, 5], direction: [1, 2, 3] }, 1),
    (b) => b.mirror([1, 1, 0]),
    (b) => b.place({ origin: [1e6, 0, 0], z: [1, 1, 1] }),
  ];
  // The first copy is not where the solid was made.
  const all = [plate, ...moves.map((move) => move(bolt)), bolt];
  const check = (bodies, copies) =>
    copies.forEach(({ first, at }, i) => {
      same(apply(at, bodies[first].mass.centroid), bodies[i].mass.centroid);
      const { positions } = bodies[first].mesh();
      const there = bodies[i].locate([apply(at, positions.subarray(0, 3))], 1e-2);
      assert.equal(there[0].side, "boundary");
    });
  const copies = kernel.copies(all);
  assert.deepEqual(copies.map((c) => c.first), [0, 1, 1, 1, 1, 1]);
  check(all, copies);
  assert.deepEqual(kernel.copies([bolt, bolt.scale(2)]).map((c) => c.first), [0, 1]);
  assert.deepEqual(kernel.copies(), []);

  const some = all.slice(0, 3);
  const { parts } = kernel.read(kernel.toSTEP(some, { names: ["Plate", "Bolt", "Bolt"] }));
  assert.equal(new Set(parts.map((p) => p.first)).size, 2);
  check(parts.map((p) => p.body), parts);
  assert.throws(() => kernel.read(kernel.toSTEP(some, { names: ["a", "b", "c"] }), { maxBodies: 2 }), {
    kind: "too-large",
    message: /3 bodies/,
  });
});

test("a mistake in an argument is named", () => {
  const block = kernel.block(1, 1, 1);
  const wrong = [
    [() => kernel.block(null, 1, 1), /length in x must be a number, not null/],
    [() => kernel.block(1, true, 1), /length in y must be a number, not true/],
    [() => kernel.cone(1, 2, undefined), /height must be a number, not undefined/],
    [() => kernel.torus(5n, 1), /major radius must be a number, not the bigint 5n/],
    [() => kernel.sphere("3"), /not the text "3"\. Number\(\.\.\.\)/],
    [() => kernel.sphere(1, 5), /place must be an object, not 5/],
    [() => kernel.sphere(1, ["1", 2, 3]), /each number of the origin/],
    [() => kernel.sphere(1, { orign: [0, 0, 0] }), /no "orign"/],
    [() => kernel.prism([[0, 0], [1, "1"], [0, 1]], 1), /each number of each of the corners/],
    [() => kernel.extrude(block, 1), /must be a Profile, not an object \(Body\)/],
    [() => kernel.extrude(kernel.profile().circle([0, 0], 1), {}), /upper height/],
    [() => kernel.extrude(kernel.profile().circle([0, 0], 1), { height: 1, to: 2 }), /no "to"/],
    [() => kernel.profile().circle([0, 0], "1"), /radius/],
    [() => kernel.profile().moveTo(1), /each number of a drawing/],
    [() => kernel.profile().arcTo([0, 0], [1, 1], 1), /`clockwise` must be true or false/],
    [() => block.rotate(null, 1), /the axis must be/],
    [() => block.rotate([0, 0, 1], "1"), /angle/],
    [() => block.scale("2"), /factor/],
    [() => block.mirror({ direction: [1, 0, 0] }), /no "direction"/],
    [() => block.edgePoint(0, "0.5"), /fraction/],
    [() => block.edge(-1), /number of an edge/],
    [() => block.check("1e-6"), /tolerance/],
    [() => block.locate([[0, 0, 0]], null), /tolerance/],
    [() => block.locate(5), /points must be a list/],
    [() => block.distance([block]), /other body must be a Body, not a list of 1/],
    [() => kernel.group(block).clashes("1"), /clearance/],
    [() => block.mesh({ chord: "0.1" }), /chord/],
    [() => block.mesh({ cord: 1 }), /can have chord, angle, but no "cord"/],
    [() => block.toSTEP({ name: 5 }), /name must be a text/],
    [() => block.toSTEP({ time: new Date(NaN) }), /no valid date/],
    [() => block.toSTEP({ names: "Part" }), /`names` must be a list of 1/],
    [() => kernel.toNative([block], ["a", "b"]), /`names` must be a list of 1/],
    [() => block.tag(1, 3), /in a list/],
    [() => kernel.read(5), /its bytes, not 5/],
  ];
  for (const [mistake, message] of wrong) assert.throws(mistake, refused(message), String(mistake));
  near(block.volume, 1);
});
