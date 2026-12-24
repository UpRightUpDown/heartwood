// Builds `dist/heartwood.wasm`: the C interface for WebAssembly, made smaller by
// `wasm-opt` from Binaryen, which `npm install` brings along. About three minutes.
//
//   node build.mjs           builds
//   node build.mjs --quick   leaves wasm-opt out, for work on the kernel
//   node build.mjs --check   only looks whether there is a module

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { optimise } from "./optimise.mjs";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const out = here("dist/heartwood.wasm");

// The package carries the licences, which npm looks for in its own folder.
for (const name of ["LICENSE-APACHE", "LICENSE-MIT"]) copyFileSync(here(`../${name}`), here(name));
if (process.argv.includes("--check")) {
  if (!existsSync(out)) throw new Error("run `npm run build` first");
  process.exit();
}
const build = [
  "build", "--locked", "--profile", "web", "--target", "wasm32-unknown-unknown",
  "--no-default-features", "-p", "heartwood-capi",
];
execFileSync("cargo", build, { cwd: here(".."), stdio: "inherit" });
const built = here("../target/wasm32-unknown-unknown/web/heartwood_capi.wasm");
mkdirSync(here("dist"), { recursive: true });

if (process.argv.includes("--quick")) {
  copyFileSync(built, out);
} else {
  await optimise(built, out);
}
if (!WebAssembly.validate(readFileSync(out))) throw new Error("the module is not valid");
console.log(`${out}: ${(statSync(out).size / 1e6).toFixed(2)} MB`);
