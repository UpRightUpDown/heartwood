// Runs the kernel in a worker, so that a page stays responsive while it computes.
//
// The worker says what it can do, and the page calls that by name:
//
//   // part.worker.js
//   serve(load(), { plate: (kernel, sizes) => ... });
//
//   // page.js
//   const start = () => new Worker(new URL("part.worker.js", import.meta.url), { type: "module" });
//   const remote = connect(start, { timeLimit: 10_000 });
//   const mesh = await remote.plate({ width: 80 });
//
// Each message of the page has the number of a call. The number 0 asks whether the worker is
// ready. A worker of a page that waits for something before it calls `serve` never sees what
// came until then. So the page asks again until it hears something, and only then sends calls.

import { HeartwoodError, number, options, refuse, show } from "./args.js";
import { Thing } from "./heartwood.js";

// Workers and ports of a page have `addEventListener`, and workers of Node have `on`.
const listen = (port, name, hear) =>
  port.addEventListener
    ? port.addEventListener(name, (event) => hear(name === "message" ? event.data : event))
    : port.on(name, hear);

/** The memory of typed arrays in an answer, which moves to the page without a copy. */
function buffers(value, found = new Set(), seen = new Set()) {
  if (value instanceof Thing) throw new TypeError("a body cannot leave its worker");
  if (ArrayBuffer.isView(value)) {
    if (value.buffer instanceof ArrayBuffer) found.add(value.buffer);
  } else if (value && typeof value === "object" && !seen.has(value)) {
    seen.add(value);
    const parts = value instanceof Map ? [...value].flat() : value instanceof Set ? value : Object.values(value);
    for (const part of parts) buffers(part, found, seen);
  }
  return found;
}

/**
 * Answers calls in a worker, one after the other. `kernel` may be a promise. Each function
 * gets the kernel and what the page passed, and may be async. Objects of the kernel that a
 * function makes are freed when it is done, unless it calls `kernel.keep` for them. In Node,
 * pass `parentPort` as `port`.
 */
export function serve(kernel, functions, port = globalThis) {
  const ready = Promise.resolve(kernel);
  // The first call hears of a failure.
  ready.catch(() => {});

  async function answer({ call, name, values }) {
    let k = null;
    try {
      k = await ready;
      if (call === 0) return port.postMessage({ call });
      if (!Object.hasOwn(functions, name)) throw new TypeError(`the worker has no "${name}"`);
      const [result, moved] = await k.tidyAsync(async () => {
        const made = await functions[name](k, ...values);
        return [made, [...buffers(made)]];
      });
      port.postMessage({ call, result }, moved);
    } catch (error) {
      // Anything can be thrown, also null.
      const { message, kind, stack } = error ?? {};
      const said = { message: String(message ?? error), kind, stack };
      port.postMessage({ call, error: said, lost: k?.lost ?? true });
    }
  }
  // An async function gives way to others while it waits, and the kernel cannot tell whose
  // objects are whose. So the next call begins when the one before it is done.
  let last = Promise.resolve();
  listen(port, "message", (message) => (last = last.then(() => answer(message))));
  // A port keeps its messages until somebody says so.
  port.start?.();
}

/**
 * The functions of a worker, each as one that gives a promise.
 *
 * Give it a worker, or better a function that starts one. A kernel that has run out of
 * memory or found a mistake of its own is lost with its worker, and so is a worker that takes
 * longer for a call than `timeLimit` milliseconds. With a function, the next call then goes
 * to a new worker. What the old one had kept is gone.
 *
 * `remote.latest.name(...)` is for sliders and dragging: while one call runs, only the
 * newest of the others waits. The ones between are dropped, and their promises give
 * undefined. `remote.close()` ends the worker.
 */
