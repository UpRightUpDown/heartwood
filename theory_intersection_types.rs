//! One input for each type in which two of the exact surfaces can meet, run in
//! many random positions, against an oracle that does not use the solver.
//!
//! The oracle walks a grid over the first surface, looks for changes of sign of
//! the distance to the second and bisects each one. A point it finds that no
//! curve passes is a lost branch. Points where the grid's ends are nearer than
//! 1e-6 to the second surface are not used, so a touch is no crossing for it.
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, intersect_surfaces};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3};
use std::f64::consts::{PI, TAU};

struct Case {
    name: &'static str,
    a: Surface,
    b: Surface,
    /// Half the size of the region.
    h: f64,
    /// Connected pieces of the crossing part, and points where branches cross
    /// or end on an apex.
    parts: usize,
    nodes: usize,
}

fn cyl(o: Point, z: Vec3, r: f64) -> Surface {
    Surface::Cylinder { f: Frame::from_z(o, z), r }
}
/// A cone given by its apex.
fn cone(p: Point, z: Vec3, half: f64) -> Surface {
    let z = z.unit();
    Surface::cone(Frame::from_z(p + z, z), half.tan(), half)
}
fn ball(o: Point, r: f64) -> Surface {
    Surface::Sphere { f: Frame::from_z(o, vec3(0.0, 0.0, 1.0)), r }
}
fn torus(o: Point, z: Vec3, major: f64, minor: f64) -> Surface {
    Surface::Torus { f: Frame::from_z(o, z), major, minor }
}
fn plane(o: Point, z: Vec3) -> Surface {
    Surface::plane(o, z.unit())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Points where the surfaces cross.
fn oracle(a: &Surface, b: &Surface, o: Point, h: f64, n: usize) -> Vec<Point> {
    let lin = |i: usize, lo: f64, hi: f64| lo + (hi - lo) * (i as f64 + 0.377) / n as f64;
    let par = |i: usize, j: usize| match a {
        Surface::Cylinder { f, .. } => {
            let m = (o - f.o).dot(f.z);
            vec2(lin(i, 0.0, TAU), lin(j, m - h, m + h))
        }
        Surface::Cone { r, sin, .. } => vec2(lin(i, 0.0, TAU), -r / sin + lin(j, 0.0, 3.0 * h)),
        Surface::Sphere { .. } => vec2(lin(i, 0.0, TAU), lin(j, -0.5 * PI, 0.5 * PI)),
        Surface::Torus { .. } => vec2(lin(i, 0.0, TAU), lin(j, -PI, PI)),
        Surface::Plane(f) => {
            let q = f.to_local(o);
            vec2(q.x + lin(i, -h, h), q.y + lin(j, -h, h))
        }
        _ => unreachable!(),
    };
    let g = |uv| b.dist(a.eval(uv));
    let mut out = Vec::new();
    let vals: Vec<f64> = (0..(n + 1) * (n + 1)).map(|k| g(par(k % (n + 1), k / (n + 1)))).collect();
    for j in 0..=n {
        for i in 0..=n {
            for (k, l) in [(i + 1, j), (i, j + 1)] {
                if k > n || l > n {
                    continue;
                }
                let (v, w) = (vals[i + j * (n + 1)], vals[k + l * (n + 1)]);
                if v * w >= 0.0 || v.abs().min(w.abs()) < 1e-6 {
                    continue;
                }
                let (p, q) = (par(i, j), par(k, l));
                let (mut lo, mut hi) = (0.0, 1.0);
                let at = |x: f64| vec2(p.x + (q.x - p.x) * x, p.y + (q.y - p.y) * x);
                for _ in 0..50 {
                    let m = 0.5 * (lo + hi);
                    if g(at(m)) * v > 0.0 { lo = m } else { hi = m }
                }
                let x = a.eval(at(0.5 * (lo + hi)));
                // A cone's distance also changes sign on the far side of its
                // apex, where there is no surface.
                if b.dist(x).abs() < 1e-9 && x.dist(o) < h && on(b, x) && on(a, x) {
                    out.push(x);
                }
            }
        }
    }
    out
}

fn on(s: &Surface, x: Point) -> bool {
    match s {
        Surface::Cone { f, .. } => (x - s.apex().unwrap()).dot(f.z) > -1e-9,
        _ => true,
    }
}

/// Points at a distance of at most h / 100 where the curve is in the ball.
fn fill(c: &Curve, a: f64, b: f64, o: Point, h: f64, depth: u32, out: &mut Vec<Point>) {
    let (p, q) = (c.eval(a), c.eval(b));
    let l = p.dist(q);
    if depth < 20 && l > 0.02 * h && seg_dist(o, p, q) < h + 0.3 * l {
        let m = 0.5 * (a + b);
        fill(c, a, m, o, h, depth + 1, out);
        fill(c, m, b, o, h, depth + 1, out);
    } else {
        out.push(p);
    }
}

fn seg_dist(p: Point, a: Point, b: Point) -> f64 {
    let d = b - a;
    let l = d.norm2();
    let t = if l > 0.0 { ((p - a).dot(d) / l).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(a + d * t)
}

#[derive(Default)]
struct Got {
    unknown: bool,
    same: bool,
    open: usize,
    closed: usize,
    nodes: usize,
    parts: usize,
    off: f64,
    lost: f64,
    far: Option<Point>,
    panic: bool,
    /// From the point that is off most to the nearest singular point.
    from_node: f64,
}

fn run(a: &Surface, b: &Surface, o: Point, h: f64) -> Got {
    let region = Aabb { min: o - vec3(h, h, h), max: o + vec3(h, h, h) };
    let mut out = Got::default();
    let got = std::panic::catch_unwind(|| intersect_surfaces(a, b, &region, 1e-7));
    let Ok(got) = got else { return Got { panic: true, ..out } };
    let (curves, singular) = match got {
        SurfacePair::Unknown => return Got { unknown: true, ..out },
        SurfacePair::Coincident(_) => return Got { same: true, ..out },
        SurfacePair::Meets { curves, singular } => (curves, singular),
    };
    let lines: Vec<Vec<Point>> = curves
        .iter()
        .map(|c| {
            // A curve can be thousands of times longer than the region, so even
            // steps would miss it. Between nodes the curve turns little.
            let mut ts: Vec<f64> = match &c.curve {
                Curve::Section(s) => {
                    let n: Vec<f64> = s.nodes.iter().map(|n| n.t).collect();
                    n.windows(2).flat_map(|w| (0..12).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / 12.0)).collect()
                }
                _ => (0..600).map(|i| c.t0 + (c.t1 - c.t0) * i as f64 / 600.0).collect(),
            };
            ts.push(c.t1);
            let mut out: Vec<Point> = Vec::new();
            for w in ts.windows(2) {
                fill(&c.curve, w[0], w[1], o, h, 0, &mut out);
            }
            out.push(c.curve.eval(c.t1));
            out
        })
        .collect();
    for p in lines.iter().flatten().filter(|p| p.dist(o) < h) {
        let d = a.dist(*p).abs().max(b.dist(*p).abs());
        if d > out.off {
            out.off = d;
            out.from_node = singular.iter().map(|s| s.dist(*p)).fold(f64::INFINITY, f64::min);
        }
    }
    out.closed = curves.iter().filter(|c| c.closed).count();
    out.open = curves.len() - out.closed;
    // Only what is inside the ball counts.
    let seen: Vec<bool> = lines.iter().map(|l| l.iter().any(|p| p.dist(o) < h)).collect();
    let mut nodes: Vec<Point> = Vec::new();
    for s in &singular {
        if s.dist(o) < h && nodes.iter().all(|n| n.dist(*s) > 1e-4) {
            nodes.push(*s);
        }
    }
    out.nodes = nodes.len();
    // Pieces joined where one ends on another or both meet a node.
    let n = lines.len();
    let mut up: Vec<usize> = (0..n + nodes.len()).collect();
    fn root(up: &[usize], mut i: usize) -> usize {
        while up[i] != i {
            i = up[i];
        }
        i
    }
    for i in 0..n {
        for (k, s) in nodes.iter().enumerate() {
            if lines[i].windows(2).any(|w| seg_dist(*s, w[0], w[1]) < 1e-4) {
                let (x, y) = (root(&up, i), root(&up, n + k));
                up[x] = y;
            }
        }
        for j in 0..n {
            let e = [lines[i][0], *lines[i].last().unwrap()];
            if i != j && e.iter().any(|e| lines[j].windows(2).any(|w| seg_dist(*e, w[0], w[1]) < 1e-5)) {
                let (x, y) = (root(&up, i), root(&up, j));
                up[x] = y;
            }
        }
    }
    let mut roots: Vec<usize> = (0..n).filter(|i| seen[*i]).map(|i| root(&up, i)).collect();
    roots.sort();
    roots.dedup();
    out.parts = roots.len();
    let pts = oracle(a, b, o, h, 150);
    let mut lost = 0;
    let mut worst = 0.0;
    for p in &pts {
        let d = lines.iter().flat_map(|l| l.windows(2)).map(|w| seg_dist(*p, w[0], w[1])).fold(f64::INFINITY, f64::min);
        if d > 0.01 * h.max(1.0) {
            lost += 1;
        }
        if d > worst {
            worst = d;
            out.far = Some(*p);
        }
    }
    out.lost = lost as f64 / pts.len().max(1) as f64;
    out
}

fn main() {
    let (o, x, y, z) = (vec3(0.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0));
    let deg = PI / 180.0;
    let dir = |tilt: f64, az: f64| vec3((tilt * deg).sin() * (az * deg).cos(), (tilt * deg).sin() * (az * deg).sin(), (tilt * deg).cos());
    let unit = cyl(o, z, 1.0);
    // A cone about the unit ball, from a point `d` away.
    let round = |d: Vec3| cone(d, -d, (1.0 / d.norm()).asin());
    let ring = torus(o, z, 2.0, 0.7);
    let level = |beta: f64, c: f64| plane(dir(beta, 0.0) * c, dir(beta, 0.0));
    let s = |beta: f64| 2.0 * (beta * deg).sin();
    let vill = (0.7f64 / 2.0).asin() / deg;
    // A cylinder that touches the ring at the tube angle `v`, with its axis
    // turned by `w` from the ring's direction, and is so thick that the
    // difference of the two curvatures has rank one.
    let cusp = |v: f64, w: f64| {
        let ((sv, cv), (sw, cw)) = ((v * deg).sin_cos(), (w * deg).sin_cos());
        let p = vec3(2.0 + 0.7 * cv, 0.0, 0.7 * sv);
        let (n, m) = (vec3(cv, 0.0, sv), vec3(-sv, 0.0, cv));
        let k = cv / (2.0 + 0.7 * cv);
        let r = sw * sw / k + cw * cw * 0.7;
        cyl(p - n * r, y * cw + m * sw, r)
    };
    let c = |name, a: &Surface, b: Surface, h, parts, nodes| Case { name, a: a.clone(), b, h, parts, nodes };
    let cases = vec![
        // Regular pencils.
        c("1  [1111] two ovals: cyl+cyl", &unit, cyl(o, x, 0.5), 3.0, 2, 0),
        c("1  [1111] two ovals: cyl+cone", &unit, cone(x * 5.0, -x, 0.1), 3.0, 2, 0),
        c("1  [1111] two ovals: ball+cyl", &ball(o, 1.0), cyl(x * 0.2, z, 0.5), 3.0, 2, 0),
        c("1  [1111] two ovals: cone+cone", &cone(z * -3.0, z, 0.4), cone(vec3(4.0, 0.1, 0.0), -x, 0.1), 6.0, 2, 0),
        c("2  [1111] none: cyl+cyl", &unit, cyl(y * 2.0, x, 0.5), 3.0, 0, 0),
        c("3  [1111] one oval: cyl+cyl", &unit, cyl(y * 0.6, x, 0.7), 3.0, 1, 0),
        c("3  [1111] one oval: ball+cyl", &ball(o, 1.0), cyl(x * 0.8, z, 0.5), 3.0, 1, 0),
        c("3  [1111] one oval: cone+cone", &cone(z * -3.0, z, 0.4), cone(vec3(4.0, 1.1, 0.0), -x, 0.15), 6.0, 1, 0),
        c("5  [211] node: cyl+cyl", &unit, cyl(y * 0.4, x, 0.6), 3.0, 1, 1),
        c("5  [211] node: ball+cyl", &ball(o, 2.0), cyl(x, z, 1.0), 3.0, 1, 1),
        c("5  [211] node at apex: ball+cone", &ball(o, 1.0), cone(z, -dir(60.0, 20.0), 45.0 * deg), 3.0, 1, 1),
        c("5  [211] node at apex: cyl+cone", &unit, cone(x, -dir(90.0, 20.0) + dir(0.0, 0.0) * 1.2, 45.0 * deg), 4.0, 1, 1),
        c("6  [211] oval + point: ball+cone", &ball(o, 1.0), cone(z, -dir(10.0, 20.0), 30.0 * deg), 3.0, 1, 1),
        c("6  [211] oval + point: cyl+cone", &unit, cone(x, -dir(80.0, 10.0), 30.0 * deg), 4.0, 1, 1),
        c("7  [211] outside touch: ball+cyl", &ball(o, 1.0), cyl(x * 1.5, z, 0.5), 3.0, 0, 0),
        c("7  [211] outside touch: cyl+cyl", &unit, cyl(y * 1.5, x, 0.5), 3.0, 0, 0),
        c("9  [22] line + cubic: cyl+cone 90", &unit, cone(vec3(1.0, 0.0, -2.0), dir(25.0, 90.0), 25.0 * deg), 4.0, 1, 1),
        c("9  [22] line + cubic: cyl+cone 130", &unit, cone(vec3(1.0, 0.0, -2.0), dir(25.0, 130.0), 25.0 * deg), 4.0, 1, 1),
        c("9  [22] line + cubic: cyl+cone 50", &unit, cone(vec3(1.0, 0.0, -2.0), dir(25.0, 50.0), 25.0 * deg), 4.0, 1, 1),
        c("9  [22] line + cubic: cone+cone up", &cone(vec3(0.0, 0.0, -2.0), dir(25.0, 180.0), 25.0 * deg), cone(vec3(0.0, 0.0, -1.0), dir(20.0, 80.0), 20.0 * deg), 4.0, 1, 1),
        c("9  [22] line + cubic: cone+cone facing", &cone(vec3(0.0, 0.0, -2.0), dir(25.0, 180.0), 25.0 * deg), cone(vec3(0.0, 0.0, 2.0), dir(160.0, 80.0), 20.0 * deg), 4.0, 1, 2),
        c("11 [31] cusp: ball+cone", &ball(o, 1.0), cone(z, -dir(60.0, 20.0), 30.0 * deg), 3.0, 1, 1),
        c("11 [31] cusp: cyl+cone", &unit, cone(x, -dir(90.0, 60.0), 30.0 * deg), 4.0, 1, 1),
        c("13 [(11)11] two conics, 2 nodes: cyl+cyl", &unit, cyl(o, dir(50.0, 30.0), 1.0), 3.0, 1, 2),
        c("13 [(11)11] two conics, 2 nodes: cyl+cone", &unit, round(dir(60.0, 0.0) * 2.0), 4.0, 1, 2),
        c("13 [(11)11] two conics, 2 nodes: cone+cone", &round(z * 2.0), round(dir(80.0, 0.0) * 2.0), 4.0, 1, 2),
        c("14 [(11)11] two conics, one a nappe: cyl+cone", &unit, round(dir(20.0, 0.0) * 2.0), 6.0, 1, 0),
        c("14 [(11)11] two circles: ball+cyl", &ball(o, 1.0), cyl(o, z, 0.5), 3.0, 2, 0),
        c("13 [(11)11] conic at infinity: cone+cone", &cone(o, z, 0.5), cone(x, z, 0.5), 4.0, 1, 0),
        c("14 [(11)11] conic at infinity: cone+cone", &cone(o, z, 0.5), cone(vec3(0.3, 0.0, 1.0), -z, 0.5), 4.0, 1, 0),
        c("16 [(11)11] none: ball in cyl", &unit, ball(o, 0.5), 3.0, 0, 0),
        c("17 [(11)11] one circle: ball+ball", &ball(o, 1.0), ball(x, 0.8), 3.0, 1, 0),
        c("19 [(111)1] touch along circle: ball+cyl", &unit, ball(o, 1.0), 3.0, 0, 0),
        c("20 [(111)1] none: concentric balls", &ball(o, 1.0), ball(o, 0.8), 3.0, 0, 0),
        c("24 [2(11)] circle + point: ball+cone", &ball(o, 1.0), cone(z, -z, 0.5), 3.0, 1, 1),
        c("25 [2(11)] outside touch: ball+ball", &ball(o, 1.0), ball(x * 1.5, 0.5), 3.0, 0, 0),
        // Singular pencils.
        c("[1{3}] conic + double line: cyl+cone in", &unit, cone(vec3(1.0, 0.0, -1.0), dir(25.0, 180.0), 25.0 * deg), 4.0, 1, 1),
        c("[1{3}] double line only: cyl+cone out", &unit, cone(vec3(1.0, 0.0, -1.0), dir(25.0, 0.0), 25.0 * deg), 4.0, 0, 1),
        c("[1{3}] conic + double line: cone+cone", &cone(o, dir(25.0, 180.0), 25.0 * deg), cone(z, dir(35.0, 180.0), 35.0 * deg), 5.0, 1, 1),
        c("[1{3}] conic + double line: cone facing", &cone(o, dir(25.0, 180.0), 25.0 * deg), cone(z * 3.0, dir(145.0, 180.0), 35.0 * deg), 5.0, 1, 2),
        c("ball touches apex from outside", &ball(o, 1.0), cone(z, z, 0.5), 3.0, 0, 1),
        c("plane through apex, no more", &cone(o, z, 0.5), plane(o, dir(20.0, 0.0)), 3.0, 0, 1),
        c("same apex, 2 rulings, equal angles", &cone(o, z, 0.5), cone(o, dir(40.0, 10.0), 0.5), 3.0, 1, 1),
        c("same apex, 2 rulings, other angles", &cone(o, z, 0.5), cone(o, dir(30.0, 10.0), 0.3), 3.0, 1, 1),
        c("same apex, one inside the other", &cone(o, z, 0.8), cone(o, dir(10.0, 10.0), 0.3), 3.0, 0, 1),
        c("parallel cylinders, 2 lines", &unit, cyl(x, z, 0.7), 3.0, 2, 0),
        c("parallel cylinders, touch", &unit, cyl(x * 1.7, z, 0.7), 3.0, 0, 0),
        // Planes.
        c("plane+cyl ellipse", &unit, plane(o, dir(40.0, 10.0)), 4.0, 1, 0),
        c("plane+cyl 2 lines", &unit, plane(x * 0.3, x), 4.0, 2, 0),
        c("plane+cone parabola", &cone(z * -2.0, z, 30.0 * deg), plane(o, dir(60.0, 0.0)), 4.0, 1, 0),
        c("plane+cone hyperbola", &cone(z * -2.0, z, 30.0 * deg), plane(x * 0.4, x), 4.0, 1, 0),
        c("plane+cone 2 rulings", &cone(o, z, 30.0 * deg), plane(o, dir(80.0, 0.0)), 4.0, 1, 1),
        c("plane+cone touch along ruling", &cone(o, z, 30.0 * deg), plane(o, dir(60.0, 0.0)), 4.0, 0, 1),
        // A torus and a plane: levels of a height function with four critical
        // points, at +-(s + r) and +-(s - r), s = R sin(tilt).
        c("torus+plane touch outside", &ring, level(40.0, s(40.0) + 0.7), 4.0, 0, 0),
        c("torus+plane one oval", &ring, level(40.0, s(40.0)), 4.0, 1, 0),
        c("torus+plane figure eight, side by side", &ring, level(60.0, s(60.0) - 0.7), 4.0, 1, 1),
        c("torus+plane two side by side", &ring, level(60.0, 0.3), 4.0, 2, 0),
        c("torus+plane figure eight, nested", &ring, level(10.0, 0.7 - s(10.0)), 4.0, 1, 1),
        c("torus+plane two nested", &ring, level(10.0, 0.1), 4.0, 2, 0),
        c("torus+plane Villarceau", &ring, level(vill, 0.0), 4.0, 1, 2),
        c("torus+plane touch along circle", &ring, plane(z * 0.7, z), 4.0, 0, 0),
        c("torus+plane two circles through axis", &ring, plane(o, x), 4.0, 2, 0),
        c("torus+plane two circles across axis", &ring, plane(z * 0.3, z), 4.0, 2, 0),
        // A torus and the others.
        c("torus+ball inscribed", &ring, ball(x * 2.0, 0.7), 4.0, 0, 0),
        c("torus+ball node", &ring, ball(x * 2.3, 1.0), 4.0, 1, 1),
        c("torus+ball coaxial", &ring, ball(o, 2.1), 4.0, 2, 0),
        c("torus+cyl through the tube", &ring, cyl(x * 2.0, z, 0.3), 4.0, 2, 0),
        c("torus+cyl pipe elbow", &ring, cyl(x * 2.0, y, 0.7), 4.5, 1, 2),
        c("torus+cyl tacnode", &ring, cyl(vec3(2.0, 0.0, 0.2), y, 0.5), 4.5, 1, 1),
        c("torus+cyl cusp", &ring, cusp(40.0, 30.0), 4.5, 1, 1),
        c("torus+cyl cusp, steeper", &ring, cusp(60.0, 50.0), 4.5, 1, 1),
        c("torus+cyl two nodes", &ring, cyl(x * 2.0, z, 0.7), 4.0, 1, 2),
        c("torus+cyl across", &ring, cyl(o, x, 0.3), 4.0, 4, 0),
        c("torus+cyl touch inside the hole", &ring, cyl(o, z, 1.3), 4.0, 0, 0),
        c("torus+cone general", &ring, cone(vec3(2.0, 0.2, 3.0), -z, 0.15), 4.0, 2, 0),
        c("torus+cone coaxial", &ring, cone(z * 3.0, -z, 0.6), 4.0, 2, 0),
        c("torus+cone apex on torus", &ring, cone(x * 2.7, vec3(-1.0, 0.2, 0.1), 0.2), 4.0, 3, 1),
        c("torus+torus linked, apart", &ring, torus(x * 2.0, y, 2.0, 0.5), 5.0, 0, 0),
        c("torus+torus parallel axes", &ring, torus(x * 1.5, z, 2.0, 0.7), 5.0, 2, 4),
        c("torus+torus S bend", &ring, torus(x * 4.0, z, 2.0, 0.7), 7.0, 1, 2),
        c("torus+torus elbow, smaller bend", &ring, torus(x * 0.8, z, 1.2, 0.7), 5.0, 1, 2),
        c("torus+torus out of plane bend", &ring, torus(vec3(2.0, 0.0, 1.5), x, 1.5, 0.7), 5.0, 1, 2),
    ];
    let arg: Vec<String> = std::env::args().collect();
    let turns: usize = arg.get(1).map_or(12, |s| s.parse().unwrap());
    let want = arg.get(2).cloned().unwrap_or_default();
    // Moves the second surface by up to this much, to be near a special
    // position and not in it.
    let shake: f64 = arg.get(3).map_or(0.0, |s| s.parse().unwrap());
    std::panic::set_hook(Box::new(|_| {}));
    if shake > 0.0 {
        return near(&cases, turns, &want, shake);
    }
    println!("{:<46} {:>5} {:>6} | as built: parts/nodes (open+closed)       lost     off", "type", "parts", "nodes");
    for k in cases.iter().filter(|k| k.name.contains(&want)) {
        let mut rng = Rng(0x9e3779b97f4a7c15);
        let mut tally: Vec<(String, usize, f64, f64, f64)> = Vec::new();
        let mut good = 0;
        for i in 0..2 * turns {
            let ax = vec3(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5).unit();
            let t = Transform::rotate(o, ax, if i < 2 { 0.0 } else { TAU * rng.next() });
            let t = Transform::translate(vec3(rng.next(), rng.next(), rng.next()) * if i < 2 { 0.0 } else { 5.0 }).after(&t);
            let (a, b) = (k.a.transformed(&t).0, k.b.transformed(&t).0);
            let (a, b) = if i % 2 == 0 { (a, b) } else { (b, a) };
            let g = run(&a, &b, t.point(o), k.h);
            let ok = !g.panic && !g.unknown && !g.same && g.parts == k.parts && g.lost == 0.0 && g.off < 1.5e-7;
            good += ok as usize;
            let s = if g.panic {
                "PANIC".to_string()
            } else if g.unknown {
                "Unknown".to_string()
            } else if g.same {
                "Coincident".to_string()
            } else {
                format!("{}/{} ({}+{})", g.parts, g.nodes, g.open, g.closed)
            };
            match tally.iter_mut().find(|x| x.0 == s) {
                Some(x) => {
                    if g.off > x.3 {
                        x.4 = g.from_node;
                    }
                    (x.1, x.2, x.3) = (x.1 + 1, x.2.max(g.lost), x.3.max(g.off));
                }
                None => tally.push((s, 1, g.lost, g.off, g.from_node)),
            }
        }
        tally.sort_by_key(|x| std::cmp::Reverse(x.1));
        let mark = if good == 2 * turns { "  " } else { "X " };
        let text: Vec<String> = tally.iter().map(|x| {
            let at = if x.3 > 1.5e-7 { format!(" at {:.0e} from a node", x.4) } else { String::new() };
            format!("{}x {} lost {:.0}% off {:.0e}{at}", x.1, x.0, 100.0 * x.2, x.3)
        }).collect();
        println!("{mark}{:<44} {:>5} {:>6} | {:>2}/{} | {}", k.name, k.parts, k.nodes, good, 2 * turns, text.join("; "));
    }
}

/// Every case moved a little, by 1e-9 up to `most`. Prints what goes wrong.
fn near(cases: &[Case], turns: usize, want: &str, most: f64) {
    let o = vec3(0.0, 0.0, 0.0);
    println!("{:<46} runs | panic unknown lost off", "type");
    let mut sum = [0usize; 5];
    for k in cases.iter().filter(|k| k.name.contains(want)) {
        let mut rng = Rng(0x2545f4914f6cdd1d);
        let mut n = [0usize; 5];
        let mut first: [Option<String>; 5] = Default::default();
        for i in 0..turns {
            let mut v = || vec3(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5).unit();
            let (ax, by, at) = (v(), v(), v());
            let m = 1e-9 * (most / 1e-9).powf(rng.next());
            let t = Transform::rotate(o, at, TAU * rng.next());
            let move_by = Transform::translate(by * m).after(&Transform::rotate(o, ax, m * rng.next()));
            let (a, b) = (k.a.transformed(&t).0, k.b.transformed(&t.after(&move_by)).0);
            let g = if i % 2 == 0 { run(&a, &b, o, k.h) } else { run(&b, &a, o, k.h) };
            n[0] += 1;
            for (j, bad) in [g.panic, g.unknown, g.lost > 0.0, g.off > 1.5e-7].into_iter().enumerate() {
                if bad {
                    n[j + 1] += 1;
                    let s = format!("moved {m:.1e} lost {:.1}% off {:.0e} ({:.0e} from a node)", 100.0 * g.lost, g.off, g.from_node);
                    first[j + 1].get_or_insert(s);
                }
            }
        }
        for j in 0..5 {
            sum[j] += n[j];
        }
        let text: Vec<String> = first.iter().flatten().cloned().collect();
        println!("{:<46} {:>4} | {:>4} {:>4} {:>4} {:>4}  {}", k.name, n[0], n[1], n[2], n[3], n[4], text.join(" / "));
    }
    println!("{:<46} {:>4} | {:>4} {:>4} {:>4} {:>4}", "all", sum[0], sum[1], sum[2], sum[3], sum[4]);
}
