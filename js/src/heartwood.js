// The kernel for JavaScript, on top of the C interface in `heartwood.h`. This file
// needs nothing but the instance of a module. `index.js` finds and loads the module.

import { array, clashNames, f64, types, u32 } from "./layout.js";

/** The kinds of errors, at the places of the `HW_ERROR` constants in the header. */
const KINDS = [
  "ok", "argument", "freed", "not-found", "boolean", "profile", "sweep", "invalid", "step",
  "file", "too-large", "room", "internal", "damaged", "relate",
];
const ROOM = KINDS.indexOf("room");
const INTERNAL = KINDS.indexOf("internal");

/** The kernel refused to do something. The message is the kernel's own. */
export class HeartwoodError extends Error {
  name = "HeartwoodError";
  constructor(message, kind) {
    super(message);
    this.kind = kind;
  }
}
const refuse = (message) => {
  throw new HeartwoodError(message, "argument");
};

/** Bytes for the arguments and results of a call. Longer ones get memory of their own. */
const DESK = 1 << 16;
const utf8 = new TextEncoder();
const text = new TextDecoder();

/** A place for a result: `kernel.call("hw_mass", body, out(types.Mass))`. */
export const out = (type) => new Out(type);
class Out {
  constructor(type) {
    this.type = type;
  }
}
/** A structure to pass to a call. */
export const pack = (type, value) => new Pack(type, value);
class Pack {
  constructor(type, value) {
    this.type = type;
    this.value = value;
  }
}
/** Room for some entries of a list. */
class Many {
  constructor(size) {
    this.size = size;
  }
}

// ------------------------------------------------------------- vectors and places

const isList = (v) => Array.isArray(v) || ArrayBuffer.isView(v);
function vector(v, what, count = 3) {
  if (!isList(v) || v.length !== count) refuse(`${what} needs ${count} numbers in a list`);
  return v;
}
/** Points as a list of lists, or as a typed array that has them one after another. */
function flat(points, what, count = 3) {
  if (ArrayBuffer.isView(points)) {
    if (points.length % count) refuse(`${what} need ${count} numbers each`);
    return Float64Array.from(points);
  }
  return Float64Array.from(points.flatMap((p) => [...vector(p, what, count)]));
}
/** Any direction across `z`. */
function across([x, y, z]) {
  const [a, b, c] = [x, y, z].map(Math.abs);
  if (a <= b && a <= c) return [0, -z, y];
  return b <= c ? [z, 0, -x] : [-y, x, 0];
}
/** A point, or a frame of which all parts may be left out. */
function placement(at) {
  if (at == null) return null;
  const { origin = [0, 0, 0], z = [0, 0, 1], x } = isList(at) ? { origin: at } : at;
  vector(z, "the z axis");
  const side = x ?? (z[0] === 0 && z[1] === 0 ? [1, 0, 0] : across(z));
  return Float64Array.of(...vector(origin, "the origin"), ...z, ...vector(side, "the x axis"));
}
/** A direction through the origin of the world, or `{ origin, direction }`. */
function axis(value, what) {
  const { origin = [0, 0, 0], direction, normal } = isList(value) ? { direction: value } : value;
  return Float64Array.of(
    ...vector(origin, "the origin"),
    ...vector(direction ?? normal, `the direction of ${what}`),
  );
}
const meshOptions = ({ chord = 0.01, angle = 0.5 } = {}) => Float64Array.of(chord, angle);
function stepOptions({ name = null, names = null, time, tolerance = 0, schema, unit } = {}, count) {
  if (names && names.length !== count) refuse(`there are ${count} bodies, not ${names.length}`);
  // The module has no clock.
  const now = time ?? new Date();
  return pack(types.StepOptions, {
    name,
    names,
    time: now instanceof Date ? now.toISOString().slice(0, 19) : now,
    tolerance,
    schema: schema ?? "AP214",
    unit: unit ?? "mm",
  });
}

// ------------------------------------------------------------------- the kernel

