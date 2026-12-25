// These types need TypeScript 5.7 or newer, and the library ES2022 or newer.
/// <reference lib="esnext.disposable" />

/** A point or a direction. */
export type Vec3 = readonly [x: number, y: number, z: number] | Float64Array | Float32Array;
/** A point in the plane of a drawing. */
export type Vec2 = readonly [x: number, y: number] | Float64Array | Float32Array;
type Point = [x: number, y: number, z: number];

/**
 * Where something stands: a point, or a frame. `z` and `x` may have any length, and `x` is
 * made square to `z`. A part that is left out is that of the world.
 */
export type Place = Vec3 | { origin?: Vec3; z?: Vec3; x?: Vec3 };
/** An axis: a direction through the origin of the world, or one through a point. */
export type Axis = Vec3 | { origin?: Vec3; direction: Vec3 };
/** A plane: its normal, for a plane through the origin of the world, or one with a point. */
export type Plane = Vec3 | { origin?: Vec3; normal: Vec3 };
export interface Frame {
  origin: Point;
  z: Point;
  x: Point;
}
export interface Box {
  min: Point;
  max: Point;
}

/** What went wrong, for a program. The message says it for people. */
export type ErrorKind =
  /** An argument is missing, not finite or out of range. */
  | "argument"
  /** The object has been freed. */
  | "freed"
  /** The body has no face, edge or vertex with this number. */
  | "not-found"
  /** The boolean operation was refused. */
  | "boolean"
  /** The drawing is not a profile. */
  | "profile"
  /** The extrusion, turn or pipe was refused. */
  | "sweep"
  /** `check` or `audit` found a fault. */
  | "invalid"
  /** The file is not one that the kernel reads. */
  | "step"
  | "file"
  /**
   * The mesh would be too large, the file has more bodies than allowed, or there is no more
   * memory. After the last one the kernel is lost, and `kernel.lost` says so.
   */
  | "too-large"
  | "room"
  /** A mistake inside the kernel, or a kernel that is lost already: `load` a new one. */
  | "internal"
  /** A file of Heartwood is damaged, or a newer version wrote it. */
  | "damaged"
  /** A distance, a clash, a section or a split could not be worked out. */
  | "relate"
  /** A drawing with visible and hidden lines was refused. */
  | "view"
  /** From `connect`: the call took longer than the limit, and its worker was stopped. */
  | "time"
  /** From `connect`: another call ended the worker while this one waited. Try it again. */
  | "lost"
  | "unknown";

/** The kernel refused to do something. The message is the kernel's own. */
export class HeartwoodError extends Error {
  constructor(message: string, kind: ErrorKind);
  readonly kind: ErrorKind;
}

// These are in the library of the DOM and in the types of Node. A project with neither of them
// has none of these values.
type WasmModule = typeof globalThis extends { WebAssembly: { Module: { prototype: infer T } } } ? T : never;
type WasmExports = typeof globalThis extends { WebAssembly: { Instance: { prototype: { exports: infer T } } } } ? T : any;
type Address = typeof globalThis extends { URL: { prototype: infer T } } ? T : never;
type Answer = typeof globalThis extends { Response: { prototype: infer T } } ? T : never;

/** Where a module comes from: an address, an answer of `fetch`, its bytes, or itself. */
export type Source = string | Address | Answer | ArrayBuffer | ArrayBufferView | WasmModule;
export interface KernelOptions {
  /**
   * The most bytes of memory that the kernel may use, 4 GB unless given. When it needs more
   * it stops with an error of the kind "too-large" and is lost.
   */
  memory?: number;
}
/** Starts a kernel from the module of this package, or from another place. */
export function load(source?: Source | Promise<Source>, options?: KernelOptions): Promise<Kernel>;
/** Compiles the module once, for several workers that then `load` it. */
export function compile(source?: Source): Promise<WasmModule>;

/**
 * Something that lives in the kernel. The kernel frees it at some time after the program has
 * lost it, and never before the program has given way to the browser, so not during a loop.
 * The browser does not see how large it is either. So call `free` on what you no longer need,
 * use `kernel.tidy`, or declare it with `using`.
 */
