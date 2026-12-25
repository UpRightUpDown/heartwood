// The kernel for JavaScript, on top of the C interface in `heartwood.h`. This file
// needs nothing but the instance of a module. `index.js` finds and loads the module.

import {
  axis, choice, flat, frame, HeartwoodError, isList, long, number, options, place, placement,
  radiusOf, refuse, show, vector, whole, yes,
} from "./args.js";
import { array, clashNames, f64, types, u32 } from "./layout.js";

export { HeartwoodError } from "./args.js";

/** The kinds of errors, at the places of the `HW_ERROR` constants in the header. */
const KINDS = [
  "ok", "argument", "freed", "not-found", "boolean", "profile", "sweep", "invalid", "step",
  "file", "too-large", "room", "internal", "damaged", "relate", "view",
];
const ROOM = KINDS.indexOf("room");
/** Frames of a module in the stack of an error, as the engines write them. */
const INSIDE = ["wasm-function", "wasm://", "[wasm code]"];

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

/** Numbers that both a mesh and lines for drawing take. */
function meshOptions(given) {
  const { chord = 0.01, angle = 0.5 } = options(given, "the options of a mesh", "chord", "angle");
  return Float64Array.of(number(chord, "the chord"), number(angle, "the angle"));
}
const STEP = ["name", "names", "time", "tolerance", "schema", "unit"];
function stepOptions(given, count) {
  const { name, names, time, tolerance = 0, schema = "AP214", unit = "mm" } =
    options(given, "the options of a STEP file", ...STEP);
  // The module has no clock.
  const now = time ?? new Date();
  if (now instanceof Date && Number.isNaN(now.getTime())) refuse("the time is no valid date");
  return pack(types.StepOptions, {
    name: name == null ? null : words(name, "the name"),
    names: names && nameList(names, count),
    time: now instanceof Date ? now.toISOString().slice(0, 19) : words(now, "the time"),
    tolerance: number(tolerance, "the tolerance"),
    schema,
    unit,
  });
}
function words(value, what) {
  return typeof value === "string" ? value : refuse(`${what} must be a text, not ${show(value)}`);
}
function nameList(names, count) {
  if (!Array.isArray(names) || names.length !== count)
    refuse(`there are ${count} bodies, so \`names\` must be a list of ${count}, not ${show(names)}`);
  return names.map((name) => words(name, "a name"));
}
/** An object of the kernel that an argument has to be. */
function need(value, Kind, what) {
  if (value instanceof Kind) return value;
  return refuse(`${what} must be a ${Kind.name}, not ${show(value)}`);
}
/** Bodies that are given one by one, in lists, or both. */
function bodiesOf(things, what) {
  const all = [];
  for (const thing of things) {
    if (thing instanceof Body) all.push(thing);
    else if (typeof thing === "object" && typeof thing?.[Symbol.iterator] === "function" && !ArrayBuffer.isView(thing))
      all.push(...bodiesOf(thing, what));
    else refuse(`${what} must be bodies, not ${show(thing)}`);
  }
  return all;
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

/** All objects of the kernel in a value, however deep they are. */
function things(value, found = new Set(), seen = new Set()) {
  if (value instanceof Thing) found.add(value);
  else if (value instanceof Drawing) value._object && found.add(value._object);
  else if (value && typeof value === "object" && !ArrayBuffer.isView(value) && !seen.has(value)) {
    seen.add(value);
    const parts = value instanceof Map ? [...value].flat() : value instanceof Set ? value : Object.values(value);
    for (const part of parts) things(part, found, seen);
  }
  return found;
}

export class Kernel {
  #c;
  #dead = null;
  /** What a call threw, until it is known whether the kernel is lost by it. */
  #thrown = null;
  /** The sentence of the last error, which must not explain a later trap. */
  #said = "";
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
    if (value instanceof Drawing) value = value._built();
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
    if (!ArrayBuffer.isView(value)) refuse(`${show(value)} cannot be passed to the kernel`);
    const at = this.#room(value.byteLength);
    this.#look().set(new Uint8Array(value.buffer, value.byteOffset, value.byteLength), at);
    return at;
  }

  /** Calls a function and gives `read` the status and the places of the arguments. */
  #run(name, values, read) {
    if (this.lost) throw new HeartwoodError(this.#dead, "internal");
    const c = this.#c;
    if (typeof c[name] !== "function") refuse(`the module has no function "${name}"`);
    const top = this.#top;
    try {
      const places = values.map((value) => this.#place(value));
      let status;
      try {
        status = c[name](...places);
      } catch (error) {
        this.#thrown = error;
        throw this.#stopped();
      }
      this.#look();
      return read(status, places);
    } finally {
      this.#top = top;
      if (this.#far.length) {
        const far = this.#far.splice(0);
        if (!this.#dead) for (const [at, size] of far) c.hw_dealloc(at, size);
      }
    }
  }

  /**
   * What to throw after a call that did not come back. When the module has stopped in the
   * middle of its work, it cannot go on. Mistakes that JavaScript finds in the arguments
   * come before that work and do no harm.
   *
   * When the stack is full there may be no room for this either. Then the next call asks.
   */
  #stopped() {
    const error = this.#thrown;
    const stack = String(error?.stack ?? "");
    const deep = !(error instanceof TypeError) && !stack.includes("\n");
    if (!(error instanceof WebAssembly.RuntimeError) && !INSIDE.some((frame) => stack.includes(frame)) && !deep) {
      this.#thrown = null;
      return error;
    }
    const full = this.#c.hw_memory_full?.();
    const sentence = this.#sentence();
    let why = String(error);
    if (full) why = "there is no more memory for the kernel";
    else if (sentence && sentence !== this.#said) why = sentence;
    else if (!(error instanceof WebAssembly.RuntimeError)) why = "there is no more stack for the kernel";
    this.#dead = `${why}. This kernel is lost, and a new one has to be loaded`;
    this.#thrown = null;
    // Its threads may wait for each other for ever.
    this.#close();
    return new HeartwoodError(this.#dead, full ? "too-large" : "internal");
  }

  #check(status) {
    if (!status) return;
    this.#said = this.#sentence();
    // This was an error that the kernel could handle, and does not explain a later trap.
    this.#c.hw_memory_full?.();
    throw new HeartwoodError(this.#said, KINDS[status] ?? "unknown");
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
   * Nothing is checked about the arguments: a text where the function wants a number
   * becomes an address. The methods check theirs. An argument is a number, null, an object of the kernel, a list of such objects, a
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
   * Runs `work` and then frees every object that it made, except for those in what it
   * returns: one object, or lists, plain objects, maps and sets that hold some.
   */
  tidy(work) {
    const scope = this.#open();
    try {
      const result = work(this);
      if (typeof result?.then === "function")
        refuse("tidy cannot wait for a promise. Use tidyAsync for an async function");
      scope.keep(result);
      return result;
    } finally {
      scope.close();
    }
  }

  /**
   * The same for an async function. One of them can run at a time. What other parts of the
   * program make while it waits belongs to it as well, and is freed with the rest.
   */
  async tidyAsync(work) {
    if (this.#scope) refuse("another tidy is still running");
    const scope = this.#open();
    try {
      const result = await work(this);
      scope.keep(result);
      return result;
    } finally {
      scope.close();
    }
  }

  #open() {
    const outer = this.#scope;
    const mine = (this.#scope = new Set());
    const kept = new Set();
    return {
      keep: (result) => things(result, kept),
      close: () => {
        this.#scope = outer;
        for (const thing of kept) if (mine.delete(thing)) outer?.add(thing);
        if (!this.#dead) for (const thing of mine) thing.free();
      },
    };
  }

  /** Takes objects out of the `tidy` that is running, so that they stay. Gives them back. */
  keep(value) {
    for (const thing of things(value)) this.#scope?.delete(thing);
    return value;
  }

  /** Whether the kernel has stopped. Nothing works after that, and a new one is needed. */
  get lost() {
    if (this.#thrown) this.#stopped();
    return this.#dead !== null;
  }
  /** Ends the kernel, and its threads if it has some. It cannot be used after that. */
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
  /** Lets the kernel use this many bytes and no more. `load` has an option for it. */
  _limit(bytes) {
    if (!(number(bytes, "the limit on memory") >= 1 << 22)) refuse("the kernel needs 4 MB of memory at least");
    if (!this.#c.hw_memory_limit) refuse("this module has no limit on memory");
    this.#c.hw_memory_limit(Math.min(Math.floor(bytes), 0xffffffff));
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
    number(x, "the length in x");
    number(y, "the length in y");
    number(z, "the length in z");
    return this.make(Body, "hw_block", placement(at), x, y, z);
  }
  /** A cylinder that stands on its place and goes along z. */
  cylinder(radius, height, at) {
    number(radius, "the radius");
    number(height, "the height");
    return this.make(Body, "hw_cylinder", placement(at), radius, height);
  }
  /** What is between two cylinders with one axis: a washer, a bush or a straight pipe. */
  tube(outerRadius, innerRadius, height, at) {
    number(outerRadius, "the outer radius");
    number(innerRadius, "the inner radius");
    number(height, "the height");
    return this.make(Body, "hw_tube", placement(at), outerRadius, innerRadius, height);
  }
  /** A cone or a part of one. One of the radii may be 0. */
  cone(bottomRadius, topRadius, height, at) {
    number(bottomRadius, "the bottom radius");
    number(topRadius, "the top radius");
    number(height, "the height");
    return this.make(Body, "hw_cone", placement(at), bottomRadius, topRadius, height);
  }
  sphere(radius, at) {
    return this.make(Body, "hw_sphere", placement(at), number(radius, "the radius"));
  }
  /** A ring about z. The larger radius is that of the circle in the middle of the tube. */
  torus(majorRadius, minorRadius, at) {
    number(majorRadius, "the major radius");
    number(minorRadius, "the minor radius");
    return this.make(Body, "hw_torus", placement(at), majorRadius, minorRadius);
  }
  /** A straight prism over a polygon in the x-y plane of its place. */
  prism(corners, height, at) {
    const points = flat(corners, "the corners", 2);
    number(height, "the height");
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
    number(radius, "the radius");
    const made = this.call("hw_path_rounded", all, all.length / 3, radius, out(u32));
    return Path._of(this, made);
  }

  /**
   * Pushes a profile to a height, along a vector, or between two heights with
   * `{ from, to }`. With `{ height, draft }` the walls lean by `draft` radians.
   */
  extrude(profile, by) {
    need(profile, Profile, "what is extruded");
    if (isList(by)) {
      const along = Float64Array.from(vector(by, "the direction"));
      return this.make(Body, "hw_extrude", profile, along);
    }
    if (by === null || typeof by !== "object") by = { from: 0, to: number(by, "the height") };
    const { height, draft = 0, from = 0, to } =
      options(by, "the way to extrude", ...("height" in by ? ["height", "draft"] : ["from", "to"]));
    if (height !== undefined || "height" in by) {
      number(height, "the height");
      return this.make(Body, "hw_extrude_drafted", profile, height, number(draft, "the draft"));
    }
    number(from, "the lower height");
    return this.make(Body, "hw_extrude_between", profile, from, number(to, "the upper height"));
  }
  /** Turns a profile about an axis in its plane, all the way around unless told otherwise. */
  revolve(profile, about, angle = 2 * Math.PI) {
    need(profile, Profile, "what is turned");
    return this.make(Body, "hw_revolve", profile, axis(about, "the axis"), number(angle, "the angle"));
  }
  /** Moves a profile along a path that starts in its plane and square to it. */
  pipe(profile, path) {
    need(profile, Profile, "what moves along the path");
    return this.make(Body, "hw_pipe", profile, need(path, Path, "the path"));
  }

  /**
   * Points that share a circle, such as the bolts of a flange, for `hole` or `place`. The
   * first one lies in the direction `start` from the x axis, and the others follow against
   * the clock. They have as many numbers as `center`.
   */
  roundPoints(count, radius, given) {
    const { center = [0, 0], start = 0 } = options(given, "a circle of points", "center", "start");
    const size = isList(center) && center.length === 2 ? 2 : 3;
    const middle = Float64Array.of(...vector(center, "the center", size), ...(size === 2 ? [0] : []));
    // More of them than this have no room in any memory.
    whole(count, "the number of points", 1e8);
    number(radius, "the radius");
    number(start, "the start");
    // The kernel has the same sine on every machine.
    const places = this._each(types.Vec3, count, "hw_round_points", middle, radius, start, count);
    return places.map((p) => p.slice(0, size));
  }

  /** Unites many bodies in one step, which is much faster than one after another. */
  union(...bodies) {
    const all = bodiesOf(bodies, "what is united");
    return new Body(this, this.call("hw_union_all", all, all.length, out(u32), null));
  }
  /** Bodies that are asked about together, such as the parts of a machine. */
  group(...bodies) {
    const all = bodiesOf(bodies, "what is grouped");
    return this.make(Group, "hw_group", all, all.length);
  }
  /**
   * Tells which bodies are copies of one solid, as `{ first, at }` for each. `first` is the
   * place in the list of the first body with the same solid, and `at` moves that one onto
   * this one: three rows of four numbers, with the shift at their ends. So a viewer needs
   * the triangles of each first body only.
   */
  copies(...bodies) {
    const all = bodiesOf(bodies, "what is compared");
    const n = all.length;
    if (!n) return [];
    const [first, places] = [new Many(4 * n), new Many(types.Transform.size * n)];
    return this.#run("hw_copies", [all, n, first, places], (status, at) => {
      this.#check(status);
      const { buffer } = this.#bytes;
      const [firsts, rows] = [new Uint32Array(buffer, at[2], n), new Float64Array(buffer, at[3], 12 * n)];
      return Array.from({ length: n }, (_, i) => ({ first: firsts[i], at: [...rows.subarray(12 * i, 12 * i + 12)] }));
    });
  }

  /**
   * An image of some bodies in the format PNG, with a transparent background. `eye` is the
   * direction from the bodies to whoever looks at them, and `up` is what points up.
   */
  image(bodies, given) {
    const all = bodiesOf([bodies], "what is drawn");
    const { width = 640, height = 480, eye, up } = options(given, "the options of an image", "width", "height", "eye", "up");
    // The kernel takes 0 for the usual size and the usual direction.
    if (whole(width, "the width") === 0 || whole(height, "the height") === 0) refuse("an image needs a width and a height");
    const from = eye && way(eye, "the direction to the eye");
    const wanted = pack(types.ImageOptions, { width, height, from, up: up && way(up, "the upward direction") });
    return this._contents(this.call("hw_image", all, all.length, wanted, out(u32)));
  }

  /**
   * Bodies as visible and hidden lines in a plane. `view` is "front", "back", "left",
   * "right", "top", "bottom" or "iso", or the direction in which the viewer looks.
   */
  draw(bodies, given) {
    const all = bodiesOf([bodies], "what is drawn");
    const { view = "iso", up, hidden = true, smooth = true, tolerance = 0.01 } =
      options(given, "the options of a drawing", "view", "up", "hidden", "smooth", "tolerance");
    if (typeof view === "string" && !Object.hasOwn(VIEWS, view))
      refuse(`there is no view "${view}", only ${Object.keys(VIEWS).join(", ")}`);
    const [direction, above] = typeof view === "string" ? VIEWS[view] : [way(view, "the view"), [0, 0, 1]];
    const wanted = pack(types.ViewOptions, {
      direction,
      up: up ? way(up, "the upward direction") : above,
      tolerance: number(tolerance, "the tolerance"),
      noHidden: 1 - yes(hidden, "`hidden`"),
      noSmooth: 1 - yes(smooth, "`smooth`"),
    });
    return this.make(Picture, "hw_draw", all, null, all.length, wanted);
  }

  // -------------------------------------------------------------------- files

  /**
   * Reads a STEP file, a Parasolid file or a file of Heartwood. A solid that cannot be read
   * becomes a warning, and the others are still there. Each part says with `first` and `at`
   * which part before it is the same solid, as `copies` does.
   *
   * A small file can place a solid very often. More bodies than `maxBodies` are refused.
   */
  read(file, given) {
    const { maxBodies = Infinity } = options(given, "the options for reading", "maxBodies");
    number(maxBodies, "`maxBodies`");
    const bytes = typeof file === "string" ? utf8.encode(file) : file;
    if (!(bytes instanceof ArrayBuffer) && !ArrayBuffer.isView(bytes))
      refuse(`a file must be a text or its bytes, not ${show(file)}`);
    const read = this.make(Thing, "hw_import_read", bytes, bytes.byteLength);
    const bodies = [];
    try {
      const [count, warnings] = this.call("hw_import_counts", read, out(u32), out(u32));
      if (count > maxBodies)
        throw new HeartwoodError(`the file has ${count} bodies, and only ${maxBodies} are allowed`, "too-large");
      const parts = [];
      for (let i = 0; i < count; i++) {
        const [number, name] = this.call("hw_import_body", read, i, out(u32), out(u32));
        const body = new Body(this, number);
        bodies.push(body);
        const tolerance = this.call("hw_import_tolerance", read, i, out(f64));
        parts.push({ body, name: name ? this.#text(name) : "", tolerance });
      }
      const copies = this.copies(bodies);
      parts.forEach((part, i) => Object.assign(part, copies[i]));
      const sentences = Array.from({ length: warnings }, (_, i) =>
        this.#text(this.call("hw_import_warning", read, i, out(u32))),
      );
      return { parts, warnings: sentences };
    } catch (error) {
      for (const body of bodies) body.free();
      throw error;
    } finally {
      read.free();
    }
  }
  /** A STEP file with some bodies. With `names`, each becomes a part of its own. */
  toSTEP(bodies, options) {
    const all = bodiesOf([bodies], "what is written");
    const packed = stepOptions(options, all.length);
    return this._contents(this.call("hw_step_bytes", all, all.length, packed, out(u32), null));
  }
  /**
   * A file in Heartwood's own format. `read` brings back every bit of it, with the
   * numbers and tags of the faces.
   */
  toNative(bodies, names = null) {
    const all = bodiesOf([bodies], "what is written");
    const list = names && nameList(names, all.length);
    return this._contents(this.call("hw_native_bytes", all, all.length, list, out(u32)));
  }
}

/** Where the viewer looks, and what is upwards. */
const VIEWS = {
  front: [[0, 1, 0], [0, 0, 1]],
  back: [[0, -1, 0], [0, 0, 1]],
  left: [[1, 0, 0], [0, 0, 1]],
  right: [[-1, 0, 0], [0, 0, 1]],
  top: [[0, 0, -1], [0, 1, 0]],
  bottom: [[0, 0, 1], [0, -1, 0]],
  iso: [[-1, 1, -1], [0, 0, 1]],
};
/** A direction for an option, where the kernel takes zero for any or for the usual one. */
function way(v, what) {
  if (vector(v, what).every((x) => x === 0)) refuse(`${what} has no length`);
  return v;
}

const [SUBTRACT, INTERSECT] = [1, 2];
const FORMATS = ["stl", "stl-text", "obj", "ply", "glb"];

const face = (id) => whole(id, "the number of a face");
const edge = (id) => whole(id, "the number of an edge");
/** A list of numbers of faces. */
function ids(list, what) {
  if (typeof list !== "object" || typeof list?.[Symbol.iterator] !== "function")
    refuse(`${what} is named by its number, or some in a list, not by ${show(list)}`);
  return Uint32Array.from(list, (id) => whole(id, `the number of ${what}`));
}
/** The radius in a filter, where 0 stands for any. */
function size(form, what) {
  if (form.radius === undefined && form.diameter === undefined) return 0;
  return radiusOf(form, what) || refuse(`the radius of ${what} is 0, and nothing is that small`);
}

/** A solid. It never changes: every operation gives a new one. */
export class Body extends Thing {
  #mass = null;

  #made(name, ...values) {
    return this.kernel.make(Body, name, this, ...values);
  }

  /**
   * Sentences about the cut, the hole or the intersection that made this body, when it is
   * probably not what was meant: which tools cut nothing, or that nothing is left.
   */
  notes = [];

  /** A body from a function that may have something to say about it. */
  #noted(name, ...values) {
    const { kernel } = this;
    const [made, notes] = kernel.call(name, this, ...values, out(u32), null, out(u32));
    const body = new Body(kernel, made);
    if (notes) body.notes = text.decode(kernel._contents(notes)).split("\n");
    return body;
  }

  /** This body together with others, given one by one or in a list. */
  union(...others) {
    const all = bodiesOf(others, "what is united");
    return all.length === 1 ? this.#made("hw_union", all[0]) : this.kernel.union(this, all);
  }
  /**
   * This body without the tools, given one by one or in a list. All of them in one call are
   * much faster than one by one. `notes` of the result names tools that cut nothing.
   */
  subtract(...tools) {
    const all = bodiesOf(tools, "tools");
    return this.#noted("hw_boolean_all", all, all.length, SUBTRACT);
  }
  /** What this body and all of the others have in common. */
  intersect(...others) {
    const all = bodiesOf(others, "what is intersected");
    return this.#noted("hw_boolean_all", all, all.length, INTERSECT);
  }
  /**
   * Drills a round hole at a place, or at each of a list of places.
   *
   * A place is where the hole starts, on the face that is drilled. From a point the hole
   * goes down, against z, and from a frame against its z axis, as if that stood on the face.
   * A point of two numbers starts at the top of the body. Without a `depth` the hole goes
   * through everything below. `counterbore: [diameter, depth]` makes room for a cylindrical
   * head, and `countersink: [diameter, angle]` for a flat one, where the angle is that of
   * the whole cone and a quarter turn when it is left out.
   */
  hole(at, given) {
    const form = options(given, "the form of a hole", "diameter", "radius", "depth", "counterbore", "countersink");
    const { depth, counterbore, countersink } = form;
    const pair = (value, what) => value === undefined ? [0, 0] : vector(value, what, 2);
    const sink = typeof countersink === "number" ? [countersink, Math.PI / 2] : countersink;
    const [boreDiameter, boreDepth] = pair(counterbore, "the counterbore");
    const [sinkDiameter, sinkAngle] = pair(sink, "the countersink");
    if (depth === 0) refuse("the depth of the hole is 0. Leave it out for a hole through all");
    const hole = pack(types.Hole, {
      diameter: 2 * radiusOf(form, "the hole"),
      depth: depth === undefined ? 0 : number(depth, "the depth of the hole"),
      counterboreDiameter: boreDiameter,
      counterboreDepth: boreDepth,
      countersinkDiameter: sinkDiameter,
      countersinkAngle: sinkAngle,
    });
    const one = !Array.isArray(at) || typeof at[0] === "number";
    let top = null;
    const places = (one ? [at] : at).map((p) => {
      if (p == null) refuse("a hole needs a place");
      if (!isList(p) || p.length !== 2) return frame(p);
      return frame([...vector(p, "the place", 2), (top ??= this.bounds.max[2])]);
    });
    return this.#noted("hw_hole", Float64Array.from(places.flat()), places.length, hole);
  }

  translate(by) {
    return this.#made("hw_translate", ...vector(by, "the shift"));
  }
  /** Turns by an angle in radians, right-handed about an axis. */
  rotate(about, angle) {
    return this.#made("hw_rotate", axis(about, "the axis"), number(angle, "the angle"));
  }
  scale(factor, centre = null) {
    return this.#made("hw_scale", place(centre, "the centre"), number(factor, "the factor"));
  }
  /** Mirrors in a plane, given by its normal or as `{ origin, normal }`. */
  mirror(plane) {
    return this.#made("hw_mirror", axis(plane, "the plane", "normal"));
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
    const { surface, ...rest } = this.kernel.call("hw_face", this, face(id), out(types.Face));
    return { id, ...surface, ...rest };
  }
  faceArea(id) {
    return this.kernel.call("hw_face_area", this, face(id), out(f64));
  }
  /** A point well inside a face, and the outward normal there. */
  facePoint(id) {
    const { Vec3 } = types;
    const [point, normal] = this.kernel.call("hw_face_point", this, face(id), out(Vec3), out(Vec3));
    return { point, normal };
  }
  /** The outward normal of a face at its place closest to a point. */
  faceNormal(id, point) {
    const p = Float64Array.from(vector(point, "the point"));
    return this.kernel.call("hw_face_normal", this, face(id), p, out(types.Vec3));
  }
  /** The edges around a face, loop by loop, as `{ edge, loop, forward }`. */
  faceEdges(id) {
    return this.kernel.list(types.Fin, "hw_face_edges", this, face(id));
  }
  /** What an edge is: its curve, ends, vertices, the two faces and its bounds. */
  edge(id) {
    const { curve, ...rest } = this.kernel.call("hw_edge", this, edge(id), out(types.Edge));
    return { id, ...curve, ...rest };
  }
  edgeLength(id) {
    return this.kernel.call("hw_edge_length", this, edge(id), out(f64));
  }
  /** The point after a fraction from 0 to 1 of an edge, and the tangent there. */
  edgePoint(id, fraction) {
    const { Vec3 } = types;
    const places = [out(Vec3), out(Vec3)];
    const [point, tangent] = this.kernel.call("hw_edge_point", this, edge(id), number(fraction, "the fraction"), ...places);
    return { point, tangent };
  }
  /**
   * The face that somebody means who points at it: the closest one to `point`, among
   * those that look along `facing`. One of the two may be left out.
   */
  findFace(given) {
    const { point, facing } = options(given, "a search for a face", "point", "facing");
    return this.#find("hw_find_face", place(point, "the point"), place(facing, "the direction"));
  }
  /** The edge closest to `point`, among those that run along `along` if that is given. */
  findEdge(given) {
    const { point, along } = options(given, "a search for an edge", "point", "along");
    return this.#find("hw_find_edge", place(point, "the point"), place(along, "the direction"));
  }
  #find(name, point, direction) {
    return this.kernel.call(name, this, point, direction, out(u32));
  }

  /**
   * The numbers of all faces that fit each condition that is given: their `kind`, flat faces
   * with this `normal`, round ones around an `axis`, the `radius` or `diameter`, `outward`
   * (false for the walls of holes), faces `touching` a point, and those with a `tag`.
   */
  findFaces(given) {
    const names = ["kind", "normal", "axis", "radius", "diameter", "outward", "touching", "tag"];
    const f = options(given, "a search for faces", ...names);
    return this.kernel.list(u32, "hw_find_faces", this, pack(types.FaceFilter, {
      kind: f.kind,
      outward: f.outward === undefined ? -1 : yes(f.outward, "`outward`"),
      normal: f.normal && way(f.normal, "the normal"),
      axis: f.axis && way(f.axis, "the axis"),
      radius: size(f, "a face"),
      touching: place(f.touching, "the point"),
      tag: f.tag === undefined ? null : BigUint64Array.of(long(f.tag, "a tag")),
    }));
  }
  /**
   * The numbers of all edges that fit each condition that is given: their `kind`, straight
   * ones `parallel` to a direction, round ones around an `axis`, the `radius` or `diameter`,
   * the `bend` ("convex" at the rim of a box, "concave" at the foot of a wall, "smooth"),
   * the edges `of` a face or of some faces, those `between` some faces, which have one of
   * them on both sides, and edges `touching` a point.
   */
  findEdges(given) {
    const names = ["kind", "parallel", "axis", "radius", "diameter", "bend", "of", "between", "touching"];
    const f = options(given, "a search for edges", ...names);
    if (f.of !== undefined && f.between !== undefined) refuse("a search for edges takes `of` or `between`, and not both");
    const around = f.of ?? f.between;
    const faces = around === undefined ? null : ids(typeof around === "number" ? [around] : around, "a face");
    return this.kernel.list(u32, "hw_find_edges", this, pack(types.EdgeFilter, {
      kind: f.kind,
      bend: f.bend,
      parallel: f.parallel && way(f.parallel, "the direction"),
      axis: f.axis && way(f.axis, "the axis"),
      radius: size(f, "an edge"),
      touching: place(f.touching, "the point"),
      // An empty list has no edges. A pointer to nothing would stand for all of them.
      faces: faces && (faces.length ? faces : Uint32Array.of(0)),
      faceCount: faces?.length,
      both: Number(f.between !== undefined),
    }));
  }
  /**
   * The faces that an earlier version of this body does not have, such as the walls of a
   * hole that was cut in between. Faces that only have another border now are not among
   * them. After an intersection, which numbers all faces anew, old ones can be.
   */
  facesSince(earlier) {
    return this.kernel.list(u32, "hw_faces_since", this, need(earlier, Body, "the earlier version"));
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
    return this.kernel._each(types.Place, count, "hw_locate", this, all, count, number(tolerance, "the tolerance"));
  }
  /** The closest place of the boundary to each point. */
  closest(points) {
    const all = flat(points, "the points");
    const count = all.length / 3;
    return this.kernel._each(types.Closest, count, "hw_closest", this, all, count);
  }

  /** Throws an error of the kind "invalid" when something is wrong with the body. */
  check(tolerance = 1e-6) {
    this.kernel.call("hw_check", this, number(tolerance, "the tolerance"));
  }
  /** A slower check that shares no code with the rest of the kernel. */
  audit() {
    this.kernel.call("hw_audit", this);
  }

  /** The least distance to another body, with a point on each. */
  distance(other) {
    return this.kernel.call("hw_distance", this, need(other, Body, "the other body"), out(types.Distance));
  }
  closerThan(other, clearance) {
    return this.kernel.call("hw_closer_than", this, need(other, Body, "the other body"), number(clearance, "the clearance"), out(u32)) === 1;
  }
  /** "apart", "touch" or "overlap". */
  clash(other) {
    return this.kernel.call("hw_clash", this, need(other, Body, "the other body"), out(clashNames));
  }

  /** What a plane cuts out of the body. */
  section(plane) {
    return this.kernel.make(Section, "hw_section", this, axis(plane, "the plane", "normal"));
  }
  /** The two parts on both sides of a plane. `above` is on the side of its normal. */
  split(plane) {
    const { kernel } = this;
    const at = axis(plane, "the plane", "normal");
    const [below, above] = kernel.call("hw_split", this, at, out(u32), out(u32));
    return { below: new Body(kernel, below), above: new Body(kernel, above) };
  }

  /**
   * Writes a number on some faces, or on all. Faces that are cut from them later
   * inherit it, so it tells where a face came from.
   */
  tag(tag, faces = null) {
    const some = faces && ids(faces, "a face");
    return this.#made("hw_tag_faces", some, some?.length ?? 0, long(tag, "a tag"));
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

  /** An image of the body in the format PNG. The options are those of `kernel.image`. */
  image(options) {
    return this.kernel.image(this, options);
  }
  /** The body as visible and hidden lines. The options are those of `kernel.draw`. */
  draw(options) {
    return this.kernel.draw(this, options);
  }

  /** A STEP file with this body. */
  toSTEP(options) {
    return this.kernel.toSTEP(this, options);
  }
  /** A file in Heartwood's own format. */
  toNative() {
    return this.kernel.toNative([this]);
  }
  /** A file with triangles: "stl", "stl-text", "obj", "ply" or "glb". */
  toMeshFile(format, options) {
    const number = choice(format, FORMATS, "the format");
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

const two = (v, what) => [...vector(v, what, 2)];
const three = (v, what) => [...vector(v, what)];
const NOT = "each number of a drawing";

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
    return this._add(0, [number(x, NOT), number(y, NOT)]);
  }
  /** A line. With `{ radius }`, the corner between it and the next line is round. */
  lineTo(x, y, given) {
    const { radius = 0 } = options(given, "a line", "radius");
    number(radius, "the radius of the corner");
    this._add(1, [number(x, NOT), number(y, NOT)]);
    return radius ? this._add(13, [radius]) : this;
  }
  /** The arc through a point to another one. */
  arcThrough(middle, end) {
    return this._add(2, [...two(middle, "the middle"), ...two(end, "the end")]);
  }
  /**
   * The arc around a centre. A whole circle when `end` is where the wire is now.
   *
   * With a radius it is `arcTo(end, { radius })`. Two arcs go that way around: it is the
   * short one, which is no more than a half circle, unless it has to be `large`.
   */
  arcTo(centre, end, clockwise = false) {
    if (!isList(end)) {
      const by = options(end, "an arc to a point", "radius", "clockwise", "large");
      const { radius, clockwise: turn = false, large = false } = by;
      if (radius === undefined) refuse("an arc needs a centre and an end, or an end and { radius }");
      const numbers = [...two(centre, "the end"), number(radius, "the radius"), yes(large, "`large`")];
      return this._add(12, numbers, yes(turn, "`clockwise`"));
    }
    const numbers = [...two(centre, "the centre"), ...two(end, "the end")];
    return this._add(3, numbers, yes(clockwise, "`clockwise`"));
  }
  /** The arc that goes on in the direction of the segment before it. */
  tangentArcTo(x, y) {
    return this._add(4, [number(x, NOT), number(y, NOT)]);
  }
  /** An arc of an ellipse whose first half axis is turned by `tilt` from the x axis. */
  ellipseArcTo(centre, radii, tilt, end, clockwise = false) {
    const [c, r] = [two(centre, "the centre"), two(radii, "the radii")];
    const numbers = [...c, ...r, number(tilt, "the tilt"), ...two(end, "the end")];
    return this._add(5, numbers, yes(clockwise, "`clockwise`"));
  }
  /** Ends the wire, with a line back to its start unless it is there already. */
  close() {
    return this._add(6, []);
  }
  /**
   * A whole wire of lines. `radius` rounds its corners. A corner with three numbers has a
   * radius of its own as the third, which may be 0.
   */
  polygon(corners, radius = 0) {
    if (!Array.isArray(corners)) refuse(`the corners must be a list, not ${show(corners)}`);
    number(radius, "the radius of the corners");
    const all = corners.map((c) => vector(c, "a corner", isList(c) && c.length === 3 ? 3 : 2));
    all.forEach(([x, y, own = radius], i) => {
      this._add(i ? 1 : 0, [x, y]);
      if (own) this._add(13, [own]);
    });
    return this.close();
  }
  /**
   * A polygon with equal sides, such as a hexagon. Its size is the width `acrossFlats`, as a
   * wrench measures it, or `acrossCorners`. The first corner lies to the right of the
   * centre, or turned from there by `tilt`. `radius` rounds the corners.
   */
  regularPolygon(center, sides, given) {
    const names = ["acrossFlats", "acrossCorners", "tilt", "radius"];
    const { acrossFlats, acrossCorners, tilt = 0, radius = 0 } = options(given, "a regular polygon", ...names);
    if ((acrossFlats === undefined) === (acrossCorners === undefined))
      refuse("a regular polygon needs acrossFlats or acrossCorners, one of them");
    const widths = [number(acrossFlats ?? 0, "`acrossFlats`"), number(acrossCorners ?? 0, "`acrossCorners`")];
    const middle = two(center, "the center");
    whole(sides, "the number of sides");
    return this._add(14, [...middle, sides, ...widths, number(tilt, "the tilt"), number(radius, "the radius")]);
  }
  circle(centre, radius) {
    return this._add(7, [...two(centre, "the centre"), number(radius, "the radius")]);
  }
  ellipse(centre, radii, tilt = 0) {
    return this._add(8, [...two(centre, "the centre"), ...two(radii, "the radii"), number(tilt, "the tilt")]);
  }
  /** Between two opposite corners, with round corners if there is a radius. */
  rectangle(corner, opposite, radius = 0) {
    const numbers = [...two(corner, "the corner"), ...two(opposite, "the corner")];
    return number(radius, "the radius") ? this._add(10, [...numbers, radius]) : this._add(9, numbers);
  }
  /** The outline of a disc that moves from one point to another. */
  slot(from, to, radius) {
    return this._add(11, [...two(from, "the start"), ...two(to, "the end"), number(radius, "the radius")]);
  }
  get area() {
    return this._kernel.call("hw_profile_area", this, out(f64));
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
    return this._add(0, three(point, "the point"));
  }
  arcThrough(middle, end) {
    return this._add(1, [...three(middle, "the middle"), ...three(end, "the end")]);
  }
  tangentArcTo(point) {
    return this._add(2, three(point, "the point"));
  }
  /** Joins the end to the start. Must be the last step. */
  close() {
    return this._add(3, []);
  }
  get length() {
    return this._kernel.call("hw_path_length", this, out(f64));
  }
  /** A place at the start with z along the path, for drawing the profile on. */
  get startFrame() {
    return this._kernel.call("hw_path_start_frame", this, out(types.Frame));
  }
}

/** Bodies as visible and hidden lines in a plane. `draw` makes it. */
export class Picture extends Thing {
  #lines = null;
  /**
   * The lines, each visible or hidden as a whole. They are exact. Where several fall onto
   * each other, one of them stands for all.
   */
  get lines() {
    return (this.#lines ??= this.kernel.list(types.PictureLine, "hw_picture_lines", this));
  }
  /** A chain of points along the line with this number, ends included. */
  points(index) {
    return this.kernel.list(types.Vec2, "hw_picture_points", this, whole(index, "the number of the line"));
  }
  /** The picture as the text of an SVG file. */
  toSVG() {
    return this.#file(0);
  }
  /** The picture as the text of a DXF file. */
  toDXF() {
    return this.#file(1);
  }
  #file(format) {
    return text.decode(this.kernel._contents(this.kernel.call("hw_picture_bytes", this, format, out(u32))));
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
    const all = this.kernel.list(types.Pair, "hw_group_clashes", this, number(clearance, "the clearance"));
    return all.map(({ a, b, distance }) => ({ a, b, ...distance }));
  }
  /** The body of the group that is closest to another body. */
  nearest(body) {
    const places = [out(u32), out(types.Distance)];
    const [index, distance] = this.kernel.call("hw_group_nearest", this, need(body, Body, "the body"), ...places);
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
