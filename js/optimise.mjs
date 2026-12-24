// Makes a module smaller with `wasm-opt` from Binaryen, which `npm install` brings along.

import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const program = fileURLToPath(new URL("node_modules/binaryen/bin/wasm-opt", import.meta.url));
// What Rust uses by default, and SIMD. Nothing newer gets in, so the module runs in every
// browser that has these.
const features = [
  "simd", "bulk-memory", "bulk-memory-opt", "nontrapping-float-to-int", "sign-ext",
  "mutable-globals", "multivalue", "reference-types", "call-indirect-overlong",
].map((name) => `--enable-${name}`);

export async function optimise(from, to, more = []) {
  if (!existsSync(program)) throw new Error("run `npm install` in the folder js first");
  const args = ["--stack-size=50000", program, ...features, ...more, "-O3", from, "-o", to];
  await promisify(execFile)(process.execPath, args);
}
