import { choice, refuse, show } from "./args.js";

// How values lie in the memory of the module. `test/header.mjs` compares the
// structures with `heartwood.h`.

const plain = (bytes, get, set, Array) => ({
  size: bytes,
  align: bytes,
  /** What stands for a value that is left out. */
  none: 0,
  Array,
  read: (view, at) => view[get](at, true),
  write: (memory, at, value) => memory.view[set](at, value, true),
});
export const f64 = plain(8, "getFloat64", "setFloat64", Float64Array);
export const u32 = plain(4, "getUint32", "setUint32", Uint32Array);
export const i32 = plain(4, "getInt32", "setInt32", Int32Array);
/** Numbers beyond 2^53 come back as a `bigint`, because a number would lose digits. */
export const u64 = {
  size: 8,
  align: 8,
  read(view, at) {
    const value = view.getBigUint64(at, true);
    return value <= Number.MAX_SAFE_INTEGER ? Number(value) : value;
  },
};
/** 0 or 1. */
export const flag = { ...i32, read: (view, at) => view.getInt32(at, true) !== 0 };
/** The number of a face, edge or vertex, or null where C has `HW_NONE`. */
export const id = {
  ...u32,
  read(view, at) {
    const value = view.getUint32(at, true);
    return value === 0xffffffff ? null : value;
  },
};
/** A pointer. A string, an array or an object of the kernel gets a place of its own. */
export const pointer = {
  ...u32,
  none: null,
  write(memory, at, value) {
    // A number would become an address, wherever it leads.
    if (["number", "bigint", "boolean"].includes(typeof value)) refuse(`a text or a list is needed, not ${show(value)}`);
    const target = memory.place(value);
    memory.view.setUint32(at, target, true);
  },
};
/** One of some names, which C knows by their places in the list. */
export const oneOf = (...names) => ({
  ...i32,
  none: undefined,
  names,

  read: (view, at) => names[view.getInt32(at, true)],
  write(memory, at, value, name) {
    memory.view.setInt32(at, choice(value, names, name ?? "a constant"), true);
  },
});
/** The same in a filter, where nothing stands for any of them. */
export const anyOf = (...names) => {
  const one = oneOf(...names);
  const write = (memory, at, value, name) =>
    value === undefined ? memory.view.setInt32(at, -1, true) : one.write(memory, at, value, name);
  return { ...one, write };
};

export const array = (type, count) => ({
  size: type.size * count,
  align: type.align,
  read(view, at) {
    const values = [];
    for (let i = 0; i < count; i++) values.push(type.read(view, at + i * type.size));
    return values;
  },
  write(memory, at, values) {
    for (let i = 0; i < count; i++) type.write(memory, at + i * type.size, values?.[i] ?? type.none);
  },
});

export function struct(fields) {
  const places = {};
  let [size, align] = [0, 1];
  const round = (to) => (size = Math.ceil(size / to) * to);
  const all = Object.entries(fields).map(([name, type]) => {
    const at = round(type.align);
    places[name] = at;
    size += type.size;
    align = Math.max(align, type.align);
    return [name, type, at];
  });
  round(align);
  return {
    size,
    align,
    places,
    fields,
    read(view, at) {
      const value = {};
      for (const [name, type, by] of all) value[name] = type.read(view, at + by);
      return value;
    },
    write(memory, at, value) {
      for (const [name, type, by] of all) type.write(memory, at + by, value?.[name] ?? type.none, `\`${name}\``);
    },
  };
}

