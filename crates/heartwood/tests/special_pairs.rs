//! Pairs of solids whose surfaces touch along a curve, share a line or an apex, or
//! are the same, and then moved, turned or enlarged by 1e-9 to 1. Each of these
//! positions has a shortcut or a rule of its own in the kernel, and the question is
//! where it stops to hold.
//!
//! Two judges look at every pair, and neither uses the solver. Where the
//! distance to the other surface changes its sign on a grid that is fine around the
//! contact, there has to be a curve. And a point that is clearly inside or outside
//! of both solids is so in the result as well.

use heartwood::TOL;
use heartwood::audit::Rng;
use heartwood::boolean::{Op, attempt};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, intersect_surfaces};
use heartwood::math::{Aabb, Frame, Point, Transform, Vec2, Vec3, powf, vec::vec2, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::query::{Side, contains_many};
use heartwood::topo::{Body, check};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub enum Solid {
    Ring(Frame, f64, f64),
    Ball(Frame, f64),
    /// From the origin of the frame up.
    Rod(Frame, f64, f64),
    Taper(Frame, f64, f64, f64),
    /// The top is at the origin of the frame.
    Slab(Frame, Vec3),
}
use Solid::*;

impl Solid {
    fn frame(&self) -> Frame {
        match self {
            Ring(f, ..) | Ball(f, _) | Rod(f, ..) | Taper(f, ..) | Slab(f, _) => *f,
        }
    }
    pub fn surface(&self) -> Surface {
        match *self {
            Ring(f, major, minor) => Surface::Torus { f, major, minor },
            Ball(f, r) => Surface::Sphere { f, r },
            Rod(f, r, _) => Surface::Cylinder { f, r },
            Taper(f, r0, r1, h) => Surface::cone(f, r0, heartwood::math::atan2(r1 - r0, h)),
            Slab(f, _) => Surface::Plane(f),
        }
    }
    pub fn body(&self) -> Body {
        match *self {
            Ring(f, major, minor) => torus(&f, major, minor),
            Ball(f, r) => sphere(&f, r),
            Rod(f, r, h) => cylinder(&f, r, h),
            Taper(f, r0, r1, h) => cone(&f, r0, r1, h),
            Slab(f, s) => block(&f.at(f.o - f.x * (0.5 * s.x) - f.y * (0.5 * s.y) - f.z * s.z), s),
        }
    }
    /// How deep a point is inside, negative outside. Close to the surface it is the
    /// distance.
    pub fn depth(&self, p: Point) -> f64 {
        let q = self.frame().to_local(p);
        let rho = (q.x * q.x + q.y * q.y).sqrt();
        match *self {
            Ring(_, major, minor) => minor - ((rho - major).powi(2) + q.z * q.z).sqrt(),
            Ball(_, r) => r - q.norm(),
            Rod(_, r, h) => (r - rho).min(q.z).min(h - q.z),
            Taper(_, r0, r1, h) => {
                let (dr, len) = (r1 - r0, ((r1 - r0).powi(2) + h * h).sqrt());
                (((r0 - rho) * h + dr * q.z) / len).min(q.z).min(h - q.z)
            }
            Slab(_, s) => (0.5 * s.x - q.x.abs()).min(0.5 * s.y - q.y.abs()).min(-q.z).min(q.z + s.z),
        }
    }
    pub fn moved(&self, t: &Transform, grow: f64) -> Solid {
        let g = self.frame();
        let f = Frame { o: t.point(g.o), x: t.dir(g.x), y: t.dir(g.y), z: t.dir(g.z) };
        match *self {
            Ring(_, a, r) => Ring(f, a, r + grow),
            Ball(_, r) => Ball(f, r + grow),
            Rod(_, r, h) => Rod(f, r + grow, h),
            Taper(_, r0, r1, h) => Taper(f, r0 + grow, if r1 == 0.0 { 0.0 } else { r1 + grow }, h),
            Slab(_, s) => Slab(f.at(f.o + f.z * grow), s),
        }
    }
}

/// Two solids and places where they touch or meet in a special way.
pub struct Case {
    pub name: &'static str,
    pub a: Solid,
    pub b: Solid,
    pub spots: Vec<Point>,
}

pub fn cases() -> Vec<Case> {
    let (o, x, y, z) = (Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z);
    let at = |o: Vec3, z: Vec3| Frame::from_z(o, z);
    let c = |name, a, b, spots: &[Vec3]| Case { name, a, b, spots: spots.to_vec() };
    let ring = Ring(at(o, z), 2.0, 0.7);
    // A cone with the half angle whose sine is 0.6 and cosine 0.8, and the ball in it
    // that has its centre on the axis at the height 2.
    let (up, r) = (2.0, (1.0 - 0.75 * -0.0) * 0.8 + 2.0 * 0.6);
    let taper = Taper(at(o, z), 1.0, 1.0 + 0.75 * 4.0, 4.0);
    let wide = 0.6435011087932844;
    let slope = |t: f64| x * t.sin() + z * t.cos();
    vec![
        c("ball in a ring's tube", Ring(at(o, z), 10.0, 1.0), Ball(at(x * 10.0, z), 1.0), &[x * 10.0 + z, x * 11.0]),
        c("ball in a rod", Rod(at(z * -3.0, z), 1.0, 6.0), Ball(at(o, z), 1.0), &[x, y]),
        c("ball in a cone", taper, Ball(at(z * up, z), r), &[(x * 0.8 - z * 0.6) * r + z * up]),
        c("ball around a ring", ring, Ball(at(o, z), 2.7), &[x * 2.7, y * 2.7]),
        c("ball in the hole of a ring", ring, Ball(at(o, z), 1.3), &[x * 1.3, y * 1.3]),
        c("ball in a ball", Ball(at(o, z), 2.0), Ball(at(x * 1.2, z), 0.8), &[x * 2.0]),
        c("the same balls", Ball(at(o, z), 1.0), Ball(at(o, z), 1.0), &[x, z]),
        c("rod in the hole of a ring", ring, Rod(at(z * -2.0, z), 1.3, 4.0), &[x * 1.3, y * 1.3]),
        c("rod around a ring", ring, Rod(at(z * -2.0, z), 2.7, 4.0), &[x * 2.7, y * 2.7]),
        c("rod along a ring's tube", ring, Rod(at(x * 2.0 - y * 3.0, y), 0.7, 6.0), &[x * 2.7, x * 2.0 + z * 0.7]),
        c("smaller bend", ring, Ring(at(x * 0.8, z), 1.2, 0.7), &[x * 2.7, x * 2.0 + z * 0.7]),
        c("S bend", ring, Ring(at(x * 4.0, z), 2.0, 0.7), &[x * 2.7, x * 2.0 + z * 0.7]),
        c("bend out of the plane", ring, Ring(at(vec3(2.0, 0.0, 1.5), x), 1.5, 0.7), &[x * 2.7, x * 2.0 + z * 0.7]),
        c("ring in a ring", ring, Ring(at(o, z), 2.2, 0.5), &[x * 2.7, y * 2.7]),
        c("ring around a ring", ring, Ring(at(o, z), 3.2, 0.5), &[x * 2.7, y * 2.7]),
        c("the same rings", ring, ring, &[x * 2.7, x * 2.0 + z * 0.7]),
        c("ring on a slab", ring, Slab(at(z * -0.7, z), vec3(6.0, 6.0, 1.0)), &[x * 2.0 - z * 0.7, y * 2.0 - z * 0.7]),
        c("ring cut through its axis", ring, Slab(at(o, y), vec3(6.0, 6.0, 1.0)), &[x * 2.7, x * 2.0 + z * 0.7]),
        c("ring in a cone", ring, Taper(at(z * -1.0, z), 1.0 + 0.7 / 0.8 + 0.25, 2.0 + 0.7 / 0.8 + 2.0 * 0.75 - 1.0 + 0.25, 2.0), &[(x * 0.8 - z * 0.6) * 0.7 + x * 2.0]),
        c("rod in a rod", Rod(at(z * -2.0, z), 1.0, 4.0), Rod(at(x * 0.5 - z * 1.5, z), 0.5, 3.0), &[x, x + z]),
        c("the same rods", Rod(at(z * -2.0, z), 1.0, 4.0), Rod(at(z * -1.5, z), 1.0, 3.0), &[x, y]),
        c("equal rods that cross", Rod(at(z * -2.0, z), 1.0, 4.0), Rod(at(x * -2.0, x), 1.0, 4.0), &[y, (x + z).unit()]),
        c("rod on a slab", Rod(at(x - y * 2.0, y), 1.0, 4.0), Slab(at(z * -1.0, z), vec3(8.0, 8.0, 1.0)), &[x - z, x - z + y]),
        c("rod in a cone", taper, Rod(at(slope(wide) * 1.0 + x - (x * 0.8 - z * 0.6) * 0.5, slope(wide)), 0.5, 2.0), &[x + slope(wide) * 2.0]),
        c("cone in a cone, one apex", Taper(at(o, z), 0.0, 3.0, 4.0), Taper(at(o, slope(0.2435011087932844)), 0.0, 2.0 * 0.4227932187381618, 2.0), &[slope(wide), o]),
        c("cone in a cone along a line", Taper(at(o, z), 0.0, 3.0, 4.0), Taper(at(slope(wide), slope(0.2435011087932844)), 0.0, 2.0 * 0.4227932187381618, 2.0), &[slope(wide) * 2.0, slope(wide)]),
        c("the same cones", taper, Taper(at(z * 0.75, z), 1.0 + 0.75 * 0.75, 1.0 + 0.75 * 2.75, 2.0), &[x * 1.75 + z]),
        c("cone on a slab", Taper(at(o, z), 0.0, 3.0, 4.0), Slab(at(slope(wide) * 2.5, x * 0.8 - z * 0.6).flipped(), vec3(9.0, 9.0, 1.0)), &[slope(wide) * 2.0, o]),
        c("rod and cone about one ball", taper, Rod(at(z * up - y * 4.0, y), r, 8.0), &[(x * 0.8 - z * 0.6) * r + z * up]),
        c("apex on a ball", Ball(at(o, z), 1.0), Taper(at(x, vec3(0.9, 0.2, 0.3).unit()), 0.0, 0.5, 1.5), &[x]),
        c("apex on a rod", Rod(at(z * -2.0, z), 1.0, 4.0), Taper(at(x, vec3(0.9, 0.2, 0.3).unit()), 0.0, 1.0, 1.5), &[x]),
        c("apex on a ring", ring, Taper(at(x * 2.7, vec3(0.9, 0.2, 0.3).unit()), 0.0, 0.5, 1.5), &[x * 2.7]),
    ]
}

pub const WAYS: [&str; 8] =
    ["moved in x", "moved in y", "moved in z", "moved askew", "turned about x", "turned about y", "turned about z", "larger"];

/// The second solid of a case after a small change, unless nothing is left of it.
pub fn change(c: &Case, way: usize, h: f64) -> Option<Solid> {
    let s = c.spots[0];
    let none = Transform::translate(Vec3::ZERO);
    let axis = [Vec3::X, Vec3::Y, Vec3::Z];
    let b = match way {
        0..=2 => c.b.moved(&Transform::translate(axis[way] * h), 0.0),
        3 => c.b.moved(&Transform::translate(vec3(0.48, 0.6, 0.64) * h), 0.0),
        4..=6 => c.b.moved(&Transform::rotate(s, axis[way - 4], h), 0.0),
        _ => c.b.moved(&none, h),
    };
    match b {
        Ring(_, _, r) | Ball(_, r) | Rod(_, r, _) if r < 0.1 => None,
        Taper(_, r0, r1, _) if r0 < 0.0 || r1 <= 0.0 => None,
        _ => Some(b),
    }
}

/// Places on a surface: an even grid, and lines that close in on the spots.
fn grid(s: &Surface, spots: &[Point], size: f64) -> [Vec<f64>; 2] {
    let at = s.invert(spots[0]);
    let (u, v) = match s {
        Surface::Plane(_) | Surface::Nurbs(_) => ((at.x - size, at.x + size), (at.y - size, at.y + size)),
        Surface::Cylinder { .. } => ((0.0, TAU), (at.y - size, at.y + size)),
        Surface::Cone { r, sin, .. } => ((0.0, TAU), ((at.y - size).max(-r / sin), at.y + size)),
        Surface::Sphere { .. } => ((0.0, TAU), (-0.5 * PI, 0.5 * PI)),
        Surface::Torus { .. } => ((0.0, TAU), (-PI, PI)),
    };
    [(u, 0), (v, 1)].map(|((lo, hi), k)| {
        let mut out: Vec<f64> = (0..=24).map(|i| lo + (hi - lo) * i as f64 / 24.0).collect();
        for p in spots {
            let c = s.invert(*p);
            let c = if k == 0 { c.x } else { c.y };
            let turn = if hi - lo == TAU { TAU } else { 0.0 };
            for i in 0..12 {
                let d = powf(10.0, -0.5 * i as f64) * 0.3;
                for x in [c - d, c + d, c - d + turn, c + d + turn, c - d - turn, c + d - turn] {
                    if x > lo && x < hi {
                        out.push(x);
                    }
                }
            }
        }
        out.sort_by(f64::total_cmp);
        out
    })
}

/// What is wrong with the curves in which two surfaces meet.
pub fn judge_curves(a: &Surface, b: &Surface, spots: &[Point]) -> Result<Vec<String>, String> {
    let size = 3.0;
    let region = Aabb { min: spots[0] - Vec3::splat(size), max: spots[0] + Vec3::splat(size) };
    let got = [1e-7, 1e-6, 1e-8, 1e-5].into_iter().find_map(|tol| {
        match intersect_surfaces(a, b, &region, tol) {
            SurfacePair::Unknown => None,
            other => Some((other, tol)),
        }
    });
    let Some((got, tol)) = got else { return Err("refused at every tolerance".into()) };
    let mut bad = Vec::new();
    let curves = match got {
        SurfacePair::Meets { curves, .. } => curves.into_vec(),
        // Then they are nowhere farther apart than that.
        _ => vec![],
    };
    let mut samples = Vec::new();
    for c in &curves {
        // Closer together where the nodes are.
        let mut ts: Vec<f64> = (0..=300).map(|i| c.t0 + (c.t1 - c.t0) * i as f64 / 300.0).collect();
        if let Curve::Section(s) = &c.curve {
            ts.extend(s.nodes.windows(2).flat_map(|w| [0.0, 0.5].map(|k| w[0].t + (w[1].t - w[0].t) * k)));
        }
        ts.sort_by(f64::total_cmp);
        let all: Vec<(f64, Point)> = ts.iter().map(|&t| (t, c.curve.eval(t))).collect();
        let off = all.iter().filter(|p| region.dist2(p.1) == 0.0);
        let off = off.map(|p| a.dist(p.1).abs().max(b.dist(p.1).abs())).fold(0.0, f64::max);
        samples.push(all);
        if off > 3.0 * tol {
            bad.push(format!("a point is {off:.1e} off, with the tolerance {tol:.0e}"));
        }
    }
    let mut lost = (0, 0.0f64, Vec3::ZERO);
    for (s, o) in [(a, b), (b, a)] {
        let [us, vs] = grid(s, spots, size);
        let d = |p: Vec2| o.dist(s.eval(p));
        let clear = 3.0 * tol;
        let mut lines: Vec<Vec<Vec2>> = us.iter().map(|&u| vs.iter().map(|&v| vec2(u, v)).collect()).collect();
        lines.extend(vs.iter().map(|&v| us.iter().map(|&u| vec2(u, v)).collect::<Vec<_>>()));
        for l in lines {
            // Neighbours on the line that are clearly on different sides.
            let mut last: Option<(Vec2, f64)> = None;
            for &p in &l {
                let v = d(p);
                if v.abs() < clear {
                    continue;
                }
                if let Some((q, w)) = last
                    && v * w < 0.0
                {
                    let mid = |k: f64| vec2(q.x + (p.x - q.x) * k, q.y + (p.y - q.y) * k);
                    // Where it stops to be clear on both sides.
                    let edge = |mut lo: f64, mut hi: f64, clear: f64| {
                        for _ in 0..40 {
                            let m = 0.5 * (lo + hi);
                            if d(mid(m)) * w.signum() > clear { lo = m } else { hi = m }
                        }
                        s.eval(mid(lo))
                    };
                    let (x, y) = (edge(0.0, 1.0, clear), edge(0.0, 1.0, -clear));
                    let root = edge(0.0, 1.0, 0.0);
                    // The distance also changes its sign beyond an apex.
                    if region.grow(-0.1).dist2(root) == 0.0 && o.dist(root).abs() < 1e-9 {
                        // The two sides of a thin crescent are closer to each other
                        // than two samples, so every place that is nearer than its
                        // neighbours gets a try, the nearest first.
                        let mut low: Vec<(f64, usize, f64)> = Vec::new();
                        for (k, all) in samples.iter().enumerate() {
                            let d: Vec<f64> = all.iter().map(|x| (x.1 - root).norm2()).collect();
                            let least = |i: usize| (i == 0 || d[i] <= d[i - 1]) && (i + 1 == d.len() || d[i] <= d[i + 1]);
                            low.extend((0..d.len()).filter(|&i| least(i)).map(|i| (d[i], k, all[i].0)));
                        }
                        low.sort_by(|x, y| x.0.total_cmp(&y.0));
                        let clear = 1e-6 + 2.0 * x.dist(y);
                        let mut near = low.first().map_or(f64::INFINITY, |x| x.0.sqrt());
                        for &(_, k, t) in low.iter().take(8) {
                            if near <= clear {
                                break;
                            }
                            let c = &curves[k];
                            let t = c.curve.project(root, t);
                            let t = if c.closed { t } else { t.clamp(c.t0, c.t1) };
                            near = near.min(c.curve.eval(t).dist(root));
                        }
                        if near > clear {
                            lost = (lost.0 + 1, lost.1.max(near), root);
                        }
                    }
                }
                last = Some((p, v));
            }
        }
    }
    if lost.0 > 0 {
        bad.push(format!("{} places are on no curve, up to {:.1e} away, as {:.6?}", lost.0, lost.1, lost.2));
    }
    Ok(bad)
}

/// Points just inside and just outside of each surface, half as far as the other
/// surface is there.
pub fn probes(a: &Solid, b: &Solid, spots: &[Point]) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    for (s, o) in [(a, b), (b, a)] {
        let f = s.surface();
        let [us, vs] = grid(&f, spots, 3.0);
        for (i, &u) in us.iter().enumerate() {
            for &v in vs.iter().skip(i % 5).step_by(5) {
                let p = f.eval(vec2(u, v));
                let (n, d) = (f.normal(p), o.depth(p).abs());
                points.extend([0.5, -0.5].map(|k| p + n * (k * d.min(0.1))));
            }
        }
    }
    points
}

