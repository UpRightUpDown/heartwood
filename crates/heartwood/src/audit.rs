//! An independent check of bodies and of boolean results.
//!
//! The kernel decides inside from outside with rays and face charts. The audit
//! decides it with solid angles, straight from the surfaces and edge curves, so
//! a mistake in one does not hide in the other. Both rely on the same formulas for
//! points and normals of curves and surfaces, and on the same search for the closest
//! point of a free-form surface. Everything else here is code of its own.
//!
//! The solid angle of a face seen from `p` is the flux through it of the field
//! `r / |r|^3` around `p`. That field is the curl of a vector potential that is
//! smooth except on one half line from `p`, the string. As long as the string
//! misses the face, Stokes' theorem turns the solid angle into an integral
//! along the edges of the face. For every analytic surface there is a direction
//! in which the string misses it, or leaves through one known point.
//!
//! The same holds for a group of faces. Seen from outside a box around them, a
//! string that points away from the box misses them all. An edge between two of
//! them is then walked both ways and cancels, so only the rim of the group counts.
//! With a tree of such groups a point costs little more than the faces around it.

use crate::TOL;
use crate::geom::nurbs::NurbsSurface;
use crate::geom::{Curve, Surface};
use crate::mass::{Integrand, face_mass, integrate_edge, pieces};
use crate::math::poly::{find_root, nodes, roots_from_values};
use crate::math::{Aabb, Point, Vec2, Vec3, angle_diff, atan2, ln, vec::vec2, vec::vec3};
use crate::par::map;
use crate::topo::{
    Body, CheckError, EdgeGeom, EdgeId, Face, FaceId, Fin, VertId, Vertex, check_tables,
};
use smallvec::{SmallVec, smallvec};
use std::cell::Cell;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt;

/// Splitmix64, a small random number generator with a fixed sequence.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// What an audit found wrong.
#[derive(Clone, Debug, PartialEq)]
pub enum AuditFailure {
    /// The result of a boolean is wrong at this point. The numbers are how
    /// often each body winds around it; `want` is 0 or 1.
    Wrong { p: Point, a: f64, b: f64, result: f64, want: f64 },
    /// A body does not wind a whole number of times around this point, so its
    /// boundary has a gap or a doubled or misplaced face. For a single body,
    /// anything other than 0 and 1 counts.
    Winding { p: Point, winding: f64 },
    /// The outward normal does not add up to zero over the boundary.
    Open(Vec3),
    /// A face covers the outside of its loops instead of the inside.
    InsideOutFace(FaceId, f64),
    /// The shell that starts with this face has a volume of the wrong sign:
    /// negative for an outer shell or positive for a void.
    InsideOutShell(FaceId, f64),
    /// A body reaches farther from the origin than [`REACH`](crate::REACH).
    TooFar,
    /// The body is not outside on the one side of this face and inside on the other,
    /// next to this point. Another face lies on it.
    Sides(FaceId, Point),
    /// The body says that this is its volume, but of `points` random points in its box
    /// `inside` are in it, which does not fit.
    Volume { volume: f64, inside: usize, points: usize },
    /// The tables do not describe a solid, so there is nothing to measure.
    Broken(CheckError),
}

impl fmt::Display for AuditFailure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use AuditFailure::*;
        let at = |p: &Point| format!("({}, {}, {})", p.x, p.y, p.z);
        match self {
            Wrong { p, a, b, result, want } => write!(
                f,
                "the result winds {result} times around {} and should wind {want} times; \
                 the first body winds {a} times and the second {b} times",
                at(p)
            ),
            Winding { p, winding } => {
                write!(f, "a body winds {winding} times around {}, which should be 0 or 1", at(p))
            }
            Open(v) => write!(f, "the boundary has a gap: its normals add up to {} and not to zero", at(v)),
            InsideOutFace(x, area) => {
                write!(f, "face {} covers the outside of its loops: its area comes out as {area}", x.0)
            }
            InsideOutShell(x, volume) => write!(
                f,
                "the shell that starts with face {} is inside out: its volume comes out as {volume}",
                x.0
            ),
            TooFar => write!(f, "a body reaches farther than {:e} from the origin", crate::REACH),
            Sides(x, p) => {
                write!(f, "face {} does not part inside from outside at {}", x.0, at(p))
            }
            Volume { volume, inside, points } => write!(
                f,
                "a volume of {volume:.3e} does not fit {inside} of {points} points in the box"
            ),
            Broken(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for AuditFailure {}

/// How often the boundary of the body wraps around `p`: 1 inside, 0 outside.
/// Where the boundary has a gap the value is in between, and exactly on a
/// smooth place of it the value is one half.
pub fn winding(body: &Body, p: Point) -> f64 {
    Winder::new(body, body.faces().map(|f| f.0)).at(p, 1e-11)
}

/// Whether a winding is the whole number `n`, up to its error. Not a number is
/// not.
fn whole(w: f64, n: f64) -> bool {
    (w - n).abs() <= 1e-3
}

/// Winding is off by less than this when it is only compared with integers.
const COARSE: f64 = 1e-6;

/// Tells how often faces of a body wrap around a point.
struct Winder<'a> {
    body: &'a Body,
    /// The first group holds all faces.
    groups: Vec<Group>,
}

/// Some faces that lie close together.
struct Group {
    bbox: Aabb,
    /// The edges that only one of the faces uses.
    rim: Vec<Fin>,
    parts: Parts,
}

enum Parts {
    None,
    Face(FaceId),
    Groups([usize; 2]),
}

impl Winder<'_> {
    fn new(body: &Body, faces: impl Iterator<Item = FaceId>) -> Winder<'_> {
        let mut faces: Vec<_> = faces.map(|f| (body.face_bbox(f).center(), f)).collect();
        let mut w = Winder { body, groups: Vec::new() };
        w.group(&mut faces);
        w
    }

    /// Makes the group of these faces, given with the middles of their boxes, and all
    /// groups in it. Returns its number.
    fn group(&mut self, faces: &mut [(Point, FaceId)]) -> usize {
        let b = self.body;
        let bbox = faces.iter().fold(Aabb::EMPTY, |x, f| x.union(b.face_bbox(f.1)));
        let mut rim: Vec<Fin> = faces.iter().flat_map(|f| b.face(f.1).fins()).collect();
        rim.sort_unstable_by_key(|x| (x.edge, x.fwd));
        let inner = |x: &[Fin]| x.len() == 2 && x[0].fwd != x[1].fwd;
        let rim = rim.chunk_by(|x, y| x.edge == y.edge).filter(|x| !inner(x)).flatten().copied();
        let me = self.groups.len();
        self.groups.push(Group { bbox, rim: rim.collect(), parts: Parts::None });
        self.groups[me].parts = match faces {
            [] => Parts::None,
            [f] => Parts::Face(f.1),
            _ => {
                let size = Aabb::from_points(faces.iter().map(|f| f.0)).size();
                let k = (0..3).max_by(|&i, &j| size[i].total_cmp(&size[j])).unwrap();
                let half = faces.len() / 2;
                let place = |f: &(Point, FaceId)| (f.0[k], f.1);
                faces.select_nth_unstable_by(half, |x, y| {
                    let (x, y) = (place(x), place(y));
                    x.0.total_cmp(&y.0).then(x.1.cmp(&y.1))
                });
                let (low, high) = faces.split_at_mut(half);
                Parts::Groups([self.group(low), self.group(high)])
            }
        };
        me
    }

    /// How often the faces wrap around `p`, up to `tol` for each edge.
    fn at(&self, p: Point, tol: f64) -> f64 {
        self.angle(0, p, tol) / (4.0 * PI)
    }

    fn angle(&self, group: usize, p: Point, tol: f64) -> f64 {
        let (b, g) = (self.body, &self.groups[group]);
        let into = p.max(g.bbox.min).min(g.bbox.max) - p;
        if let (Some(a), false) = (into.try_unit(), g.bbox.is_empty()) {
            return g.rim.iter().map(|x| fan(&b.edge(x.edge).geom, x.fwd, p, a, tol)).sum();
        }
        match g.parts {
            Parts::None => 0.0,
            Parts::Face(f) => solid_angle(b, b.face(f), p, tol),
            Parts::Groups(parts) => parts.iter().map(|&i| self.angle(i, p, tol)).sum(),
        }
    }
}

/// The vector potential along an edge. The string points along `-a`.
struct Potential<'a> {
    c: &'a Curve,
    p: Point,
    a: Vec3,
}

impl Integrand<1> for Potential<'_> {
    fn at(&mut self, t: f64) -> [f64; 1] {
        let (q, d) = self.c.d1(t);
        let r = q - self.p;
        let (n, k) = (r.norm(), r.dot(self.a));
        // The string passes very close to the edge when the point is close to a
        // wall. The plain sum would lose all its digits there.
        let past = if k < 0.0 { r.cross(self.a).norm2() / (n - k) } else { n + k };
        [r.cross(d).dot(self.a) / (n * past)]
    }
}

