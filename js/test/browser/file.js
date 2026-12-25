// The worker for one file of tests.
import { run } from "./test.js";

const file = location.search.slice(1);
await import(`../${file}.test.mjs`);
await run(file);
postMessage("done");
