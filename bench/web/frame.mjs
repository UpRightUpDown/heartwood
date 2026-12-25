// The places of the solids in `bench/baselines/cases.json`, in the forms that kernels ask for.

const cross = (a, b) => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];

export function frame({ at, x = [1, 0, 0], z = [0, 0, 1] }) {
  const y = cross(z, x);
  const plain = x[0] === 1 && z[2] === 1;
  // Three rows of four numbers. The columns are the axes and the origin.
  const rows = [0, 1, 2].map((i) => [x[i], y[i], z[i], at[i]]);
  return { at, x, y, z, plain, rows };
}

/** The turn of a frame as an axis and an angle. */
export function turn({ x, y, z }) {
  const angle = Math.acos(Math.min(1, Math.max(-1, (x[0] + y[1] + z[2] - 1) / 2)));
  let axis = [y[2] - z[1], z[0] - x[2], x[1] - y[0]];
  if (Math.PI - angle < 1e-6) {
    // Half a turn. The axis is a column of (R + 1) that is not zero.
    const columns = [
      [x[0] + 1, x[1], x[2]],
      [y[0], y[1] + 1, y[2]],
      [z[0], z[1], z[2] + 1],
    ];
    axis = columns.sort((a, b) => Math.hypot(...b) - Math.hypot(...a))[0];
  }
  const long = Math.hypot(...axis) || 1;
  return { axis: axis.map((v) => v / long), angle };
}