/// Solid angle of the fan between the direction `a` and an edge.
fn fan(g: &EdgeGeom, fwd: bool, p: Point, a: Vec3, tol: f64) -> f64 {
    if let Curve::Line { .. } = g.curve {
        // A spherical triangle.
        let (r, s) = (g.start() - p, g.end() - p);
        let (m, n) = (r.norm(), s.norm());
        let den = m * n + r.dot(s) + a.dot(r) * n + a.dot(s) * m;
        let w = 2.0 * atan2(a.dot(r.cross(s)), den);
        return if fwd { w } else { -w };
    }
    let (mut out, mut err) = ([0.0], [0.0]);
    let mut f = Potential { c: &g.curve, p, a };
    let aim = (tol, f64::INFINITY);
    integrate_edge(&mut f, g, fwd, &peaks(g, p, a), &[1.0], aim, &mut out, &mut err);
    out[0]
}

/// Where to cut an edge that runs close past `p` or past the string along `-a`. The
/// potential has a peak there, as narrow as the edge is close. The quadrature could miss
/// it, or take it for noise, so the pieces get four times longer with each step away.
fn peaks(g: &EdgeGeom, p: Point, a: Vec3) -> SmallVec<[f64; 16]> {
    // The shortest way from the string, and how fast it gets longer along the edge.
    let off = |q: Point| (q - p) - a * (q - p).dot(a).min(0.0);
    let slope = |t: f64| {
        let (q, d) = g.curve.d1(t);
        off(q).dot(d)
    };
    // Between the places looked at here the edge is nearly straight.
    let cuts = pieces(g);
    let part = |w: &[f64], k: i32| w[0] + (w[1] - w[0]) * 0.25 * k as f64;
    let parts = cuts.windows(2).flat_map(|w| (0..4).map(move |k| part(w, k)));
    let at: Vec<(f64, Point)> = parts.chain([g.t1]).map(|t| (t, g.curve.eval(t))).collect();
    let far: Vec<f64> = at.iter().map(|x| off(x.1).norm()).collect();
    let mut out = SmallVec::new();
    for i in 0..at.len() {
        let (l, r) = (i.saturating_sub(1), (i + 1).min(at.len() - 1));
        if far[i] <= far[l] && far[i] <= far[r] && far[i] < at[l].1.dist(at[r].1) {
            let (fl, fr) = (slope(at[l].0), slope(at[r].0));
            let turns = fl < 0.0 && fr > 0.0;
            let t = if turns { find_root(slope, at[l].0, fl, at[r].0, fr) } else { at[i].0 };
            let (q, d) = g.curve.d1(t);
            let (whole, mut step) = (at[r].0 - at[l].0, off(q).norm() / d.norm());
            out.push(t);
            // The step is not zero, or the integral means nothing.
            while step > 1e-14 * whole && step < whole {
                out.extend([t - step, t + step]);
                step *= 4.0;
            }
        }
    }
    out
}

/// Solid angle of a face seen from `p`, positive when `p` sees its inner side.
fn solid_angle(b: &Body, f: &Face, p: Point, tol: f64) -> f64 {
    let s = &f.surface;
    let (d, n) = s.near(p);
    let fr = s.frame();
    // Straight out of a wall next to the point, and leaning from there to four sides.
    let leaning = || {
        let (x, y) = (n.any_perp() * ASIDE, n.cross(n.any_perp()) * ASIDE);
        [n, n + x, n - x, n + y, n - y]
    };
    if d == 0.0 && s.is_plane() {
        return 0.0;
    }
    let sense = if f.sense { 1.0 } else { -1.0 };
    // For a string that goes through the surface at these places.
    let total = |string: Vec3, hits: &[(Point, f64)]| {
        let fans = f.fins().map(|x| fan(&b.edge(x.edge).geom, x.fwd, p, -string, tol));
        let through = hits.iter().filter(|x| covers(b, f, x.0)).map(|x| x.1);
        fans.sum::<f64>() + 4.0 * PI * sense * through.sum::<f64>()
    };
    if let Some(free) = s.free() {
        // Straight away from the surface. The string may still go through it
        // farther on, where it bends back. If it only touches the surface there, or
        // runs through a pole, one that is a little turned does better.
        let away = n * if d < 0.0 { -1.0 } else { 1.0 };
        let aside = away.any_perp() + Vec3::splat(0.1);
        let way = |k: i32| {
            let string = (away + aside * (0.07 * k as f64)).unit();
            let (hits, certain) = passes(free.surface(), p, string);
            (certain || k == 3).then_some((string, hits))
        };
        let (string, hits) = (0..4).find_map(way).unwrap();
        return total(string, &hits);
    }
    if f.loops.is_empty() {
        // A whole sphere or torus.
        return if d < 0.0 { 4.0 * PI * sense } else { 0.0 };
    }
    // Direction of the string, and where it goes through the surface.
    let (string, hits) = match s {
        // Straight away from a plane, or from the convex solid that a cylinder,
        // cone or sphere bounds.
        Surface::Plane(_) | Surface::Nurbs(_) => (n * d.signum(), Hits::new()),
        Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. } if d > 0.0 => {
            (n, Hits::new())
        }
        // Out through the wall from just inside it. A string along the wall would
        // pass so close to the edges there that the quadrature misses them.
        Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } if d > -1e-4 * r => {
            let round = matches!(s, Surface::Sphere { .. });
            let w = p - fr.o;
            let w = if round { w } else { w.reject(fr.z) };
            way_out(b, f, p, &leaning(), |a| {
                let square = if round { 1.0 } else { a.reject(fr.z).norm2() };
                [square, w.dot(a), -d * (2.0 * r + d)]
            })
        }
        Surface::Cone { r, sin, cos, .. } if d > -1e-4 * (p - fr.o).reject(fr.z).norm() => {
            // The wall is where the distance from the axis times `cos` is `m`, and `m`
            // grows by `sin` along the axis.
            let w = p - fr.o;
            let m = r * cos + w.dot(fr.z) * sin;
            way_out(b, f, p, &leaning(), |a| {
                let (up, out) = (a.dot(fr.z) * sin, a.reject(fr.z) * (cos * cos));
                [out.dot(a) - up * up, out.dot(w) - m * up, -d * (2.0 * m + d)]
            })
        }
        // Along the axis from inside a cylinder, towards the closer end so that
        // it passes few edges. A cone is open towards positive z only.
        Surface::Cylinder { .. } => {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for fin in f.fins() {
                let g = &b.edge(fin.edge).geom;
                for q in [g.start(), g.mid(), g.end()] {
                    let z = (q - p).dot(fr.z);
                    (lo, hi) = (lo.min(z), hi.max(z));
                }
            }
            (if hi < -lo { fr.z } else { -fr.z }, Hits::new())
        }
        Surface::Cone { .. } => (fr.z, Hits::new()),
        Surface::Sphere { r, .. } => {
            let ways = Vec3::splat(1.0);
            let dirs = [fr.x, -fr.x, fr.y, -fr.y, fr.z, -fr.z, ways.unit(), -ways.unit()];
            let hit = |d: Vec3| {
                let q = p - fr.o;
                let k = q.dot(d);
                p + d * ((k * k + r * r - q.norm2()).max(0.0).sqrt() - k)
            };
            clearest(b, f, dirs.iter().map(|&d| (d, smallvec![(hit(d), 1.0)])).collect())
        }
        // Away from the tube, and up or down enough to pass over the far side of the
        // ring: it gets to the axis at the height of the tube's top at the earliest.
        Surface::Torus { minor, .. } if d > -1e-4 * minor => {
            let w = p - fr.o;
            let up = if w.dot(fr.z) >= 0.0 { fr.z } else { -fr.z };
            let away = n * (w.reject(fr.z).norm() / minor).min(1.0) + up;
            if d > 0.0 {
                return total(away.unit(), &[]);
            }
            // So near the wall the tube is as good as straight.
            let ahead = fr.z.cross(w).try_unit().unwrap_or(fr.y);
            let ways = [away + ahead * ASIDE, away - ahead * ASIDE];
            way_out(b, f, p, &ways, |a| {
                let square = a.reject(ahead).norm2();
                [square, a.dot(n) * (minor + d), -d * (2.0 * minor + d)]
            })
        }
        Surface::Torus { major, minor, .. } => {
            let w = p - fr.o;
            let e = w.reject(fr.z).try_unit().unwrap_or(fr.x);
            let ahead = fr.z.cross(e);
            let long = w.norm() + major.abs() + minor;
            let through = |a: Vec3| {
                // The equation of the torus along the string, divided by the fourth
                // power of its length.
                let g = |k: f64| {
                    let q = w / long + a * k;
                    let (r, m) = (major / long, minor / long);
                    let sum = q.norm2() + r * r - m * m;
                    sum * sum - 4.0 * r * r * q.reject(fr.z).norm2()
                };
                let mut hits = Hits::new();
                let values: SmallVec<[f64; 5]> = nodes(4).iter().map(|&k| g(k)).collect();
                roots_from_values(&values, 0.0, |k| {
                    let x = p + a * (k * long);
                    // A tube that reaches over the axis has a second sheet, which is
                    // no part of the surface.
                    let (d, n) = s.near(x);
                    if d.abs() < 1e-6 * long {
                        hits.push((x, n.dot(a).signum()));
                    }
                });
                (a, hits)
            };
            let lean = |a: Vec3| [a + ahead * ASIDE, a - ahead * ASIDE];
            let ways = [fr.z, -fr.z, e].into_iter().flat_map(lean);
            let ways: Vec<_> = ways.map(|a| through(a.unit())).collect();
            // From inside it goes out once more than in.
            let (right, wrong): (Vec<_>, Vec<_>) =
                ways.into_iter().partition(|x| x.1.iter().map(|h| h.1).sum::<f64>() == 1.0);
            clearest(b, f, if right.is_empty() { wrong } else { right })
        }
    };
    total(string, &hits)
}