export class Thing {
  constructor(kernel: Kernel, id: number);
  readonly kernel: Kernel;
  /** Its number in the kernel. Throws after `free`. */
  readonly id: number;
  readonly freed: boolean;
  /** Gives the memory back now. Freeing twice does nothing. */
  free(): void;
  [Symbol.dispose](): void;
}

export interface MeshOptions {
  /** Largest distance between a triangle and the true surface. 0.01 unless given. */
  chord?: number;
  /** Largest turn from one point of an edge to the next, in radians. 0.5 unless given. */
  angle?: number;
}
export interface Mesh {
  /** Three numbers for each vertex. */
  positions: Float32Array<ArrayBuffer>;
  /** Unit normals of the true surface, three numbers for each vertex. */
  normals: Float32Array<ArrayBuffer>;
  /** The face of each vertex, to find out what was clicked. */
  faces: Uint32Array<ArrayBuffer>;
  /** Three for each triangle, anticlockwise when seen from outside. */
  indices: Uint32Array<ArrayBuffer>;
}
export type MeshFormat = "stl" | "stl-text" | "obj" | "ply" | "glb";

export interface StepOptions {
  /** Name of the product, or of the assembly when there are `names`. */
  name?: string;
  /** Time in the header of the file. Now, unless given. */
  time?: Date | string;
  /** How far a spline may lie from the exact curve that it stands for. 1e-6 unless given. */
  tolerance?: number;
  schema?: "AP214" | "AP242";
  /** The unit in the file. The numbers of bodies are millimetres. */
  unit?: "mm" | "cm" | "m" | "in";
}

export interface Mass {
  volume: number;
  area: number;
  centroid: Point;
  /** Inertia tensor about the centroid, along the axes of the world. */
  inertia: [Point, Point, Point];
  /** Estimated absolute error of the volume. */
  error: number;
}
export type SurfaceKind = "plane" | "cylinder" | "cone" | "sphere" | "torus" | "nurbs";
/** Numbers that a kind of surface does not have are 0. */
export interface Face {
  id: number;
  kind: SurfaceKind;
  /** Plane: z is the normal. Others: z is the axis. */
  frame: Frame;
  radius: number;
  /** The tube of a torus. */
  minorRadius: number;
  /** The angle between the axis and the wall of a cone. */
  halfAngle: number;
  /** Whether the body lies on the inner side, as in a boss, and not outside, as in a hole. */
  outward: boolean;
  /** Number of closed loops around the face. A whole sphere has none. */
  loops: number;
  /** What `tag` wrote, or 0. A `bigint` only when it is beyond 2^53. */
  tag: number | bigint;
  bounds: Box;
}
export type CurveKind =
  | "line"
  | "circle"
  | "ellipse"
  | "parabola"
  | "hyperbola"
  /** The curve in which two surfaces meet. */
  | "intersection"
  | "nurbs";
/** Numbers that a kind of curve does not have are 0. */
export interface Curve {
  kind: CurveKind;
  /** Line: z is the direction. Others: z is square to the plane of the curve. */
  frame: Frame;
  radius: number;
  minorRadius: number;
  focal: number;
}
export interface Edge extends Curve {
  id: number;
  start: Point;
  end: Point;
  /** Both are null for a closed edge, such as the rim of a cylinder. */
  vertices: [number | null, number | null];
  /** The faces that meet here. */
  faces: [number, number];
  bounds: Box;
}
export interface Vertex {
  id: number;
  point: Point;
  tolerance: number;
}
export interface Hit {
  /** The hit is at origin + t * direction. */
  t: number;
  point: Point;
  face: number;
  /** Whether the ray goes into the body here. */
  enters: boolean;
}
export interface Closest {
  point: Point;
  distance: number;
  kind: "nothing" | "face" | "edge" | "vertex";
  id: number | null;
}
export type Clash = "apart" | "touch" | "overlap" | "unclear";
export interface Distance {
  /** 0 when the bodies touch or overlap. */
  distance: number;
  clash: Clash;
  /** A point of each body. */
  points: [Point, Point];
  kinds: [Closest["kind"], Closest["kind"]];
  ids: [number | null, number | null];
}

