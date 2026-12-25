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