/// The string from a point just inside a wall that goes out through it farthest from the
/// edges. An edge can lie on the shortest way out, and all of them on none. Along `a` it
/// gets to the wall at the smallest `k` above zero with `x k^2 + 2 y k = z`, where `wall`
/// gives `[x, y, z]`.
fn way_out(
    b: &Body,
    f: &Face,
    p: Point,
    ways: &[Vec3],
    wall: impl Fn(Vec3) -> [f64; 3],
) -> (Vec3, Hits) {
    let room = |q: Point| {
        f.fins().map(|x| b.edge(x.edge).geom.nearest(q).1).fold(f64::INFINITY, f64::min)
    };
    let ways = ways.iter().map(|a| {
        let a = a.unit();
        let [x, y, z] = wall(a);
        let q = p + a * (z / (y + (y * y + x * z).sqrt()));
        (room(q), a, q)
    });
    let (_, a, q) = ways.max_by(|x, y| x.0.total_cmp(&y.0)).unwrap();
    (a, smallvec![(q, 1.0)])
}

/// Where a string goes through a surface, with 1 where it goes out and -1 where in.
type Hits = SmallVec<[(Point, f64); 4]>;

/// How far a string at a torus leans out of the plane through the axis. The circles
/// round the tube lie in such planes, and next to one of them the string would run
/// into it.
const ASIDE: f64 = 0.3;

/// Where the half line from `p` along the unit vector `d` goes through a free-form
/// surface, with 1 where it does so along the normal and -1 where against it. Also
/// tells whether that is certain, which it is not where the line touches the surface or
/// runs through a pole.
///
/// With the line as the third axis, a patch is a net of control points. A piece of it is
/// halved until the line misses the hull of its net, or until the steps in the net are
/// nearly the same everywhere. Then the line meets the piece once at most, and Newton's
/// method cannot miss that place.
fn passes(s: &NurbsSurface, p: Point, d: Vec3) -> (Vec<(Point, f64)>, bool) {
    // Pieces of a patch to look at. A line in the plane of a flat patch meets half of all
    // pieces, however small they are, and others need less than a hundred.
    const MOST: usize = 1000;
    let x = d.any_perp();
    let y = d.cross(x);
    let (mut out, mut certain): (Vec<(Point, f64)>, bool) = (Vec::new(), true);
    for patch in s.patches() {
        let (m, n) = (patch.degree.0 + 1, patch.degree.1 + 1);
        // Without the division by the weight, this is a polynomial that is zero in x and
        // y where the line is.
        let net = patch.points.iter().map(|h| vec3(h[0], h[1], h[2]) - p * h[3]);
        let net = net.map(|q| vec3(q.dot(x), q.dot(y), q.dot(d))).collect::<Vec<_>>();
        let mut count = 0;
        let mut todo = vec![(net, [patch.u.0, patch.v.0], [patch.u.1, patch.v.1], 0)];
        while let Some((net, low, high, depth)) = todo.pop() {
            count += 1;
            if count > MOST {
                certain = false;
                break;
            }
            let flat = |q: Vec3| vec2(q.x, q.y);
            let middle = net.iter().fold(Vec3::ZERO, |x, q| x + *q);
            let beside = |q: &Vec3| flat(*q).dot(flat(middle)) > 0.0;
            if net.iter().all(beside) || net.iter().all(|q| q.z < 0.0) {
                continue;
            }
            let steps = |n: usize, by: usize| {
                let first = (0..net.len()).filter(move |k| k / by % n + 1 < n);
                first.map(|k| flat(net[k + by] - net[k])).collect::<Vec<_>>()
            };
            let ways = [steps(m, 1), steps(n, m)];
            let sum = |w: &Vec<Vec2>| w.iter().fold(vec2(0.0, 0.0), |x, w| x + *w);
            let [a, b] = [&ways[0], &ways[1]].map(|w| sum(w) / w.len() as f64);
            let area = a.cross(b);
            // How much a step differs from the mean one, measured with the mean ones.
            let differs = |ways: &[Vec2], mean: Vec2| {
                let off = |w: &Vec2| (*w - mean).cross(b).abs().max(a.cross(*w - mean).abs());
                ways.iter().map(off).fold(0.0, f64::max) / area.abs()
            };
            // Written so that not a number is refused too.
            let even = differs(&ways[0], a) + differs(&ways[1], b) <= 0.25;
            if !even && depth == 40 {
                certain = false;
            } else if !even {
                // Not by the mean steps, which are zero where a row closes in itself.
                let long = |i: usize| {
                    ways[i].iter().map(|w| w.norm()).sum::<f64>() / [n, m][i] as f64
                };
                let i = (long(1) > long(0)) as usize;
                let half = 0.5 * (low[i] + high[i]);
                let (mut end, mut start) = (high, low);
                (end[i], start[i]) = (half, half);
                let [first, last] = halve(&net, [(m, 1), (n, m)][i]);
                todo.push((first, low, end, depth + 1));
                todo.push((last, start, high, depth + 1));
            } else {
                let mut at = vec2(0.5, 0.5);
                for _ in 0..60 {
                    let rows: Vec<_> = net.chunks(m).map(|row| bezier(row, at.x)).collect();
                    let column = |i: usize| rows.iter().map(|r| r[i]).collect::<Vec<_>>();
                    let [q, dv] = bezier(&column(0), at.y).map(flat);
                    let du = flat(bezier(&column(1), at.y)[0]);
                    let to = at - vec2(q.cross(dv), du.cross(q)) / du.cross(dv);
                    let to = vec2(to.x.clamp(0.0, 1.0), to.y.clamp(0.0, 1.0));
                    let step = (to - at).norm();
                    at = to;
                    if step < 1e-15 {
                        break;
                    }
                }
                let mix = |i: usize, k: f64| low[i] + (high[i] - low[i]) * k;
                let q = s.eval(mix(0, at.x), mix(1, at.y));
                // A place between two pieces is found from both sides.
                let new = out.iter().all(|o| o.0.dist(q) > TOL);
                let on = (q - p).reject(d).norm() <= 1e-10 * (1.0 + (q - p).norm());
                if on && new && (q - p).dot(d) > 0.0 {
                    out.push((q, area.signum()));
                }
            }
        }
    }
    (out, certain)
}

/// A point of a Bezier curve and the derivative there.
fn bezier(points: &[Vec3], t: f64) -> [Vec3; 2] {
    let mut w: SmallVec<[Vec3; 8]> = points.into();
    let mut slope = Vec3::ZERO;
    for k in (1..w.len()).rev() {
        slope = w[1] - w[0];
        (0..k).for_each(|i| w[i] = w[i].lerp(w[i + 1], t));
    }
    [w[0], slope * (w.len() - 1) as f64]
}

/// Both halves of a net, cut across its lines of `n` points that are `by` apart.
fn halve(net: &[Vec3], (n, by): (usize, usize)) -> [Vec<Vec3>; 2] {
    let (mut low, mut high) = (net.to_vec(), net.to_vec());
    for first in (0..net.len()).filter(|k| k / by % n == 0) {
        for k in 1..n {
            for i in (first..).step_by(by).take(n - k) {
                high[i] = (high[i] + high[i + by]) * 0.5;
            }
            low[first + k * by] = high[first];
        }
    }
    [low, high]
}

const SAMPLES: usize = 24;

/// Points along the edges of a face, with fin number and edge parameter.
fn samples<'a>(b: &'a Body, f: &'a Face) -> impl Iterator<Item = (usize, f64, Point)> + 'a {
    f.fins().enumerate().flat_map(move |(i, fin)| {
        let g = &b.edge(fin.edge).geom;
        (0..=SAMPLES).map(move |k| {
            let t = g.t0 + (g.t1 - g.t0) * k as f64 / SAMPLES as f64;
            (i, t, g.curve.eval(t))
        })
    })
}

