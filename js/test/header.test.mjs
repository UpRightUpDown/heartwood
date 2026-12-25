// Compares the structures and functions of the package with `heartwood.h`.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { types } from "../src/index.js";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");
const header = (await read("../../crates/heartwood-capi/include/heartwood.h"))
  .replace(/\/\*.*?\*\//gs, " ");
const source = await read("../src/heartwood.js");

const camel = (name) => name.replace(/_(\w)/g, (_, c) => c.toUpperCase());
const sizes = { double: 8, int32_t: 4, uint32_t: 4, size_t: 4, uint64_t: 8 };
const structures = new Map();
for (const [, name, body] of header.matchAll(/typedef struct Hw(\w+) \{(.*?)\} Hw\1;/gs)) {
  let [at, align] = [0, 1];
  const fields = {};
  for (const [, type, list] of body.matchAll(/(?:const )?(\w+)\s+([^;]+);/g)) {
    for (const one of list.split(",")) {
      const [, pointer, field, counts] = one.trim().match(/^((?:\*\s*(?:const\s*)?)*)(\w+)(.*)$/);
      const part = structures.get(type.replace(/^Hw/, ""));
      const size = pointer ? 4 : (sizes[type] ?? part.size);
      const by = pointer ? 4 : (sizes[type] ?? part.align);
      at = Math.ceil(at / by) * by;
      fields[camel(field)] = at;
      at += [...counts.matchAll(/\[(\d+)\]/g)].reduce((n, [, c]) => n * c, size);
      align = Math.max(align, by);
    }
  }
  structures.set(name, { size: Math.ceil(at / align) * align, align, fields });
}

test("structures lie in memory as in the header", () => {
  assert.ok(structures.size > 20);
  for (const [name, type] of Object.entries(types)) {
    const real = structures.get(name);
    assert.ok(real, `the header has no Hw${name}`);
    assert.deepEqual([type.size, type.align], [real.size, real.align], name);
    if (type.places) assert.deepEqual(type.places, real.fields, name);
  }
});

test("the names of constants stand at their numbers", () => {
  const value = (name) => Number(header.match(new RegExp(`#define HW_${name} (\\d+)`))[1]);
  const errors = source.match(/const KINDS = \[(.*?)\]/s)[1].match(/[\w-]+/g);
  const same = { freed: "HANDLE" };
  errors.slice(1).forEach((kind, i) => {
    assert.equal(value(`ERROR_${same[kind] ?? kind.toUpperCase().replace("-", "_")}`), i + 1);
  });
  const lists = [
    [types.Face.fields.surface.fields.kind, { nurbs: "NURBS_SURFACE" }],
    [types.Curve.fields.kind, { nurbs: "NURBS_CURVE" }],
    [types.Place.fields.side, { boundary: "ON_BOUNDARY" }],
    [types.Closest.fields.kind, {}],
    [types.Distance.fields.clash, {}],
    [types.PictureLine.fields.kind, {}],
    [types.PictureLine.fields.shape, { nurbs: "NURBS_CURVE" }],
    [types.PictureLine.fields.on, {}],
    [types.FaceFilter.fields.kind, { nurbs: "NURBS_SURFACE" }],
    [types.EdgeFilter.fields.kind, { nurbs: "NURBS_CURVE" }],
    [types.EdgeFilter.fields.bend, {}],
    [types.StepOptions.fields.schema, {}],
    [types.StepOptions.fields.unit, { mm: "MILLIMETRES", cm: "CENTIMETRES", m: "METRES", in: "INCHES" }],
  ];
  for (const [{ names }, other] of lists)
    names.forEach((name, i) => assert.equal(value(other[name] ?? name.toUpperCase()), i, name));
  assert.equal(value("SUBTRACT"), 1);
  assert.equal(value("INTERSECT"), 2);
  assert.match(source, /const \[SUBTRACT, INTERSECT\] = \[1, 2\]/);
  assert.equal(value("PICTURE_SVG"), 0);
  assert.equal(value("PICTURE_DXF"), 1);
});

test("every function of the header has a place in the package", () => {
  // Those that need a file system, which a page does not have, and those for which
  // `kernel.call` is enough.
  const left = new Set([
    "hw_abi_version", "hw_boolean", "hw_subtract", "hw_subtract_all", "hw_intersect", "hw_profile_place", "hw_ray_hits", "hw_audit_boolean",
    "hw_vertex", "hw_mesh_face", "hw_mesh_view", "hw_mesh_range", "hw_mesh_measure",
    "hw_import_bytes", "hw_report_same", "hw_report_after", "hw_report_before",
    "hw_report_changed", "hw_report_runs", "hw_report_tolerance", "hw_report_then",
    "hw_versions_open", "hw_versions_count", "hw_versions_get", "hw_versions_append",
    "hw_mesh_save", "hw_step_save", "hw_import_load", "hw_import_save", "hw_native_save",
  ]);
  const all = [...header.matchAll(/HW_API [^;]*?\b(hw_\w+)\(/g)].map(([, name]) => name);
  assert.ok(all.length > 80);
  const used = new Set(source.match(/\bhw_\w+/g));
  for (const name of all) assert.notEqual(used.has(name), left.has(name), name);
  for (const name of [...used, ...left])
    assert.ok(all.includes(name) || /^hw_(de)?alloc$|^hw_memory_(full|limit)$/.test(name), `${name} is not in the header`);
});
