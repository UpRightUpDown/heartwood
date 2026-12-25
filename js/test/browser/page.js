// Runs each file of tests in a worker of its own, because a page may not wait for threads.
// The tests of the page itself follow.

import assert from "./assert-strict.js";
import { run, say, test } from "./test.js";
import { load } from "../../src/index.js";
import { connect } from "../../src/worker.js";

const FILES = ["kernel", "methods", "worker", "limits", "threads"];

for (const file of FILES) {
  await new Promise((resolve) => {
    const worker = new Worker(`file.js?${file}`, { type: "module", name: file });
    worker.onmessage = resolve;
    worker.onerror = (event) => {
      say({ file, name: "the file", state: "failed", text: event.message || "it did not start" }).then(resolve);
    };
  });
}

const until = async (ready, what) => {
  const end = Date.now() + 20_000;
  while (!ready()) {
    assert.ok(Date.now() < end, `waited too long for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
};

test("the kernel runs in the page itself", async () => {
  const kernel = await load();
  const part = kernel.block(40, 30, 10).subtract(kernel.cylinder(5, 10, [20, 15, 0]));
  assert.ok(Math.abs(part.volume - (12000 - 250 * Math.PI)) < 1e-6);
  assert.equal(part.mesh().positions.length % 3, 0);
  const image = await createImageBitmap(new Blob([part.image({ width: 64, height: 48 })], { type: "image/png" }));
  assert.deepEqual([image.width, image.height], [64, 48]);
  const picture = new DOMParser().parseFromString(part.draw({ view: "top" }).toSVG(), "image/svg+xml");
  assert.equal(picture.documentElement.localName, "svg");
  assert.equal(picture.querySelector("parsererror"), null);
});

test("a worker that is not there rejects its calls, and the next one tries again", async () => {
  let started = 0;
  const start = () => new Worker(++started === 1 ? "nothing-here.js" : "/js/test/part.worker.mjs", { type: "module" });
  const remote = connect(start);
  await assert.rejects(remote.live());
  assert.equal(await remote.live(), 0);
  remote.close();
});

test("the example cuts its part when a slider moves", async () => {
  const frame = document.createElement("iframe");
  frame.style = "width: 1000px; height: 700px";
  frame.src = "/examples/web/index.html";
  document.body.append(frame);
  const wrong = [];
  await until(() => frame.contentWindow?.location.pathname.includes("examples"), "the page");
  frame.contentWindow.addEventListener("error", (event) => wrong.push(event.message));
  frame.contentWindow.addEventListener("unhandledrejection", (event) => wrong.push(String(event.reason)));
  const says = (id) => frame.contentDocument.getElementById(id)?.textContent ?? "";
  const cut = () => /\d/.test(says("volume"));
  await until(cut, "the first cut");
  const first = says("volume");
  const slider = frame.contentDocument.querySelector("#sizes input[name=radius]");
  slider.value = String(Number(slider.value) - 3);
  slider.dispatchEvent(new Event("input", { bubbles: true }));
  await until(() => says("volume") !== first, "the second cut");
  assert.equal(says("refused"), "");
  assert.deepEqual(wrong, []);
  frame.remove();
});

await run("page");
await say({ state: "end" });