/// The string that goes through the surface farthest from the edges of the face.
fn clearest(b: &Body, f: &Face, mut ways: Vec<(Vec3, Hits)>) -> (Vec3, Hits) {
    let mut room = vec![f64::INFINITY; ways.len()];
    for (_, _, q) in samples(b, f) {
        for (r, w) in room.iter_mut().zip(&ways) {
            *r = w.1.iter().fold(*r, |r, x| r.min(x.0.dist2(q)));
        }
    }
    let best = (0..ways.len()).max_by(|&i, &j| room[i].total_cmp(&room[j])).unwrap();
    ways.swap_remove(best)
}

/// Whether a face on a round or free-form surface covers a point of its surface.
///
/// The shortest way over the surface from the point to the boundary crosses no
/// other boundary, so the side of the boundary on which it arrives decides.
/// "Shortest" is measured along great circles on a sphere, and in the unrolled
/// parameter plane on a cylinder or torus.
fn covers(b: &Body, f: &Face, x: Point) -> bool {
    if f.loops.is_empty() {
        return true;
    }
    let s = &f.surface;
    // On a free-form surface, neighbours on an edge lead to each other.
    let last = Cell::new(None);
    let invert = |q: Point| {
        let Some(free) = s.free() else { return s.invert(q) };
        last.set(Some(free.foot_of(q, last.get())));
        last.get().unwrap()
    };
    let at = invert(x);
    // Whether to measure in the parameter plane, in turns of the axis.
    let unrolls = !matches!(s, Surface::Sphere { .. });
    let high = if let Surface::Cylinder { r, .. } = s { 1.0 / r } else { 1.0 };
    let periods = s.periods();
    let way = |a: Vec2, b: Vec2| -> Vec2 {
        let go = |a: f64, b: f64, p: Option<f64>| p.map_or(a - b, |_| angle_diff(a, b));
        vec2(go(a.x, b.x, periods.0), go(a.y, b.y, periods.1) * high)
    };
    let flat = |q: Point| -> Vec2 { way(invert(q), at) };
    let gap = |q: Point| if unrolls { flat(q).norm() } else { q.dist(x) };
    let fins: Vec<_> = f.fins().collect();
    // Parameters past the end of a ring go on from its start.
    let put = |i: usize, t: f64| {
        let e = b.edge(fins[i].edge);
        let (t0, t1) = (e.geom.t0, e.geom.t1);
        match e.is_ring() {
            true if t < t0 => t + (t1 - t0),
            true if t > t1 => t - (t1 - t0),
            _ => t.clamp(t0, t1),
        }
    };
    // Close in on the nearest point between the neighbouring samples.
    let nearest = |i: usize, t: f64| {
        let e = b.edge(fins[i].edge);
        let g = &e.geom;
        let h = (g.t1 - g.t0) / SAMPLES as f64;
        let (mut lo, mut hi) = (t - h, t + h);
        if !e.is_ring() {
            (lo, hi) = (lo.max(g.t0), hi.min(g.t1));
        }
        let gap = |t: f64| gap(g.curve.eval(put(i, t)));
        for _ in 0..60 {
            let (m, n) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if gap(m) <= gap(n) { hi = n } else { lo = m }
        }
        put(i, 0.5 * (lo + hi))
    };
    // Unit vector from the edge into the face, in the metric of `gap`, and the
    // way from the edge to the point.
    let side = |i: usize, t: f64| -> (Vec3, Vec3) {
        let g = &b.edge(fins[i].edge).geom;
        let (q, d) = g.curve.d1(t);
        let d = if fins[i].fwd { d } else { -d };
        if !unrolls {
            return (f.normal(q).cross(d).unit(), x - q);
        }
        let h = 1e-6 * (g.t1 - g.t0);
        let (p, r) = (flat(g.curve.eval(put(i, t - h))), flat(g.curve.eval(put(i, t + h))));
        let d = way(r, p);
        let turn = if fins[i].fwd == f.sense { 1.0 } else { -1.0 };
        let to = flat(q);
        (vec3(-d.y * turn, d.x * turn, 0.0).unit(), vec3(-to.x, -to.y, 0.0))
    };
    // Every edge with a sample about as close as the closest one can hold the
    // nearest point, above all the two edges at a corner. An edge comes nearer
    // than its samples by less than its longest step from one to the next.
    let mut close: Vec<(f64, usize, f64, f64)> = Vec::new();
    let mut reach = f64::INFINITY;
    let mut last: Option<(usize, Point)> = None;
    for (i, t, q) in samples(b, f) {
        let d = gap(q);
        let step = match last {
            Some((j, p)) if j == i => {
                if unrolls {
                    (flat(p) - flat(q)).norm()
                } else {
                    p.dist(q)
                }
            }
            _ => 0.0,
        };
        last = Some((i, q));
        reach = reach.min(d);
        match close.last_mut() {
            Some(c) if c.1 == i => {
                c.3 = c.3.max(step);
                if d < c.0 {
                    (c.0, c.2) = (d, t);
                }
            }
            _ => close.push((d, i, t, step)),
        }
    }
    let (_, i, t) = close
        .into_iter()
        .filter(|c| c.0 - c.3 <= reach)
        .map(|(_, i, t, _)| {
            let t = nearest(i, t);
            (gap(b.edge(fins[i].edge).geom.curve.eval(t)), i, t)
        })
        .min_by(|p, q| p.0.total_cmp(&q.0))
        .unwrap();
    let (into, to) = side(i, t);
    let g = &b.edge(fins[i].edge).geom;
    let end = 1e-6 * (g.t1 - g.t0);
    let e = b.edge(fins[i].edge);
    if e.is_ring() || (t - g.t0 > end && g.t1 - t > end) {
        return into.dot(to) > 0.0;
    }
    // At a corner, the sum of both edges' directions gives the right side.
    let v = e.v[(t - g.t0 > end) as usize];
    let mut sum = Vec3::ZERO;
    let mut ends: SmallVec<[(usize, f64, f64); 2]> = SmallVec::new();
    for (j, fin) in fins.iter().enumerate() {
        let e = b.edge(fin.edge);
        for (k, t, way) in [(0, e.geom.t0, 1.0), (1, e.geom.t1, -1.0)] {
            if e.v[k] == v {
                sum += side(j, t).0;
                ends.push((j, t, way / e.geom.curve.d1(t).1.norm()));
            }
        }
    }
    // Two edges that leave the corner in one direction cancel. The face is either the
    // sliver between them, which ends before the point, or everything else. A little way
    // along the edges it shows on which side of the first one the second one is.
    if let (true, &[x, y]) = (sum.norm() < 1e-2, &ends[..]) {
        let [m, n] = [x, y].map(|(j, ..)| b.edge(fins[j].edge).geom.length_hint());
        let [x, y] = [x, y].map(|(j, t, speed)| side(j, t + 1e-2 * m.min(n) * speed));
        return x.0.dot(x.1 - y.1) <= 0.0;
    }
    sum.dot(to) > 0.0
}

/// Integral of the outward normal over the boundary, which is zero for a
/// closed body. An edge that lies off one of its faces counts as a gap.
pub fn closure(body: &Body) -> Vec3 {
    let o = body.bbox().center();
    let mut sum = Vec3::ZERO;
    for (_, f) in body.faces() {
        for fin in f.fins() {
            let g = &body.edge(fin.edge).geom;
            let (mut v, mut err) = ([0.0; 3], [0.0; 3]);
            let mut c = Sweep { c: &g.curve, s: &f.surface, o };
            integrate_edge(&mut c, g, fin.fwd, &[], &[1.0; 3], (f64::INFINITY, f64::INFINITY), &mut v, &mut err);
            sum += vec3(v[0], v[1], v[2]);
        }
    }
    sum
}

/// Half of `r x dr` along the shadow of an edge on its face.
struct Sweep<'a> {
    c: &'a Curve,
    s: &'a Surface,
    o: Point,
}

impl Integrand<3> for Sweep<'_> {
    fn at(&mut self, t: f64) -> [f64; 3] {
        let (p, d) = self.c.d1(t);
        // To first order in the gap, and exact when there is none.
        let v = (p - self.o).cross(d) * 0.5 + (self.s.closest(p) - p).cross(d);
        [v.x, v.y, v.z]
    }
}

/// Points near the faces of a body, just off the surface on both sides.
struct NearFaces<'a> {
    body: &'a Body,
    faces: Vec<FaceId>,
    size: f64,
}

/// A point next to a place on the surface of a face.
struct NearFace {
    p: Point,
    face: FaceId,
    q: Point,
    /// Distance between the two.
    off: f64,
}

