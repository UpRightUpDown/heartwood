import type { Kernel } from "./index.js";

type Functions = Record<string, (kernel: Kernel, ...values: any[]) => unknown>;

/** What a page and its worker talk through: a worker, `parentPort` of Node, or a port. */
export interface Port {
  postMessage(message: any, transfer: any[]): void;
}

/**
 * Answers calls in a worker, one after the other. Each function gets the kernel and what the
 * page passed, and may be async. Objects of the kernel that it makes are freed when it is
 * done, unless it calls `kernel.keep` for them. Typed arrays in its answer move to the page
 * without a copy, so an array that the worker keeps has to be copied first. In Node, pass
 * `parentPort` as `port`.
 */
export function serve(kernel: Kernel | Promise<Kernel>, functions: Functions, port?: Port): void;

type Remote<F extends Functions, Dropped = never> = {
  [Name in keyof F]: F[Name] extends (kernel: Kernel, ...values: infer V) => infer R
    ? (...values: V) => Promise<Awaited<R> | Dropped>
    : never;
};

export interface ConnectOptions {
  /**
   * The most milliseconds that a call may run. The time in which it waits for others or for
   * the module does not count. When it is over the worker is stopped, and the call is
   * rejected with an error of the kind "time".
   */
  timeLimit?: number;
}

/**
 * The functions of a worker, each as one that gives a promise.
 *
 * Give it a function that starts the worker. When a kernel is lost, or a call takes too long,
 * the worker ends, and the next call goes to a new one. What the old one had kept is gone. A
 * worker that is given itself cannot be started again: all calls after that are rejected.
 */
export function connect<F extends Functions = Functions>(
  worker: (Port & ({ terminate(): unknown } | { close(): unknown })) | (() => Port),
  options?: ConnectOptions,
): Remote<F> & {
  /**
   * For sliders and dragging: while one call of a function runs, only the newest of the
   * others waits. The promises of those between give undefined.
   */
  latest: Remote<F, undefined>;
  /** Ends the worker for good. Calls that still wait are rejected. */
  close(): void;
};
