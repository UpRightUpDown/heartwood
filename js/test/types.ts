// Compiled by `types.test.mjs`, never run. Each `@ts-expect-error` has to be an error.
import { type Body, HeartwoodError, load, out, types } from "../src/index.js";
import { loadThreads } from "../src/threads.js";
import { connect, serve } from "../src/worker.js";

const kernel = await load(new URL("https://example.com/heartwood.wasm"));
const part: Body = kernel.tidy((k) => k.block(1, 2, 3).subtract(k.sphere(1, [0, 0, 0])));
const { positions, indices } = part.mesh({ chord: 0.1 });
new Blob([positions, indices, part.toSTEP({ unit: "in" })]);
const hit = part.firstHit([0, 0, 0], new Float64Array(3));
// @ts-expect-error a ray may miss
hit.face;
// @ts-expect-error a point has three numbers
kernel.sphere(1, [0, 0]);
// @ts-expect-error not a unit
part.toSTEP({ unit: "mile" });
kernel.extrude(kernel.profile().circle([0, 0], 1), { from: -1, to: 1 });
kernel.call("hw_mass", part, out(types.Mass!));
try {
  part.check();
} catch (error) {
  if (error instanceof HeartwoodError && error.kind === "invalid") console.log(error.message);
}

const functions = { volume: (k: typeof kernel, size: number) => k.block(size, 1, 1).volume };
serve(kernel, functions);
declare const worker: Worker;
const remote = connect<typeof functions>(worker);
const volume: number = await remote.volume(3);
const newest: number | undefined = await remote.latest.volume(volume);
// @ts-expect-error the size is a number
remote.volume(String(newest));
(await loadThreads(2)).close();

const drilled = part.hole([[1, 1], { origin: [0, 0, 3], z: [0, 0, 1] }], { diameter: 1, counterbore: [2, 1] });
// @ts-expect-error a hole needs a size
part.hole([1, 1], { depth: 3 });
console.log(drilled.notes.length, drilled.findFaces({ kind: "cylinder", outward: false }).length);
drilled.findEdges({ bend: "convex", of: drilled.facesSince(part) });
// @ts-expect-error not a bend
drilled.findEdges({ bend: "round" });
kernel.profile().regularPolygon([0, 0], 6, { acrossFlats: 18 }).lineTo(1, 2, { radius: 1 }).arcTo([1, 2], { radius: 5 });
// @ts-expect-error a polygon needs a size
kernel.profile().regularPolygon([0, 0], 6, { tilt: 1 });
const [bolt] = kernel.roundPoints(8, 80);
const flat: [number, number] = bolt!;
const deep: [number, number, number] = kernel.roundPoints(8, 80, { center: [...flat, 1] })[0]!;
for (const line of kernel.draw([part, [drilled]], { view: "top" }).lines) if (line.on === "edge") part.edge(line.id);
for (const { first, at, name } of kernel.read("", { maxBodies: 9 }).parts) console.log(first, at[deep[0]], name);
const quick = connect<typeof functions>(() => worker, { timeLimit: 1000 });
await quick.volume(3);
const later = { async size(k: typeof kernel) { return k.block(1, 1, 1).volume; } };
serve(load(undefined, { memory: 2 ** 28 }), later);
const waited: number = await connect<typeof later>(worker).size();
const kept: { a: Body } = await kernel.tidyAsync(async (k) => ({ a: k.sphere(waited) }));
kernel.keep(kept);