impl NearFaces<'_> {
    fn new(body: &Body, size: f64) -> NearFaces<'_> {
        NearFaces { body, faces: body.faces().map(|f| f.0).collect(), size }
    }

    /// A point near face number `i`.
    fn pick(&self, i: usize, r: &mut Rng) -> NearFace {
        let face = self.faces[i % self.faces.len()];
        let f = self.body.face(face);
        // Next to a small face the steps are small, too.
        let size = self.size.min(self.body.face_bbox(face).diagonal());
        // Distances spread evenly over the orders of magnitude.
        let span = |r: &mut Rng, lo: f64, hi: f64| lo * libm::pow(hi / lo, r.unit());
        let fins: Vec<_> = f.fins().collect();
        let q = if fins.is_empty() {
            let (u, v) = (2.0 * PI * r.unit(), 2.0 * PI * r.unit());
            f.surface.eval(vec2(u, v))
        } else {
            // Step from a random edge into the face. This may overshoot into
            // the open, where the check holds as well.
            let fin = fins[(r.next_u64() % fins.len() as u64) as usize];
            let g = &self.body.edge(fin.edge).geom;
            let (q, d) = g.curve.d1(g.t0 + (g.t1 - g.t0) * r.unit());
            let into = f.normal(q).cross(if fin.fwd { d } else { -d }).unit();
            f.surface.closest(q + into * span(r, 1e-3 * size, 0.3 * size))
        };
        let off = span(r, (1e-4 * size).max(100.0 * TOL), (1e-2 * size).max(200.0 * TOL));
        let way = if r.next_u64() & 1 == 0 { off } else { -off };
        NearFace { p: q + f.surface.normal(q) * way, face, q, off }
    }

    /// The first of up to 20 points near face number `i` that passes the test.
    fn draw(&self, i: usize, seed: u64, good: impl Fn(&NearFace) -> bool) -> Option<NearFace> {
        let mut r = Rng::new(seed);
        (0..20).map(|_| self.pick(i, &mut r)).find(good)
    }

    /// How often the body has to wind around the point, when the face covers the
    /// place next to it and no other face passes close by. Faces that lie on this
    /// one there do not count as others, but neighbours do, since they can run into
    /// it smoothly.
    fn wants(&self, x: &NearFace) -> Option<f64> {
        let f = self.body.face(x.face);
        let normal = f.normal(x.q);
        let ends = |f: &Face| -> Vec<VertId> {
            f.fins().flat_map(|y| self.body.edge(y.edge).v).filter(|v| v.is_some()).collect()
        };
        let apart = |g: &Face| {
            let (edges, corners): (Vec<EdgeId>, _) = (f.fins().map(|y| y.edge).collect(), ends(f));
            !g.fins().any(|y| edges.contains(&y.edge)) && !ends(g).iter().any(|v| corners.contains(v))
        };
        let alone = self.body.faces().all(|(id, g)| {
            if id == x.face || self.body.face_bbox(id).dist2(x.q) > 4.0 * x.off * x.off {
                return true;
            }
            let (d, n) = g.surface.near(x.q);
            let on = || d.abs() < 1e-9 * self.size && n.cross(normal).norm() < 1e-6 && apart(g);
            d.abs() > 2.0 * x.off || on()
        });
        let outside = (x.p - x.q).dot(normal) > 0.0;
        // The solid angle of the face jumps by a full turn where it covers the place.
        let own = |p: Point| solid_angle(self.body, f, p, COARSE) / (4.0 * PI);
        let jump = |sign: f64| if outside { -sign } else { sign };
        let covered = || jump(own(x.p) - own(x.q * 2.0 - x.p)) > 0.9;
        (alone && covered()).then_some(if outside { 0.0 } else { 1.0 })
    }
}

/// True when `p` is well clear of all faces of the body.
fn is_clear(body: &Body, p: Point, room: f64) -> bool {
    body.faces().all(|(id, f)| {
        body.face_bbox(id).dist2(p) > room * room || f.surface.dist(p).abs() > room
    })
}

/// Two points beside every vertex, one on the side to which the faces look there and
/// one on the other, and the room that each needs. Where a corner of one part reaches
/// into another one by very little, no other point sees it.
fn corners(body: &Body) -> Vec<(Point, f64)> {
    let mut at: HashMap<VertId, (Vec3, f64)> = HashMap::new();
    for (_, f) in body.faces() {
        for x in f.fins() {
            let e = body.edge(x.edge);
            let v = e.v[!x.fwd as usize];
            if v.is_none() {
                continue;
            }
            let p = body.vertex(v).p;
            let tip = f.surface.apex().is_some_and(|x| x.dist2(p) < TOL * TOL);
            let n = if tip { -f.surface.frame().z } else { f.surface.normal(p) };
            let (sum, short) = at.entry(v).or_insert((Vec3::ZERO, f64::INFINITY));
            *sum += if f.sense { n } else { -n };
            *short = short.min(e.geom.length_hint());
        }
    }
    let beside = |(id, v): (VertId, &Vertex)| {
        let (sum, short) = at.get(&id)?;
        let off = (1e-3 * short).max(100.0 * TOL);
        let n = sum.try_unit()? * off;
        Some([(v.p + n, 0.1 * off), (v.p - n, 0.1 * off)])
    };
    body.vertices().filter_map(beside).flatten().collect()
}

/// How many of `n` faces were not looked at, given the face and the outcome of every
/// attempt.
fn unseen(n: usize, tried: impl Iterator<Item = (usize, bool)>) -> usize {
    let mut seen = vec![false; n];
    tried.for_each(|(i, found)| seen[i % n] |= found);
    seen.iter().filter(|x| !**x).count()
}

/// Whether `hits` of `n` random points can fall into something that covers this share
/// of the space. Says no by mistake once in 1e8 times at most, by Chernoff's bound.
fn likely(hits: usize, n: usize, share: f64) -> bool {
    let part = |k: usize, p: f64| if k == 0 { 0.0 } else { k as f64 * ln(k as f64 / n as f64 / p) };
    let odds = part(hits, share) + part(n - hits, 1.0 - share);
    (0.0..=1.0).contains(&share) && odds < 20.0
}

/// Whether numbers at the far end of the body are precise enough to judge it.
fn in_reach(b: &Body) -> Result<(), AuditFailure> {
    let near = b.is_empty() || b.bbox().max_abs() <= crate::REACH;
    if near { Ok(()) } else { Err(AuditFailure::TooFar) }
}

fn random_in(b: &Aabb, r: &mut Rng) -> Point {
    let s = b.size();
    b.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit())
}

/// Checks a boolean result against its inputs. `op` says whether a point
/// belongs to the result, given whether it is in `a` and in `b`.
///
/// Looks at `samples` random points, at as many points close to the faces of `a` and
/// `b`, but at one near every face at least, and at two beside every vertex. Points
/// too close to `a` or `b` to be sure of are left out. A face can be so narrow that
/// there is no other point near it. Returns how many faces that were.
pub fn audit_boolean(
    a: &Body,
    b: &Body,
    result: &Body,
    op: impl Fn(bool, bool) -> bool + Sync + Send,
    samples: usize,
    seed: u64,
) -> Result<usize, AuditFailure> {
    in_reach(a)?;
    in_reach(b)?;
    let bb = a.bbox().union(b.bbox());
    if bb.is_empty() {
        return Ok(0);
    }
    let size = bb.diagonal();
    let mut r = Rng::new(seed);
    let [ta, tb, tr] = [a, b, result].map(|x| Winder::new(x, x.faces().map(|f| f.0)));
    let near = [NearFaces::new(a, size), NearFaces::new(b, size)];
    enum Ask {
        /// A point near this face of `a` or `b`, drawn with this seed.
        Near(usize, usize, u64),
        /// This point, if there is this much room around it.
        At(Point, f64),
    }
    let clear = |p: Point, room: f64| is_clear(a, p, room) && is_clear(b, p, room);
    // Whether there was a point to look at.
    let test = |ask: &Ask| -> Result<bool, AuditFailure> {
        let p = match *ask {
            Ask::Near(k, i, seed) => {
                near[k].draw(i, seed, |x| clear(x.p, 0.3 * x.off)).map(|x| x.p)
            }
            Ask::At(p, room) => clear(p, room).then_some(p),
        };
        let Some(p) = p else { return Ok(false) };
        let (wa, wb) = (ta.at(p, COARSE), tb.at(p, COARSE));
        for w in [wa, wb] {
            if !whole(w, w.round()) {
                return Err(AuditFailure::Winding { p, winding: w });
            }
        }
        let want = op(wa > 0.5, wb > 0.5) as u8 as f64;
        let wr = tr.at(p, COARSE);
        if !whole(wr, want) {
            return Err(AuditFailure::Wrong { p, a: wa, b: wb, result: wr, want });
        }
        Ok(true)
    };
    let mut asks = Vec::new();
    for (k, near) in near.iter().enumerate() {
        let n = near.faces.len();
        let n = if n == 0 { 0 } else { n.max(samples / 2) };
        asks.extend((0..n).map(|i| Ask::Near(k, i, r.next_u64())));
    }
    asks.extend([a, b].into_iter().flat_map(corners).map(|(p, room)| Ask::At(p, room)));
    let around = bb.grow(0.02 * size);
    asks.extend((0..samples).map(|_| Ask::At(random_in(&around, &mut r), 1e-5 * size)));
    let cost = 100 * (a.face_count() + b.face_count() + result.face_count());
    let found: Vec<bool> = map(&asks, cost, test).into_iter().collect::<Result<_, _>>()?;
    let tried = |k: usize| {
        asks.iter().zip(&found).filter_map(move |(x, &found)| match *x {
            Ask::Near(j, i, _) if j == k => Some((i, found)),
            _ => None,
        })
    };
    Ok((0..2).map(|k| unseen(near[k].faces.len(), tried(k))).sum())
}

