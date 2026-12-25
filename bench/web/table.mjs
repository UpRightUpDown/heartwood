// Writes `results/table.md` from `results/results.json`.

import { readFileSync, writeFileSync } from "node:fs";

const here = (path) => new URL(path, import.meta.url);
const { machine, sizes, rows } = JSON.parse(readFileSync(here("results/results.json")));

const TITLES = {
  heartwood: "Heartwood",
  "occt-wasm": "OCCT 8, occt-wasm",
  "opencascade.js": "OCCT 7, opencascade.js",
  libcascade: "OCCT 8, libcascade",
  margo: "Margo",
  brepkit: "brepkit",
  formcad: "solidcore, formcad",
  golf: "Golf",
  springrep: "springrep",
  truck: "truck",
  manifold: "Manifold*",
  jscad: "JSCAD*",
};
const kernels = Object.keys(TITLES).filter((k) => rows.some((r) => r.kernel === k));
const cases = [...new Set(rows.map((r) => r.case))];
const find = (k, c) => rows.find((r) => r.kernel === k && r.case === c);
const all = JSON.parse(readFileSync(here("../baselines/cases.json"))).cases;
const tolerances = Object.fromEntries(all.map((c) => [c.name, c.tol]));
/** Kernels of triangles are off by the flat pieces of their circles. */
const LOOSE = { manifold: 2e-3, jscad: 2e-3 };

const number = (v) => (v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v >= 1 ? v.toFixed(2) : v.toFixed(3));
const cell = (r, key) => {
  if (!r) return "";
  if (r.error?.startsWith("cannot")) return "–";
  if (r.error) return r.error === "over 60 s" ? "> 60 s" : "failed";
  if (r[key] === undefined) return "";
  const wrong = r.off > Math.max(LOOSE[r.kernel] ?? 0, tolerances[r.case], 1e-6);
  return number(r[key]) + (wrong ? " ✗" : "");
};
const table = (head, lines) =>
  [head, head.map((_, i) => (i ? "---:" : "---")), ...lines].map((l) => `| ${l.join(" | ")} |`).join("\n");
const times = (key, some = kernels) =>
  table(["Case", ...some.map((k) => TITLES[k])], cases.map((c) => [c, ...some.map((k) => cell(find(k, c), key))]));

/** How many times longer than Heartwood a kernel takes, over the cases that both do. */
function ratio(kernel, key) {
  const all = cases
    .map((c) => [find(kernel, c), find("heartwood", c)])
    .filter(([a, b]) => a?.[key] && b?.[key])
    .map(([a, b]) => a[key] / b[key]);
  if (!all.length) return ["", "", ""];
  const mean = Math.exp(all.reduce((s, v) => s + Math.log(v), 0) / all.length);
  return [all.length, number(mean), number(Math.min(...all))];
}
const median = (kernel, key) => {
  const all = rows.filter((r) => r.kernel === kernel && r[key] !== undefined).map((r) => r[key]);
  return all.sort((a, b) => a - b)[all.length >> 1];
};
const mb = (bytes) => (bytes / 1e6).toFixed(2);
const packages = kernels.filter((k) => sizes[k]);
const peak = (k, c) => {
  const r = find(k, c);
  return r?.memory_end ? mb(r.memory_end) : r?.error?.startsWith("cannot") ? "–" : "";
};

writeFileSync(
  here("results/table.md"),
  `# Kernels in WebAssembly

Made by \`table.mjs\` from \`results.json\`. Node ${machine.node} with V8 ${machine.v8}, on ${machine.cpu}. Times are milliseconds, and each is the median of the calls after the first one.

The computer was a virtual one that shares its processor, and its speed changed during the hours of the run. Heartwood ran at the start and at the end, and its rows are the slower ones of the two, which differ by up to a factor of two. So a ratio below 2 or 3 says little.

An empty cell was not measured. "–" stands for something that the kernel or its package cannot do, "failed" for an error or a crash, and ✗ for a wrong volume. The kernels with a star work on triangles, with 128 segments to a circle, so they do a smaller job.

## After warm-up

${times("median_ms")}

## How many times longer than Heartwood

${table(
  ["Kernel", "Cases that both do", "After warm-up, mean", "Least", "First call, mean", "Least"],
  kernels.slice(1).map((k) => {
    const [n, mean, least] = ratio(k, "median_ms");
    const [, firstMean, firstLeast] = ratio(k, "first_ms");
    return [TITLES[k], n, mean, least, firstMean, firstLeast];
  }),
)}

The means are geometric.

## The first call

${times("first_ms", packages)}

## Triangles

How many triangles each mesh has. All kernels got the same options, and one that needs fewer triangles to keep them leaves less for a page to draw. Read the times of C15 together with this.

${table(
  ["Case", ...kernels.map((k) => TITLES[k])],
  cases.filter((c) => c.startsWith("C15")).map((c) => [c, ...kernels.map((k) => find(k, c)?.triangles ?? "")]),
)}

## Where Heartwood is slower or less than twice as fast

${table(
  ["Case", "Kernel", "Its time", "Heartwood", "Times Heartwood"],
  cases.flatMap((c) =>
    kernels.slice(1).flatMap((k) => {
      const [a, b] = [find(k, c), find("heartwood", c)];
      const wrong = a?.off > Math.max(LOOSE[k] ?? 0, tolerances[c] ?? 0, 1e-6);
      if (!a?.median_ms || !b?.median_ms || wrong || a.median_ms >= 2 * b.median_ms) return [];
      return [[c, TITLES[k], number(a.median_ms), number(b.median_ms), number(a.median_ms / b.median_ms)]];
    }),
  ),
)}

## Download and start

The module and the scripts that start it, in megabytes, as the packages have them. The start is the time until the kernel can be called, with the files on the disk.

${table(
  ["Kernel", "Raw", "gzip", "Brotli", "Start, ms"],
  packages.map((k) => [TITLES[k], mb(sizes[k].raw), mb(sizes[k].gzip), mb(sizes[k].brotli), number(median(k, "start_ms"))]),
)}

## Memory of the module

Megabytes that the module holds after it has started, and after a case with all its repeats.

${table(
  ["Kernel", "Start", ...["C1", "C4/N32/multi", "C9/L3/multi", "C15/plate32", "C17/import"]],
  packages
    .filter((k) => k !== "jscad")
    .map((k) => [
      TITLES[k],
      mb(median(k, "memory_start")),
      ...["C1", "C4/N32/multi", "C9/L3/multi", "C15/plate32", "C17/import"].map((c) => peak(k, c)),
    ]),
)}
`,
);
console.log("results/table.md");