/** Bodies, or lists of them, which may hold lists themselves. */
export type Bodies = Body | Iterable<Bodies>;

/** A round hole as drawings give it. */
export type HoleOptions = ({ diameter: number } | { radius: number }) & {
  /** From the start to the flat floor. Without it the hole goes through everything below. */
  depth?: number;
  /** Room for a cylindrical head. */
  counterbore?: readonly [diameter: number, depth: number];
  /** Room for a flat head. The angle is that of the whole cone, a quarter turn unless given. */
  countersink?: number | readonly [diameter: number, angle: number];
};
/** Where a hole starts. A point of two numbers is on the top of the body. */
export type HolePlace = Place | Vec2;

/** What faces have to be like. All conditions that are given have to hold. */
export interface FaceFilter {
  kind?: SurfaceKind;
  /** Flat faces that look exactly this way. */
  normal?: Vec3;
  /** Cylinders, cones and tori around an axis that runs this way, either way around. */
  axis?: Vec3;
  /** Of a cylinder or a ball, or of the tube of a torus. */
  radius?: number;
  diameter?: number;
  /** False for the walls of holes, and true for those of pins. */
  outward?: boolean;
  /** Faces that go through this point. */
  touching?: Vec3;
  /** Faces with this number from `tag`. */
  tag?: number | bigint;
}
/** What edges have to be like. All conditions that are given have to hold. */
export interface EdgeFilter {
  kind?: CurveKind;
  /** Straight edges that run this way, either way around. */
  parallel?: Vec3;
  /** Circles and ellipses around an axis that runs this way. */
  axis?: Vec3;
  /** Of a circle. */
  radius?: number;
  diameter?: number;
  /** "convex" as at the rim of a box, "concave" as at the foot of a wall. */
  bend?: "concave" | "convex" | "smooth";
  /** The edges around a face, or around any of some faces. */
  of?: number | Iterable<number>;
  /** Edges that have one of these faces on both sides. */
  between?: Iterable<number>;
  /** Edges that go through this point. */
  touching?: Vec3;
}

export interface ImageOptions {
  /** In pixels, at most 4096. 640 by 480 unless given. */
  width?: number;
  height?: number;
  /** The direction from the bodies to the eye: the front, the right and above unless given. */
  eye?: Vec3;
  /** What points up in the image: z, or y for a look along z. */
  up?: Vec3;
}
export interface DrawOptions {
  /** A name, or the direction in which the viewer looks. "iso" unless given. */
  view?: "front" | "back" | "left" | "right" | "top" | "bottom" | "iso" | Vec3;
  up?: Vec3;
  /** False leaves out hidden lines. */
  hidden?: boolean;
  /** False leaves out edges where faces go on smoothly. */
  smooth?: boolean;
  /** How far points and files may be from a curve that is no line or arc. 0.01 unless given. */
  tolerance?: number;
}
type Flat = [x: number, y: number];
export interface PictureLine {
  visible: boolean;
  /** A bend between two faces, the place where a curved face turns away, or a smooth edge. */
  kind: "sharp" | "outline" | "smooth";
  /** "intersection" stands for any other curve. `points` gives points of all of them. */
  shape: CurveKind;
  /** The place of the body in the list, and its edge, or its face for an outline. */
  body: number;
  on: "edge" | "face";
  id: number;
  start: Flat;
  end: Flat;
  /** From here on for circles and ellipses, and otherwise 0. */
  center: Flat;
  radius: number;
  minorRadius: number;
  /** The angle of the longer axis. */
  tilt: number;
  /** Where the line begins, counted from the longer axis against the clock. */
  angle: number;
  /** How far it turns. Below 0 it runs with the clock. */
  turn: number;
}
/** Bodies as visible and hidden lines in a plane. `draw` makes it. */
export class Picture extends Thing {
  readonly lines: PictureLine[];
  /** A chain of points along the line with this number, ends included. */
  points(index: number): Flat[];
  /** The text of an SVG file. */
  toSVG(): string;
  /** The text of a DXF file. */
  toDXF(): string;
}

