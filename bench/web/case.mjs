// Runs one case with one kernel in a process of its own and prints a line of JSON:
// `node case.mjs KERNEL CASE`. `run.mjs` calls this.

import { readFileSync } from "node:fs";

const [name, wanted] = process.argv.slice(2);
/** What a step needs from a kernel. */
const NEEDS = { cut_all: "cutAll", union_all: "unionAll", chain: "cut" };
/** Milliseconds for the repeats after the first call. */
const BUDGET = Number(process.env.BENCH_SECONDS || 1) * 1e3;

// Every module goes through one of these calls, so this finds its memory.
const memories = new Set();
const watch = (instance, imports) => {
  for (const group of [instance.exports, ...Object.values(imports ?? {})])
    for (const v of Object.values(group)) if (v instanceof WebAssembly.Memory) memories.add(v);
};
const { instantiate, Instance } = WebAssembly;
WebAssembly.instantiate = async (source, imports, ...rest) => {
  const made = await instantiate(source, imports, ...rest);
  watch(made.instance ?? made, imports);
  return made;
};
WebAssembly.Instance = new Proxy(Instance, {
  construct(target, [module, imports]) {
    const made = new target(module, imports);
    watch(made, imports);
    return made;
  },
});
const linear = () => [...memories].reduce((sum, m) => sum + m.buffer.byteLength, 0);
const status = (key) => {
  const line = readFileSync("/proc/self/status", "utf8").match(new RegExp(`^${key}:\\s+(\\d+)`, "m"));
  return line ? Number(line[1]) * 1024 : null;
};
const now = () => performance.now();

const { groups, cases } = JSON.parse(readFileSync(new URL("../baselines/cases.json", import.meta.url)));
/** What `cases.json` leaves out: the free-form parts of C27, written again. */
const more = ["wavy-5", "wavy-6"].map((part) => ({
  ...cases.find((c) => c.name === `C27/read/${part}`),
  name: `C27/write/${part}`,
  before: [["load", `steps/${part}.step`]],
  timed: [["save", 0]],
}));
const c = [...cases, ...more].find((c) => c.name === wanted);
// Every kernel reads the same file, and not the one that it wrote itself. `run.mjs` makes it.
if (wanted === "C17/import") [c.make, c.before, c.timed] = [[], [], [["load", "../../target/web/plate32.step"]]];
const file = (path) => new Uint8Array(readFileSync(new URL(`../baselines/${path}`, import.meta.url)));
const files = new Map([...c.before, ...c.timed].filter(([name, path]) => name === "load" && path).map(([, path]) => [path, file(path)]));
const solids = c.make.flatMap((g) => groups[g]);

function volumeOf({ positions: p, indices }) {
  let six = 0;
  for (let i = 0; i < indices.length; i += 3) {
    const [a, b, c] = [3 * indices[i], 3 * indices[i + 1], 3 * indices[i + 2]];
    six +=
      p[a] * (p[b + 1] * p[c + 2] - p[b + 2] * p[c + 1]) +
      p[a + 1] * (p[b + 2] * p[c] - p[b] * p[c + 2]) +
      p[a + 2] * (p[b] * p[c + 1] - p[b + 1] * p[c]);
  }
  return six / 6;
}

function step(k, on, [name, ...args]) {
  const range = ([from, to]) => on.slice(from, to);
  switch (name) {
    case "cut": case "union": case "common":
      return { solid: k[name](on[args[0]], on[args[1]]) };
    case "cut_all": return { solid: k.cutAll(on[args[0]], range(args[1])) };
    case "union_all": return { solid: k.unionAll(range(args[0])) };
    case "chain": {
      const between = [];
      let now = on[args[0]];
      for (const [op, tool] of args[1]) between.push((now = k[op](now, on[tool])));
      return { solid: between.pop(), between };
    }
    case "volume": return { volume: k.volume(on[args[0]]) };
    case "mesh": return { mesh: k.mesh(on[args[0]], args[1], args[2]) };
    case "save": return { file: k.save(on[args[0]]) };
    case "load": return { solid: k.load(args[0] ? files.get(args[0]) : on.file) };
    case "section": return { cut: k.section(on[args[0]], args[1], args[2]) };
  }
  throw new Error(`no step ${name}`);
}

function once(k) {
  const on = solids.map((s) => k.make(s));
  const extra = [];
  const run = (steps) => {
    let last;
    for (const s of steps) {
      last = step(k, on, s);
      if (last.solid !== undefined) on.push(last.solid);
      if (last.file !== undefined) on.file = last.file;
      extra.push(...(last.between ?? []));
    }
    return last;
  };
  run(c.before);
  const start = now();
  const out = run(c.timed);
  const ms = now() - start;
  const free = () => {
    if (out.cut !== undefined) k.free(out.cut);
    for (const s of [...on, ...extra]) k.free(s);
    k.reset?.();
  };
  return { ms, out, free };
}

let row = { kernel: name, case: wanted };
try {
  const { KERNELS } = await import("./kernels.mjs");
  let start = now();
  const k = await KERNELS[name].start();
  row.start_ms = now() - start;
  row.memory_start = linear();
  const lacks = [
    ...solids.map((s) => s.kind).filter((kind) => !k.kinds.includes(kind)),
    ...[...c.before, ...c.timed].map(([name]) => NEEDS[name] ?? name).filter((name) => !k[name]),
  ];
  if (lacks.length) throw new Error(`cannot: ${lacks[0]}`);

  const first = once(k);
  row.first_ms = first.ms;
  row.memory_first = linear();
  const { out } = first;
  if (out.mesh) row.triangles = out.mesh.indices.length / 3;
  if (out.file) row.bytes = out.file.length;
  // A kernel that gives curves only has no area to compare.
  if (out.cut !== undefined) row.volume = k.areaOf ? k.areaOf(out.cut) : null;
  else row.volume = out.volume ?? (out.mesh ? volumeOf(out.mesh) : out.solid === undefined ? null : k.volume(out.solid));
  if (row.volume !== null && c.volume) row.off = Math.abs(row.volume / c.volume - 1);
  first.free();

  const times = [];
  start = now();
  while (times.length < 5 || (now() - start < BUDGET && times.length < 500)) {
    // A slow case has shown enough after two more runs.
    if (times.length >= 2 && now() - start > 20 * BUDGET) break;
    const { ms, free } = once(k);
    free();
    times.push(ms);
  }
  times.sort((a, b) => a - b);
  row = { ...row, n: times.length, least_ms: times[0], median_ms: times[times.length >> 1] };
  row.memory_end = linear();
  row.resident_peak = status("VmHWM");
} catch (error) {
  row.error = String(error?.message ?? error).split("\n")[0].slice(0, 200);
}
console.log(JSON.stringify(row));
process.exit(0);
