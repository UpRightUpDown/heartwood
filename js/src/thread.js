// One thread of the kernel. See `threads.js`.

import { FREE, imports, READY, SLOT } from "./wasi.js";

const port = globalThis.process?.getBuiltinModule?.("node:worker_threads")?.parentPort ?? globalThis;
const hear = async (event) => {
  const { module, memory, slots, index } = event.data ?? event;
  const { exports } = await WebAssembly.instantiate(module, imports(memory, slots, {}));
  port.postMessage("ready");
  const at = 1 + SLOT * index;
  for (;;) {
    let state;
    while ((state = Atomics.load(slots, at)) !== READY) Atomics.wait(slots, at, state);
    exports.wasi_thread_start(slots[at + 1], slots[at + 2]);
    Atomics.store(slots, at, FREE);
  }
};
if (port.once) port.once("message", hear);
else port.addEventListener("message", hear, { once: true });
