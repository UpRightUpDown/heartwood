// The worker for one file of tests.
import { run } from "./test.js";

// One test throws where nobody can catch it, and a page hears of that as well.
addEventListener("error", (event) => event.message.includes("in a timer") && event.preventDefault());

const file = location.search.slice(1);
await import(`../${file}.test.mjs`);
await run(file);
postMessage("done");
