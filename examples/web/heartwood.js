// The C interface of Heartwood in a web page or in node, without any tools.
//
// `Kernel.call` reaches every function of `heartwood.h`. The methods below it wrap
// the functions that the example needs, and show how to wrap more.

/** The kernel refused to do something. The text is the kernel's own. */
export class HeartwoodError extends Error {
  constructor(text, status) {
    super(text);
    this.name = "HeartwoodError";
    /** One of the `HW_ERROR` constants of the header. */
    this.status = status;
  }
}

/** Loads the module from the first of some addresses that has one. */
export async function load(...addresses) {
  for (const address of addresses) {
    const answer = await fetch(address).catch(() => null);
    if (answer?.ok) return start(await answer.arrayBuffer());
  }
  throw new Error(`there is no WebAssembly module at ${addresses.join(" or ")}`);
}

/** Starts the module from its bytes. */
export async function start(bytes) {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  return new Kernel(instance.exports);
}

/** Room for a result, `size` bytes, to pass to `Kernel.call`. */
export const room = (size) => new Room(size);

class Room {
  constructor(size) {
    this.size = size;
    /** The result as a `DataView`, after the call. */
    this.view = null;
  }
  number(at = 0) {
    return this.view.getUint32(at, true);
  }
  doubles(at, count) {
    return Array.from({ length: count }, (_, i) => this.view.getFloat64(at + 8 * i, true));
  }
}

/** A structure of `size` zero bytes with strings at some places in it. */
class Texts {
  constructor(size, places) {
    this.size = size;
    this.places = places;
  }
}

/** Something that lives in the kernel. */
class Thing {
  constructor(kernel, id) {
    this.kernel = kernel;
    this.id = id;
    kernel.release.register(this, id, this);
  }
  /**
   * Gives the memory back now. Otherwise that happens at some time after the
   * page has lost the object.
   */
  free() {
    this.kernel.release.unregister(this);
    this.kernel.call("hw_free", this);
    this.id = 0;
  }
}

/** A point, or a frame `{ origin, z, x }`, as the nine numbers of an `HwFrame`. */
function frame(at) {
  if (!at) return null;
  const { origin, z, x } = Array.isArray(at) ? { origin: at, z: [0, 0, 1], x: [1, 0, 0] } : at;
  return Float64Array.of(...origin, ...z, ...x);
}

const SURFACES = ["plane", "cylinder", "cone", "sphere", "torus", "nurbs"];

export class Kernel {
  #c;
  #dead = null;