/// Checks that a body bounds a solid, see [`check`](crate::topo::check): that it is
/// closed, that it winds 0 or 1 times around every point tried and has one of
/// these on each side of a face, and that no face or shell is inside out. Returns
/// next to how many faces there was no room for a point.
pub fn audit_body(body: &Body) -> Result<usize, AuditFailure> {
    if body.is_empty() {
        return Ok(0);
    }
    check_tables(body, f64::INFINITY).map_err(AuditFailure::Broken)?;
    in_reach(body)?;
    let bb = body.bbox();
    let size = bb.diagonal();
    let open = closure(body);
    let mut area = 0.0;
    let mut parts = vec![0.0; body.faces().map(|f| f.0.0 as usize + 1).max().unwrap_or(0)];
    let ids: Vec<FaceId> = body.faces().map(|f| f.0).collect();
    for (id, m) in ids.iter().copied().zip(map(&ids, 10_000, |&id| face_mass(body, id))) {
        // A face thinner than the tolerance can have any area next to zero.
        let rim: f64 = body.face(id).fins().map(|x| body.edge(x.edge).geom.length_hint()).sum();
        if m.area < -TOL * rim {
            return Err(AuditFailure::InsideOutFace(id, m.area));
        }
        area += m.area;
        parts[id.0 as usize] = m.volume;
    }
    if open.norm() > 1e-9 * area + 1e-6 * size {
        return Err(AuditFailure::Open(open));
    }
    let mut r = Rng::new(0x5EED);
    let near = NearFaces::new(body, size);
    let all = Winder::new(body, ids.iter().copied());
    let measure = |p: Point| {
        let w = all.at(p, COARSE);
        let sound = whole(w, 0.0) || whole(w, 1.0);
        if sound { Ok(w) } else { Err(AuditFailure::Winding { p, winding: w }) }
    };
    let asks: Vec<(usize, u64)> = (0..2 * near.faces.len()).map(|i| (i, r.next_u64())).collect();
    let cost = 100 * ids.len();
    let tried = map(&asks, cost, |&(i, seed)| {
        let clear = |x: &NearFace| is_clear(body, x.p, 0.3 * x.off);
        // Best is a point that has to be on a known side of the face.
        let known = |x: &NearFace| clear(x) && near.wants(x).is_some();
        let Some(x) = near.draw(i, seed, known).or_else(|| near.draw(i, seed, clear)) else {
            return Ok((i, false));
        };
        let w = measure(x.p)?;
        match near.wants(&x) {
            Some(want) if !whole(w, want) => Err(AuditFailure::Sides(x.face, x.q)),
            _ => Ok((i, true)),
        }
    });
    let tried = tried.into_iter().collect::<Result<Vec<_>, _>>()?;
    let at_corners = map(&corners(body), cost, |&(p, room)| {
        if is_clear(body, p, room) { measure(p).map(|_| ()) } else { Ok(()) }
    });
    at_corners.into_iter().collect::<Result<(), _>>()?;
    let around = bb.grow(0.02 * size);
    let points: Vec<Point> = (0..64).map(|_| random_in(&around, &mut r)).collect();
    let found = map(&points, cost, |&p| {
        if is_clear(body, p, 1e-5 * size) { measure(p).map(Some) } else { Ok(None) }
    });
    let found = found.into_iter().filter_map(Result::transpose);
    let found: Vec<f64> = found.collect::<Result<_, _>>()?;
    let inside = found.iter().filter(|w| whole(**w, 1.0)).count();
    let volume: f64 = parts.iter().sum();
    let s = around.size();
    if !likely(inside, found.len(), volume / (s.x * s.y * s.z)) {
        return Err(AuditFailure::Volume { volume, inside, points: found.len() });
    }
    let shells = body.shells();
    for (i, shell) in shells.iter().enumerate() {
        // A shell inside the others is a void and encloses negative volume.
        let p = on_shell(body, shell);
        let others = shells.iter().enumerate().filter(|s| s.0 != i).flat_map(|s| s.1);
        let w = Winder::new(body, others.copied()).at(p, COARSE);
        let v: f64 = shell.iter().map(|f| parts[f.0 as usize]).sum();
        if (w > 0.5) == (v > 0.0) {
            return Err(AuditFailure::InsideOutShell(shell[0], v));
        }
    }
    Ok(unseen(ids.len(), tried.into_iter()))
}

