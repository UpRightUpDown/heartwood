// Runs a program that was built for `wasm32-wasip1` in Node, for example
// `node bench/web/wasi.mjs heartwood-bench.wasm digest`. It can read the cases of
// `bench/baselines`, and it writes to a new folder that is deleted at the end.

import { mkdtempSync, rmSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { setFlagsFromString } from "node:v8";

// Node 22.24 crashes when a program opens a file after its memory has grown, unless this
// shortcut for calls out of WebAssembly is off.
setFlagsFromString("--no-turbo-fast-api-calls");

// Node warns that its WASI is an experiment. Nothing else is held back.
const { emitWarning } = process;
process.emitWarning = (text, ...rest) =>
  String(text).startsWith("WASI is an") ? undefined : emitWarning.call(process, text, ...rest);
const { WASI } = await import("node:wasi");

const [file, ...args] = process.argv.slice(2);
const scratch = mkdtempSync(join(tmpdir(), "heartwood-"));
process.on("exit", () => rmSync(scratch, { recursive: true }));
const wasi = new WASI({
  version: "preview1",
  args: [file, ...args],
  env: { BENCH_DIR: "/cases", BENCH_SECONDS: process.env.BENCH_SECONDS ?? "" },
  preopens: {
    "/cases": fileURLToPath(new URL("../baselines", import.meta.url)),
    "/scratch": scratch,
  },
});
const { instance } = await WebAssembly.instantiate(await readFile(file), wasi.getImportObject());
process.exitCode = wasi.start(instance);
