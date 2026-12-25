// Finds the module and starts the kernel, in a page, in a worker, in Node, Deno and Bun.

import { Kernel } from "./heartwood.js";

export * from "./heartwood.js";
export { types } from "./layout.js";

/**
 * Starts a kernel. Without an argument it takes the module of this package. Bundlers
 * know the pattern `new URL(..., import.meta.url)` and copy the file along.
 *
 * `source` can be an address, a response, the bytes, or a compiled module.
 */
export async function load(source = new URL("../dist/heartwood.wasm", import.meta.url)) {
  const module = await compile(await source);
  return new Kernel((await WebAssembly.instantiate(module, {})).exports);
}

/** Compiles the module, so that several workers can start from one download. */
export async function compile(source = new URL("../dist/heartwood.wasm", import.meta.url)) {
  if (source instanceof WebAssembly.Module) return source;
  if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) {
    return WebAssembly.compile(source);
  }
  if (typeof source === "string" || source instanceof URL) {
    const url = new URL(source, globalThis.location?.href ?? import.meta.url);
    // Node has no `fetch` for files.
    const files = url.protocol === "file:" && globalThis.process?.getBuiltinModule?.("node:fs");
    if (files) return WebAssembly.compile(await files.promises.readFile(url));
    source = await fetch(url);
  }
  if (!source.ok) throw new Error(`no module at ${source.url}: status ${source.status}`);
  // Compiling while the file still comes in needs the right type from the server.
  const type = source.headers.get("content-type") ?? "";
  if (type.startsWith("application/wasm")) return WebAssembly.compileStreaming(source);
  return WebAssembly.compile(await source.arrayBuffer());
}
