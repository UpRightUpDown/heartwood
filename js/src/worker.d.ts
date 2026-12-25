import type { Kernel } from "./index.js";

type Functions = Record<string, (kernel: Kernel, ...values: any[]) => unknown>;

/** What a page and its worker talk through: a worker, `parentPort` of Node, or a port. */
export interface Port {
  postMessage(message: any, transfer: any[]): void;
}

/**
 * Answers calls in a worker. Each function gets the kernel and what the page passed. Objects
 * of the kernel that it makes are freed when it is done, unless it calls `kernel.keep` for
 * them. Typed arrays in its answer move to the page without a copy. In Node, pass `parentPort` as `port`.
 */
export function serve(kernel: Kernel | Promise<Kernel>, functions: Functions, port?: Port): void;

type Remote<F extends Functions, Dropped = never> = {
  [Name in keyof F]: F[Name] extends (kernel: Kernel, ...values: infer V) => infer R
    ? (...values: V) => Promise<R | Dropped>
    : never;
};

/** The functions of a worker, each as one that gives a promise. */
export function connect<F extends Functions = Functions>(
  worker: Port & { terminate(): unknown },
): Remote<F> & {
  /**
   * For sliders and dragging: while one call of a function runs, only the newest of the
   * others waits. The promises of those between give undefined.
   */
  latest: Remote<F, undefined>;
  /** Ends the worker. Calls that still wait are rejected. */
  close(): void;
};