  constructor(exports) {
    this.#c = exports;
    this.release = new FinalizationRegistry((id) => this.#dead ?? this.#c.hw_free(id));
  }

  /**
   * Calls a function of the header, and throws when its status is an error.
   *
   * An argument can be a number, `null`, an object of the kernel, a string, a typed
   * array for a pointer to numbers, or a `room` for a pointer to a result.
   */
  call(name, ...values) {
    if (this.#dead) throw new HeartwoodError(this.#dead, 12);
    const c = this.#c;
    const lent = [];
    const lend = (bytes) => {
      const at = c.hw_alloc(bytes.length);
      if (!at) throw new Error("the kernel is out of memory");
      lent.push([at, bytes.length]);
      new Uint8Array(c.memory.buffer, at, bytes.length).set(bytes);
      return at;
    };
    const rooms = [];
    const plain = (value) => {
      if (value === null) return 0;
      if (value instanceof Thing) return value.id;
      if (value instanceof Room) {
        const at = lend(new Uint8Array(value.size));
        rooms.push([value, at]);
        return at;
      }
      if (typeof value === "string") return lend(new TextEncoder().encode(value + "\0"));
      if (value instanceof Texts) {
        const view = new DataView(new ArrayBuffer(value.size));
        for (const [at, text] of value.places) view.setUint32(at, plain(text), true);
        return plain(view);
      }
      if (ArrayBuffer.isView(value)) {
        return lend(new Uint8Array(value.buffer, value.byteOffset, value.byteLength));
      }
      return value;
    };
    try {
      const status = c[name](...values.map(plain));
      if (status) throw new HeartwoodError(this.#text(c.hw_last_error()), status);
      for (const [room, at] of rooms) {
        room.view = new DataView(this.#copy(at, room.size).buffer);
      }
    } catch (error) {
      if (!(error instanceof WebAssembly.RuntimeError)) throw error;
      // The module has stopped in the middle of its work and cannot go on.
      this.#dead = this.#text(c.hw_last_error()) || String(error);
      throw new HeartwoodError(this.#dead, 12);
    } finally {
      if (!this.#dead) lent.forEach(([at, size]) => c.hw_dealloc(at, size));
    }
  }

  // The memory of the module moves when it grows, so nobody keeps a view of it.
  #copy(at, size) {
    return new Uint8Array(this.#c.memory.buffer, at, size).slice();
  }

  #text(at) {
    const bytes = new Uint8Array(this.#c.memory.buffer, at);
    return new TextDecoder().decode(bytes.slice(0, bytes.indexOf(0)));
  }

  /** The object that a function makes. Its place is the last argument. */
  make(Kind, name, ...values) {
    const out = room(4);
    this.call(name, ...values, out);
    return new Kind(this, out.number());
  }

  /** The entries of an array that a function fills, each `size` bytes long. */
  list(name, size, ...values) {
    const count = room(4);
    this.call(name, ...values, null, 0, count);
    const out = room(size * count.number());
    this.call(name, ...values, out, count.number(), count);
    return out;
  }

  /** `count` entries of the kernel's memory as a typed array of their own. */
  numbers(Kind, at, count) {
    return new Kind(this.#copy(at, count * Kind.BYTES_PER_ELEMENT).buffer);
  }

  /** The contents of a byte buffer, which is released. */
  bytes(buffer) {
    const [data, size] = [room(4), room(4)];
    this.call("hw_bytes_view", buffer, data, size);
    const out = this.#copy(data.number(), size.number());
    buffer.free();
    return out;
  }

  liveObjects() {
    return this.#c.hw_live_objects();
  }

  block(x, y, z, at = null) {
    return this.make(Body, "hw_block", frame(at), x, y, z);
  }
  cylinder(radius, height, at = null) {
    return this.make(Body, "hw_cylinder", frame(at), radius, height);
  }
  sphere(radius, at = null) {
    return this.make(Body, "hw_sphere", frame(at), radius);
  }
}

/** A solid. It never changes: every operation gives a new one. */
export class Body extends Thing {
  union(other) {
    return this.kernel.make(Body, "hw_union", this, other);
  }
  intersect(other) {
    return this.kernel.make(Body, "hw_intersect", this, other);
  }
  subtract(...tools) {
    const ids = Uint32Array.from(tools, (tool) => tool.id);
    // The last argument is a place for a report, which nobody needs here.
    const out = room(4);
    this.kernel.call("hw_subtract_all", this, ids, tools.length, out, null);
    return new Body(this.kernel, out.number());
  }

  get mass() {
    const out = room(15 * 8);
    this.kernel.call("hw_mass", this, out);
    const [volume, area, ...rest] = out.doubles(0, 5);
    return { volume, area, centroid: rest };
  }

  /** The numbers of all faces or edges. */
  get faces() {
    return new Uint32Array(this.kernel.list("hw_faces", 4, this).view.buffer);
  }
  get edges() {
    return new Uint32Array(this.kernel.list("hw_edges", 4, this).view.buffer);
  }

  /** What a face is, given its number. */
  face(id) {
    const [face, area] = [room(168), room(8)];
    this.kernel.call("hw_face", this, id, face);
    this.kernel.call("hw_face_area", this, id, area);
    return {
      kind: SURFACES[face.view.getInt32(0, true)],
      radius: face.doubles(80, 1)[0],
      minorRadius: face.doubles(88, 1)[0],
      area: area.doubles(0, 1)[0],
    };
  }

  /** The first face that a ray meets, or null. */
  firstHit(origin, direction) {
    const hit = room(40);
    this.kernel.call("hw_first_hits", this, Float64Array.of(...origin, ...direction), 1, hit);
    const face = hit.number(32);
    return face === 0xffffffff ? null : face;
  }

  /** Vertex and index buffers for a graphics card, with the face of each vertex. */
  drawing(chord, angle = 0.3) {
    const mesh = this.kernel.make(Thing, "hw_mesh", this, Float64Array.of(chord, angle));
    const out = room(6 * 4);
    this.kernel.call("hw_mesh_drawing", mesh, out);
    const [positions, normals, faces, vertices, indices, count] = new Uint32Array(out.view.buffer);
    const drawing = {
      positions: this.kernel.numbers(Float32Array, positions, 3 * vertices),
      normals: this.kernel.numbers(Float32Array, normals, 3 * vertices),
      faces: this.kernel.numbers(Uint32Array, faces, vertices),
      indices: this.kernel.numbers(Uint32Array, indices, count),
    };
    mesh.free();
    return drawing;
  }

  /** The edges as pairs of points, for drawing lines. */
  lines(chord, angle = 0.3) {
    const options = Float64Array.of(chord, angle);
    const out = [];
    for (const edge of this.edges) {
      const { view } = this.kernel.list("hw_edge_line", 24, this, edge, options);
      const p = new Float64Array(view.buffer);
      for (let i = 0; i + 3 < p.length; i += 3) out.push(...p.slice(i, i + 6));
    }
    return new Float32Array(out);
  }

  toSTEP(name = "Part") {
    // An HwStepOptions, whose size the header gives. The module does not know the time.
    const options = new Texts(32, [[0, name], [4, new Date().toISOString().slice(0, 19)]]);
    const out = room(4);
    this.kernel.call("hw_step_bytes", Uint32Array.of(this.id), 1, options, out, null);
    return this.kernel.bytes(new Thing(this.kernel, out.number()));
  }

  toSTL(chord) {
    const mesh = this.kernel.make(Thing, "hw_mesh", this, Float64Array.of(chord, 0.3));
    const file = this.kernel.make(Thing, "hw_mesh_bytes", Uint32Array.of(mesh.id), 1, 0);
    mesh.free();
    return this.kernel.bytes(file);
  }
}