/** Something that lives in the kernel. */
export class Thing {
  #id;
  constructor(kernel, id) {
    this.kernel = kernel;
    this.#id = id;
    kernel._own(this, id);
  }
  /** Its number in the kernel. */
  get id() {
    if (!this.#id) throw new HeartwoodError("this object has been freed", "freed");
    return this.#id;
  }
  get freed() {
    return this.#id === 0;
  }
  /** Gives the memory back now. Freeing twice does nothing. */
  free() {
    if (!this.#id) return;
    const id = this.#id;
    this.#id = 0;
    this.kernel._disown(this, id);
  }
}
if (Symbol.dispose) Thing.prototype[Symbol.dispose] = Thing.prototype.free;

export class Kernel {
  #c;
  #dead = null;
  #registry;
  #scope = null;
  #view = null;
  #bytes = null;
  #desk;
  #top;
  /** What the parts of an argument need to find their own places. */
  #memory;
  #far = [];
  #close;

  constructor(exports, close = () => {}) {
    this.#c = exports;
    this.#close = close;
    this.#desk = this.#top = exports.hw_alloc(DESK) >>> 0;
    this.#registry = new FinalizationRegistry((id) => this.#dead ?? this.#c.hw_free(id));
    const kernel = this;
    this.#memory = {
      get view() {
        kernel.#look();
        return kernel.#view;
      },
      place: (value) => kernel.#place(value),
    };
  }

  /** The memory of the module moves when it grows, so every use looks again. */
  #look() {
    const { buffer } = this.#c.memory;
    if (this.#view?.buffer !== buffer) {
      this.#view = new DataView(buffer);
      this.#bytes = new Uint8Array(buffer);
    }
    return this.#bytes;
  }

