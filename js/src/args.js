// Arguments as a page gives them, and what is checked about them.
//
// A module of WebAssembly takes numbers and nothing else. JavaScript makes a number of
// nearly everything: null becomes 0, true becomes 1, and the text of a slider would be taken
// for the address of a text. So every argument is checked here before it goes to the kernel.

/** The kernel refused to do something. The message is the kernel's own. */
export class HeartwoodError extends Error {
  name = "HeartwoodError";
  constructor(message, kind) {
    super(message);
    this.kind = kind;
  }
}
export const refuse = (message) => {
  throw new HeartwoodError(message, "argument");
};

/** A value in a message, in a few words. */
export function show(value) {
  if (typeof value === "string") return `the text ${JSON.stringify(value.slice(0, 40))}`;
  if (Array.isArray(value)) return `a list of ${value.length}`;
  if (typeof value === "bigint") return `the bigint ${value}n`;
  if (typeof value === "function") return "a function";
  if (value && typeof value === "object") return `an object (${value.constructor?.name || "Object"})`;
  return String(value);
}

/** The kernel itself says when a number is not finite or out of range. */
export function number(value, what) {
  if (typeof value === "number") return value;
  const hint = typeof value === "string" && value.trim() && !Number.isNaN(Number(value));
  return refuse(
    `${what} must be a number, not ${show(value)}${hint ? ". Number(...) makes one of a text" : ""}`,
  );
}
/** A number of 32 bits that names or counts something. */
export function whole(value, what, most = 0xffffffff) {
  if (Number.isInteger(value) && value >= 0 && value <= most) return value;
  return refuse(`${what} must be a whole number from 0 to ${most}, not ${show(value)}`);
}
/** A number of 64 bits. */
export function long(value, what) {
  const fits = typeof value === "bigint" ? value < 2n ** 64n : Number.isSafeInteger(value);
  if (fits && value >= 0) return BigInt(value);
  return refuse(`${what} must be a whole number from 0 to 2^53, or a bigint below 2^64, not ${show(value)}`);
}
export function yes(value, what) {
  if (typeof value === "boolean") return Number(value);
  return refuse(`${what} must be true or false, not ${show(value)}`);
}

export const isList = (v) => Array.isArray(v) || (ArrayBuffer.isView(v) && !(v instanceof DataView));
export function vector(v, what, count = 3) {
  if (!isList(v) || v.length !== count) refuse(`${what} needs ${count} numbers in a list, not ${show(v)}`);
  for (let i = 0; i < count; i++) number(v[i], `each number of ${what}`);
  return v;
}
/** The same as an array for the kernel, or null when it may be left out. */
export const place = (v, what) => (v == null ? null : Float64Array.from(vector(v, what)));

/** Points as a list of lists, or as a typed array that has them one after another. */
export function flat(points, what, count = 3) {
  if (!isList(points)) refuse(`${what} must be a list, not ${show(points)}`);
  if (ArrayBuffer.isView(points)) {
    if (points.length % count) refuse(`${what} need ${count} numbers each`);
    if (typeof points[0] === "bigint") number(points[0], `each number of ${what}`);
    return Float64Array.from(points);
  }
  const all = new Float64Array(count * points.length);
  points.forEach((p, i) => all.set(vector(p, `each of ${what}`, count), count * i));
  return all;
}

/** Options by name. One that nobody knows is a mistake in writing, and would do nothing. */
export function options(given, what, ...names) {
  if (given == null) return {};
  if (typeof given !== "object" || isList(given)) refuse(`${what} must be an object, not ${show(given)}`);
  for (const name of Object.keys(given))
    if (!names.includes(name)) refuse(`${what} can have ${names.join(", ")}, but no "${name}"`);
  return given;
}

/** Any direction across `z`. */
function across([x, y, z]) {
  const [a, b, c] = [x, y, z].map(Math.abs);
  if (a <= b && a <= c) return [0, -z, y];
  return b <= c ? [z, 0, -x] : [-y, x, 0];
}
/** The nine numbers of a point, or of a frame of which all parts may be left out. */
export function frame(at) {
  const parts = isList(at) ? { origin: at } : options(at, "a place", "origin", "z", "x");
  const { origin = [0, 0, 0], z = [0, 0, 1], x } = parts;
  vector(z, "the z axis");
  const side = x ?? (z[0] === 0 && z[1] === 0 ? [1, 0, 0] : across(z));
  return [...vector(origin, "the origin"), ...z, ...vector(side, "the x axis")];
}
export const placement = (at) => (at == null ? null : Float64Array.from(frame(at)));

/** A direction through the origin of the world, or `{ origin, direction }`. */
export function axis(value, what, name = "direction") {
  if (value == null) refuse(`${what} must be a list or an object, not ${value}`);
  const parts = isList(value) ? { [name]: value } : options(value, what, "origin", name);
  return Float64Array.of(
    ...vector(parts.origin ?? [0, 0, 0], "the origin"),
    ...vector(parts[name], `the ${name} of ${what}`),
  );
}

/** A radius that may be given as a diameter. */
export function radiusOf({ radius, diameter }, what) {
  if (radius !== undefined && diameter !== undefined) refuse(`${what} has a radius and a diameter`);
  if (diameter !== undefined) return number(diameter, `the diameter of ${what}`) / 2;
  if (radius === undefined) refuse(`${what} needs a radius or a diameter`);
  return number(radius, `the radius of ${what}`);
}

/** The place of a name in a list. */
export function choice(value, names, what) {
  const at = names.indexOf(value);
  if (at < 0) refuse(`${what} must be one of ${names.join(", ")}, not ${show(value)}`);
  return at;
}
