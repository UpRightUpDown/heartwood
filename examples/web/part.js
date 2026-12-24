// The part on the page: a strainer plate with a raised rim, four posts, and many holes
// with countersinks. A large hole is then cut through it wherever the visitor drags it.

/** Outer size of the plate, in millimetres. */
export const PLATE = { width: 160, depth: 100, height: 16, floor: 7 };
/** The number on the walls of the large hole, by which the page finds and paints them. */
export const WALL = 1;

const { width, depth, height, floor } = PLATE;
/** Where posts stand, from the middle of the plate. */
const POSTS = [-1, 1].flatMap((x) => [-1, 1].map((y) => [x * 66, y * 36]));

/** Columns, rows and the distance between holes for about `count` of them. */
export function grid(count) {
  const [w, d] = [width - 40, depth - 30];
  const rows = Math.max(2, Math.round(Math.sqrt((count * d) / w)));
  const pitch = d / rows;
  return { rows, columns: Math.floor(w / pitch), pitch };
}

/** The volume of the plate by a formula, to test the kernel. */
export function plateVolume(count) {
  const { PI } = Math;
  const rounded = (w, d, r) => w * d - (4 - PI) * r * r;
  const { rows, columns, pitch } = grid(count);
  const r = pitch / 5;
  const tray = rounded(width, depth, 12) * height - rounded(width - 10, depth - 10, 7) * (height - floor);
  const posts = POSTS.length * PI * (36 * (height - 2 - floor) - 2.5 ** 2 * (height - 2));
  // The cone is wider than the hole in the upper half of its way through the floor.
  return tray + posts - rows * columns * PI * (r * r * floor + (7 / 24) * r ** 3);
}

/** The plate without the large hole. */
export function plate(kernel, count) {
  const outline = (inset, radius) =>
    kernel
      .profile()
      .rectangle([inset - width / 2, inset - depth / 2], [width / 2 - inset, depth / 2 - inset], radius);
  return kernel.tidy(() => {
    const tray = kernel
      .extrude(outline(0, 12), height)
      .subtract(kernel.extrude(outline(5, 7), { from: floor, to: height + 1 }));
    const posts = POSTS.map(([x, y]) => kernel.cylinder(6, height - 2, [x, y, 0]));
    const { rows, columns, pitch } = grid(count);
    const radius = pitch / 5;
    const tools = POSTS.map(([x, y]) => kernel.cylinder(2.5, height, [x, y, -1]));
    for (let i = 0; i < columns; i++)
      for (let j = 0; j < rows; j++) {
        const [x, y] = [(i - (columns - 1) / 2) * pitch, (j - (rows - 1) / 2) * pitch];
        const drill = kernel.cylinder(radius, floor + 2, [x, y, -1]);
        // The cone goes on a little above the floor of the tray.
        const sink = kernel.cone(radius / 2, 2 * radius, 1.5 * radius, [x, y, floor - radius]);
        tools.push(drill, sink);
      }
    return tray.union(...posts).subtract(...tools);
  });
}

/** What the large hole takes away: a cylinder that leans by `tilt` degrees along x. */
export function drill(kernel, { x, y, radius, tilt }) {
  const lean = (tilt * Math.PI) / 180;
  const z = [Math.sin(lean), 0, Math.cos(lean)];
  const back = 60;
  const origin = [x - back * z[0], y, floor - back * z[2]];
  return kernel.tidy(() => kernel.cylinder(radius, 2 * back, { origin, z }).tag(WALL));
}
