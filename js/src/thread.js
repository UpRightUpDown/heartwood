// One thread of the kernel. See `threads.js`.

import { FREE, HEAD, imports, READY, SLOT, stop } from "./wasi.js";

const port = globalThis.process?.getBuiltinModule?.("node:worker_threads")?.parentPort ?? globalThis;
const hear = async (event) => {
  const { module, memory, shared, index } = event.data ?? event;
  const { slots } = shared;
  let said = "";
  const { exports } = await WebAssembly.instantiate(
    module,
    imports(memory, shared, {}, { hear: (text) => (said += text) }),
  );
  port.postMessage("ready");
  const at = HEAD + SLOT * index;
  try {
    for (;;) {
      let state;
      while ((state = Atomics.load(slots, at)) !== READY) Atomics.wait(slots, at, state);
      exports.wasi_thread_start(slots[at + 1], slots[at + 2]);
      Atomics.store(slots, at, FREE);
    }
  } catch (error) {
    // Others wait for the work of this thread. The kernel hears of it and stops.
    stop(shared, said.trim() || String(error));
  }
};
if (port.once) port.once("message", hear);
else port.addEventListener("message", hear, { once: true });
