// Makes the part away from the page, so that the page never waits for it.

import { compile, load } from "../../js/src/index.js";
import { serve } from "../../js/src/worker.js";
import { drill, plate, WALL } from "./part.js";

/** Where the module may be: in the package, or just built by Rust. */
const PLACES = [
  "../../js/dist/heartwood.wasm",
  "../../target/wasm32-unknown-unknown/web/heartwood_capi.wasm",
];

async function start() {
  for (const place of PLACES) {
    const answer = await fetch(new URL(place, import.meta.url));
    if (answer.ok) return load(await compile(answer));
  }
  throw new Error("there is no WebAssembly module");
}

/** How fine the triangles are: the largest distance and the largest turn. */
const FINE = { chord: 0.03, angle: 0.35 };
/** The plate for some number of holes, and the part that is on the screen. */
let base = null;
let part = null;

function timed(work) {
  const start = performance.now();
  const result = work();
  return [result, performance.now() - start];
}

const functions = {
  /** Resolves when the kernel has started. */
  ready: () => true,

  /** Cuts the large hole and gives what the page draws and says. */
  cut(kernel, { count, ...hole }) {
    if (base?.count !== count) {
      base?.body.free();
      const body = plate(kernel, count);
      base = { count, body: kernel.keep(body), faces: new Set(body.faces) };
    }
    const tool = drill(kernel, hole);
    const [next, cutting] = timed(() => base.body.subtract(tool));
    const [mesh, meshing] = timed(() => next.mesh(FINE));
    const lines = next.lines(FINE);
    // Faces that the cut did not touch kept their numbers, so only new ones can be walls.
    const walls = [...next.faces].filter((id) => !base.faces.has(id) && next.face(id).tag === WALL);
    part?.free();
    part = kernel.keep(next);
    const { faces, edges } = part.counts;
    return { mesh, lines, walls, cutting, meshing, faces, edges, volume: part.volume };
  },

  /** The face that a ray meets first, with what there is to say about it. */
  pick(kernel, origin, direction) {
    const hit = part?.firstHit(origin, direction);
    if (!hit) return null;
    const { id, kind, radius, minorRadius } = part.face(hit.face);
    return { id, kind, radius, minorRadius, area: part.faceArea(id) };
  },

  file: (kernel, kind) =>
    kind === "step" ? part.toSTEP({ name: "Strainer" }) : part.toMeshFile(kind, { chord: 0.01 }),
};

serve(start(), functions);
