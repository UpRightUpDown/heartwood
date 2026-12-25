// The few functions of WASI that the kernel needs when it has threads. It has no files.

/** Each worker has a slot of three numbers: its state, and the thread that it should run. */
export const SLOT = 3;
export const FREE = 0;
const TAKEN = 1;
export const READY = 2;

const OK = 0;
const NO_SUCH_FILE = 8;
const NOT_SUPPORTED = 52;

/** `slots` starts with the number of threads so far, and the slots follow. */
export function imports(memory, slots, environment) {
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
    // Rust writes the message of a panic there. The error that the caller gets has it, too.
    fd_write(_file, list, count, written) {
      let size = 0;
      for (let i = 0; i < count; i++) size += view().getUint32(list + 8 * i + 4, true);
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
    for (let at = 1; at < slots.length; at += SLOT) {
      if (Atomics.compareExchange(slots, at, FREE, TAKEN) !== FREE) continue;
      const number = Atomics.add(slots, 0, 1) + 1;
      slots[at + 1] = number;
      slots[at + 2] = argument;
      Atomics.store(slots, at, READY);
      Atomics.notify(slots, at);
      return number;
    }
    return -1;
  };
  return { env: { memory }, wasi_snapshot_preview1: wasi, wasi: { "thread-spawn": spawn } };
}