/// Some point of a shell.
fn on_shell(b: &Body, shell: &[FaceId]) -> Point {
    let edge = shell.iter().find_map(|&f| b.face(f).fins().next());
    match edge {
        Some(fin) => b.edge(fin.edge).geom.mid(),
        None => b.face(shell[0]).surface.eval(vec2(0.3711, 0.2513)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, Transform, sin_cos};
    use crate::primitives::*;
    use crate::topo::{EdgeId, Fin, VertId};
    use std::f64::consts::TAU;
    use std::sync::Arc;

    fn fin(edge: EdgeId, fwd: bool) -> Fin {
        Fin { edge, fwd }
    }

    fn primitives() -> Vec<Body> {
        let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X);
        vec![
            block(&f, vec3(1.0, 2.0, 3.0)),
            cylinder(&f, 2.0, 5.0),
            cone(&f, 3.0, 1.0, 4.0),
            cone(&f, 3.0, 0.0, 4.0),
            cone(&f, 0.0, 2.0, 4.0),
            sphere(&f, 2.0),
            torus(&f, 4.0, 1.0),
            crate::query::tests::plate(2),
        ]
    }

    /// Two unit balls whose centres are 1 apart: their union, the part of `a`
    /// outside `b`, and their intersection, made by hand.
    fn two_balls(axis: Vec3) -> [Body; 5] {
        let s = |o: Vec3| Surface::Sphere { f: Frame::WORLD.at(o), r: 1.0 };
        let make = |fa: bool, fb: bool, sb: bool| {
            let mut b = Body::new();
            let c = Curve::circle(Frame::from_z(axis * 0.5, axis), 0.75f64.sqrt());
            let e = b.add_edge(Arc::new(EdgeGeom::new(c, 0.0, TAU)), [VertId::NONE; 2]);
            b.add_face(Face::new(s(Vec3::ZERO), true, [vec![fin(e, fa)]]));
            b.add_face(Face::new(s(axis), sb, [vec![fin(e, fb)]]));
            b
        };
        [
            sphere(&Frame::WORLD, 1.0),
            sphere(&Frame::WORLD.at(axis), 1.0),
            make(false, true, true),
            make(false, true, false),
            make(true, false, true),
        ]
    }

    #[test]
    fn good_bodies_pass_and_stay_good_when_moved() {
        let t = Transform::mirror(vec3(1.0, 0.0, 0.0), vec3(1.0, 2.0, 0.3))
            .after(&Transform::rotate(Vec3::ZERO, vec3(1.0, 1.0, 0.0), 1.1))
            .after(&Transform::scale(Vec3::ZERO, 2.5));
        for b in primitives() {
            audit_body(&b).unwrap();
            audit_body(&b.transformed(&t)).unwrap();
        }
    }

    #[test]
    fn bodies_out_of_reach_are_refused_in_words() {
        let far = Frame { o: vec3(1e9, 0.0, 0.0), ..Frame::WORLD };
        let (far, near) = (sphere(&far, 10.0), sphere(&Frame::WORLD, 10.0));
        assert_eq!(audit_body(&far), Err(AuditFailure::TooFar));
        assert_eq!(audit_boolean(&near, &far, &near, |a, _| a, 10, 1), Err(AuditFailure::TooFar));
        // A result that is not the one asked for.
        let wrong = audit_boolean(&near, &near, &near, |_, _| false, 10, 1).unwrap_err();
        assert!(wrong.to_string().starts_with("the result winds 1"), "{wrong}");
        assert!(!whole(f64::NAN, 0.0));
    }

    #[test]
    fn winding_agrees_with_the_ray_answer_everywhere() {
        let mut r = Rng::new(5);
        for b in primitives() {
            let bb = b.bbox().grow(0.5);
            for _ in 0..200 {
                let p = random_in(&bb, &mut r);
                let w = winding(&b, p);
                let want = (crate::query::contains(&b, p, 1e-9) == crate::query::Side::In) as u8;
                assert!((w - want as f64).abs() < 1e-9, "{w} at {p:?}");
            }
        }
    }

    #[test]
    fn points_level_with_a_cylinder_wall_that_ends_nearby() {
        // A rod with a bite taken out of its side, seen from where the wall was.
        let rod = cylinder(&Frame::WORLD, 1.0, 4.0);
        let bite = block(&Frame::WORLD.at(vec3(0.3, -0.7, 1.0)), vec3(2.0, 1.5, 2.0));
        let b = crate::boolean::subtract(&rod, &bite).unwrap();
        for away in [1e-13, 1e-10, 1e-7, 1e-4, 1e-2] {
            for (angle, z, want) in [
                (0.1, 2.2, 0.0),
                (0.1, 1.1, 0.0),
                (0.1, 0.5, 1.0),
                (2.0, 2.0, 1.0),
                (1.2, 3.3, 1.0),
            ] {
                let (s, c) = sin_cos(angle);
                let p = vec3(c, s, 0.0) * (1.0 - away) + Vec3::Z * z;
                assert!((winding(&b, p) - want).abs() < 1e-6, "{} {away} {p:?}", winding(&b, p));
                let q = vec3(c, s, 0.0) * (1.0 + away) + Vec3::Z * z;
                assert!(winding(&b, q).abs() < 1e-6, "{} {away} {q:?}", winding(&b, q));
            }
        }
    }

    /// Below an edge where a round wall goes on smoothly in another one. The shortest way
    /// out runs through that edge.
    #[test]
    fn points_below_a_smooth_edge() {
        use crate::sweep::{Path, Profile, extrude, extrude_drafted, pipe};
        for i in 0..8 {
            let (s, c) = sin_cos(0.8 * i as f64);
            let f = Frame::from_zx(vec3(3.0, 1.0, 2.0) * s, vec3(s, c, 0.4), vec3(c, 0.3, s));
            let slot = Profile::on(f).slot((0.0, 0.0), (6.0, 1.0), 2.0).build().unwrap();
            let path = [vec3(0.0, 0.0, 0.0), vec3(9.0, 0.0, 0.0), vec3(9.0, 9.0, 4.0)];
            let path = Path::rounded(&path.map(|p| f.to_world(p)), 4.0);
            let disc = Profile::on(path.start_frame()).circle((0.0, 0.0), 1.5).build().unwrap();
            for b in [
                extrude(&slot, f.z * 3.0).unwrap(),
                extrude_drafted(&slot, 3.0, 0.3).unwrap(),
                extrude_drafted(&slot, 3.0, -0.3).unwrap(),
                pipe(&disc, &path).unwrap(),
            ] {
                let mut seams = 0;
                for (_, e) in b.edges() {
                    let p = e.geom.mid();
                    let [n, m] = [0, 1].map(|k| b.face(e.uses[k].face).normal(p));
                    if n.dot(m) > 1.0 - 1e-9 {
                        seams += 1;
                        for away in [1e-4, 1e-6, 1e-9] {
                            let w = winding(&b, p - n * away);
                            assert!((w - 1.0).abs() < 1e-6, "{w} at {away} below {p:?}");
                        }
                    }
                }
                assert!(seams >= 2);
            }
        }
    }

    /// Where a rod lies on the plane on which half a ball stands, two edges of a face
    /// leave a corner in one direction.
    #[test]
    fn right_solids_with_a_corner_of_no_angle() {
        use crate::boolean::{intersect, subtract, union};
        let f = Frame::WORLD;
        let above = block_between(vec3(-2.0, -2.0, 0.0), vec3(2.0, 2.0, 2.0));
        let half = intersect(&sphere(&f, 1.0), &above).unwrap();
        for (r, shift) in [(2.0, 0.0), (0.5, 0.0), (2.0, 0.3), (0.5, 0.3)] {
            let rod = cylinder(&Frame::from_z(vec3(shift, -1.2, r), Vec3::Y), r, 3.0);
            for b in [union(&half, &rod).unwrap(), subtract(&half, &rod).unwrap()] {
                audit_body(&b).unwrap();
            }
        }
        let ball = sphere(&f.at(vec3(1.0, 0.0, 4.0)), 2.0);
        let ring = torus(&f.at(vec3(1.0, 3.0, 4.0)), 2.0, 1.0);
        let rod = cylinder(&f.at(vec3(1.0, 0.0, 0.0)), 2.0, 3.0);
        let one_by_one = subtract(&subtract(&ball, &ring).unwrap(), &rod).unwrap();
        let at_once = subtract(&ball, &union(&ring, &rod).unwrap()).unwrap();
        audit_body(&one_by_one).unwrap();
        audit_body(&at_once).unwrap();
    }

    /// The same next to all round walls, where a face ends and its surface goes on.
    #[test]
    fn points_next_to_a_round_wall_that_ends_nearby() {
        let f = Frame::WORLD;
        let bite = block_between(vec3(0.3, -0.7, 0.4), vec3(9.0, 0.8, 9.0));
        let rings = [torus(&f, 1.2, 1.0), torus(&f, 3.0, 1.0)];
        for whole in [cone(&f, 0.3, 1.5, 3.0), sphere(&f, 1.0)].into_iter().chain(rings) {
            let b = crate::boolean::subtract(&whole, &bite).unwrap();
            let wall = whole.faces().map(|(_, f)| &f.surface).find(|s| !s.is_plane()).unwrap();
            let mut r = Rng::new(8);
            for i in 0..4000 {
                let v = if i % 2 == 0 { PI } else { 3.0 } * (r.unit() - 0.5);
                let q = wall.eval(vec2(TAU * r.unit(), v));
                let away = [1e-13, 1e-10, 1e-7, 1e-4, 1e-2][i / 2 % 5];
                let p = q + wall.normal(q) * if r.unit() < 0.5 { away } else { -away };
                // Not next to an edge.
                if b.edges().any(|(_, e)| e.geom.nearest(p).1 < 0.02) {
                    continue;
                }
                let left = !bite.bbox().contains(p) && whole.bbox().contains(p);
                let want = left && wall.dist(p) < 0.0;
                let got = winding(&b, p);
                assert!((got - want as u8 as f64).abs() < 1e-6, "{got} {away} {p:?} {wall:?}");
            }
        }
    }

    #[test]
    fn an_open_body_gives_a_fraction_that_shows_the_hole() {
        // From the middle of a cube, one missing side is a sixth of the view.
        let mut b = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
        let f = b.faces().next().unwrap().0;
        b.remove_face(f);
        let c = Vec3::splat(1.0);
        assert!((winding(&b, c) - 5.0 / 6.0).abs() < 1e-14);
        assert!((closure(&b) - Vec3::Z * 4.0).norm() < 1e-13);
        assert!(!b.is_closed());
        assert!(matches!(audit_body(&b), Err(AuditFailure::Broken(CheckError::EdgeUses(_, 1)))));
        // A cylinder without its lid.
        let mut b = cylinder(&Frame::WORLD, 1.0, 2.0);
        let lid = b.faces().last().unwrap().0;
        b.remove_face(lid);
        let want = 1.0 - 0.5 * (1.0 - 0.5f64.sqrt());
        assert!((winding(&b, Vec3::Z) - want).abs() < 1e-11);
        // On a face the answer is one half.
        let b = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
        assert!((winding(&b, vec3(1.0, 0.7, 0.0)) - 0.5).abs() < 1e-13);
    }

    #[test]
    fn hand_made_results_pass_and_mix_ups_are_caught() {
        for axis in [Vec3::Z, Vec3::X, vec3(0.6, 0.0, 0.8), vec3(-0.48, 0.6, 0.64)] {
            let [a, b, union, minus, common] = two_balls(axis);
            for x in [&union, &minus, &common] {
                audit_body(x).unwrap();
            }
            let run = |x: &Body, g: fn(bool, bool) -> bool| audit_boolean(&a, &b, x, g, 60, 7);
            run(&union, |x, y| x || y).unwrap();
            run(&minus, |x, y| x && !y).unwrap();
            run(&common, |x, y| x && y).unwrap();
            assert!(matches!(run(&union, |x, y| x && !y), Err(AuditFailure::Wrong { .. })));
            assert!(matches!(run(&minus, |x, y| x && y), Err(AuditFailure::Wrong { .. })));
            assert!(run(&common, |x, y| x || y).is_err());
        }
    }

    #[test]
    fn a_small_missing_piece_is_found() {
        // The result of cutting a pin hole that was forgotten.
        let a = block(&Frame::WORLD, vec3(10.0, 10.0, 10.0));
        let b = cylinder(&Frame::WORLD.at(vec3(5.0, 5.0, -1.0)), 0.2, 12.0);
        let got = audit_boolean(&a, &b, &a, |x, y| x && !y, 50, 1);
        let Err(AuditFailure::Wrong { p, .. }) = got else { panic!("{got:?}") };
        assert_eq!(crate::query::contains(&b, p, 1e-9), crate::query::Side::In);
    }

    /// A block with slanted pockets all over its top. The planes of these pockets run on
    /// through the whole block.
    #[test]
    fn a_missing_pocket_among_many_slanted_ones_is_found() {
        let mut r = Rng::new(3);
        let n = 6;
        let tool = |i: i32, r: &mut Rng| {
            let at = vec3(4.0 * (i % n) as f64 + 2.0, 4.0 * (i / n) as f64 + 2.0, 5.0);
            let z = vec3(r.unit() - 0.5, r.unit() - 0.5, 1.0).unit();
            let f = Frame::from_z(at, z);
            block(&f.at(at - f.x * 0.9 - f.y * 0.9 - z * 0.7), vec3(1.8, 1.8, 3.0))
        };
        let tools: Vec<Body> = (0..n * n).map(|i| tool(i, &mut r)).collect();
        let base = block(&Frame::WORLD, vec3(4.0 * n as f64, 4.0 * n as f64, 5.0));
        let all = crate::boolean::subtract_all(&base, &tools).unwrap();
        assert_eq!(audit_body(&all), Ok(0));
        for left_out in 0..12 {
            let mut some = tools.clone();
            let tool = some.remove(left_out);
            let bad = crate::boolean::subtract_all(&base, &some).unwrap();
            let got = audit_boolean(&bad, &tool, &bad, |x, y| x && !y, 200, left_out as u64);
            assert!(matches!(got, Err(AuditFailure::Wrong { .. })), "pocket {left_out}: {got:?}");
        }
    }

    #[test]
    fn parts_that_run_into_each_other_by_very_little_are_found() {
        let cube = block(&Frame::WORLD, vec3(10.0, 10.0, 10.0));
        for other in [
            block(&Frame::WORLD.at(Vec3::splat(9.99)), vec3(10.0, 10.0, 10.0)),
            sphere(&Frame::WORLD.at(vec3(10.0, 5.0, 5.0)), 0.01),
        ] {
            let mut b = cube.clone();
            b.append(&other);
            assert!(audit_body(&b).is_err());
        }
    }

    #[test]
    fn inside_out_faces_and_shells_are_found() {
        // All normals pointing in.
        let good = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        let flipped = |b: &Body| {
            let mut out = Body::new();
            let v: Vec<_> = b.vertices().map(|v| out.add_vertex(v.1.p)).collect();
            for (_, e) in b.edges() {
                let ends = e.v.map(|x| if x.is_none() { x } else { v[x.0 as usize] });
                out.add_edge(e.geom.clone(), ends);
            }
            for (_, f) in b.faces() {
                let loops = f
                    .loops
                    .iter()
                    .map(|l| l.iter().rev().map(|x| fin(x.edge, !x.fwd)).collect::<Vec<_>>());
                out.add_face(Face::new(f.surface.clone(), !f.sense, loops));
            }
            out
        };
        let bad = audit_body(&flipped(&good));
        assert!(matches!(bad, Err(AuditFailure::Winding { .. } | AuditFailure::Sides(..))), "{bad:?}");
        // A void inside a block is fine, a lump inside a block is not.
        for (inner, ok) in
            [(flipped(&sphere(&Frame::WORLD, 1.0)), true), (sphere(&Frame::WORLD, 1.0), false)]
        {
            let mut b = block_between(Vec3::splat(-3.0), Vec3::splat(3.0));
            b.append(&inner);
            assert_eq!(audit_body(&b).is_ok(), ok);
        }
        // One face with the wrong sense.
        let mut b = good.clone();
        let (id, f) = b.faces().next().unwrap();
        let wrong = Face::with_loops(f.surface.clone(), !f.sense, f.loops.iter().cloned());
        b.remove_face(id);
        let new = b.add_face(wrong);
        assert_eq!(audit_body(&b), Err(AuditFailure::InsideOutFace(new, -1.0)));
    }

    #[test]
    fn faces_that_lie_on_each_other_are_found() {
        let cube = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
        let rod = cylinder(&Frame::WORLD, 1.0, 2.0);
        for (a, b) in [
            (&cube, block(&Frame::WORLD.at(vec3(2.0, 0.0, 0.0)), vec3(2.0, 2.0, 2.0))),
            (&cube, cube.clone()),
            (&rod, cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, 2.0)), 1.0, 1.0)),
        ] {
            let mut both = a.clone();
            both.append(&b);
            assert!(audit_body(&both).is_err());
        }
    }

    #[test]
    fn torus_pieces_seen_from_inside_and_outside() {
        // A bent tube, once with a short and once with a long bend.
        let f = Frame::from_z(vec3(0.5, 0.0, 0.0), vec3(0.2, 0.1, 1.0));
        for turn in [0.4, 5.0] {
            let mut b = Body::new();
            let end = |u: f64| {
                let (s, c) = sin_cos(u);
                let e = f.x * c + f.y * s;
                Frame { o: f.o + e * 5.0, x: e, y: f.z, z: e.cross(f.z) }
            };
            let (g, h) = (end(0.0), end(turn));
            let e = [g, h].map(|g| {
                let c = EdgeGeom::new(Curve::circle(g, 1.0), 0.0, TAU);
                b.add_edge(Arc::new(c), [VertId::NONE; 2])
            });
            let t = Surface::Torus { f, major: 5.0, minor: 1.0 };
            b.add_face(Face::new(t, true, [vec![fin(e[0], false)], vec![fin(e[1], true)]]));
            b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(e[0], true)]]));
            b.add_face(Face::new(Surface::Plane(h.flipped()), true, [vec![fin(e[1], false)]]));
            audit_body(&b).unwrap();
            let mid = end(0.5 * turn).o;
            assert!((winding(&b, mid) - 1.0).abs() < 1e-10);
            let gap = end(0.5 * (turn + TAU)).o;
            assert!(winding(&b, gap).abs() < 1e-10);
        }
    }

    /// The common part of two crossed cylinders of radius 5 (along z) and 3
    /// (along x), whose edges are exact intersection curves.
    #[test]
    fn crossed_cylinders_with_section_edges() {
        let outer = Surface::Cylinder { f: Frame::WORLD, r: 5.0 };
        let inner = Surface::Cylinder { f: Frame::from_z(Vec3::ZERO, Vec3::X), r: 3.0 };
        let region = Aabb { min: Vec3::splat(-20.0), max: Vec3::splat(20.0) };
        let crate::intersect::SurfacePair::Meets { curves, .. } =
            crate::intersect::intersect_surfaces(&outer, &inner, &region, 1e-7)
        else {
            panic!()
        };
        assert_eq!(curves.len(), 2);
        let mut body = Body::new();
        let mut wall = Vec::new();
        for c in &curves {
            let g = EdgeGeom::new(c.curve.clone(), c.t0, c.t1);
            assert!(matches!(g.curve, Curve::Section(_)));
            // The cap lies to the left of its boundary.
            let (p, d) = g.curve.d1(g.t0);
            let middle = vec3(5.0 * p.x.signum(), 0.0, 0.0);
            let fwd = outer.normal(p).cross(d).dot(middle - p) > 0.0;
            let e = body.add_edge(Arc::new(g), [VertId::NONE; 2]);
            body.add_face(Face::new(outer.clone(), true, [vec![fin(e, fwd)]]));
            wall.push(vec![fin(e, !fwd)]);
        }
        body.add_face(Face::new(inner.clone(), true, wall));
        crate::topo::check(&body, 1e-9).unwrap();
        audit_body(&body).unwrap();
        // The integral of 4 sqrt(25 - y^2) sqrt(9 - y^2), with y = 3 sin a.
        let n = 64;
        let want = (0..n)
            .map(|i| {
                let (s, c) = sin_cos(PI * i as f64 / n as f64);
                36.0 * c * c * (25.0 - 9.0 * s * s).sqrt() * PI / n as f64
            })
            .sum::<f64>();
        let m = crate::mass::mass(&body);
        assert!((m.volume - want).abs() < 1e-12 * want, "{} {want}", m.volume);
        assert!(m.centroid.norm() < 1e-13);
        // All three ways of telling inside from outside agree.
        let mut r = Rng::new(11);
        let whole = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -9.0)), 5.0, 18.0);
        let f = Frame::from_z(vec3(-9.0, 0.0, 0.0), Vec3::X);
        audit_boolean(&whole, &cylinder(&f, 3.0, 18.0), &body, |x, y| x && y, 100, 2).unwrap();
        for _ in 0..500 {
            let p = random_in(&body.bbox(), &mut r);
            let want = outer.dist(p) < 0.0 && inner.dist(p) < 0.0;
            assert_eq!(crate::query::contains(&body, p, 1e-9) == crate::query::Side::In, want);
        }
    }

    #[test]
    fn the_generator_matches_the_published_sequence() {
        let mut r = Rng::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }
}
