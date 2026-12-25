// Runs the kernel in a worker, so that a page stays responsive while it computes.
//
// The worker says what it can do, and the page calls that by name:
//
//   // part.worker.js
//   serve(load(), { plate: (kernel, sizes) => ... });
//
//   // page.js
//   const remote = connect(new Worker(new URL("part.worker.js", import.meta.url), { type: "module" }));
//   const mesh = await remote.plate({ width: 80 });

import { HeartwoodError, Thing } from "./heartwood.js";

// Workers of a page have `addEventListener`, and those of Node have `on`.
const listen = (port, name, hear) =>
  port.addEventListener
    ? port.addEventListener(name, (event) => hear(name === "message" ? event.data : event))
    : port.on(name, hear);

/** The memory of typed arrays in an answer, which moves to the page without a copy. */
function buffers(value, found = new Set()) {
  if (value instanceof Thing) throw new TypeError("a body cannot leave its worker");
  if (ArrayBuffer.isView(value)) {
    if (value.buffer instanceof ArrayBuffer) found.add(value.buffer);
  } else if (value && typeof value === "object") {
    for (const part of Object.values(value)) buffers(part, found);
  }
  return found;
}

/**
 * Answers calls in a worker. `kernel` may be a promise. Each function gets the kernel and
 * what the page passed. Objects of the kernel that a function makes are freed when it is
 * done, unless it calls `kernel.keep` for them. In Node, pass `parentPort` as `port`.
 */
export function serve(kernel, functions, port = globalThis) {
  const ready = Promise.resolve(kernel);
  // `listen` hears of a failure later, with the first call.
  ready.catch(() => {});
  listen(port, "message", async ({ call, name, values }) => {
    try {
      const k = await ready;
      if (!Object.hasOwn(functions, name)) throw new TypeError(`the worker has no "${name}"`);
      const [result, moved] = k.tidy(() => {
        const made = functions[name](k, ...values);
        return [made, [...buffers(made)]];
      });
      port.postMessage({ call, result }, moved);
    } catch (error) {
      const { message, kind, stack } = error;
      port.postMessage({ call, error: { message: message ?? String(error), kind, stack } });
    }
  });
}

/**
 * The functions of a worker, each as one that gives a promise.
 *
 * `remote.latest.name(...)` is for sliders and dragging: while one call runs, only the
 * newest of the others waits. The ones between are dropped, and their promises give
 * undefined. `remote.close()` ends the worker.
 */
export function connect(worker) {
  const waiting = new Map();
  let calls = 0;
  let broken = null;
  const fail = (error) => {
    broken = error;
    for (const { reject } of waiting.values()) reject(error);
    waiting.clear();
  };
  listen(worker, "message", ({ call, result, error }) => {
    const { resolve, reject } = waiting.get(call) ?? {};
    waiting.delete(call);
    if (!error) return resolve?.(result);
    const { message, kind, stack } = error;
    const made = kind ? new HeartwoodError(message, kind) : new Error(message);
    made.stack = stack;
    reject?.(made);
  });
  listen(worker, "error", (event) =>
    fail(event instanceof Error ? event : new Error(event.message || "the worker did not start")),
  );
  const send = (name, values) =>
    new Promise((resolve, reject) => {
      if (broken) return reject(broken);
      const call = ++calls;
      worker.postMessage({ call, name, values });
      waiting.set(call, { resolve, reject });
    });

  const queues = new Map();
  const newest = (name, values) => {
    const queue = queues.get(name);
    if (queue) {
      queue.next?.resolve(undefined);
      return new Promise((resolve, reject) => (queue.next = { values, resolve, reject }));
    }
    const mine = { next: null };
    queues.set(name, mine);
    const done = send(name, values);
    const go = () => {
      queues.delete(name);
      const { next } = mine;
      if (next) newest(name, next.values).then(next.resolve, next.reject);
    };
    done.then(go, go);
    return done;
  };

  // A promise is told apart by its `then`, so the remote must not have one.
  const names = (call, rest = {}) =>
    new Proxy(rest, {
      get: (known, name) =>
        name in known || typeof name !== "string" || name === "then"
          ? known[name]
          : (...values) => call(name, values),
    });
  return names(send, {
    latest: names(newest),
    close() {
      fail(new Error("the worker was closed"));
      worker.terminate();
    },
  });
}
