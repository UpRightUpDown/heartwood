// Runs the tests of the package in a browser:
//
//   node test/browser/run.mjs [PROGRAM]
//
// PROGRAM is a browser, by default the first of Chrome and Chromium that is there. `CHROME`
// names one as well. Firefox works too. Nothing has to be installed besides.
//
// The files are those that Node runs. This server puts small modules in the place of the few
// that only Node has, and the page sends back what each test said. `HEARTWOOD_WASM` names
// another module than the one of the package.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("../../..", import.meta.url));
/** The browser has no answer for longer than this many seconds. */
const PATIENCE = 120;
const TYPES = {
  ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript",
  ".wasm": "application/wasm", ".css": "text/css",
};

function browser() {
  const names = [process.argv[2] ?? process.env.CHROME ?? []].flat();
  if (names.length) return names[0];
  const works = (name) => spawnSync(name, ["--version"], { stdio: "ignore" }).status === 0;
  const found = [
    "google-chrome", "chromium", "chromium-browser", "/opt/pw-browsers/chromium",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  ].find(works);
  if (!found) throw new Error("there is no Chrome here. Name a browser as the argument");
  return found;
}

let finish;
let last = Date.now();
const done = new Promise((resolve) => (finish = resolve));
const counts = { passed: 0, failed: 0, skipped: 0 };

function hear({ file, name, state, text }) {
  last = Date.now();
  if (state === "end") return finish();
  counts[state]++;
  if (state === "failed") console.log(`FAILED ${file}: ${name}\n${text}\n`);
  else console.log(`${state === "passed" ? "ok" : "skipped"} ${file}: ${name}`);
}

const server = createServer(async (request, response) => {
  if (request.method === "POST") {
    let text = "";
    for await (const part of request) text += part;
    response.end();
    return hear(JSON.parse(text));
  }
  const path = normalize(decodeURIComponent(new URL(request.url, "http://x").pathname));
  const { HEARTWOOD_WASM: other } = process.env;
  const file = other && path === "/js/dist/heartwood.wasm" ? other : join(ROOT, path);
  try {
    let bytes = await readFile(file);
    if (path.startsWith("/js/test/") && path.endsWith(".mjs"))
      bytes = bytes.toString().replace(/"node:([\w/]+)"/g, (_, name) => `"/js/test/browser/${name.replaceAll("/", "-")}.js"`);
    response.writeHead(200, {
      "content-type": TYPES[extname(path)] ?? "application/octet-stream",
      // Without these there is no memory for several threads.
      "cross-origin-opener-policy": "same-origin",
      "cross-origin-embedder-policy": "require-corp",
      "cache-control": "no-store",
    });
    response.end(bytes);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const address = `http://127.0.0.1:${server.address().port}/js/test/browser/index.html`;

const program = browser();
const profile = mkdtempSync(join(tmpdir(), "heartwood-browser-"));
const options = /firefox/i.test(program)
  ? ["--headless", "--profile", profile, address]
  : [
      "--headless", `--user-data-dir=${profile}`, "--no-first-run", "--no-sandbox",
      "--js-flags=--expose-gc", "--enable-unsafe-swiftshader", address,
    ];
const running = spawn(program, options, { stdio: "ignore" });
running.on("error", (error) => {
  console.log(String(error));
  finish();
});
const watch = setInterval(() => {
  if (Date.now() - last < 1000 * PATIENCE) return;
  counts.failed++;
  console.log(`FAILED: the browser has said nothing for ${PATIENCE} seconds`);
  finish();
}, 1000);

await done;
clearInterval(watch);
const ended = new Promise((resolve) => running.once("exit", resolve));
if (running.exitCode === null && running.kill()) await ended;
server.close();
server.closeAllConnections();
if (existsSync(profile)) rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
console.log(`${program}: ${counts.passed} passed, ${counts.failed} failed, ${counts.skipped} skipped`);
process.exitCode = counts.failed || counts.passed < 50 ? 1 : 0;
