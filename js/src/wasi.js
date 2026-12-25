// The few functions of WASI that the kernel needs when it has threads. It has no files.

/** Each worker has a slot of three numbers: its state, and the thread that it should run. */
export const SLOT = 3;
export const FREE = 0;
const TAKEN = 1;
export const READY = 2;

/**
 * What all threads see of each other. `slots` has the number of threads so far, whether one
 * of them has stopped, and a slot for each worker. `text` has the last words of the one that
 * stopped, after their length.
 */
export const share = (threads) => ({
  slots: new Int32Array(new SharedArrayBuffer(4 * (HEAD + SLOT * threads))),
  text: new Uint16Array(new SharedArrayBuffer(2 * (1 + WORDS))),
});
const [COUNT, STOPPED] = [0, 1];
/** Where the slots begin. */
export const HEAD = 2;
const WORDS = 1000;
/** How often the kernel looks whether a thread that it waits for is still there. */
const LOOK = 100;

/** Tells the kernel that a thread has stopped, and why. Only the first one is heard. */
export function stop({ slots, text }, why) {
  if (Atomics.compareExchange(slots, STOPPED, 0, 1) !== 0) return;
  const said = why.slice(0, WORDS);
  for (let i = 0; i < said.length; i++) text[1 + i] = said.charCodeAt(i);
  Atomics.store(text, 0, said.length);
  Atomics.store(slots, STOPPED, 2);
}

const OK = 0;
const NO_SUCH_FILE = 8;
const NOT_SUPPORTED = 52;

/**
 * `shared` comes from `share`. `kernel` says whether this is the thread that calls the kernel,
 * which has to notice when another one stops. `hear` gets what the thread writes, such as the
 * message of a panic.
 */
export function imports(memory, shared, environment, { kernel = false, hear = () => {} } = {}) {
  const { slots, text } = shared;
  const view = () => new DataView(memory.buffer);
  const pairs = Object.entries(environment).map(([k, v]) => new TextEncoder().encode(`${k}=${v}\0`));

  const known = {
    environ_sizes_get(count, size) {
      view().setUint32(count, pairs.length, true);
      view().setUint32(size, pairs.reduce((n, p) => n + p.length, 0), true);
      return OK;
    },
    environ_get(places, text) {
      pairs.forEach((pair, i) => {
        view().setUint32(places + 4 * i, text, true);
        new Uint8Array(memory.buffer).set(pair, text);
        text += pair.length;
      });
      return OK;
    },
    clock_time_get(_clock, _precision, at) {
      view().setBigUint64(at, BigInt(Math.round((performance.timeOrigin + performance.now()) * 1e6)), true);
      return OK;
    },
    random_get(at, size) {
      // `getRandomValues` does not take shared memory.
      new Uint8Array(memory.buffer).set(crypto.getRandomValues(new Uint8Array(size)), at);
      return OK;
    },
    // Rust writes the message of a panic there.
    fd_write(_file, list, count, written) {
      let size = 0;
      for (let i = 0; i < count; i++) {
        const [at, long] = [0, 4].map((by) => view().getUint32(list + 8 * i + by, true));
        hear(new TextDecoder().decode(new Uint8Array(memory.buffer).slice(at, at + long)));
        size += long;
      }
      view().setUint32(written, size, true);
      return OK;
    },
    fd_prestat_get: () => NO_SUCH_FILE,
    sched_yield: () => OK,
    proc_exit(code) {
      throw new WebAssembly.RuntimeError(`the kernel stopped with ${code}`);
    },
  };
  const wasi = new Proxy(known, { get: (all, name) => all[name] ?? (() => NOT_SUPPORTED) });

  /** Hands a thread to a sleeping worker. Gives its number, or -1 when all are busy. */
  const spawn = (argument) => {
    for (let at = HEAD; at < slots.length; at += SLOT) {
      if (Atomics.compareExchange(slots, at, FREE, TAKEN) !== FREE) continue;
      const number = Atomics.add(slots, COUNT, 1) + 1;
      slots[at + 1] = number;
      slots[at + 2] = argument;
      Atomics.store(slots, at, READY);
      Atomics.notify(slots, at);
      return number;
    }
    return -1;
  };

  /**
   * Sleeps until another thread wakes this one. `build.mjs` puts it in the place of the
   * instruction for that, `memory.atomic.wait32`, which would sleep for ever when the thread
   * that should do the waking has stopped. Its answers are those of the instruction.
   */
  const wait = (at, expected, nanoseconds) => {
    const words = new Int32Array(memory.buffer);
    const end = nanoseconds < 0n ? Infinity : performance.now() + Number(nanoseconds) / 1e6;
    for (;;) {
      if (kernel && Atomics.load(slots, STOPPED) === 2) {
        const why = String.fromCharCode(...text.subarray(1, 1 + text[0]));
        throw new WebAssembly.RuntimeError(`a thread of the kernel stopped: ${why}`);
      }
      const rest = end - performance.now();
      const said = Atomics.wait(words, (at >>> 0) / 4, expected, kernel ? Math.min(rest, LOOK) : rest);
      if (said === "ok") return 0;
      if (said === "not-equal") return 1;
      if (performance.now() >= end) return 2;
    }
  };
  return {
    env: { memory },
    wasi_snapshot_preview1: wasi,
    wasi: { "thread-spawn": spawn },
    heartwood: { wait },
  };
}
