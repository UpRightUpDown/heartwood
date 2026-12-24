// The page: sizes go in, a body comes out.

import { flange } from "./flange.js";
import { HeartwoodError, load } from "./heartwood.js";
import { View } from "./view.js";

const $ = (id) => document.getElementById(id);
const form = $("sizes");
const inputs = [...form.elements].filter((e) => e.name);

/** `123456.7` as "123 457 mm³", with thin spaces. */
function size(value, unit, digits = 0) {
  const text = value.toLocaleString("en", { maximumFractionDigits: digits });
  return `${text.replaceAll(",", "\u2009")}\u00a0${unit}`;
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

/** A command that breaks between its words only. */
function code(text) {
  const c = document.createElement("code");
  for (const word of text.split(" ")) {
    const span = document.createElement("span");
    span.textContent = word;
    c.append(span, " ");
  }
  return c;
}

const BUILD = code(
  "cargo build --profile web --target wasm32-unknown-unknown " +
    "--no-default-features -p heartwood-capi",
);

function save(name, bytes, type) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes], { type }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

async function main() {
  const kernel = await load(
    "../../target/wasm32-unknown-unknown/web/heartwood_capi.wasm",
    "heartwood_capi.wasm",
  );
  let body = null;
  const view = new View(
    document.querySelector("canvas"),
    (origin, direction) => body?.firstHit(origin, direction) ?? null,
    choose,
  );

  function choose(face) {
    view.select(face);
    $("no-face").hidden = face !== null;
    $("face-numbers").hidden = face === null;
    if (face === null) return;
    const { kind, radius, area } = body.face(face);
    const rows = [["Kind", kind[0].toUpperCase() + kind.slice(1)]];
    if (radius) rows.push(["Radius", size(radius, "mm", 2)]);
    rows.push(["Area", size(area, "mm²")]);
    $("face-numbers").replaceChildren(
      ...rows.flatMap(([name, value]) => {
        const [dt, dd] = ["dt", "dd"].map((tag) => document.createElement(tag));
        dt.textContent = name;
        dd.textContent = value;
        return [dt, dd];
      }),
    );
  }

  function rebuild() {
    const sizes = Object.fromEntries(inputs.map((i) => [i.name, i.valueAsNumber]));
    for (const i of inputs) {
      const unit = i.dataset.unit ?? "mm";
      i.previousElementSibling.textContent = unit ? `${i.value}\u00a0${unit}` : i.value;
    }
    const start = performance.now();
    const next = flange(kernel, sizes);
    const time = performance.now() - start;
    body?.free();
    body = next;
    choose(null);
    view.show(body.drawing(0.05), body.lines(0.05), [0, 0, 11], 53);
    const { volume, area } = body.mass;
    $("volume").textContent = size(volume, "mm³");
    $("area").textContent = size(area, "mm²");
    $("count").textContent = body.faces.length;
    $("time").textContent = size(time, "ms", 1);
  }

  const guarded = (work) => () => {
    try {
      work();
    } catch (error) {
      if (!(error instanceof HeartwoodError)) throw error;
      problem(`The kernel refused: ${error.message}`);
      return;
    }
    problem();
  };
  form.addEventListener("input", guarded(rebuild));
  form.addEventListener("submit", (event) => event.preventDefault());
  $("step").addEventListener(
    "click",
    guarded(() => save("flange.step", body.toSTEP("Flange"), "model/step")),
  );
  $("stl").addEventListener(
    "click",
    guarded(() => save("flange.stl", body.toSTL(0.01), "model/stl")),
  );
  guarded(rebuild)();
  [...inputs, $("step"), $("stl")].forEach((e) => (e.disabled = false));
  $("hint").hidden = false;
}

main().catch((error) => {
  console.error(error);
  if (error.message.startsWith("there is no WebAssembly module")) {
    problem("The kernel is not built yet. Run this in the project, then reload the page:", BUILD);
  } else {
    problem(`The page cannot start: ${error.message}`);
  }
});