/** What a body is a copy of, see `kernel.copies`. */
export interface Copy {
  /** The place in the list of the first body with the same solid, which may be its own. */
  first: number;
  /** Moves the first body onto this one: three rows of four numbers, with the shift last. */
  at: number[];
}

/** A solid. It never changes: every operation gives a new one that shares memory with it. */
export class Body extends Thing {
  /**
   * Sentences about the cut, the hole or the intersection that made this body, when it is
   * probably not what was meant: which tools cut nothing, or that nothing is left.
   */
  readonly notes: readonly string[];

  /** This body together with others, given one by one or in lists. */
  union(...others: Bodies[]): Body;
  /**
   * This body without the tools. All in one call are much faster than one by one. `notes` of
   * the result names tools that cut nothing.
   */
  subtract(...tools: Bodies[]): Body;
  /** What this body and all of the others have in common. */
  intersect(...others: Bodies[]): Body;
  /**
   * Drills a round hole at a place, or at each of a list of places. A place is where the hole
   * starts, on the face that is drilled. From a point it goes down, against z, and from a
   * frame against its z axis, as if that stood on the face and looked out of it.
   */
  hole(at: HolePlace | readonly HolePlace[], options: HoleOptions): Body;

  translate(by: Vec3): Body;
  /** Turns by an angle in radians, right-handed about an axis. */
  rotate(about: Axis, angle: number): Body;
  /** Scales about a centre, or about the origin of the world. */
  scale(factor: number, centre?: Vec3 | null): Body;
  mirror(plane: Plane): Body;
  /** Moves the body so that the origin and axes of the world land on a place. */
  place(at: Place): Body;
  /** Moves by three rows of four numbers. They must not shear or stretch one way only. */
  transform(rows: ArrayLike<number>): Body;
  /** The same body under a second object, to be freed on its own. */
  copy(): Body;

  /** Mass properties with density 1. */
  readonly mass: Mass;
  readonly volume: number;
  readonly area: number;
  readonly bounds: Box;
  readonly counts: { faces: number; edges: number; vertices: number };
  /** The numbers of all faces. They can have gaps. */
  readonly faces: Uint32Array;
  readonly edges: Uint32Array;
  readonly vertices: Vertex[];
  /** For each face, in the order of `faces`, the number of the shell that it is in. */
  readonly shells: Uint32Array;

  face(id: number): Face;
  faceArea(id: number): number;
  /** A point well inside a face, and the outward normal there. */
  facePoint(id: number): { point: Point; normal: Point };
  /** The outward normal of a face at its place closest to a point. */
  faceNormal(id: number, point: Vec3): Point;
  /** The edges around a face, loop by loop. */
  faceEdges(id: number): { edge: number; loop: number; forward: boolean }[];
  edge(id: number): Edge;
  edgeLength(id: number): number;
  /** The point after a fraction from 0 to 1 of an edge, and the tangent there. */
  edgePoint(id: number, fraction: number): { point: Point; tangent: Point };
  /** The face closest to a point, among those that look along `facing`. */
  findFace(how: { point?: Vec3 | null; facing?: Vec3 | null }): number;
  /** The edge closest to a point, among those that run along `along`. */
  findEdge(how: { point: Vec3; along?: Vec3 | null }): number;
  /** The numbers of all faces that fit each condition. */
  findFaces(how?: FaceFilter): Uint32Array;
  /** The numbers of all edges that fit each condition. */
  findEdges(how?: EdgeFilter): Uint32Array;
  /**
   * The faces that an earlier version of this body does not have, such as the walls of a hole
   * that was cut in between. Faces that only have another border now are not among them. After
   * an intersection, which numbers all faces anew, faces that went on can be.
   */
  facesSince(earlier: Body): Uint32Array;