/// What is wrong with the solids that two others give, and which are refused.
pub fn judge_solids(a: &Solid, b: &Solid, spots: &[Point]) -> (Vec<String>, Vec<String>) {
    let (mut bad, mut refused) = (Vec::new(), Vec::new());
    let points = probes(a, b, spots);
    let (x, y) = (a.body(), b.body());
    for op in [Op::Union, Op::Intersect, Op::Subtract] {
        let got = [1.0, 10.0, 0.1, 100.0].into_iter().find_map(|k| Some((attempt(&x, &y, op, k * TOL).ok()?, k * TOL)));
        let Some((c, tol)) = got else {
            refused.push(format!("{op:?}"));
            continue;
        };
        if let Err(e) = check(&c, 1e-6f64.max(tol)) {
            bad.push(format!("{op:?} at {tol:.0e}: {e}"));
        }
        let clear = |p: &Point| a.depth(*p).abs().min(b.depth(*p).abs()) > 5.0 * tol;
        let points: Vec<Point> = points.iter().copied().filter(clear).collect();
        let sides = contains_many(&c, &points, 0.0);
        let wrong = points.iter().zip(&sides).filter(|(p, s)| {
            let want = op.keeps(a.depth(**p) > 0.0, b.depth(**p) > 0.0);
            **s != if want { Side::In } else { Side::Out }
        });
        let deep = |p: &Point| a.depth(*p).abs().min(b.depth(*p).abs());
        let wrong: Vec<f64> = wrong.map(|(p, _)| deep(p)).collect();
        if !wrong.is_empty() {
            let most = wrong.iter().fold(0.0f64, |m, d| m.max(*d));
            bad.push(format!("{op:?} at {tol:.0e}: {} of {} points are on the wrong side, up to {most:.1e} deep", wrong.len(), points.len()));
        }
    }
    (bad, refused)
}