  #room(size) {
    const next = this.#top + Math.ceil(size / 16) * 16;
    if (next <= this.#desk + DESK) {
      const at = this.#top;
      this.#top = next;
      return at;
    }
    const at = this.#c.hw_alloc(size) >>> 0;
    if (!at) throw new HeartwoodError("the kernel is out of memory", "too-large");
    this.#far.push([at, size]);
    return at;
  }

  /** An argument as C takes it. What is not a number is copied, and its address passed. */
  #place(value) {
    if (typeof value === "number" || typeof value === "bigint") return value;
    if (value == null) return 0;
    if (value instanceof Thing) {
      if (value.kernel !== this) refuse("this object belongs to another kernel");
      return value.id;
    }
    if (value instanceof Out) return this.#room(value.type.size);
    if (value instanceof Many) return this.#room(value.size);
    if (value instanceof Pack) {
      const at = this.#room(value.type.size);
      value.type.write(this.#memory, at, value.value);
      return at;
    }
    if (typeof value === "string") value = utf8.encode(`${value.replaceAll("\0", " ")}\0`);
    else if (Array.isArray(value)) value = Uint32Array.from(value, (v) => this.#place(v));
    else if (value instanceof ArrayBuffer) value = new Uint8Array(value);
    else if (typeof value === "boolean") return Number(value);
    if (!ArrayBuffer.isView(value)) refuse(`${value} cannot be passed to the kernel`);
    const at = this.#room(value.byteLength);
    this.#look().set(new Uint8Array(value.buffer, value.byteOffset, value.byteLength), at);
    return at;
  }

  /** Calls a function and gives `read` the status and the places of the arguments. */
  #run(name, values, read) {
    if (this.#dead) throw new HeartwoodError(this.#dead, "internal");
    const c = this.#c;
    const top = this.#top;
    try {
      const places = values.map((value) => this.#place(value));
      let status;
      try {
        status = c[name](...places);
      } catch (error) {
        // The module has stopped in the middle of its work and cannot go on.
        this.#dead = this.#sentence() || String(error);
        throw new HeartwoodError(this.#dead, KINDS[INTERNAL]);
      }
      this.#look();
      return read(status, places);
    } finally {
      this.#top = top;
      if (this.#far.length && !this.#dead) {
        for (const [at, size] of this.#far.splice(0)) c.hw_dealloc(at, size);
      }
    }
  }

  #check(status) {
    if (status) throw new HeartwoodError(this.#sentence(), KINDS[status] ?? "unknown");
  }

  #sentence() {
    return this.#text(this.#c.hw_last_error());
  }

  #text(address) {
    const at = address >>> 0;
    const bytes = this.#look();
    return text.decode(bytes.slice(at, bytes.indexOf(0, at)));
  }

  /**
   * Calls any function of `heartwood.h`, and throws when its status is an error.
   *
   * An argument is a number, null, an object of the kernel, a list of such objects, a
   * string, a typed array for a pointer to numbers, or `out(type)` for a pointer to a
   * result. Gives the result, or a list of them when there are several.
   */
  call(name, ...values) {
    return this.#run(name, values, (status, places) => {
      this.#check(status);
      const read = [];
      values.forEach((v, i) => {
        if (v instanceof Out) read.push(v.type.read(this.#view, places[i]));
      });
      return read.length > 1 ? read : read[0];
    });
  }

  /** The object of the class `Kind` that a function makes. Its place is the last argument. */
  make(Kind, name, ...values) {
    return new Kind(this, this.call(name, ...values, out(u32)));
  }

  /**
   * The entries of an array that a function fills. The last three arguments of such a
   * function are the array, its room, and a place for the count. `read(at, count)` takes
   * the entries. Without it they come as a typed array or as a list.
   */
  list(type, name, ...values) {
    return this.#list(type, name, values, (at, count) =>
      type.Array
        ? new type.Array(this.#view.buffer, at, count).slice()
        : Array.from({ length: count }, (_, i) => type.read(this.#view, at + i * type.size)),
    );
  }
  #list(type, name, values, read) {
    // Most lists fit on the desk, and then one call is enough.
    let room = Math.floor(DESK / 2 / type.size);
    for (;;) {
      const all = [...values, new Many(room * type.size), room, new Many(4)];
      const done = this.#run(name, all, (status, places) => {
        const count = this.#view.getUint32(places.at(-1), true);
        if (status === ROOM) {
          room = count;
          return null;
        }
        this.#check(status);
        return { list: read(places.at(-3), count) };
      });
      if (done) return done.list;
    }
  }

  /** Results for each entry of a list, in an array that the caller gives. */
  _each(type, count, name, ...values) {
    return this.#run(name, [...values, new Many(type.size * count)], (status, places) => {
      this.#check(status);
      const at = places.at(-1);
      return Array.from({ length: count }, (_, i) => type.read(this.#view, at + i * type.size));
    });
  }

  /** Entries of the kernel's memory, which are gone with the next call. */
  _numbers(Kind, at, count) {
    return new Kind(this.#look().buffer, at, count);
  }

  /** Takes what the lines of an edge or a section need straight from the memory. */
  _lines(name, items, of, options) {
    let [lines, used] = [new Float32Array(6 * 64), 0];
    for (const item of items) {
      this.#list(types.Vec3, name, [of, item, options], (at, count) => {
        const p = new Float64Array(this.#view.buffer, at, 3 * count);
        const more = Math.max(0, 6 * (count - 1));
        if (used + more > lines.length) {
          const longer = new Float32Array(2 * (used + more));
          longer.set(lines);
          lines = longer;
        }
        for (let i = 0; i + 3 < p.length; i += 3)
          for (let k = 0; k < 6; k++) lines[used++] = p[i + k];
      });
    }
    return lines.slice(0, used);
  }

  /** The contents of a byte buffer, which is freed. */
  _contents(number) {
    const buffer = new Thing(this, number);
    const [at, size] = this.call("hw_bytes_view", buffer, out(u32), out(u32));
    const bytes = this.#look().slice(at, at + size);
    buffer.free();
    return bytes;
  }

  _own(thing, id) {
    this.#registry.register(thing, id, thing);
    this.#scope?.add(thing);
  }
  _disown(thing, id) {
    this.#registry.unregister(thing);
    this.#scope?.delete(thing);
    if (!this.#dead) this.call("hw_free", id);
  }

  /**
   * Runs `work` and then frees every object that it made, except for those that it
   * returns: one object, or a list or a plain object that holds some.
   */
  tidy(work) {
    const outer = this.#scope;
    const mine = (this.#scope = new Set());
    let kept = [];
    try {
      const result = work(this);
      if (typeof result?.then === "function") refuse("tidy cannot wait for a promise");
      if (result instanceof Thing) kept = [result];
      else if (typeof result === "object" && !ArrayBuffer.isView(result))
        kept = Object.values(result ?? {});
      return result;
    } finally {
      this.#scope = outer;
      for (const thing of kept) if (mine.delete(thing)) outer?.add(thing);
      if (!this.#dead) for (const thing of mine) thing.free();
    }
  }

  /** Takes an object out of the `tidy` that is running, so that it stays. Gives it back. */
  keep(thing) {
    this.#scope?.delete(thing);
    return thing;
  }

  /** Ends the threads of a kernel that has some. It cannot be used after that. */
  close() {
    this.#dead ??= "this kernel was closed";
    this.#close();
  }

  /** The version of the kernel, such as "0.1.0". */
  get version() {
    return this.#text(this.#c.hw_version());
  }
  /** How many objects have not been freed, for finding leaks. */
  get liveObjects() {
    return this.#c.hw_live_objects();
  }
  /** Bytes of memory that the module has taken. It never gives any back. */
  get memoryUsed() {
    return this.#c.memory.buffer.byteLength;
  }

  // ------------------------------------------------------------------- solids

  /** A body without faces. */
  empty() {
    return this.make(Body, "hw_empty");
  }
  /** A block with one corner at its place and its sides along the axes. */
  block(x, y, z, at) {
    return this.make(Body, "hw_block", placement(at), x, y, z);
  }
  /** A cylinder that stands on its place and goes along z. */
  cylinder(radius, height, at) {
    return this.make(Body, "hw_cylinder", placement(at), radius, height);
  }
  /** A cone or a part of one. One of the radii may be 0. */
  cone(bottomRadius, topRadius, height, at) {
    return this.make(Body, "hw_cone", placement(at), bottomRadius, topRadius, height);
  }
  sphere(radius, at) {
    return this.make(Body, "hw_sphere", placement(at), radius);
  }
  /** A ring about z. The larger radius is that of the circle in the middle of the tube. */
  torus(majorRadius, minorRadius, at) {
    return this.make(Body, "hw_torus", placement(at), majorRadius, minorRadius);
  }
  /** A straight prism over a polygon in the x-y plane of its place. */
  prism(corners, height, at) {
    const points = flat(corners, "the corners", 2);
    return this.make(Body, "hw_prism", placement(at), points, points.length / 2, height);
  }

  /** An empty drawing in the x-y plane of a place. */
  profile(at) {
    return new Profile(this, placement(at));
  }
  /** A path in space that starts at a point. */
  path(start) {
    return new Path(this, Float64Array.from(vector(start, "the start")));
  }
  /** Lines between points, with an arc of a radius at every corner. */
  roundedPath(points, radius) {
    const all = flat(points, "the points");
    const made = this.call("hw_path_rounded", all, all.length / 3, radius, out(u32));
    return Path._of(this, made);
  }

  /**
   * Pushes a profile to a height, along a vector, or between two heights with
   * `{ from, to }`. With `{ height, draft }` the walls lean by `draft` radians.
   */
  extrude(profile, by) {
    const flatProfile = profile._built();
    if (isList(by)) {
      const along = Float64Array.from(vector(by, "the direction"));
      return this.make(Body, "hw_extrude", flatProfile, along);
    }
    if (typeof by === "number") by = { from: 0, to: by };
    if ("height" in by) {
      return this.make(Body, "hw_extrude_drafted", flatProfile, by.height, by.draft ?? 0);
    }
    return this.make(Body, "hw_extrude_between", flatProfile, by.from ?? 0, by.to);
  }
  /** Turns a profile about an axis in its plane, all the way around unless told otherwise. */
  revolve(profile, about, angle = 2 * Math.PI) {
    return this.make(Body, "hw_revolve", profile._built(), axis(about, "the axis"), angle);
  }
  /** Moves a profile along a path that starts in its plane and square to it. */
  pipe(profile, path) {
    return this.make(Body, "hw_pipe", profile._built(), path._built());
  }

  /** Unites many bodies in one step, which is much faster than one after another. */
  union(bodies) {
    const all = [...bodies];
    return new Body(this, this.call("hw_union_all", all, all.length, out(u32), null));
  }
  /** Bodies that are asked about together, such as the parts of a machine. */
  group(bodies) {
    const all = [...bodies];
    return this.make(Group, "hw_group", all, all.length);
  }

  // -------------------------------------------------------------------- files

  /**
   * Reads a STEP file or a file of Heartwood. A solid that cannot be read becomes a
   * warning, and the others are still there.
   */
  read(file) {
    const bytes = typeof file === "string" ? utf8.encode(file) : file;
    const read = this.make(Thing, "hw_import_read", bytes, bytes.byteLength);
    try {
      const [count, warnings] = this.call("hw_import_counts", read, out(u32), out(u32));
      const parts = Array.from({ length: count }, (_, i) => {
        const [number, name] = this.call("hw_import_body", read, i, out(u32), out(u32));
        const body = new Body(this, number);
        const tolerance = this.call("hw_import_tolerance", read, i, out(f64));
        return { body, name: name ? this.#text(name) : "", tolerance };
      });
      const sentences = Array.from({ length: warnings }, (_, i) =>
        this.#text(this.call("hw_import_warning", read, i, out(u32))),
      );
      return { parts, warnings: sentences };
    } finally {
      read.free();
    }
  }
  /** A STEP file with some bodies. With `names`, each becomes a part of its own. */
  toSTEP(bodies, options) {
    const all = [...bodies];
    const packed = stepOptions(options, all.length);
    return this._contents(this.call("hw_step_bytes", all, all.length, packed, out(u32), null));
  }
  /**
   * A file in Heartwood's own format. `read` brings back every bit of it, with the
   * numbers and tags of the faces.
   */
  toNative(bodies, names = null) {
    const all = [...bodies];
    if (names && names.length !== all.length) refuse("every body needs a name");
    return this._contents(this.call("hw_native_bytes", all, all.length, names, out(u32)));
  }
}

const FORMATS = ["stl", "stl-text", "obj", "ply", "glb"];

/** A solid. It never changes: every operation gives a new one. */
export class Body extends Thing {
  #mass = null;

  #made(name, ...values) {
    return this.kernel.make(Body, name, this, ...values);
  }

  /** This body together with others. */
  union(...others) {
    if (others.length === 1) return this.#made("hw_union", others[0]);
    return this.kernel.union([this, ...others]);
  }
  /** This body without the tools. All of them in one call are much faster than one by one. */
  subtract(...tools) {
    if (tools.length === 1) return this.#made("hw_subtract", tools[0]);
    const { kernel } = this;
    const made = kernel.call("hw_subtract_all", this, tools, tools.length, out(u32), null);
    return new Body(kernel, made);
  }
  /** What this body and another one have in common. */
  intersect(other) {
    return this.#made("hw_intersect", other);
  }

  translate(by) {
    return this.#made("hw_translate", ...vector(by, "the shift"));
  }
  /** Turns by an angle in radians, right-handed about an axis. */
  rotate(about, angle) {
    return this.#made("hw_rotate", axis(about, "the axis"), angle);
  }
  scale(factor, centre = null) {
    const point = centre && Float64Array.from(vector(centre, "the centre"));
    return this.#made("hw_scale", point, factor);
  }
  /** Mirrors in a plane, given by its normal or as `{ origin, normal }`. */
  mirror(plane) {
    return this.#made("hw_mirror", axis(plane, "the plane"));
  }
  /** Moves the body so that the origin and axes of the world land on a place. */
  place(at) {
    return this.#made("hw_place", placement(at));
  }
  /** Moves by a matrix of 12 numbers: three rows with the shift at their ends. */
  transform(rows) {
    return this.#made("hw_transform", Float64Array.from(vector(rows, "the matrix", 12)));
  }
  /** The same body under a second object, to be freed on its own. */
  copy() {
    return this.#made("hw_copy");
  }

  /** `{ volume, area, centroid, inertia, error }` with density 1. */
  get mass() {
    return (this.#mass ??= this.kernel.call("hw_mass", this, out(types.Mass)));
  }
  get volume() {
    return this.mass.volume;
  }
  get area() {
    return this.mass.area;
  }
  /** The smallest box around the body, as `{ min, max }`. */
  get bounds() {
    return this.kernel.call("hw_bounds", this, out(types.Box));
  }
  /** How many `{ faces, edges, vertices }` there are. */
  get counts() {
    return this.kernel.call("hw_counts", this, out(types.Counts));
  }

  /** The numbers of all faces. */
  get faces() {
    return this.kernel.list(u32, "hw_faces", this);
  }
  /** The numbers of all edges. */
  get edges() {
    return this.kernel.list(u32, "hw_edges", this);
  }
  /** All vertices as `{ id, point, tolerance }`. */
  get vertices() {
    return this.kernel.list(types.Vertex, "hw_vertices", this);
  }
  /** For each face, in the order of `faces`, the number of the shell that it is in. */
  get shells() {
    return this.kernel.list(u32, "hw_shells", this);
  }

  /** What a face is: its surface, which way it looks, its loops, tag and bounds. */
  face(id) {
    const { surface, ...rest } = this.kernel.call("hw_face", this, id, out(types.Face));
    return { id, ...surface, ...rest };
  }
  faceArea(id) {
    return this.kernel.call("hw_face_area", this, id, out(f64));
  }
  /** A point well inside a face, and the outward normal there. */
  facePoint(id) {
    const { Vec3 } = types;
    const [point, normal] = this.kernel.call("hw_face_point", this, id, out(Vec3), out(Vec3));
    return { point, normal };
  }
  /** The outward normal of a face at its place closest to a point. */
  faceNormal(id, point) {
    const p = Float64Array.from(vector(point, "the point"));
    return this.kernel.call("hw_face_normal", this, id, p, out(types.Vec3));
  }
  /** The edges around a face, loop by loop, as `{ edge, loop, forward }`. */
  faceEdges(id) {
    return this.kernel.list(types.Fin, "hw_face_edges", this, id);
  }
  /** What an edge is: its curve, ends, vertices, the two faces and its bounds. */
  edge(id) {
    const { curve, ...rest } = this.kernel.call("hw_edge", this, id, out(types.Edge));
    return { id, ...curve, ...rest };
  }
  edgeLength(id) {
    return this.kernel.call("hw_edge_length", this, id, out(f64));
  }
  /** The point after a fraction from 0 to 1 of an edge, and the tangent there. */
  edgePoint(id, fraction) {
    const { Vec3 } = types;
    const places = [out(Vec3), out(Vec3)];
    const [point, tangent] = this.kernel.call("hw_edge_point", this, id, fraction, ...places);
    return { point, tangent };
  }
  /**
   * The face that somebody means who points at it: the closest one to `point`, among
   * those that look along `facing`. One of the two may be left out.
   */
  findFace({ point = null, facing = null }) {
    return this.#find("hw_find_face", point, facing);
  }
  /** The edge closest to `point`, among those that run along `along` if that is given. */
  findEdge({ point = null, along = null }) {
    return this.#find("hw_find_edge", point, along);
  }
  #find(name, point, direction) {
    const list = (v, what) => v && Float64Array.from(vector(v, what));
    const places = [list(point, "the point"), list(direction, "the direction")];
    return this.kernel.call(name, this, ...places, out(u32));
  }

  /** The first place where a ray goes into or out of the body, or null. */
  firstHit(origin, direction) {
    const ray = [...vector(origin, "the origin"), ...vector(direction, "the direction")];
    return this.firstHits(Float64Array.from(ray))[0];
  }
  /** The same for many rays, each with six numbers: its origin and its direction. */
  firstHits(rays) {
    const all = flat(rays, "the rays", 6);
    const count = all.length / 6;
    const hits = this.kernel._each(types.Hit, count, "hw_first_hits", this, all, count);
    return hits.map((hit) => (hit.face === null ? null : hit));
  }
  /** For each point whether it is inside, outside or on a face. */
  locate(points, tolerance = 1e-7) {
    const all = flat(points, "the points");
    const count = all.length / 3;
    return this.kernel._each(types.Place, count, "hw_locate", this, all, count, tolerance);
  }
  /** The closest place of the boundary to each point. */
  closest(points) {
    const all = flat(points, "the points");
    const count = all.length / 3;
    return this.kernel._each(types.Closest, count, "hw_closest", this, all, count);
  }

  /** Throws an error of the kind "invalid" when something is wrong with the body. */
  check(tolerance = 1e-6) {
    this.kernel.call("hw_check", this, tolerance);
  }
  /** A slower check that shares no code with the rest of the kernel. */
  audit() {
    this.kernel.call("hw_audit", this);
  }

  /** The least distance to another body, with a point on each. */
  distance(other) {
    return this.kernel.call("hw_distance", this, other, out(types.Distance));
  }
  closerThan(other, clearance) {
    return this.kernel.call("hw_closer_than", this, other, clearance, out(u32)) === 1;
  }
  /** "apart", "touch" or "overlap". */
  clash(other) {
    return this.kernel.call("hw_clash", this, other, out(clashNames));
  }

  /** What a plane cuts out of the body. */
  section(plane) {
    return this.kernel.make(Section, "hw_section", this, axis(plane, "the plane"));
  }
  /** The two parts on both sides of a plane. `above` is on the side of its normal. */
  split(plane) {
    const { kernel } = this;
    const at = axis(plane, "the plane");
    const [below, above] = kernel.call("hw_split", this, at, out(u32), out(u32));
    return { below: new Body(kernel, below), above: new Body(kernel, above) };
  }

  /**
   * Writes a number on some faces, or on all. Faces that are cut from them later
   * inherit it, so it tells where a face came from.
   */
  tag(tag, faces = null) {
    if (typeof tag !== "bigint" && !Number.isSafeInteger(tag)) refuse("a tag is a whole number");
    if (tag < 0) refuse("a tag cannot be negative");
    const ids = faces && Uint32Array.from(faces);
    return this.#made("hw_tag_faces", ids, ids?.length ?? 0, BigInt(tag));
  }

  /**
   * Triangles for a graphics card: `positions` and `normals` with three numbers for each
   * vertex, `faces` with the face of each vertex, and `indices`. The arrays are the
   * caller's own, so a worker can hand them over.
   */
  mesh(options) {
    return this.viewMesh(options, ({ positions, normals, faces, indices }) => ({
      positions: positions.slice(),
      normals: normals.slice(),
      faces: faces.slice(),
      indices: indices.slice(),
    }));
  }
  /**
   * Gives `use` the same arrays without a copy. They are windows into the memory of the
   * kernel: read them, and do not keep them or call the kernel before `use` returns.
   */
  viewMesh(options, use) {
    const { kernel } = this;
    const mesh = kernel.make(Thing, "hw_mesh", this, meshOptions(options));
    try {
      const d = kernel.call("hw_mesh_drawing", mesh, out(types.Drawing));
      return use({
        positions: kernel._numbers(Float32Array, d.positions, 3 * d.vertexCount),
        normals: kernel._numbers(Float32Array, d.normals, 3 * d.vertexCount),
        faces: kernel._numbers(Uint32Array, d.faces, d.vertexCount),
        indices: kernel._numbers(Uint32Array, d.indices, d.indexCount),
      });
    } finally {
      mesh.free();
    }
  }
  /** The edges for drawing: two points, and so six numbers, for each piece of a line. */
  lines(options) {
    return this.kernel._lines("hw_edge_line", this.edges, this, meshOptions(options));
  }

  /** A STEP file with this body. */
  toSTEP(options) {
    return this.kernel.toSTEP([this], options);
  }
  /** A file in Heartwood's own format. */
  toNative() {
    return this.kernel.toNative([this]);
  }
  /** A file with triangles: "stl", "stl-text", "obj", "ply" or "glb". */
  toMeshFile(format, options) {
    const number = FORMATS.indexOf(format);
    if (number < 0) refuse(`"${format}" is not one of ${FORMATS.join(", ")}`);
    const { kernel } = this;
    const mesh = kernel.make(Thing, "hw_mesh", this, meshOptions(options));
    try {
      return kernel._contents(kernel.call("hw_mesh_bytes", [mesh], 1, number, out(u32)));
    } finally {
      mesh.free();
    }
  }
}

/** Steps that become an object of the kernel when they are first needed. */
class Drawing {
  _kernel;
  _steps = [];
  _object = null;
  constructor(kernel) {
    this._kernel = kernel;
  }
  static _of(kernel, number) {
    const made = new this(kernel);
    made._object = new Thing(kernel, number);
    made._steps = null;
    return made;
  }
  _add(kind, numbers, turn = 0) {
    if (!this._steps) refuse("this drawing is complete");
    this._object?.free();
    this._object = null;
    this._steps.push({ kind, turn, unused: 0, v: numbers });
    return this;
  }
  _built() {
    if (!this._object || this._object.freed) {
      if (!this._steps) throw new HeartwoodError("this drawing has been freed", "freed");
      this._object = new Thing(this._kernel, this._make());
    }
    return this._object;
  }
  free() {
    this._object?.free();
  }
}

/**
 * A flat region: closed wires of lines and arcs. A wire inside another one is a hole.
 * Every method adds to the drawing and returns it.
 */
export class Profile extends Drawing {
  #at;
  constructor(kernel, at) {
    super(kernel);
    this.#at = at;
  }
  _make() {
    const steps = pack(array(types.Draw, this._steps.length), this._steps);
    return this._kernel.call("hw_profile", this.#at, steps, this._steps.length, out(u32));
  }
  /** Starts a wire. */
  moveTo(x, y) {
    return this._add(0, [x, y]);
  }
  lineTo(x, y) {
    return this._add(1, [x, y]);
  }
  /** The arc through a point to another one. */
  arcThrough(middle, end) {
    return this._add(2, [...vector(middle, "the middle", 2), ...vector(end, "the end", 2)]);
  }
  /** The arc around a centre. A whole circle when `end` is where the wire is now. */
  arcTo(centre, end, clockwise = false) {
    const numbers = [...vector(centre, "the centre", 2), ...vector(end, "the end", 2)];
    return this._add(3, numbers, Number(clockwise));
  }
  /** The arc that goes on in the direction of the segment before it. */
  tangentArcTo(x, y) {
    return this._add(4, [x, y]);
  }
  /** An arc of an ellipse whose first half axis is turned by `tilt` from the x axis. */
  ellipseArcTo(centre, radii, tilt, end, clockwise = false) {
    const [c, r] = [vector(centre, "the centre", 2), vector(radii, "the radii", 2)];
    return this._add(5, [...c, ...r, tilt, ...vector(end, "the end", 2)], Number(clockwise));
  }
  /** Ends the wire, with a line back to its start unless it is there already. */
  close() {
    return this._add(6, []);
  }
  polygon(corners) {
    corners.forEach((c, i) => this._add(i ? 1 : 0, [...vector(c, "a corner", 2)]));
    return this.close();
  }
  circle(centre, radius) {
    return this._add(7, [...vector(centre, "the centre", 2), radius]);
  }
  ellipse(centre, radii, tilt = 0) {
    const numbers = [...vector(centre, "the centre", 2), ...vector(radii, "the radii", 2)];
    return this._add(8, [...numbers, tilt]);
  }
  /** Between two opposite corners, with round corners if there is a radius. */
  rectangle(corner, opposite, radius = 0) {
    const numbers = [...vector(corner, "the corner", 2), ...vector(opposite, "the corner", 2)];
    return radius ? this._add(10, [...numbers, radius]) : this._add(9, numbers);
  }
  /** The outline of a disc that moves from one point to another. */
  slot(from, to, radius) {
    return this._add(11, [...vector(from, "the start", 2), ...vector(to, "the end", 2), radius]);
  }
  get area() {
    return this._kernel.call("hw_profile_area", this._built(), out(f64));
  }
}

/** A chain of lines and arcs in space. Every method adds to it and returns it. */
export class Path extends Drawing {
  #start;
  constructor(kernel, start) {
    super(kernel);
    this.#start = start;
  }
  _make() {
    const steps = pack(array(types.Step, this._steps.length), this._steps);
    return this._kernel.call("hw_path", this.#start, steps, this._steps.length, out(u32));
  }
  lineTo(point) {
    return this._add(0, [...vector(point, "the point")]);
  }
  arcThrough(middle, end) {
    return this._add(1, [...vector(middle, "the middle"), ...vector(end, "the end")]);
  }
  tangentArcTo(point) {
    return this._add(2, [...vector(point, "the point")]);
  }
  /** Joins the end to the start. Must be the last step. */
  close() {
    return this._add(3, []);
  }
  get length() {
    return this._kernel.call("hw_path_length", this._built(), out(f64));
  }
  /** A place at the start with z along the path, for drawing the profile on. */
  get startFrame() {
    return this._kernel.call("hw_path_start_frame", this._built(), out(types.Frame));
  }
}

/** Closed outlines in the plane of a cut. */
export class Section extends Thing {
  get area() {
    return this.kernel.call("hw_section_area", this, out(f64));
  }
  /** The place of the section, with z along the normal of the plane. */
  get frame() {
    return this.kernel.call("hw_section_frame", this, out(types.Frame));
  }
  /** The pieces of the outlines, each with its curve, its ends and the face that is cut. */
  get curves() {
    const all = this.kernel.list(types.SectionCurve, "hw_section_curves", this);
    return all.map(({ curve, ...rest }) => ({ ...curve, ...rest }));
  }
  /** The outlines for drawing, like the `lines` of a body. */
  lines(options) {
    const all = this.curves.keys();
    return this.kernel._lines("hw_section_line", all, this, meshOptions(options));
  }
  /** The section as a profile, if it has lines, circles and ellipses only. */
  profile() {
    return Profile._of(this.kernel, this.kernel.call("hw_section_profile", this, out(u32)));
  }
}

/** Many bodies that are asked about together. A body is named by its place in the list. */
export class Group extends Thing {
  /** All pairs that touch, overlap or are less than `clearance` apart. */
  clashes(clearance = 0) {
    const all = this.kernel.list(types.Pair, "hw_group_clashes", this, clearance);
    return all.map(({ a, b, distance }) => ({ a, b, ...distance }));
  }
  /** The body of the group that is closest to another body. */
  nearest(body) {
    const places = [out(u32), out(types.Distance)];
    const [index, distance] = this.kernel.call("hw_group_nearest", this, body, ...places);
    return { index, ...distance };
  }
  /** The body of the group that is closest to a point. */
  closest(point) {
    const p = Float64Array.from(vector(point, "the point"));
    const places = [out(u32), out(types.Closest)];
    const [index, closest] = this.kernel.call("hw_group_closest", this, p, ...places);
    return { index, ...closest };
  }
}