export function connect(worker, given) {
  const { timeLimit = Infinity } = options(given, "the options of a connection", "timeLimit");
  if (!(number(timeLimit, "the limit on time") > 0)) refuse("the limit on time must be larger than 0");
  const start = typeof worker === "function" ? worker : null;
  if (!start && typeof worker?.postMessage !== "function")
    refuse(`connect needs a worker or a function that starts one, not ${show(worker)}`);
  let calls = 0;
  let closed = null;
  let line = null;

  /** A worker with the calls that it has not answered. */
  function open() {
    const port = start ? start() : worker;
    const waiting = new Map();
    const mine = { port, waiting, broken: null, end: null, send: null };
    let ready = false;
    let timer;
    const post = (call, { name, values, reject }) => {
      try {
        port.postMessage({ call, name, values });
      } catch (error) {
        // Something in the arguments that cannot be sent, such as a function.
        waiting.delete(call);
        reject(error);
      }
    };
    /** The worker takes one call after the other, so the oldest one is running. */
    const watch = () => {
      clearTimeout(timer);
      if (!ready || !waiting.size || timeLimit === Infinity) return;
      // A timer cannot count further than this.
      timer = setTimeout(late, Math.min(timeLimit, 2 ** 31 - 1));
    };
    const late = () => {
      const [[call, { name, reject }]] = waiting;
      waiting.delete(call);
      const text = `"${name}" took longer than ${timeLimit} ms, and its worker was stopped`;
      reject(new HeartwoodError(text, "time"));
      mine.end(new HeartwoodError(`the worker was stopped, because ${text}`, "lost"));
    };
    /** Nothing more comes from this worker. */
    mine.end = (error) => {
      if (mine.broken) return;
      mine.broken = error;
      clearInterval(asking);
      clearTimeout(timer);
      for (const { reject } of waiting.values()) reject(error);
      waiting.clear();
      if (port.terminate) port.terminate();
      else port.close?.();
    };
    mine.send = (name, values, resolve, reject) => {
      const call = ++calls;
      const all = { name, values, resolve, reject };
      waiting.set(call, all);
      if (ready) post(call, all);
      if (waiting.size === 1) watch();
    };

    listen(port, "message", ({ call, result, error, lost }) => {
      if (!ready) {
        ready = true;
        clearInterval(asking);
        for (const one of [...waiting]) post(...one);
      }
      const { resolve, reject } = waiting.get(call) ?? {};
      waiting.delete(call);
      // More than one answer to the question can come, and tells nothing about a call.
      if (call !== 0 || !timer) watch();
      if (error) {
        const { message, kind, stack } = error;
        const made = kind ? new HeartwoodError(message, kind) : new Error(message);
        made.stack = stack;
        reject?.(made);
        // Without a function that starts another worker, this one goes on with its answers.
        if (lost && start) mine.end(new HeartwoodError(`the worker was stopped: ${message}`, "lost"));
      } else {
        resolve?.(result);
      }
    });
    listen(port, "error", (event) => {
      // A worker of a page goes on after an error that nobody caught, such as one in a
      // timer. One that has never answered did not start. Those of Node always end.
      if (ready && port.addEventListener) return;
      mine.end(event instanceof Error ? event : new Error(event?.message || "the worker did not start"));
    });
    listen(port, "messageerror", () => mine.end(new Error("an answer of the worker could not be read")));
    listen(port, "exit", (code) => mine.end(new Error(`the worker ended with ${code}`)));
    listen(port, "close", () => mine.end(new Error("the other end of the port was closed")));
    port.start?.();
    const ask = () => port.postMessage({ call: 0 });
    const asking = setInterval(ask, 50);
    ask();
    return mine;
  }

  const send = (name, values) =>
    new Promise((resolve, reject) => {
      if (closed) throw closed;
      if (!line || (start && line.broken)) line = open();
      if (line.broken) throw line.broken;
      line.send(name, values, resolve, reject);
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
        Object.hasOwn(known, name) || typeof name !== "string" || name === "then"
          ? known[name]
          : (...values) => call(name, values),
    });
  // The module loads while the page gets ready.
  line = open();
  return names(send, {
    latest: names(newest),
    close() {
      closed ??= new Error("the worker was closed");
      line.end(closed);
    },
  });
}
