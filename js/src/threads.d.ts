import type { Kernel, KernelOptions, Source } from "./index.js";

/**
 * Starts a kernel that shares large work among some threads, by default one for each core.
 *
 * It has to run in a worker of a page that is cross-origin isolated, or in Node. `source` is
 * the module that `node build.mjs --threads` builds. `kernel.close()` ends the threads.
 */
export function loadThreads(
  threads?: number,
  source?: Source | Promise<Source>,
  options?: KernelOptions,
): Promise<Kernel>;
