// The part on the page.

/** A flange: a disc and a hub, with a bore and a ring of bolt holes. */
export function flange(kernel, { bolts, hole, bore, thickness }) {
  const disc = kernel.cylinder(50, thickness);
  const hub = kernel.cylinder(bore + 6, 28);
  const holes = Array.from({ length: bolts }, (_, i) => {
    const angle = (2 * Math.PI * i) / bolts;
    const at = [39 * Math.cos(angle), 39 * Math.sin(angle), 0];
    return kernel.cylinder(hole, thickness, at);
  });
  const parts = [disc, hub, kernel.cylinder(bore, 28), ...holes];
  const whole = disc.union(hub);
  const body = whole.subtract(...parts.slice(2));
  [...parts, whole].forEach((part) => part.free());
  return body;
}
