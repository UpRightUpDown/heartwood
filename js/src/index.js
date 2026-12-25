// Finds the module and starts the kernel, in a page, in a worker, in Node, Deno and Bun.

import { options } from "./args.js";
import { Kernel } from "./heartwood.js";

export * from "./heartwood.js";
export { types } from "./layout.js";

/**
 * Starts a kernel. Without an argument it takes the module of this package. Bundlers
 * know the pattern `new URL(..., import.meta.url)` and copy the file along.
 *
 * `source` can be an address, a response, the bytes, or a compiled module.
 *
 * With `{ memory }` the kernel may use that many bytes, and otherwise 4 GB. When it needs
 * more it stops, like after a mistake of its own.
 */
export async function load(source = new URL("../dist/heartwood.wasm", import.meta.url), given) {
  const { memory } = options(given, "the options of a kernel", "memory");
  const module = await compile(await source);
  const kernel = new Kernel((await WebAssembly.instantiate(module, {})).exports);
  if (memory !== undefined) kernel._limit(memory);
  return kernel;
}

/**
 * A server that answers every address with a page is the usual reason for something else
 * than a module, and the engine only says that it expected `00 61 73 6d`.
 */
function wasm(bytes, from) {
  const start = ArrayBuffer.isView(bytes)
    ? new Uint8Array(bytes.buffer, bytes.byteOffset, Math.min(4, bytes.byteLength))
    : new Uint8Array(bytes, 0, Math.min(4, bytes.byteLength));
  if (String(start) !== "0,97,115,109") throw new Error(`there is no WebAssembly module ${from}`);
  return WebAssembly.compile(bytes);
}

/** Compiles the module, so that several workers can start from one download. */
export async function compile(source = new URL("../dist/heartwood.wasm", import.meta.url)) {
  if (source instanceof WebAssembly.Module) return source;
  if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) {
    return wasm(source, "in these bytes");
  }
  if (typeof source === "string" || source instanceof URL) {
    const url = new URL(source, globalThis.location?.href ?? import.meta.url);
    // Node has no `fetch` for files.
    const files = url.protocol === "file:" && globalThis.process?.getBuiltinModule?.("node:fs");
    if (files) return wasm(await files.promises.readFile(url), `at ${url}`);
    source = await fetch(url);
  }
  if (!source.ok) throw new Error(`no module at ${source.url}: status ${source.status}`);
  // Compiling while the file still comes in needs the right type from the server.
  const type = source.headers.get("content-type") ?? "";
  if (type.startsWith("application/wasm")) return WebAssembly.compileStreaming(source);
  return wasm(await source.arrayBuffer(), `at ${source.url}, but ${type || "something else"}`);
}