  /** The first place where a ray goes into or out of the body. */
  firstHit(origin: Vec3, direction: Vec3): Hit | null;
  /** The same for many rays, each with six numbers: its origin and its direction. */
  firstHits(rays: Float64Array | Float32Array | readonly ArrayLike<number>[]): (Hit | null)[];
  /** For each point whether it is inside, outside or on a face. */
  locate(
    points: Float64Array | Float32Array | readonly Vec3[],
    tolerance?: number,
  ): { side: "outside" | "inside" | "boundary"; face: number | null }[];
  /** The closest place of the boundary to each point. */
  closest(points: Float64Array | Float32Array | readonly Vec3[]): Closest[];

  /** Throws an error of the kind "invalid" when something is wrong with the body. */
  check(tolerance?: number): void;
  /** A slower check that shares no code with the rest of the kernel. */
  audit(): void;

  /** The least distance to another body. */
  distance(other: Body): Distance;
  /** Whether another body is nearer than `clearance`. Quicker than `distance`. */
  closerThan(other: Body, clearance: number): boolean;
  clash(other: Body): Clash;
  /** What a plane cuts out of the body, right below the plane. */
  section(plane: Plane): Section;
  /** The two parts on both sides of a plane. `above` is on the side of its normal. */
  split(plane: Plane): { below: Body; above: Body };
  /** Writes a number on faces, or on all. Faces that are cut from them inherit it. */
  tag(tag: number | bigint, faces?: Iterable<number> | null): Body;

  /** Triangles for a graphics card. The arrays are yours, so a worker can hand them over. */
  mesh(options?: MeshOptions): Mesh;
  /**
   * The same without a copy. The arrays are windows into the memory of the kernel: do not
   * keep them, write to them, or call the kernel before `use` returns.
   */
  viewMesh<T>(options: MeshOptions | undefined, use: (mesh: Mesh) => T): T;
  /** The edges for drawing: two points, and so six numbers, for each piece of a line. */
  lines(options?: MeshOptions): Float32Array<ArrayBuffer>;

  /** An image in the format PNG, with a transparent background. */
  image(options?: ImageOptions): Uint8Array<ArrayBuffer>;
  /** The body as visible and hidden lines. */
  draw(options?: DrawOptions): Picture;

  toSTEP(options?: StepOptions & { names?: readonly string[] }): Uint8Array<ArrayBuffer>;
  /** A file in Heartwood's own format, which brings back every bit. */
  toNative(): Uint8Array<ArrayBuffer>;
  toMeshFile(format: MeshFormat, options?: MeshOptions): Uint8Array<ArrayBuffer>;
}

/** A flat region: closed wires of lines and arcs. A wire inside another one is a hole. */
export class Profile {
  private constructor();
  moveTo(x: number, y: number): this;
  /** A line. With a radius, the corner between it and the next line is round. */
  lineTo(x: number, y: number, options?: { radius?: number }): this;
  arcThrough(middle: Vec2, end: Vec2): this;
  /** The arc around a centre. A whole circle when `end` is where the wire is now. */
  arcTo(centre: Vec2, end: Vec2, clockwise?: boolean): this;
  /**
   * The arc to an end with a radius. Two arcs go that way around: it is the short one, which
   * is no more than a half circle, unless it has to be `large`.
   */
  arcTo(end: Vec2, by: { radius: number; clockwise?: boolean; large?: boolean }): this;
  /** The arc that goes on in the direction of the segment before it. */
  tangentArcTo(x: number, y: number): this;
  ellipseArcTo(centre: Vec2, radii: Vec2, tilt: number, end: Vec2, clockwise?: boolean): this;
  /** Ends the wire, with a line back to its start unless it is there already. */
  close(): this;
  /**
   * A whole wire of lines. `radius` rounds its corners. A corner with three numbers has a
   * radius of its own as the third.
   */
  polygon(corners: readonly (Vec2 | Vec3)[], radius?: number): this;
  /**
   * A polygon with equal sides, such as a hexagon. Its size is the width across flats, as a
   * wrench measures it, or across corners. The first corner lies to the right of the centre,
   * or turned from there by `tilt`. `radius` rounds the corners.
   */
  regularPolygon(
    center: Vec2,
    sides: number,
    options: ({ acrossFlats: number } | { acrossCorners: number }) & { tilt?: number; radius?: number },
  ): this;
  circle(centre: Vec2, radius: number): this;
  ellipse(centre: Vec2, radii: Vec2, tilt?: number): this;
  rectangle(corner: Vec2, opposite: Vec2, radius?: number): this;
  /** The outline of a disc that moves from one point to another. */
  slot(from: Vec2, to: Vec2, radius: number): this;
  readonly area: number;
  free(): void;
}