/// Some random position.
pub fn position(seed: u64) -> Transform {
    let mut r = Rng::new(seed);
    let mut v = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
    let (o, axis) = (v() * 20.0, v());
    Transform::rotate(o, axis, r.unit() * TAU)
}

/// Every change by 1e-9 to 1, in half decades and both ways, of the cases and ways
/// that have these parts in their names. Prints a row for each: `.` for right, `#` for
/// wrong, `-` for refused and `P` for a panic. With `every`, only one of so many changes
/// is tried, another one in every row. A `turn` other than 0 puts every row in some random
/// position, because a lot of rounding is exactly zero while the axes are along the
/// coordinates. Returns how many are wrong and how many refused.
pub fn table(
    solids: bool,
    case: &str,
    way: &str,
    part: (usize, usize),
    every: usize,
    turn: u64,
) -> (usize, usize) {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let all = cases();
    let rows = (0..all.len()).flat_map(|i| (0..WAYS.len()).map(move |w| (i, w)));
    let rows: Vec<(usize, usize)> =
        rows.filter(|&(i, w)| all[i].name.contains(case) && WAYS[w].contains(way)).skip(part.0).step_by(part.1).collect();
    let judge = |c: &Case, b: &Solid, t: &Transform| -> Result<Vec<String>, String> {
        let (a, b) = (c.a.moved(t, 0.0), b.moved(t, 0.0));
        let spots: Vec<Point> = c.spots.iter().map(|p| t.point(*p)).collect();
        if !solids {
            return judge_curves(&a.surface(), &b.surface(), &spots);
        }
        let (bad, refused) = judge_solids(&a, &b, &spots);
        if bad.is_empty() && !refused.is_empty() { Err(refused.join(" ")) } else { Ok(bad) }
    };
    let (next, wrong, refused) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let out = Mutex::new(());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(|| {
                while let Some(&(i, w)) = rows.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let c = &all[i];
                    let t = if turn == 0 { Transform::IDENTITY } else { position(1000 * turn + (8 * i + w) as u64) };
                    let (mut row, mut notes) = (String::new(), String::new());
                    for (n, k) in (0..19).chain(100..119).enumerate() {
                        if (n + 5 * i + w) % every != 0 {
                            continue;
                        }
                        let h = if k < 100 { 1.0 } else { -1.0 } * powf(10.0, 0.5 * (k % 100) as f64 - 9.0);
                        // A ring that crosses its own axis is a surface and no solid.
                        let whole = |b: &Solid| !solids || !matches!(b, Ring(_, a, r) if r >= a);
                        let Some(b) = change(c, w, h).filter(whole) else { row.push(' '); continue };
                        let got = std::panic::catch_unwind(|| judge(c, &b, &t));
                        let (mark, note) = match got {
                            Ok(Ok(bad)) if bad.is_empty() => ('.', String::new()),
                            Ok(Ok(bad)) => ('#', bad.join("; ")),
                            Ok(Err(why)) => ('-', why),
                            Err(_) => ('P', "panic".into()),
                        };
                        row.push(mark);
                        match mark {
                            '.' => 0,
                            '-' => refused.fetch_add(1, Ordering::Relaxed),
                            _ => wrong.fetch_add(1, Ordering::Relaxed),
                        };
                        if mark != '.' {
                            notes += &format!("\n    {mark} {h:.1e}: {note}");
                        }
                    }
                    let _line = out.lock();
                    println!("{:28} {:15} {row}{notes}", c.name, WAYS[w]);
                }
            });
        }
    });
    (wrong.into_inner(), refused.into_inner())
}

