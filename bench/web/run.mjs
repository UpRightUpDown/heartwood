// Runs the cases with every kernel, one after another, and writes `results/results.json`:
//
//   node run.mjs                                everything, about 45 minutes
//   node run.mjs --kernels heartwood,manifold   some kernels, the other rows stay
//   node run.mjs --cases C1,C15                 some cases, by the start of their names
//   node run.mjs --out FILE                     another file
//
// Kernels in Rust without a package for JavaScript run as programs for WASI, with the
// runners of `bench/baselines`. `RIVALS_WASM` is the folder with their modules, and the
// README says how to build them. Without it they are left out.
//
// `table.mjs` turns the file into tables. Close other programs before a run that counts.

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { cpus } from "node:os";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";
import { KERNELS } from "./kernels.mjs";

const CASES = [
  "C1", "C2", "C3", "C4/N4/multi", "C4/N10/seq", "C4/N10/multi", "C4/N32/multi", "C5",
  "C6/common", "C6/fuse", "C7", "C8/sphere-box", "C8/sphere+sphere", "C8/cone-cylinder",
  "C8/torus-box", "C9/L2/multi", "C9/L3/multi", "C10/coincident-wall", "C23/H50/build",
  "C23/H200/build", "C26/grid3", "C26/wall6", "C15/plate32", "C15/ball", "C15/ring",
  "C16/mass/plate32", "C17/export", "C17/import",
  "C21/menger2", "C27/read/wavy-5", "C27/read/wavy-6", "C27/write/wavy-5", "C27/write/wavy-6",
];
/** A case that takes longer than this many milliseconds is stopped. */
const LIMIT = 60_000;

const RIVALS = process.env.RIVALS_WASM;
const PROGRAMS = RIVALS ? ["springrep", "truck"] : [];

const { values: options } = parseArgs({
  options: {
    kernels: { type: "string", default: [...Object.keys(KERNELS), ...PROGRAMS].join() },
    cases: { type: "string", default: "" },
    out: { type: "string", default: fileURLToPath(new URL("results/results.json", import.meta.url)) },
  },
});
const kernels = options.kernels.split(",");
const starts = options.cases.split(",").filter(Boolean);
const cases = CASES.filter((c) => !starts.length || starts.some((s) => c === s || c.startsWith(`${s}/`)));

const old = existsSync(options.out) ? JSON.parse(readFileSync(options.out)) : { sizes: {}, rows: [] };
const rows = new Map(old.rows.map((r) => [`${r.kernel} ${r.case}`, r]));
const sizes = old.sizes;

/** What a page downloads: the module and the script that starts it. */
function sizeOf(files) {
  const all = files.map((f) => readFileSync(f));
  const sum = (pack) => all.reduce((n, bytes) => n + pack(bytes).length, 0);
  const brotli = (bytes) =>
    brotliCompressSync(bytes, {
      params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 24 },
    });
  return { raw: sum((b) => b), gzip: sum((b) => gzipSync(b, { level: 9 })), brotli: sum(brotli) };
}

const save = () => {
  mkdirSync(dirname(options.out), { recursive: true });
  const machine = { cpu: cpus()[0].model, node: process.version, v8: process.versions.v8 };
  const list = [...rows.values()].map((r) => `    ${JSON.stringify(r)}`).join(",\n");
  writeFileSync(
    options.out,
    `{\n  "machine": ${JSON.stringify(machine)},\n  "sizes": ${JSON.stringify(sizes)},\n  "rows": [\n${list}\n  ]\n}\n`,
  );
};

const here = (path) => fileURLToPath(new URL(path, import.meta.url));

/** The line of JSON that a process prints last, or why there is none. */
function lineOf(args) {
  const { stdout, error, signal, status } = spawnSync(process.execPath, args, {
    timeout: LIMIT,
    // Emscripten catches the usual signal.
    killSignal: "SIGKILL",
    encoding: "utf8",
    stdio: ["ignore", "pipe", "ignore"],
  });
  const last = stdout.split("\n").findLast((l) => l.startsWith("{") && !l.startsWith('{"start"'));
  if (last) return JSON.parse(last);
  return { error: error?.code === "ETIMEDOUT" ? "over 60 s" : `stopped: ${signal ?? status}` };
}

/** One case of a program for WASI, in the words of `case.mjs`. */
function program(kernel, name) {
  const r = lineOf([here("wasi.mjs"), `${RIVALS}/${kernel}.wasm`, "time", name]);
  const row = { kernel, case: name };
  if (r.unsupported) row.error = "cannot";
  else if (r.error) row.error = r.error;
  else [row.least_ms, row.median_ms] = r.wall_ms;
  for (const key of ["volume", "off", "n", "triangles"]) if (r[key] !== undefined) row[key] = r[key];
  return row;
}

/**
 * The plate with 1,024 holes as a file, which all kernels read. OpenCASCADE writes it, because
 * most files come from it and its relatives, and none of the kernels it is compared with does.
 */
const plate = here("../../target/web/plate32.step");
if (cases.includes("C17/import") && !existsSync(plate)) {
  mkdirSync(dirname(plate), { recursive: true });
  const { groups } = JSON.parse(readFileSync(here("../baselines/cases.json")));
  const k = await KERNELS["occt-wasm"].start();
  const [block, ...holes] = [...groups.plate32, ...groups.holes32].map((s) => k.make(s));
  writeFileSync(plate, k.save(k.cutAll(block, holes)));
}

for (const kernel of kernels) {
  if (KERNELS[kernel]) sizes[kernel] = sizeOf(KERNELS[kernel].files);
  for (const name of cases) {
    // The runners in Rust know the cases of `cases.json` and no others.
    if (!KERNELS[kernel] && name.startsWith("C27/write")) continue;
    const row = KERNELS[kernel]
      ? { kernel, case: name, ...lineOf([here("case.mjs"), kernel, name]) }
      : program(kernel, name);
    rows.set(`${kernel} ${name}`, row);
    const time = row.median_ms?.toFixed(3) ?? row.error;
    console.log(`${kernel.padEnd(16)}${name.padEnd(22)}${time}`);
    save();
  }
}