/** A chain of lines and arcs in space. */
export class Path {
  private constructor();
  lineTo(point: Vec3): this;
  arcThrough(middle: Vec3, end: Vec3): this;
  tangentArcTo(point: Vec3): this;
  /** Joins the end to the start. Must be the last step. */
  close(): this;
  readonly length: number;
  /** A place at the start with z along the path, for drawing the profile on. */
  readonly startFrame: Frame;
  free(): void;
}

/** Closed outlines in the plane of a cut. */
export class Section extends Thing {
  readonly area: number;
  readonly frame: Frame;
  readonly curves: (Curve & {
    start: Point;
    end: Point;
    /** The face that the plane cuts here. */
    face: number;
    /** The number of the outline that this is a piece of. */
    outline: number;
    hole: boolean;
  })[];
  lines(options?: MeshOptions): Float32Array<ArrayBuffer>;
  profile(): Profile;
}

/** Many bodies that are asked about together. A body is named by its place in the list. */
export class Group extends Thing {
  /** All pairs that touch, overlap or are less than `clearance` apart. */
  clashes(clearance?: number): (Distance & { a: number; b: number })[];
  nearest(body: Body): Distance & { index: number };
  closest(point: Vec3): Closest & { index: number };
}

export class Kernel {
  /** From the exports of an instance of the module. `load` does this for you. */
  constructor(exports: WasmExports, close?: () => void);
  /** Ends the kernel, and its threads if it has some. It cannot be used after that. */
  close(): void;
  /** Whether the kernel has stopped. Nothing works after that, and a new one is needed. */
  readonly lost: boolean;
  /** The version of the kernel, such as "0.1.0". */
  readonly version: string;
  /** How many objects have not been freed, for finding leaks. */
  readonly liveObjects: number;
  /** Bytes of memory that the module has taken. */
  readonly memoryUsed: number;

  empty(): Body;
  /** A block with one corner at its place and its sides along the axes. */
  block(x: number, y: number, z: number, at?: Place): Body;
  /** A cylinder that stands on its place and goes along z. */
  cylinder(radius: number, height: number, at?: Place): Body;
  /** What is between two cylinders with one axis: a washer, a bush or a straight pipe. */
  tube(outerRadius: number, innerRadius: number, height: number, at?: Place): Body;
  /** A cone or a part of one. One of the radii may be 0. */
  cone(bottomRadius: number, topRadius: number, height: number, at?: Place): Body;
  sphere(radius: number, at?: Place): Body;
  torus(majorRadius: number, minorRadius: number, at?: Place): Body;
  /** A straight prism over a polygon in the x-y plane of its place. */
  prism(corners: readonly Vec2[], height: number, at?: Place): Body;

  /** An empty drawing in the x-y plane of a place. */
  profile(at?: Place): Profile;
  path(start: Vec3): Path;
  /** Lines between points, with an arc of a radius at every corner. */
  roundedPath(points: readonly Vec3[], radius: number): Path;
  /** Pushes a profile to a height, along a vector, or between two heights. */
  extrude(
    profile: Profile,
    by: number | Vec3 | { from?: number; to: number } | { height: number; draft?: number },
  ): Body;
  /** Turns a profile about an axis in its plane, all the way around unless told otherwise. */
  revolve(profile: Profile, about: Axis, angle?: number): Body;
  /** Moves a profile along a path that starts in its plane and square to it. */
  pipe(profile: Profile, path: Path): Body;

