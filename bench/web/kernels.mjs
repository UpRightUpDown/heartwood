// The kernels of the benchmark. Each one starts its module and gives the functions
// that `case.mjs` calls. A kernel leaves out what it cannot do.
//
// `make` gets a solid of `cases.json`. Its place is not timed. All other functions
// are timed as a whole, with everything that a page has to do for a call: lists of
// tools, copies of the triangles, and temporary objects that have to be deleted.

import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { frame, turn } from "./frame.mjs";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const DEGREES = 180 / Math.PI;
/** Segments to a circle for kernels that only know triangles, as in `bench/baselines`. */
const SEGMENTS = 128;

/** The module of the package. `HEARTWOOD_WASM` names another one, to compare two builds. */
const HEARTWOOD = process.env.HEARTWOOD_WASM ?? here("../../js/dist/heartwood.wasm");

export const KERNELS = {
  heartwood: {
    title: "Heartwood",
    exact: true,
    files: [HEARTWOOD, ...["index.js", "heartwood.js", "layout.js"].map((f) => here(`../../js/src/${f}`))],
    async start() {
      const { load } = await import("../../js/src/index.js");
      const k = await load(readFileSync(HEARTWOOD));
      const primitive = {
        block: (s, at) => k.block(...s.size, at),
        cylinder: (s, at) => k.cylinder(s.r, s.h, at),
        cone: (s, at) => k.cone(s.r0, s.r1, s.h, at),
        sphere: (s, at) => k.sphere(s.r, at),
        torus: (s, at) => k.torus(s.major, s.minor, at),
      };
      return {
        kinds: Object.keys(primitive),
        make(s) {
          const f = frame(s);
          return primitive[s.kind](s, { origin: f.at, z: f.z, x: f.x });
        },
        union: (a, b) => a.union(b),
        common: (a, b) => a.intersect(b),
        cut: (a, b) => a.subtract(b),
        cutAll: (a, tools) => a.subtract(...tools),
        unionAll: (all) => k.union(all),
        volume: (a) => a.volume,
        mesh: (a, chord, angle) => a.mesh({ chord, angle }),
        save: (a) => a.toSTEP(),
        load: (bytes) => k.read(bytes).parts[0].body,
        section: (a, origin, normal) => a.section({ origin, normal }),
        areaOf: (cut) => cut.area,
        free: (a) => a.free(),
      };
    },
  },

  "occt-wasm": {
    title: "OpenCASCADE 8, occt-wasm 5.28.0",
    exact: true,
    files: ["dist/occt-wasm.wasm", "dist/occt-wasm.js", "dist/index.js"].map((f) => here(`node_modules/occt-wasm/${f}`)),
    async start() {
      const { OcctKernel } = await import("occt-wasm");
      const k = await OcctKernel.init();
      const primitive = {
        block: (s) => k.makeBox(...s.size),
        cylinder: (s) => k.makeCylinder(s.r, s.h),
        cone: (s) => k.makeCone(s.r0, s.r1, s.h),
        sphere: (s) => k.makeSphere(s.r),
        torus: (s) => k.makeTorus(s.major, s.minor),
      };
      return {
        kinds: Object.keys(primitive),
        make(s) {
          const plain = primitive[s.kind](s);
          const placed = k.transform(plain, frame(s).rows.flat());
          k.release(plain);
          return placed;
        },
        union: (a, b) => k.fuse(a, b),
        common: (a, b) => k.common(a, b),
        cut: (a, b) => k.cut(a, b),
        cutAll: (a, tools) => k.cutAll(a, tools),
        unionAll: (all) => k.fuseAll(all),
        volume: (a) => k.getVolume(a),
        mesh(a, linearDeflection, angularDeflection) {
          const m = k.tessellate(a, { linearDeflection, angularDeflection });
          return { positions: m.positions, indices: m.indices };
        },
        save: (a) => k.exportStep(a),
        load: (bytes) => k.importStep(new TextDecoder().decode(bytes)),
        // It gives curves, and no area.
        section: (a, [x, y, z], [u, v, w]) => k.sectionPlane(a, { x, y, z }, { x: u, y: v, z: w }),
        free: (a) => k.release(a),
      };
    },
  },

  "opencascade.js": {
    title: "OpenCASCADE 7, opencascade.js 2.0.0-beta",
    exact: true,
    files: ["opencascade.full.wasm", "opencascade.full.js"].map((f) => here(`node_modules/opencascade.js/dist/${f}`)),
    async start() {
      const oc = await (await import("opencascade.js/dist/node.js")).default({ module: { print() {} } });
      const progress = new oc.Message_ProgressRange_1();
      // Embind objects live until they are deleted.
      const using = (work) => {
        const all = [];
        const keep = (o) => (all.push(o), o);
        try {
          return work(keep);
        } finally {
          for (const o of all.reverse()) o.delete();
        }
      };
      const shape = (make) => using((keep) => {
        const made = keep(make(keep));
        const out = made.Shape();
        if (out.IsNull()) throw new Error("no result");
        return out;
      });
      const list = (keep, shapes) => {
        const out = keep(new oc.TopTools_ListOfShape_1());
        for (const s of shapes) out.Append_1(s);
        return out;
      };
      const many = (Kind, args, tools) => shape((keep) => {
        const made = new Kind();
        made.SetArguments(list(keep, args));
        made.SetTools(list(keep, tools));
        made.Build(progress);
        return made;
      });
      const primitive = {
        block: (s) => new oc.BRepPrimAPI_MakeBox_2(...s.size),
        cylinder: (s) => new oc.BRepPrimAPI_MakeCylinder_1(s.r, s.h),
        cone: (s) => new oc.BRepPrimAPI_MakeCone_1(s.r0, s.r1, s.h),
        sphere: (s) => new oc.BRepPrimAPI_MakeSphere_1(s.r),
        torus: (s) => new oc.BRepPrimAPI_MakeTorus_1(s.major, s.minor),
      };
      return {
        kinds: Object.keys(primitive),
        make: (s) => using((keep) => {
          const plain = keep(shape(() => primitive[s.kind](s)));
          const to = keep(new oc.gp_Trsf_1());
          to.SetValues(...frame(s).rows.flat());
          return shape(() => new oc.BRepBuilderAPI_Transform_2(plain, to, false));
        }),
        union: (a, b) => shape(() => new oc.BRepAlgoAPI_Fuse_3(a, b, progress)),
        common: (a, b) => shape(() => new oc.BRepAlgoAPI_Common_3(a, b, progress)),
        cut: (a, b) => shape(() => new oc.BRepAlgoAPI_Cut_3(a, b, progress)),
        cutAll: (a, tools) => many(oc.BRepAlgoAPI_Cut_1, [a], tools),
        unionAll: ([first, ...rest]) => many(oc.BRepAlgoAPI_Fuse_1, [first], rest),
        volume: (a) => using((keep) => {
          const g = keep(new oc.GProp_GProps_1());
          oc.BRepGProp.VolumeProperties_1(a, g, false, false, false);
          return g.Mass();
        }),
        mesh: (a, chord, angle) => using((keep) => {
          keep(new oc.BRepMesh_IncrementalMesh_2(a, chord, false, angle, false));
          const positions = [];
          const indices = [];
          const faces = keep(new oc.TopExp_Explorer_2(a, oc.TopAbs_ShapeEnum.TopAbs_FACE, oc.TopAbs_ShapeEnum.TopAbs_SHAPE));
          for (; faces.More(); faces.Next()) {
            const face = keep(oc.TopoDS.Face_1(faces.Current()));
            const place = keep(new oc.TopLoc_Location_1());
            const handle = keep(oc.BRep_Tool.Triangulation(face, place, 0));
            if (handle.IsNull()) throw new Error("a face has no triangles");
            const t = handle.get();
            const to = keep(place.Transformation());
            const first = positions.length / 3 - 1;
            for (let i = 1; i <= t.NbNodes(); i++) {
              const node = t.Node(i);
              const p = node.Transformed(to);
              positions.push(p.X(), p.Y(), p.Z());
              p.delete();
              node.delete();
            }
            const back = face.Orientation_1() === oc.TopAbs_Orientation.TopAbs_REVERSED;
            for (let i = 1; i <= t.NbTriangles(); i++) {
              const n = t.Triangle(i);
              const [p, q, r] = [n.Value(1), n.Value(2), n.Value(3)];
              indices.push(first + p, first + (back ? r : q), first + (back ? q : r));
              n.delete();
            }
          }
          return { positions: Float32Array.from(positions), indices: Uint32Array.from(indices) };
        }),
        save: (a) => using((keep) => {
          const w = keep(new oc.STEPControl_Writer_1());
          w.Transfer(a, oc.STEPControl_StepModelType.STEPControl_AsIs, true, progress);
          w.Write("/out.step");
          return oc.FS.readFile("/out.step");
        }),
        load: (bytes) => using((keep) => {
          oc.FS.writeFile("/in.step", bytes);
          const r = keep(new oc.STEPControl_Reader_1());
          r.ReadFile("/in.step");
          r.TransferRoots(progress);
          return r.OneShape();
        }),
        free: (a) => a.delete(),
      };
    },
  },

  libcascade: {
    title: "OpenCASCADE 8, libcascade 3.1.0",
    exact: true,
    files: ["opencascade_single.wasm", "opencascade_single.js", "init.single.js"].map((f) => here(`node_modules/libcascade/dist/${f}`)),
    async start() {
      const { createInstance } = await import("libcascade/single/init");
      const oc = await createInstance();
      const progress = new oc.Message_ProgressRange();
      const using = (work) => {
        const all = [];
        const keep = (o) => (all.push(o), o);
        try {
          return work(keep);
        } finally {
          for (const o of all.reverse()) o.delete();
        }
      };
      const shape = (make) => using((keep) => {
        const out = keep(make(keep)).Shape();
        if (out.IsNull()) throw new Error("no result");
        return out;
      });
      const combine = (Kind, args, tools) => shape((keep) => {
        const made = new Kind();
        const list = (shapes) => {
          const out = keep(new oc.NCollection_List_TopoDS_Shape());
          for (const s of shapes) out.Append(s);
          return out;
        };
        made.SetArguments(list(args));
        made.SetTools(list(tools));
        // Nobody asks for what became of each face, and no input is inside out.
        made.SetToFillHistory(false);
        made.SetCheckInverted(false);
        made.Build(progress);
        return made;
      });
      const primitive = {
        block: (s) => new oc.BRepPrimAPI_MakeBox(...s.size),
        cylinder: (s) => new oc.BRepPrimAPI_MakeCylinder(s.r, s.h),
        cone: (s) => new oc.BRepPrimAPI_MakeCone(s.r0, s.r1, s.h),
        sphere: (s) => new oc.BRepPrimAPI_MakeSphere(s.r),
        torus: (s) => new oc.BRepPrimAPI_MakeTorus(s.major, s.minor),
      };
      return {
        kinds: Object.keys(primitive),
        make: (s) => using((keep) => {
          const plain = keep(shape(() => primitive[s.kind](s)));
          const to = keep(new oc.gp_Trsf());
          to.SetValues(...frame(s).rows.flat());
          return shape(() => new oc.BRepBuilderAPI_Transform(plain, to, false));
        }),
        union: (a, b) => combine(oc.BRepAlgoAPI_Fuse, [a], [b]),
        common: (a, b) => combine(oc.BRepAlgoAPI_Common, [a], [b]),
        cut: (a, b) => combine(oc.BRepAlgoAPI_Cut, [a], [b]),
        cutAll: (a, tools) => combine(oc.BRepAlgoAPI_Cut, [a], tools),
        unionAll: ([first, ...rest]) => combine(oc.BRepAlgoAPI_Fuse, [first], rest),
        volume: (a) => using((keep) => {
          const g = keep(new oc.GProp_GProps());
          oc.BRepGProp.VolumeProperties(a, g, false, false, false);
          return g.Mass();
        }),
        // A file in the memory of the module is one call, and faster than point by point.
        mesh: (a, chord, angle) => using((keep) => {
          keep(new oc.BRepMesh_IncrementalMesh(a, chord, false, angle, false));
          if (!oc.StlAPI.Write(a, "/out.stl", false)) throw new Error("no triangles");
          const bytes = oc.FS.readFile("/out.stl");
          const view = new DataView(bytes.buffer, bytes.byteOffset);
          const count = view.getUint32(80, true);
          const positions = new Float32Array(9 * count);
          for (let i = 0; i < count; i++)
            for (let j = 0; j < 9; j++) positions[9 * i + j] = view.getFloat32(96 + 50 * i + 4 * j, true);
          return { positions, indices: Uint32Array.from({ length: 3 * count }, (_, i) => i) };
        }),
        save: (a) => using((keep) => {
          const w = keep(new oc.STEPControl_Writer());
          w.Transfer(a, oc.STEPControl_StepModelType.STEPControl_AsIs, true, progress);
          w.Write("/out.step");
          return oc.FS.readFile("/out.step");
        }),
        load: (bytes) => using((keep) => {
          oc.FS.writeFile("/in.step", bytes);
          const r = keep(new oc.STEPControl_Reader());
          r.ReadFile("/in.step");
          r.TransferRoots(progress);
          return r.OneShape();
        }),
        // Curves, and no area.
        section: (a, origin, normal) => using((keep) => {
          const [at, way] = [keep(new oc.gp_Pnt(...origin)), keep(new oc.gp_Dir(...normal))];
          const made = keep(new oc.BRepAlgoAPI_Section(a, keep(new oc.gp_Pln(at, way)), false));
          made.SetToFillHistory(false);
          made.Build(progress);
          return made.Shape();
        }),
        free: (a) => a.delete(),
      };
    },
  },

  margo: {
    title: "Margo, @margoengine/brep 1.0.1 (plain JavaScript)",
    exact: true,
    files: [here("node_modules/@margoengine/brep/dist/index.js")],
    async start() {
      const { model, parseSTEP } = await import("@margoengine/brep");
      // Its lengths are metres.
      const mm = 1e-3;
      const primitive = {
        block: (s, at) => model.box("a", s.size.map((v) => v * mm), at),
        cylinder: (s, at) => model.cylinder("a", s.r * mm, s.h * mm, at),
        cone: (s, at) => model.cone("a", s.r0 * mm, s.r1 * mm, s.h * mm, at),
        sphere: (s, at) => model.sphere("a", s.r * mm, at),
        torus: (s, at) => model.torus("a", s.major * mm, s.minor * mm, at),
      };
      // Faces have names, and no two of them may be the same.
      let count = 0;
      const combine = (op) => (a, b) => model.boolean(`r${++count}`, op, a, b);
      const each = (op) => (first, rest) => rest.reduce(combine(op), first);
      return {
        kinds: Object.keys(primitive),
        make(s) {
          const { at, x, y, z } = frame(s);
          const made = primitive[s.kind](s, { origin: at.map((v) => v * mm), x, y, z });
          return made;
        },
        union: combine("union"),
        common: combine("intersect"),
        cut: combine("subtract"),
        cutAll: each("subtract"),
        unionAll: ([first, ...rest]) => each("union")(first, rest),
        volume: (a) => model.massProperties(a).volume / mm ** 3,
        mesh(a, chord, angle) {
          const { meshes: [m] } = model.meshBodies([a], { deflection: chord * mm, angle });
          return { positions: m.positions.map((v) => (v * m.unit) / mm), indices: m.indices };
        },
        save: (a) => model.bodiesToSTEP([a]),
        load(bytes) {
          const { bodies: [first, ...more], problems } = model.bodiesFromSTEP(parseSTEP(bytes));
          if (!first || more.length) throw new Error(problems[0]?.problem ?? "not one solid");
          return first;
        },
        free() {},
      };
    },
  },

  brepkit: {
    title: "brepkit 4.12.12",
    exact: true,
    files: ["brepkit_wasm_bg.wasm", "brepkit_wasm_bg.js"].map((f) => here(`node_modules/brepkit-wasm/${f}`)),
    async start() {
      const { BrepKernel } = (await import("brepkit-wasm")).default;
      const k = new BrepKernel();
      const primitive = {
        block: (s) => k.makeBox(...s.size),
        cylinder: (s) => k.makeCylinder(s.r, s.h),
        cone: (s) => k.makeCone(s.r0, s.r1, s.h),
        sphere: (s) => k.makeSphere(s.r, 64),
        torus: (s) => k.makeTorus(s.major, s.minor, 64),
      };
      // Its solids live in one table that only a checkpoint can shorten.
      k.checkpoint();
      return {
        kinds: Object.keys(primitive),
        make: (s) => k.copyAndTransformSolid(primitive[s.kind](s), [...frame(s).rows.flat(), 0, 0, 0, 1]),
        union: (a, b) => k.fuse(a, b),
        common: (a, b) => k.intersect(a, b),
        cut: (a, b) => k.cut(a, b),
        cutAll: (a, tools) => k.compoundCut(a, tools),
        unionAll: (all) => k.fuseAll(all),
        volume: (a) => k.volume(a, 1e-3),
        mesh(a, chord, angle) {
          const m = k.tessellateSolid(a, chord, angle);
          const out = { positions: m.positions, indices: m.indices };
          m.free();
          return out;
        },
        save: (a) => k.exportStep(a),
        load(bytes) {
          const [first, ...more] = k.importStep(bytes);
          if (first === undefined || more.length) throw new Error("not one solid");
          return first;
        },
        section: (a, origin, normal) => k.section(a, ...origin, ...normal),
        areaOf: (faces) => [...faces].reduce((sum, face) => sum + k.faceArea(face, 1e-6), 0),
        free() {},
        reset: () => k.restore(0),
      };
    },
  },

  formcad: {
    title: "solidcore, formcad 0.40.0",
    exact: true,
    files: ["formcad_bg.wasm", "formcad.js"].map((f) => here(`node_modules/formcad/pkg/${f}`)),
    async start() {
      const m = await import("formcad/pkg/formcad.js");
      await m.default({ module_or_path: readFileSync(here("node_modules/formcad/pkg/formcad_bg.wasm")) });
      const S = m.WasmSolid;
      const primitive = {
        block: (s) => S.makeBox(0, 0, 0, ...s.size),
        cylinder: (s) => S.makeCylinder(0, 0, 0, s.r, s.h),
        cone: (s) => S.makeCone(0, 0, 0, s.r0, s.r1, s.h),
        sphere: (s) => S.makeSphere(0, 0, 0, s.r),
        torus: (s) => S.makeTorus(0, 0, 0, s.major, s.minor),
      };
      // It has no call for several tools at once, so a page has to loop.
      const each = (op) => (first, rest) => {
        let now = first;
        for (const tool of rest) {
          const next = now[op](tool);
          if (now !== first) now.free();
          now = next;
        }
        return now;
      };
      return {
        kinds: Object.keys(primitive),
        make(s) {
          const f = frame(s);
          let now = primitive[s.kind](s);
          const then = (next) => (now.free(), (now = next));
          if (!f.plain) {
            const { axis, angle } = turn(f);
            then(now.rotate(0, 0, 0, ...axis, angle));
          }
          return then(now.translate(...f.at));
        },
        union: (a, b) => a.union(b),
        common: (a, b) => a.intersect(b),
        cut: (a, b) => a.subtract(b),
        cutAll: each("subtract"),
        unionAll: ([first, ...rest]) => each("union")(first, rest),
        volume: (a) => JSON.parse(a.measureJson()).volume,
        mesh(a, chord) {
          const t = a.tessellate(chord);
          const out = { positions: t.positions, indices: t.indices };
          t.free();
          return out;
        },
        save: (a) => a.exportStep(),
        load(bytes) {
          const [first, ...more] = m.importStep(new TextDecoder().decode(bytes));
          if (!first || more.length) throw new Error("not one solid");
          return first;
        },
        free: (a) => a.free(),
      };
    },
  },

  golf: {
    title: "Golf, golf-js 0.3.6",
    exact: true,
    files: ["golf_js_bg.wasm", "golf_js.js"].map((f) => here(`node_modules/@design-once/golf-js/${f}`)),
    async start() {
      const m = await import("@design-once/golf-js");
      await m.default({ module_or_path: readFileSync(here("node_modules/@design-once/golf-js/golf_js_bg.wasm")) });
      const { Part, Location } = m;
      const list = (parts) => {
        const out = new m.PartList();
        for (const p of parts) out.push(p);
        return out;
      };
      const primitive = {
        block: (s, at) => Part.cuboid(...s.size, at),
        cylinder: (s, at) => Part.cylinder(s.r, s.h, at),
        cone: (s, at) => Part.cone(s.r0, s.r1, s.h, at),
        sphere: (s, at) => Part.sphere(s.r, at),
        torus: (s, at) => Part.torus(s.major, s.minor, at),
      };
      return {
        kinds: Object.keys(primitive),
        make(s) {
          // Its solids are centred on their place.
          const f = frame(s);
          const middle = s.size ? s.size.map((v) => v / 2) : [0, 0, (s.h ?? 0) / 2];
          const p = f.rows.map((r) => r[3] + r[0] * middle[0] + r[1] * middle[1] + r[2] * middle[2]);
          let at = Location.translation(...p);
          if (!f.plain) {
            const { axis, angle } = turn(f);
            at = at.mul(Location.about(new m.Axis(new Float64Array(3), Float64Array.from(axis)), angle * DEGREES));
          }
          return primitive[s.kind](s, at);
        },
        union: (a, b) => Part.union(list([a, b])),
        common: (a, b) => Part.intersection(a, b),
        cut: (a, b) => Part.difference(a, list([b])),
        cutAll: (a, tools) => Part.difference(a, list(tools)),
        unionAll: (all) => Part.union(list(all)),
        volume: (a) => a.volume(),
        mesh(a, chord, angle) {
          const t = a.mesh(chord, angle * DEGREES);
          const out = { positions: t.points(), indices: t.triangles() };
          t.free();
          return out;
        },
        save: (a) => m.export_step(list([a])),
        load(bytes) {
          const read = m.import_step(bytes);
          if (read.num_parts() !== 1) throw new Error("not one solid");
          const part = read.fork_part(0);
          read.free();
          return part;
        },
        free: (a) => a.free(),
      };
    },
  },

  manifold: {
    title: "Manifold 4.0.0 (triangles)",
    exact: false,
    files: ["manifold.wasm", "manifold.js"].map((f) => here(`node_modules/manifold-3d/${f}`)),
    async start() {
      const m = await (await import("manifold-3d")).default();
      m.setup();
      const { Manifold } = m;
      const primitive = {
        block: (s) => Manifold.cube(s.size),
        cylinder: (s) => Manifold.cylinder(s.h, s.r, s.r, SEGMENTS),
        cone: (s) => Manifold.cylinder(s.h, s.r0, s.r1, SEGMENTS),
        sphere: (s) => Manifold.sphere(s.r, SEGMENTS),
      };
      // It works only when somebody asks for the result, so ask.
      const done = (a) => {
        if (a.status() !== "NoError") throw new Error(a.status());
        return a;
      };
      return {
        kinds: Object.keys(primitive),
        make(s) {
          const [x, y, z] = frame(s).rows;
          const columns = [0, 1, 2, 3].flatMap((i) => [x[i], y[i], z[i], i === 3 ? 1 : 0]);
          return done(primitive[s.kind](s).transform(columns));
        },
        union: (a, b) => done(a.add(b)),
        common: (a, b) => done(a.intersect(b)),
        cut: (a, b) => done(a.subtract(b)),
        cutAll: (a, tools) => done(Manifold.difference([a, ...tools])),
        unionAll: (all) => done(Manifold.union(all)),
        volume: (a) => a.volume(),
        free: (a) => a.delete(),
      };
    },
  },

  jscad: {
    title: "JSCAD 2.13.0 (triangles, plain JavaScript)",
    exact: false,
    files: [here("node_modules/@jscad/modeling/dist/jscad-modeling.min.js")].filter(existsSync),
    async start() {
      const m = (await import("@jscad/modeling")).default;
      const { booleans, primitives, measurements, transforms } = m;
      const primitive = {
        block: (s) => primitives.cuboid({ size: s.size, center: s.size.map((v) => v / 2) }),
        cylinder: (s) => primitives.cylinder({ radius: s.r, height: s.h, segments: SEGMENTS, center: [0, 0, s.h / 2] }),
        cone: (s) =>
          primitives.cylinderElliptic({
            startRadius: [s.r0, s.r0],
            endRadius: [s.r1, s.r1],
            height: s.h,
            segments: SEGMENTS,
            center: [0, 0, s.h / 2],
          }),
        sphere: (s) => primitives.sphere({ radius: s.r, segments: SEGMENTS }),
      };
      return {
        kinds: Object.keys(primitive),
        make(s) {
          const [x, y, z] = frame(s).rows;
          const columns = [0, 1, 2, 3].flatMap((i) => [x[i], y[i], z[i], i === 3 ? 1 : 0]);
          const placed = transforms.transform(columns, primitive[s.kind](s));
          // It moves the points only when somebody asks for them.
          m.geometries.geom3.toPolygons(placed);
          return placed;
        },
        union: (a, b) => booleans.union(a, b),
        common: (a, b) => booleans.intersect(a, b),
        cut: (a, b) => booleans.subtract(a, b),
        cutAll: (a, tools) => booleans.subtract(a, ...tools),
        unionAll: (all) => booleans.union(...all),
        volume: (a) => measurements.measureVolume(a),
        free() {},
      };
    },
  },
};
