// What the tests use of `node:worker_threads`.

export class Worker extends globalThis.Worker {
  constructor(address) {
    super(address, { type: "module" });
  }
}
export const { MessageChannel } = globalThis;
export const parentPort = globalThis;