  /**
   * Points that share a circle, such as the bolts of a flange. The first one lies in the
   * direction `start` from the x axis, and the others follow against the clock.
   */
  roundPoints(count: number, radius: number, options: { center: Vec3; start?: number }): Point[];
  roundPoints(count: number, radius: number, options?: { center?: Vec2; start?: number }): Flat[];

  /** Unites many bodies in one step, which is much faster than one after another. */
  union(...bodies: Bodies[]): Body;
  group(...bodies: Bodies[]): Group;
  /**
   * Tells which bodies are copies of one solid, so that a viewer needs the triangles of each
   * first one only. Copies come from moves, and from files that place a solid many times.
   */
  copies(...bodies: Bodies[]): Copy[];
  /** An image of some bodies in the format PNG, with a transparent background. */
  image(bodies: Bodies, options?: ImageOptions): Uint8Array<ArrayBuffer>;
  /** Bodies as visible and hidden lines in a plane. */
  draw(bodies: Bodies, options?: DrawOptions): Picture;

  /**
   * Reads a STEP file, a Parasolid file (.x_t, .x_b) or a file of Heartwood. A file of a
   * stranger can take long and much memory: run the kernel in a worker, and give `load` a
   * limit on memory and `connect` one on time.
   *
   * Names and warnings can hold any text from the file, also HTML. Show them with
   * `textContent`.
   */
  read(
    file: string | ArrayBuffer | ArrayBufferView,
    options?: {
      /** A small file can place a solid very often. More bodies than this are refused. */
      maxBodies?: number;
    },
  ): {
    /** Each part says which part before it is the same solid, as `copies` does. */
    parts: (Copy & {
      body: Body;
      name: string;
      /** How far an edge is from its faces at most. `check` with at least this. */
      tolerance: number;
    })[];
    /** Sentences about what was left out or looks wrong. */
    warnings: string[];
  };
  /** A STEP file with some bodies. With `names`, each becomes a part of its own. */
  toSTEP(
    bodies: Bodies,
    options?: StepOptions & { names?: readonly string[] },
  ): Uint8Array<ArrayBuffer>;
  /** A file in Heartwood's own format, which `read` brings back bit by bit. */
  toNative(bodies: Bodies, names?: readonly string[] | null): Uint8Array<ArrayBuffer>;

  /**
   * Runs `work` and then frees every object that it made, except for those in what it
   * returns: one object, or lists, plain objects, maps and sets that hold some.
   */
  tidy<T>(work: (kernel: Kernel) => T): T;
  /**
   * The same for an async function. One of them can run at a time, and what other parts of
   * the program make while it waits is freed with the rest.
   */
  tidyAsync<T>(work: (kernel: Kernel) => T | Promise<T>): Promise<T>;
  /** Takes objects out of the `tidy` that is running, so that they stay. Gives them back. */
  keep<T>(value: T): T;

  /**
   * Calls any function of `heartwood.h`, and throws when its status is an error. An argument
   * is a number, null, an object of the kernel, a list of such objects, a string, a typed
   * array for a pointer to numbers, or `out(type)` for a pointer to a result. Nothing is
   * checked about them: a text where the function wants a number becomes an address.
   */
  call(name: string, ...values: unknown[]): any;
  /** The object that a function makes, whose place is the last argument. */
  make<T extends Thing>(
    Kind: new (kernel: Kernel, id: number) => T,
    name: string,
    ...values: unknown[]
  ): T;
  /** The entries of an array that a function fills. */
  list(type: Type, name: string, ...values: unknown[]): any;
}

/** How a value lies in the memory of the module. */
export interface Type {
  readonly size: number;
  readonly align: number;
}
/** A place for a result of `kernel.call`. */
export function out(type: Type): unknown;
/** A structure to pass to `kernel.call`. */
export function pack(type: Type, value: unknown): unknown;
/** The structures of `heartwood.h`, without the `Hw` of their names. */
export const types: Readonly<Record<string, Type>>;
