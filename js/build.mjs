// Builds the modules of the package and makes them smaller with `wasm-opt`:
//
//   node build.mjs             dist/heartwood.wasm, about three minutes
//   node build.mjs --threads   dist/heartwood-threads.wasm, for `src/threads.js`
//   node build.mjs --quick     without wasm-opt, for work on the kernel
//   node build.mjs --check     only looks whether both modules are there, before `npm pack`

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { fileURLToPath } from "node:url";
import { awaken, optimise } from "./optimise.mjs";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const has = (option) => process.argv.includes(option);

// The package carries the licences, which npm looks for in its own folder.
for (const name of ["LICENSE-APACHE", "LICENSE-MIT"]) copyFileSync(here(`../${name}`), here(name));

if (has("--check")) {
  for (const [name, script] of [["heartwood", "build"], ["heartwood-threads", "build:threads"]])
    if (!existsSync(here(`dist/${name}.wasm`))) throw new Error(`run \`npm run ${script}\` first`);
  process.exit();
}

const [target, name, options, features] = has("--threads")
  ? ["wasm32-wasip1-threads", "heartwood-threads", [], ["--enable-threads"]]
  : ["wasm32-unknown-unknown", "heartwood", ["--no-default-features"], []];
// Messages of panics name files. Those of other crates would tell where this computer
// keeps them.
const cargoHome = process.env.CARGO_HOME ?? `${homedir()}/.cargo`;
const flags = JSON.stringify([`--remap-path-prefix=${cargoHome}=cargo`]);
const build = [
  "build", "--locked", "--profile", "web", "--target", target, ...options, "-p", "heartwood-capi",
  "--config", `target.${target}.rustflags=${flags}`,
];
execFileSync("cargo", build, { cwd: here(".."), stdio: "inherit" });

let built = here(`../target/${target}/web/heartwood_capi.wasm`);
const out = here(`dist/${name}.wasm`);
mkdirSync(here("dist"), { recursive: true });
if (has("--threads")) {
  const awake = built.replace(/\.wasm$/, "-awake.wasm");
  await awaken(built, awake);
  built = awake;
}
if (has("--quick")) copyFileSync(built, out);
else await optimise(built, out, features);
const bytes = readFileSync(out);
if (!WebAssembly.validate(bytes)) throw new Error("the module is not valid");
if (bytes.includes(cargoHome)) throw new Error("the module names a folder of this computer");
console.log(`${out}: ${(statSync(out).size / 1e6).toFixed(2)} MB`);
