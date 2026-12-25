// Tests that the kernel gives the same bits in WebAssembly as on this computer:
//
//   rustup target add wasm32-wasip1
//   node bench/web/digest.mjs          the module as Rust builds it, about two minutes
//   node bench/web/digest.mjs --opt    after wasm-opt as well, as in the npm package
//
// Both programs print a line for each of the 9,000 results of `heartwood-bench digest`.

import { execFile } from "node:child_process";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const root = fileURLToPath(new URL("../..", import.meta.url));
const run = async (program, args) => {
  const { stdout } = await promisify(execFile)(program, args, { cwd: root, maxBuffer: 1 << 26 });
  return stdout.trimEnd().split(/\r?\n/);
};
const cargo = (...args) => run("cargo", ["build", "--locked", "-p", "heartwood-bench", ...args]);
const wasm = (file) => run(process.execPath, ["bench/web/wasi.mjs", file, "digest", "each"]);

const file = "target/wasm32-wasip1/web/heartwood-bench.wasm";
const [native] = await Promise.all([
  cargo("--profile", "quick").then(() => run("target/quick/heartwood-bench", ["digest", "each"])),
  cargo("--profile", "web", "--target", "wasm32-wasip1"),
]);
const results = { "as Rust builds it": await wasm(file) };
if (process.argv.includes("--opt")) {
  const { optimise } = await import("../../js/optimise.mjs");
  const small = file.replace(/\.wasm$/, "-opt.wasm");
  await optimise(file, small);
  results["after wasm-opt"] = await wasm(small);
}

for (const [name, lines] of Object.entries(results)) {
  const other = native.filter((line, i) => line !== lines[i]);
  if (other.length || lines.length !== native.length || lines.length < 9000) {
    console.error(`${name}: ${other.length} of ${native.length} results differ, first`, other.slice(0, 9));
    process.exitCode = 1;
  } else {
    console.log(`${name}: all ${lines.length} lines are the same bits as in the native program`);
  }
}