const vec2 = array(f64, 2);
const vec3 = array(f64, 3);
const box = struct({ min: vec3, max: vec3 });
const frame = struct({ origin: vec3, z: vec3, x: vec3 });
const curveKinds = ["line", "circle", "ellipse", "parabola", "hyperbola", "intersection", "nurbs"];
const surfaceKinds = ["plane", "cylinder", "cone", "sphere", "torus", "nurbs"];
const place = oneOf("nothing", "face", "edge", "vertex");
export const clashNames = oneOf("apart", "touch", "overlap", "unclear");
const distance = struct({
  distance: f64,
  clash: clashNames,
  points: array(vec3, 2),
  kinds: array(place, 2),
  ids: array(id, 2),
});
const curve = struct({
  kind: oneOf(...curveKinds),
  frame,
  radius: f64,
  minorRadius: f64,
  focal: f64,
});

/** The structures of the header by their names in C, without the `Hw`. */
export const types = {
  Vec2: vec2,
  Vec3: vec3,
  Box: box,
  Frame: frame,
  Transform: struct({ m: array(array(f64, 4), 3) }),
  Hole: struct({
    diameter: f64,
    depth: f64,
    counterboreDiameter: f64,
    counterboreDepth: f64,
    countersinkDiameter: f64,
    countersinkAngle: f64,
  }),
  Draw: struct({ kind: i32, turn: i32, v: array(f64, 7) }),
  Step: struct({ kind: i32, unused: i32, v: array(f64, 6) }),
  Mass: struct({
    volume: f64,
    area: f64,
    centroid: vec3,
    inertia: array(vec3, 3),
    error: f64,
  }),
  Place: struct({ side: oneOf("outside", "inside", "boundary"), face: id }),
  Closest: struct({ point: vec3, distance: f64, kind: place, id }),
  Hit: struct({ t: f64, point: vec3, face: id, enters: flag }),
  Distance: distance,
  Pair: struct({ a: u32, b: u32, distance }),
  Counts: struct({ faces: u32, edges: u32, vertices: u32 }),
  Vertex: struct({ id: u32, point: vec3, tolerance: f64 }),
  Face: struct({
    surface: struct({
      kind: oneOf(...surfaceKinds),
      frame,
      radius: f64,
      minorRadius: f64,
      halfAngle: f64,
    }),
    outward: flag,
    loops: u32,
    tag: u64,
    bounds: box,
  }),
  Fin: struct({ edge: u32, loop: u32, forward: flag }),
  Curve: curve,
  Edge: struct({
    curve,
    start: vec3,
    end: vec3,
    vertices: array(id, 2),
    faces: array(id, 2),
    bounds: box,
  }),
  Drawing: struct({
    positions: u32,
    normals: u32,
    faces: u32,
    vertexCount: u32,
    indices: u32,
    indexCount: u32,
  }),
  SectionCurve: struct({ curve, start: vec3, end: vec3, face: u32, outline: u32, hole: flag }),
  StepOptions: struct({
    name: pointer,
    time: pointer,
    tolerance: f64,
    schema: oneOf("AP214", "AP242"),
    unit: oneOf("mm", "cm", "m", "in"),
    names: pointer,
  }),
  FaceFilter: struct({
    kind: anyOf(...surfaceKinds),
    outward: i32,
    normal: vec3,
    axis: vec3,
    radius: f64,
    touching: pointer,
    tag: pointer,
  }),
  EdgeFilter: struct({
    kind: anyOf(...curveKinds),
    bend: anyOf("concave", "convex", "smooth"),
    parallel: vec3,
    axis: vec3,
    radius: f64,
    touching: pointer,
    faces: pointer,
    faceCount: u32,
    both: i32,
  }),
  ImageOptions: struct({ width: u32, height: u32, from: vec3, up: vec3 }),
  ViewOptions: struct({ direction: vec3, up: vec3, tolerance: f64, noHidden: i32, noSmooth: i32 }),
  PictureLine: struct({
    shape: oneOf(...curveKinds),
    kind: oneOf("sharp", "outline", "smooth"),
    visible: flag,
    body: u32,
    on: place,
    id: u32,
    start: vec2,
    end: vec2,
    center: vec2,
    radius: f64,
    minorRadius: f64,
    tilt: f64,
    angle: f64,
    turn: f64,
  }),
};