/// A few changes in every row, for the curves and for the solids. The refusals that are
/// known are bends of one thickness, tilted by a hair.
#[test]
fn some_changes() {
    for (solids, every, turn) in [(false, 23, 0), (false, 11, 1), (true, 71, 0), (true, 47, 1)] {
        let (wrong, refused) = table(solids, "", "", (0, 1), every, turn);
        assert!(wrong == 0 && refused <= 4, "solids {solids}, turn {turn}: {wrong} wrong, {refused} refused");
    }
}

/// All of the changes take minutes. HEARTWOOD_PAIRS picks some of them: `solids` or
/// `curves`, a part of the name of the pair, a part of the name of the change, which part
/// of how many, and the number of a turn, with commas between.
#[test]
#[ignore = "takes minutes"]
fn all_changes() {
    let which = std::env::var("HEARTWOOD_PAIRS").unwrap_or_default();
    let w: Vec<&str> = which.split(',').chain([""; 6]).collect();
    let number = |s: &str, or: usize| s.parse().unwrap_or(or);
    let part = (number(w[3], 0), number(w[4], 1));
    let (wrong, refused) = table(w[0] != "curves", w[1], w[2], part, 1, number(w[5], 0) as u64);
    assert_eq!(wrong, 0, "wrong results, and {refused} refused");
}
