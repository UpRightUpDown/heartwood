// Makes a module smaller with `wasm-opt` from Binaryen, which `npm install` brings along.

import { execFile } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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

/**
 * Lets the module sleep with a function of JavaScript, `wait` in `src/wasi.js`, wherever it
 * would sleep with an instruction. Rust has no other way to ask for that. A rest at the
 * address is part of the instruction, so a module with one is refused here.
 */
export async function awaken(from, to) {
  const text = `${to}.wat`;
  const run = (...args) =>
    promisify(execFile)(process.execPath, ["--stack-size=50000", program, ...features, "--enable-threads", ...args]);
  try {
    await run(from, "-S", "-o", text);
    const code = readFileSync(text, "latin1");
    const waits = code.match(/memory\.atomic\.wait\d+[^\n]*/g) ?? [];
    if (!waits.length || waits.some((w) => w !== "memory.atomic.wait32"))
      throw new Error(`the module sleeps in a way that this script does not know: ${waits}`);
    const imported = '(import "heartwood" "wait" (func $heartwood_wait (param i32 i32 i64) (result i32)))';
    const changed = code
      .replaceAll("(memory.atomic.wait32", "(call $heartwood_wait")
      .replace(/^ \(import /m, (first) => ` ${imported}\n${first}`);
    writeFileSync(text, changed, "latin1");
    await run(text, "-o", to);
  } finally {
    rmSync(text, { force: true });
  }
}
