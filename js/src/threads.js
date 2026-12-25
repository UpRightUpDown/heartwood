// The kernel with several threads, as an option. It needs the module that
// `node build.mjs --threads` builds, and these conditions, which `README.md` explains:
//
// - The page is isolated: its server sends two headers, so that memory can be shared.
// - The kernel runs in a worker, because a page must not wait for another thread.
//
// Rust makes its threads through the interface of WASI. Each one is a worker with an
// instance of its own over the same memory. A new worker starts only when the thread that
// made it is idle, and the kernel is not while it waits for its threads. So all workers
// start before the kernel does, and then each sleeps until there is a thread to run.

import { number, options, refuse } from "./args.js";
import { Kernel } from "./heartwood.js";
import { compile } from "./index.js";
import { imports, share } from "./wasi.js";

/** As in `.cargo/config.toml`, in pages of 64 KiB. */
const PAGE = 65536;
const MEMORY = { initial: 256, maximum: 65536, shared: true };

/**
 * Starts a kernel with this many threads besides the one that calls it. With `{ memory }` it
 * may use that many bytes, and otherwise 4 GB.
 */
export async function loadThreads(
  threads = globalThis.navigator?.hardwareConcurrency ?? 4,
  source = new URL("../dist/heartwood-threads.wasm", import.meta.url),
  given,
) {
  const { memory: limit = PAGE * MEMORY.maximum } = options(given, "the options of a kernel", "memory");
  const maximum = Math.min(MEMORY.maximum, Math.floor(number(limit, "the limit on memory") / PAGE));
  if (!(maximum >= MEMORY.initial)) refuse("a kernel with threads needs 16 MB of memory at least");
  if (!Number.isInteger(threads) || threads < 1) throw new RangeError("at least one thread");
  if (globalThis.crossOriginIsolated === false)
    throw new Error("threads need a page that is cross-origin isolated");
  const module = await compile(await source);
  const memory = new WebAssembly.Memory({ ...MEMORY, maximum });
  const shared = share(threads);
  const environment = { RAYON_NUM_THREADS: String(threads) };
  // The first instance over a memory fills it and gets the variables of the first thread.
  // So this one has to come before those of the workers.
  const { exports } = await WebAssembly.instantiate(
    module,
    imports(memory, shared, environment, { kernel: true }),
  );
  // What happens before `main` in a program: the C library notes who the first thread is,
  // and sets itself up.
  exports.__wasi_init_tp();
  exports.__wasm_call_ctors();

  const workers = [];
  const close = () => workers.forEach((worker) => worker.terminate());
  try {
    await Promise.all(
      Array.from({ length: threads }, (_, index) => {
        const worker = start();
        workers.push(worker);
        const ready = new Promise((resolve, reject) => {
          const on = worker.addEventListener ? "addEventListener" : "on";
          worker[on]("message", resolve);
          worker[on]("error", (e) => reject(e instanceof Error ? e : new Error(e.message)));
        });
        worker.postMessage({ module, memory, shared, index });
        // Node would wait for the workers before it ends.
        return ready.then(() => worker.unref?.());
      }),
    );
    return new Kernel({ ...exports, memory }, close);
  } catch (error) {
    close();
    throw error;
  }
}

function start() {
  const node = globalThis.process?.getBuiltinModule?.("node:worker_threads");
  if (node) return new node.Worker(new URL("./thread.js", import.meta.url));
  return new Worker(new URL("./thread.js", import.meta.url), { type: "module" });
}
