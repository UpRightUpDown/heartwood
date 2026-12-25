// The page: the visitor moves the hole, a worker cuts it, and the page draws the result.

import { connect } from "../../js/src/worker.js";
import { PLATE } from "./part.js";
import { View } from "./view.js";

const $ = (id) => document.getElementById(id);
const form = $("sizes");
const inputs = [...form.elements].filter((e) => e.name);

/** `123456.7` as "123 457 mm³", with thin spaces. */
function size(value, unit = "", digits = 0) {
  const text = value.toLocaleString("en", {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
  return text.replaceAll(",", "\u2009") + (unit && `\u00a0${unit}`);
}

function problem(...texts) {
  $("problem").replaceChildren(
    ...texts.map((text) => {
      const p = document.createElement("p");
      p.append(text);
      return p;
    }),
  );
  $("problem").hidden = !texts.length;
}

/** The last cuts as bars, the newest on the right. */
class History {
  #canvas = $("history");
  #times = [];
  add(time) {
    this.#times.push(time);
    if (this.#times.length > 72) this.#times.shift();
    this.draw();
  }
  draw() {
    const canvas = this.#canvas;
    const [w, h] = [canvas.clientWidth, canvas.clientHeight].map((v) => v * devicePixelRatio);
    [canvas.width, canvas.height] = [Math.round(w), Math.round(h)];
    const pen = canvas.getContext("2d");
    pen.fillStyle = getComputedStyle(canvas).color;
    const most = Math.max(...this.#times, 1);
    const step = w / 72;
    this.#times.forEach((time, i) => {
      const x = w - (this.#times.length - i) * step;
      const high = Math.max(devicePixelRatio, (time / most) * h);
      pen.fillRect(x, h - high, step * 0.7, high);
    });
    $("most").textContent = size(Math.max(0, ...this.#times), "ms", 1);
  }
}

function save(name, bytes, type) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes], { type }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

async function main() {
  // A cut takes some milliseconds. One that takes this long will not come back.
  const remote = connect(
    () => new Worker(new URL("part.worker.js", import.meta.url), { type: "module" }),
    { timeLimit: 10_000 },
  );
  await remote.ready();

  const hole = { x: -28, y: 6 };
  const history = new History();
  const values = () => Object.fromEntries(inputs.map((i) => [i.name, i.valueAsNumber]));
  const handle = () => {
    const { radius } = values();
    return { centre: [hole.x, hole.y, PLATE.floor], radius };
  };

  const view = new View(document.querySelector("main canvas"), {
    handle,
    move([x, y]) {
      const [w, d] = [PLATE.width / 2 + 5, PLATE.depth / 2 + 5];
      hole.x = Math.max(-w, Math.min(w, x));
      hole.y = Math.max(-d, Math.min(d, y));
      cut();
    },
    choose,
  });

  async function choose(ray) {
    const face = ray && (await remote.pick(...ray));
    view.select(face?.id ?? null);
    $("no-face").hidden = Boolean(face);
    $("face-numbers").hidden = !face;
    if (!face) return;
    const { kind, radius, minorRadius, area } = face;
    const rows = [["Kind", kind[0].toUpperCase() + kind.slice(1)]];
    if (radius) rows.push(["Radius", size(radius, "mm", 2)]);
    if (minorRadius) rows.push(["Tube", size(minorRadius, "mm", 2)]);
    rows.push(["Area", size(area, "mm²", 1)]);
    $("face-numbers").replaceChildren(
      ...rows.flatMap(([name, value]) => {
        const [dt, dd] = ["dt", "dd"].map((tag) => document.createElement(tag));
        dt.textContent = name;
        dd.textContent = value;
        return [dt, dd];
      }),
    );
  }

  async function cut() {
    for (const i of inputs) {
      const unit = i.dataset.unit ?? "\u00a0mm";
      i.previousElementSibling.textContent = `${i.value}${unit}`;
    }
    let result;
    try {
      // While one cut runs, only the newest place of the hole waits.
      result = await remote.latest.cut({ ...values(), ...hole });
    } catch (error) {
      if (error.name !== "HeartwoodError") throw error;
      // The last part stays on the screen.
      $("refused").textContent = `Refused here: ${error.message}.`;
      return;
    }
    if (!result) return;
    $("refused").textContent = "";
    choose(null);
    view.show(result.mesh, result.lines, result.walls);
    history.add(result.cutting);
    $("cut").textContent = size(result.cutting, "ms", 1);
    $("mesh").textContent = size(result.meshing, "ms", 1);
    $("triangles").textContent = size(result.mesh.indices.length / 3);
    $("count").textContent = size(result.faces);
    $("volume").textContent = size(result.volume, "mm³", 1);
  }

  form.addEventListener("input", cut);
  form.addEventListener("submit", (event) => event.preventDefault());
  $("step").addEventListener("click", async () =>
    save("strainer.step", await remote.file("step", { ...values(), ...hole }), "model/step"),
  );
  $("stl").addEventListener("click", async () =>
    save("strainer.stl", await remote.file("stl", { ...values(), ...hole }), "model/stl"),
  );
  new ResizeObserver(() => history.draw()).observe($("history"));

  view.look([0, 0, PLATE.height / 2], Math.hypot(PLATE.width, PLATE.depth) / 2);
  await cut();
  problem();
  [...inputs, $("step"), $("stl")].forEach((e) => (e.disabled = false));
  $("hint").hidden = false;
}

main().catch((error) => {
  console.error(error);
  if (error.message.startsWith("there is no WebAssembly module")) {
    const command = document.createElement("code");
    command.textContent = "node js/build.mjs --quick";
    problem("The kernel is not built yet. Run this in the project, then reload the page:", command);
  } else {
    problem(`The page cannot start: ${error.message}`);
  }
});
