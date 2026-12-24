//! Volume, area, centroid and inertia.
//!
//! Everything is a sum over faces, and every face is a sum over its edges.
//!
//! With `w` the vector from a fixed reference point to a point of the boundary
//! and `n` the outward normal, the solid is a pile of thin cones that share
//! their tip at the reference point. That turns the volume into
//! `1/3 ∫ w.n dA`, the first moments into `1/4 ∫ w (w.n) dA` and the second
//! moments into `1/5 ∫ w w^T (w.n) dA`.
//!
//! Over a face, the inner integral along `v` has a closed form on every
//! analytic surface. Green's theorem then leaves integrals along the edges. On
//! planes these have closed forms for lines and conics, and on surfaces of
//! revolution for circles about the axis. All other edges use Gauss-Legendre
//! quadrature, split until the estimated error is at rounding level.
//!
//! Faces that wrap around their surface need no seam, because the integrands
//! are periodic. On a surface that closes, as spheres and tori do, the edges
//! give the integrals only up to whole copies of the surface, whatever the
//! formula. The size of the area tells how many are missing. Only next to none
//! or all of the surface a point has to be located, see [`copies`].
//!
//! What was worked out is kept with the face, with each chunk of the table of
//! faces and with the body. Versions of a body share faces and chunks, so after
//! an edit only the faces that are new have to be integrated. The sums run over
//! the chunks in the order of their handles, whatever was kept before. So the
//! result depends on the body alone, down to the last bit.

use crate::geom::nurbs::NurbsSurface;
use crate::geom::{Curve, Free, Surface};
use crate::math::{
    Aabb, Frame, Point, Vec2, Vec3, angle_diff, atan2, cosh, sin_cos, sinh, vec::vec2, vec::vec3,
};
use crate::par;
use crate::topo::chart::work_surface;
use crate::topo::{Body, EdgeGeom, Face, FaceId};
use smallvec::SmallVec;
use std::f64::consts::{PI, TAU};
use std::sync::{Mutex, OnceLock, PoisonError};

/// Mass properties of a body with density 1.
///
/// Of a body that is not [closed](Body::is_closed) only the area is known. The
/// other numbers are not a number, and the error has no limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    pub volume: f64,
    pub area: f64,
    pub centroid: Point,
    /// Inertia tensor about the centroid, along the world axes.
    pub inertia: [[f64; 3]; 3],
    /// Estimated absolute error of the volume. It says nothing about the centroid and
    /// the inertia.
    pub error: f64,
    /// Estimated absolute error of the area. On a free-form face the area has no
    /// closed form and is worked out to about ten digits.
    pub area_error: f64,
}

/// What one face adds to the mass properties of its body. Parts with the same
/// reference point can be added up in any order with [`Mass::from_parts`]. A
/// part stays valid for as long as the face is unchanged and
/// [`reference_point`] of the body stays the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MassPart {
    /// Reference point.
    pub about: Point,
    pub area: f64,
    /// Volume of the cone from the reference point to the face. Negative when
    /// the face looks towards the reference point.
    pub volume: f64,
    /// First moments of that cone about the reference point.
    pub first: Vec3,
    /// Second moments of that cone: xx, xy, xz, yy, yz, zz.
    pub second: [f64; 6],
    /// Estimated absolute error of `volume`.
    pub error: f64,
    /// Estimated absolute error of `area`.
    pub area_error: f64,
}

impl std::ops::AddAssign for MassPart {
    fn add_assign(&mut self, p: MassPart) {
        debug_assert!(self.about == p.about, "parts measure from different points");
        self.area += p.area;
        self.volume += p.volume;
        self.first += p.first;
        for i in 0..6 {
            self.second[i] += p.second[i];
        }
        self.error += p.error;
        self.area_error += p.area_error;
    }
}

/// Mass properties of a body.
pub fn mass(b: &Body) -> Mass {
    *par::fill(&b.faces.notes.mass, || {
        let key = Key::new(b);
        let chunks: Vec<_> = b.faces.chunks().map(|c| c.1).collect();
        let mut sums: Vec<_> = chunks.iter().map(|c| c.notes.mass.get(&key)).collect();
        let sum = |i: &usize| {
            let mut sum = MassPart { about: key.about, ..MassPart::default() };
            chunks[*i].iter().for_each(|(_, f)| sum += kept_part(b, f, &key));
            chunks[*i].notes.mass.set(&key, sum);
            sum
        };
        let missing: Vec<usize> = (0..sums.len()).filter(|&i| sums[i].is_none()).collect();
        let found = sum_all(&missing, sum);
        missing.iter().zip(found).for_each(|(&i, s)| sums[i] = Some(s));
        let m = Mass::from_parts(sums.into_iter().flatten());
        if b.is_closed() {
            return m;
        }
        const NONE: f64 = f64::NAN;
        Mass {
            volume: NONE,
            centroid: Vec3::splat(NONE),
            inertia: [[NONE; 3]; 3],
            error: f64::INFINITY,
            ..m
        }
    })
}

fn sum_all(missing: &[usize], sum: impl Fn(&usize) -> MassPart + Sync) -> Vec<MassPart> {
    #[cfg(feature = "parallel")]
    if missing.len() > 64 {
        // Less takes less time than it takes to wake the threads.
        use rayon::prelude::*;
        return missing.par_iter().map(&sum).collect();
    }
    missing.iter().map(sum).collect()
}

/// What the parts depend on besides the face.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    about: Point,
    /// At least the size of the body. A power of two, so that most edits leave
    /// it as it is.
    size: f64,
}

/// The part of a face, or the sum for a chunk of faces, for the reference point
/// it was last needed for. A face can belong to several bodies, and these can
/// have different ones.
#[derive(Debug, Default)]
pub(crate) struct Kept(Mutex<Option<Box<(f64, MassPart)>>>);

impl Kept {
    fn get(&self, key: &Key) -> Option<MassPart> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (size, part) = kept.as_deref()?;
        (*size == key.size && part.about == key.about).then_some(*part)
    }
    fn set(&self, key: &Key, part: MassPart) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new((key.size, part)));
    }
}

/// The part of a face, from memory if that is quicker than working it out.
fn kept_part(b: &Body, f: &Face, key: &Key) -> MassPart {
    let conic = |fin: crate::topo::Fin| {
        matches!(b.edge(fin.edge).geom.curve, Curve::Line { .. } | Curve::Circle { .. })
    };
    match &f.surface {
        Surface::Cylinder { f: fr, r } => {
            if let Some(p) = bore(b, f, fr, *r, key.about, key.size) {
                return p;
            }
        }
        Surface::Plane(_) if f.fins().nth(8).is_none() && f.fins().all(conic) => {
            return part(b, f, key);
        }
        _ => {}
    }
    f.mass.get(key).unwrap_or_else(|| {
        let p = part(b, f, key);
        f.mass.set(key, p);
        p
    })
}

/// Volume of a body.
pub fn volume(b: &Body) -> f64 {
    mass(b).volume
}

/// What a face adds to [`mass`], measured from [`reference_point`].
pub fn face_mass(b: &Body, f: FaceId) -> MassPart {
    kept_part(b, b.face(f), &Key::new(b))
}

/// The point that [`face_mass`] measures from. It lies near the middle of the
/// body on a coarse grid, so most edits leave it where it is.
pub fn reference_point(b: &Body) -> Point {
    Key::new(b).about
}

impl Key {
    fn new(b: &Body) -> Key {
        let bb = b.bbox();
        let size = bb.diagonal();
        if !(size > 0.0 && size.is_finite()) {
            return Key { about: Point::ZERO, size: 1.0 };
        }
        let size = libm::ldexp(1.0, libm::ilogb(size) + 1);
        let grid = 0.125 * size;
        let c = bb.center();
        let snap = |x: f64| (x / grid).round() * grid;
        Key { about: vec3(snap(c.x), snap(c.y), snap(c.z)), size }
    }
}

impl Mass {
    /// Adds up parts that share a reference point.
    pub fn from_parts(parts: impl IntoIterator<Item = MassPart>) -> Mass {
        let mut parts = parts.into_iter();
        let mut s = parts.next().unwrap_or_default();
        parts.for_each(|p| s += p);
        let v = s.volume;
        let d = if v != 0.0 { s.first / v } else { Vec3::ZERO };
        let [xx, xy, xz, yy, yz, zz] = s.second;
        let (xx, xy, xz) = (xx - v * d.x * d.x, xy - v * d.x * d.y, xz - v * d.x * d.z);
        let (yy, yz, zz) = (yy - v * d.y * d.y, yz - v * d.y * d.z, zz - v * d.z * d.z);
        Mass {
            volume: v,
            area: s.area,
            centroid: s.about + d,
            inertia: [[yy + zz, -xy, -xz], [-xy, xx + zz, -yz], [-xz, -yz, xx + yy]],
            error: s.error,
            area_error: s.area_error,
        }
    }
}

/// Running integrals of a face: area, then `w.n` times 1, x, y, z, xx, xy, xz,
/// yy, yz, zz, and last one number whose meaning depends on the surface.
type Sum = [f64; 12];

fn part(b: &Body, f: &Face, key: &Key) -> MassPart {
    let Key { about, size } = *key;
    let mut err = [0.0; 12];
    let far = far_face(b, f, about, size, &mut err);
    let (frame, sum) = match &f.surface {
        _ if far.is_some() => far.unwrap(),
        Surface::Plane(fr) => (*fr, plane_face(b, f, fr, about, size, &mut err)),
        Surface::Cylinder { .. } | Surface::Cone { .. } => {
            (*f.surface.frame(), ruled_face(b, f, about, size, &mut err))
        }
        Surface::Sphere { .. } => {
            let s = work_surface(&f.surface, f.fins().map(|x| &*b.edge(x.edge).geom));
            (*s.frame(), sphere_face(b, f, &s, about, size, &mut err))
        }
        Surface::Torus { .. } => (*f.surface.frame(), torus_face(b, f, about, size, &mut err)),
        Surface::Nurbs(s) => (Frame::WORLD, free_face(b, f, s, about, size, &mut err)),
    };
    let s = &sum;
    let count = f.loops.iter().map(|l| l.len()).sum::<usize>() as f64;
    // Largest distance from the reference point to a tangent plane.
    let lever = match &f.surface {
        Surface::Plane(fr) => (fr.o - about).dot(fr.z).abs(),
        _ => size,
    };
    let world = |x: f64, y: f64, z: f64| frame.dir_to_world(vec3(x, y, z));
    // Rows of M R^T, then R times that.
    let (r0, r1, r2) = (world(s[5], s[6], s[7]), world(s[6], s[8], s[9]), world(s[7], s[9], s[10]));
    let cols =
        |i: usize, j: usize| 0.2 * (frame.x[i] * r0[j] + frame.y[i] * r1[j] + frame.z[i] * r2[j]);
    MassPart {
        about,
        area: if f.sense { s[0] } else { -s[0] },
        volume: s[1] / 3.0,
        first: world(s[2], s[3], s[4]) * 0.25,
        second: [cols(0, 0), cols(0, 1), cols(0, 2), cols(1, 1), cols(1, 2), cols(2, 2)],
        // Quadrature, and rounding in the sum over the edges.
        error: err[1] / 3.0 + f64::EPSILON * (2.0 + count.sqrt()) * (s[0] * lever).abs(),
        area_error: err[0] + f64::EPSILON * (2.0 + count.sqrt()) * size * size,
    }
}

// ------------------------------------------------- faces with a far away axis

/// A round surface counts as gently curved when its radius is this many times
/// the size in the [`Key`], which is up to twice the size of the body.
const FAR: f64 = 4.0;

/// An edge of a gently curved face. The closed forms measure from the axis, so
/// rounding would grow with the cube of the radius. Here the inner integral is
/// done by quadrature along the surface, over points seen from the reference
/// point, and starts near the face.
struct Far<'a> {
    c: &'a Curve,
    f: &'a Frame,
    about: Point,
    /// Origin of the frame, seen from the reference point.
    o: Vec3,
    profile: Bend,
    start: f64,
}

/// What the profile of a surface of revolution does.
enum Bend {
    /// It is a line in this direction (outwards, along the axis).
    Line(f64, f64),
    /// It is a circle around `(major, 0)`.
    Circle { major: f64, r: f64 },
    /// It is a circle too small to count as gently curved. Then the inner
    /// integral runs around the axis.
    Tube { major: f64, r: f64 },
}

impl Far<'_> {
    /// The parameter in which the inner integral runs.
    fn place(&self, p: Point) -> f64 {
        let q = self.f.dir_to_local(p - self.about) - self.o;
        let rho = (q.x * q.x + q.y * q.y).sqrt();
        match self.profile {
            Bend::Line(sin, cos) => rho * sin + q.z * cos,
            Bend::Circle { major, .. } => atan2(q.z, rho - major),
            Bend::Tube { .. } => atan2(q.y, q.x),
        }
    }
}

impl Integrand<12> for Far<'_> {
    fn at(&mut self, t: f64) -> Sum {
        const X: [f64; 3] = [0.238_619_186_083_196_9, 0.661_209_386_466_264_5, 0.932_469_514_203_152];
        const W: [f64; 3] = [0.467_913_934_572_691, 0.360_761_573_048_138_6, 0.171_324_492_379_170_3];
        let (p, d) = self.c.d1(t);
        let (x, d) = (self.f.dir_to_local(p - self.about), self.f.dir_to_local(d));
        let q = x - self.o;
        let rho = (q.x * q.x + q.y * q.y).sqrt();
        let e = vec3(q.x / rho, q.y / rho, 0.0);
        let side = vec3(-e.y, e.x, 0.0);
        let away = angle_diff_or_not(self.start, self.place(p), &self.profile);
        // The edge moves by `step` across the inner integral, which runs over a
        // `length`.
        let (step, length, tube) = match self.profile {
            Bend::Line(..) => (side.dot(d) / rho, away, (0.0, 0.0)),
            Bend::Circle { major, r } => {
                (side.dot(d) / rho, away * r, ((rho - major) / r, q.z / r))
            }
            Bend::Tube { major, r } => {
                let (c, s) = ((rho - major) / r, q.z / r);
                ((e.dot(d) * s - d.z * c) / r, away * rho, (c, s))
            }
        };
        let mut out = [0.0; 12];
        for i in 0..6 {
            let (k, w) = if i < 3 { (X[i], W[i]) } else { (-X[i - 3], W[i - 3]) };
            let k = 0.5 * (1.0 + k);
            // How far this place is from the edge, and the normal there.
            let (moved, n, spread) = match self.profile {
                Bend::Line(sin, cos) => {
                    let l = k * length;
                    ((e * sin + Vec3::Z * cos) * l, e * cos - Vec3::Z * sin, rho + l * sin)
                }
                Bend::Circle { r, .. } => {
                    let (s, c) = sin_cos(0.5 * k * away);
                    let (n0, t0) = (e * tube.0 + Vec3::Z * tube.1, Vec3::Z * tube.0 - e * tube.1);
                    let l = (t0 * c - n0 * s) * (2.0 * s);
                    (l * r, n0 + l, rho + l.dot(e) * r)
                }
                Bend::Tube { r, .. } => {
                    let (s, c) = sin_cos(0.5 * k * away);
                    let l = (side * c - e * s) * (2.0 * s);
                    (l * rho, (e + l) * tube.0 + Vec3::Z * tube.1, r)
                }
            };
            let y = x + moved;
            let g = 0.5 * w * length * step * spread;
            let h = g * y.dot(n);
            out[0] += g;
            let m = [1.0, y.x, y.y, y.z, y.x * y.x, y.x * y.y, y.x * y.z, y.y * y.y, y.y * y.z, y.z * y.z];
            for j in 0..10 {
                out[j + 1] += h * m[j];
            }
        }
        out
    }
}

/// Way from `a` to `b`, the short way round if these are angles.
fn angle_diff_or_not(a: f64, b: f64, p: &Bend) -> f64 {
    if let Bend::Line(..) = p { a - b } else { angle_diff(a, b) }
}

/// The integrals over a face that is gently curved, and the frame they refer
/// to. `None` for all other faces.
fn far_face(b: &Body, f: &Face, about: Point, size: f64, err: &mut Sum) -> Option<(Frame, Sum)> {
    let far = FAR * size;
    let mut fr = *f.surface.frame();
    let profile = match &f.surface {
        Surface::Plane(_) => return None,
        Surface::Cylinder { r, .. } if *r > far => Bend::Line(0.0, 1.0),
        Surface::Cone { sin, cos, .. } if (about - fr.o).reject(fr.z).norm() > far => {
            Bend::Line(*sin, *cos)
        }
        Surface::Sphere { r, .. } if *r > far => {
            // Any axis will do. This one keeps the poles away from the face.
            let out = about - fr.o;
            fr = Frame::from_zx(fr.o, out.any_perp(), out);
            Bend::Circle { major: 0.0, r: *r }
        }
        Surface::Torus { major, minor, .. } if *minor > far => {
            Bend::Circle { major: *major, r: *minor }
        }
        Surface::Torus { major, minor, .. } if *major > far => {
            Bend::Tube { major: *major, r: *minor }
        }
        _ => return None,
    };
    let first = b.edge(f.fins().next()?.edge).geom.clone();
    let mut a = Far {
        c: &first.curve,
        f: &fr,
        about,
        o: fr.dir_to_local(fr.o - about),
        profile,
        start: 0.0,
    };
    a.start = a.place(first.start());
    let mut out = [0.0; 12];
    for fin in f.fins() {
        let g = &*b.edge(fin.edge).geom;
        a.c = &g.curve;
        integrate_edge(&mut a, g, fin.fwd, &[], &scales(size, 0.0), (TARGET, size), &mut out, err);
    }
    Some((fr, out))
}

// ---------------------------------------------------------------- quadrature

/// Something to integrate along a curve.
pub(crate) trait Integrand<const N: usize> {
    fn at(&mut self, t: f64) -> [f64; N];
    /// Called with the start of a piece before it is sampled. Returns a state
    /// that `rewind` can bring back when the piece has to be split.
    fn mark(&mut self) -> [f64; 2] {
        [0.0; 2]
    }
    fn rewind(&mut self, _: [f64; 2]) {}
    /// Called at the end of a piece. False asks for a split.
    fn done(&mut self, _: f64) -> bool {
        true
    }
}

/// Gauss-Legendre rule, with the weights that project samples onto the six
/// highest Legendre polynomials the samples can tell apart. So it needs six points.
pub(crate) struct Rule {
    x: Vec<f64>,
    w: Vec<f64>,
    tail: Vec<[f64; 6]>,
}

impl Rule {
    fn new(n: usize) -> Rule {
        // P_n and P_(n-1) at x.
        let legendre = |n: usize, x: f64| {
            let (mut a, mut b) = (1.0, 0.0);
            for k in 0..n {
                let k = k as f64;
                (a, b) = (((2.0 * k + 1.0) * x * a - k * b) / (k + 1.0), a);
            }
            (a, b)
        };
        let mut r = Rule { x: Vec::new(), w: Vec::new(), tail: Vec::new() };
        for i in 0..n {
            let mut x = -sin_cos(PI * (0.5 + (i as f64 + 0.75) / (n as f64 + 0.5))).0;
            let mut d = 1.0;
            for _ in 0..8 {
                let (p, q) = legendre(n, x);
                d = n as f64 * (x * p - q) / (x * x - 1.0);
                x -= p / d;
            }
            let w = 2.0 / ((1.0 - x * x) * d * d);
            r.x.push(x);
            r.w.push(w);
            r.tail.push(std::array::from_fn(|k| {
                let k = n - 1 - k;
                w * legendre(k, x).0 * (k as f64 + 0.5)
            }));
        }
        r
    }

    /// The error for a function with these last coefficients, in units of half the
    /// length of the piece.
    ///
    /// The coefficients of a smooth function fall geometrically, and the first one
    /// that the rule gets wrong is the one of twice the degree. Two coefficients are
    /// looked at together, since odd or even ones may vanish, and the slower one of two
    /// steps counts, since one can look steep by chance.
    fn error(&self, tail: impl Fn(usize) -> f64) -> f64 {
        let pair = |k: usize| tail(k).abs().max(tail(k + 1).abs());
        let (hi, mid, lo) = (pair(0), pair(2), pair(4));
        if hi == 0.0 {
            return 0.0;
        }
        let fall = (hi / mid).max(mid / lo).min(1.0);
        (0..self.x.len().div_ceil(2)).fold(hi, |e, _| e * fall)
    }

    /// Ten points, for long smooth pieces.
    pub(crate) fn long() -> &'static Rule {
        static R: OnceLock<Rule> = OnceLock::new();
        R.get_or_init(|| Rule::new(10))
    }

    /// A rule with `n` points.
    fn with(n: usize) -> &'static Rule {
        static R: [OnceLock<Rule>; 64] = [const { OnceLock::new() }; 64];
        R[n].get_or_init(|| Rule::new(n))
    }
}

/// The rule applied to one piece of a curve.
struct Piece<const N: usize> {
    a: f64,
    b: f64,
    sum: [f64; N],
    /// Estimated errors, the largest of them in the units of the target, and how small
    /// that is next to the integral.
    err: [f64; N],
    worst: f64,
    share: f64,
    split: bool,
    /// States of the integrand at both ends.
    marks: [[f64; 2]; 2],
}

/// Adds the integral of `f` from `a` to `b` to `out` and error estimates to
/// `err`. `tol` is in units where output `i` is multiplied by `scale[i]`; an
/// output with scale zero is not watched.
pub(crate) fn integrate<const N: usize>(
    f: &mut impl Integrand<N>,
    a: f64,
    b: f64,
    rule: &Rule,
    scale: &[f64; N],
    tol: f64,
    out: &mut [f64; N],
    err: &mut [f64; N],
) {
    let p = sample(f, a, b, rule, scale, tol);
    refine(f, &p, rule, scale, tol, (0, false), out, err);
}

fn sample<const N: usize>(
    f: &mut impl Integrand<N>,
    a: f64,
    b: f64,
    rule: &Rule,
    scale: &[f64; N],
    tol: f64,
) -> Piece<N> {
    let (m, h) = (0.5 * (a + b), 0.5 * (b - a));
    let start = f.mark();
    let mut sum = [0.0; N];
    let mut heft = [0.0; N];
    let mut tail = [[0.0; N]; 6];
    for i in 0..rule.x.len() {
        let v = f.at(m + h * rule.x[i]);
        let t = &rule.tail[i];
        for j in 0..N {
            sum[j] += rule.w[i] * v[j];
            heft[j] += rule.w[i] * v[j].abs();
            tail[0][j] += t[0] * v[j];
            tail[1][j] += t[1] * v[j];
            tail[2][j] += t[2] * v[j];
            tail[3][j] += t[3] * v[j];
            tail[4][j] += t[4] * v[j];
            tail[5][j] += t[5] * v[j];
        }
    }
    let mut split = !f.done(b);
    let mut err = [0.0; N];
    let (mut worst, mut share) = (0.0f64, if split { 1.0f64 } else { 0.0 });
    for j in 0..N {
        err[j] = rule.error(|k| tail[k][j]) * h.abs();
        let e = err[j] * scale[j];
        // Coefficients at rounding level say nothing about smoothness.
        let hi = tail[0][j].abs().max(tail[1][j].abs());
        if e > tol && hi > 1e-13 * heft[j] {
            split = true;
            share = share.max(hi / heft[j]);
        }
        worst = worst.max(e);
    }
    sum.iter_mut().for_each(|x| *x *= h);
    Piece { a, b, sum, err, worst, share, split, marks: [start, f.mark()] }
}

/// Splits a piece until its error is low enough. Leaves `f` at its end. `stuck`
/// says that the last split did not help much.
fn refine<const N: usize>(
    f: &mut impl Integrand<N>,
    p: &Piece<N>,
    rule: &Rule,
    scale: &[f64; N],
    tol: f64,
    (depth, stuck): (u32, bool),
    out: &mut [f64; N],
    err: &mut [f64; N],
) {
    let mut take = |p: &Piece<N>| {
        (0..N).for_each(|j| out[j] += p.sum[j]);
        (0..N).for_each(|j| err[j] += p.err[j]);
    };
    if !p.split || depth >= 40 {
        take(p);
        f.rewind(p.marks[1]);
        return;
    }
    let m = 0.5 * (p.a + p.b);
    f.rewind(p.marks[0]);
    let l = sample(f, p.a, m, rule, scale, tol);
    let r = sample(f, m, p.b, rule, scale, tol);
    // The error of a smooth function falls steeply once it is small, but it can
    // look too small by chance, so once is not enough to tell. Noise does not
    // fall, and more pieces would not help against it. The points of a curve in
    // which two surfaces nearly touch are that noisy.
    // It is all over the piece, though, while a place where the function is not
    // smooth is in one of the halves.
    let steady = p.share < 1e-4 && l.worst.min(r.worst) > 0.1 * p.worst;
    if steady && stuck || depth > 12 && l.worst + r.worst >= p.worst {
        take(&l);
        take(&r);
        return;
    }
    refine(f, &l, rule, scale, tol, (depth + 1, steady), out, err);
    refine(f, &r, rule, scale, tol, (depth + 1, steady), out, err);
}

/// Where to cut an edge so that its pieces are smooth and turn by little.
pub(crate) fn pieces(g: &EdgeGeom) -> SmallVec<[f64; 32]> {
    let mut cuts = SmallVec::new();
    match &g.curve {
        c @ (Curve::Section(_) | Curve::Nurbs(_)) => {
            // Smooth between nodes only.
            c.smooth_cuts(g.t0, g.t1, &mut cuts);
        }
        c => {
            cuts.push(g.t0);
            let n = match c {
                Curve::Line { .. } => 1,
                Curve::Circle { .. } | Curve::Ellipse { .. } => {
                    ((g.t1 - g.t0) / 1.6).ceil().max(1.0) as usize
                }
                _ => 2,
            };
            for k in 1..n {
                cuts.push(g.t0 + (g.t1 - g.t0) * k as f64 / n as f64);
            }
            cuts.push(g.t1);
        }
    }
    cuts
}

/// Integrates over a whole edge in the direction of the fin. `more` are the
/// parameters where the integrand has a narrow peak or a kink. `aim` is the target
/// for the error and the size that it is relative to. Where the points of an
/// edge are not known that well the target is as low as they allow. That size
/// is infinite for targets far above the rounding of the points.
pub(crate) fn integrate_edge<const N: usize>(
    f: &mut impl Integrand<N>,
    g: &EdgeGeom,
    fwd: bool,
    more: &[f64],
    scale: &[f64; N],
    (tol, size): (f64, f64),
    out: &mut [f64; N],
    err: &mut [f64; N],
) {
    let mut cuts = pieces(g);
    for &t in more.iter().filter(|&&t| t > g.t0 && t < g.t1) {
        let i = cuts.partition_point(|&c| c < t);
        cuts.insert(i, t);
    }
    if !fwd {
        cuts.reverse();
    }
    let noise = |t: f64| match &g.curve {
        Curve::Section(s) if size < f64::INFINITY => s.noise(t) / (size * size),
        _ => 0.0,
    };
    for w in cuts.windows(2) {
        let tol = tol.max(noise(0.5 * (w[0] + w[1])) * (w[1] - w[0]).abs());
        integrate(f, w[0], w[1], Rule::long(), scale, tol, out, err);
    }
}

/// The length of an edge.
pub fn edge_length(g: &EdgeGeom) -> f64 {
    match &g.curve {
        Curve::Line { .. } => return g.t1 - g.t0,
        Curve::Circle { r, .. } => return r * (g.t1 - g.t0),
        _ => {}
    }
    struct Speed<'a>(&'a Curve);
    impl Integrand<1> for Speed<'_> {
        fn at(&mut self, t: f64) -> [f64; 1] {
            [self.0.d1(t).1.norm()]
        }
    }
    let (mut out, mut err) = ([0.0], [0.0]);
    let scale = [1.0 / g.length_hint().max(crate::TOL)];
    let aim = (1e-13, f64::INFINITY);
    integrate_edge(&mut Speed(&g.curve), g, true, &[], &scale, aim, &mut out, &mut err);
    out[0]
}

/// Quadrature stops at this error, relative to the size of the body or, where
/// that is more, to the distance of a round surface's axis. The integrands are
/// rounded at that scale. For a gently curved face it is far larger than the
/// body, and a finer target would have the quadrature split rounding noise
/// without end.
const TARGET: f64 = 1e-16;

/// Makes all outputs comparable for a body of the given size.
fn scales(size: f64, last: f64) -> Sum {
    let k = 1.0 / size;
    let (k2, k3) = (k * k, k * k * k);
    let (k4, k5) = (k2 * k2, k2 * k3);
    [k2, k3, k4, k4, k4, k5, k5, k5, k5, k5, k5, last]
}

// -------------------------------------------------------------------- planes

/// Moments of a flat region: area, x, y, xx, xy, yy.
type Flat = [f64; 6];

/// Adds the triangle from the origin to `p` and `q`.
#[inline]
fn triangle(s: &mut Flat, p: Vec2, q: Vec2, sign: f64) {
    let k = p.cross(q) * sign;
    let (sx, sy) = (p.x + q.x, p.y + q.y);
    s[0] += k * 0.5;
    s[1] += k * sx / 6.0;
    s[2] += k * sy / 6.0;
    s[3] += k * (sx * sx + p.x * p.x + q.x * q.x) / 24.0;
    s[4] += k * (sx * sy + p.x * p.y + q.x * q.y) / 24.0;
    s[5] += k * (sy * sy + p.y * p.y + q.y * q.y) / 24.0;
}

/// Adds the region swept from `m` along a curve `m + x c(t) + y s(t)` with
/// `c s' - s c' = k'(t)`, given the integrals of `k'` times 1, c, s, cc, cs, ss.
#[inline]
fn sector(s: &mut Flat, m: Vec2, x: Vec2, y: Vec2, i: Flat, sign: f64) {
    let k = x.cross(y) * sign;
    let a = 0.5 * k * i[0];
    let f = (x * i[1] + y * i[2]) * (k / 3.0);
    let e = 0.25 * k;
    let xy = x.x * y.y + x.y * y.x;
    s[0] += a;
    s[1] += f.x + a * m.x;
    s[2] += f.y + a * m.y;
    s[3] += e * (x.x * x.x * i[3] + 2.0 * x.x * y.x * i[4] + y.x * y.x * i[5])
        + 2.0 * m.x * f.x
        + a * m.x * m.x;
    s[4] += e * (x.x * x.y * i[3] + xy * i[4] + y.x * y.y * i[5])
        + m.x * f.y
        + m.y * f.x
        + a * m.x * m.y;
    s[5] += e * (x.y * x.y * i[3] + 2.0 * x.y * y.y * i[4] + y.y * y.y * i[5])
        + 2.0 * m.y * f.y
        + a * m.y * m.y;
}

fn full_turn(g: &EdgeGeom) -> bool {
    (g.t1 - g.t0 - TAU).abs() < 1e-14
}

/// A section curve in a plane.
struct FlatCurve<'a> {
    c: &'a Curve,
    f: &'a Frame,
    o: Point,
}

impl Integrand<12> for FlatCurve<'_> {
    fn at(&mut self, t: f64) -> Sum {
        let (p, d) = self.c.d1(t);
        let w = p - self.o;
        let (x, y) = (w.dot(self.f.x), w.dot(self.f.y));
        let k = x * d.dot(self.f.y) - y * d.dot(self.f.x);
        let q = 0.25 * k;
        let mut s = [0.0; 12];
        s[0] = 0.5 * k;
        (s[1], s[2]) = (k * x / 3.0, k * y / 3.0);
        (s[3], s[4], s[5]) = (q * x * x, q * x * y, q * y * y);
        s
    }
}

fn plane_face(b: &Body, f: &Face, fr: &Frame, about: Point, size: f64, err: &mut Sum) -> Sum {
    let h = (fr.o - about).dot(fr.z);
    // Measured from a point of its own. Seen from afar, a tiny face is the difference
    // of large numbers.
    let near = f.fins().next().map_or(about, |x| b.edge(x.edge).geom.start());
    let flat = |v: Vec3| vec2(v.dot(fr.x), v.dot(fr.y));
    let mut s: Flat = [0.0; 6];
    for fin in f.fins() {
        let g = &*b.edge(fin.edge).geom;
        let sign = if fin.fwd { 1.0 } else { -1.0 };
        // Closes the sweep from the centre `m` to one from the origin.
        let fan = |s: &mut Flat, m: Vec2| {
            triangle(s, flat(g.start() - near), m, sign);
            triangle(s, m, flat(g.end() - near), sign);
        };
        let conic = |s: &mut Flat, f: &Frame, a: f64, b: f64| {
            let (m, x, y) = (flat(f.o - near), flat(f.x) * a, flat(f.y) * b);
            if full_turn(g) {
                let k = 0.25 * PI * x.cross(y) * sign;
                let ds = 4.0 * k;
                s[0] += ds;
                s[1] += ds * m.x;
                s[2] += ds * m.y;
                s[3] += ds * m.x * m.x + k * (x.x * x.x + y.x * y.x);
                s[4] += ds * m.x * m.y + k * (x.x * x.y + y.x * y.y);
                s[5] += ds * m.y * m.y + k * (x.y * x.y + y.y * y.y);
            } else {
                let ((s0, c0), (s1, c1)) = (sin_cos(g.t0), sin_cos(g.t1));
                let half = 0.5 * (g.t1 - g.t0);
                let sc = 0.5 * (s1 * c1 - s0 * c0);
                let i =
                    [2.0 * half, s1 - s0, c0 - c1, half + sc, 0.5 * (s1 * s1 - s0 * s0), half - sc];
                sector(s, m, x, y, i, sign);
                fan(s, m);
            }
        };
        // The closed forms subtract numbers that grow with the fourth power of the
        // half axes and of the distance to the centre. For a short piece of a large
        // conic nothing would be left, so that one is integrated in steps, as well
        // as its points are known.
        let reach = match &g.curve {
            Curve::Circle { f, r } => r.max(f.o.dist(near)),
            Curve::Ellipse { f, a, b } | Curve::Hyperbola { f, a, b } => {
                a.max(*b).max(f.o.dist(near))
            }
            Curve::Parabola { f, focal } => focal.max(f.o.dist(near)),
            _ => 0.0,
        };
        let far = reach > FAR * size && !full_turn(g);
        match &g.curve {
            Curve::Line { o, d } => {
                let (o, d) = (flat(*o - near), flat(*d));
                triangle(&mut s, o + d * g.t0, o + d * g.t1, sign);
            }
            c if far || matches!(c, Curve::Section(_) | Curve::Nurbs(_)) => {
                let mut out = [0.0; 12];
                let sc = scales(size, 0.0);
                let sc = [sc[0], sc[1], sc[1], sc[2], sc[2], sc[2], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                let mut fc = FlatCurve { c, f: fr, o: near };
                let aim = (TARGET.max(f64::EPSILON * reach / size), size);
                let mut miss = [0.0; 12];
                integrate_edge(&mut fc, g, fin.fwd, &[], &sc, aim, &mut out, &mut miss);
                err[0] += miss[0];
                err[1] += miss[0] * h.abs();
                for i in 0..6 {
                    s[i] += out[i];
                }
            }
            Curve::Circle { f, r } if full_turn(g) && f.z.dot(fr.z).abs() > 1.0 - 1e-15 => {
                let m = flat(f.o - near);
                let a = PI * r * r * sign * f.z.dot(fr.z);
                let q = 0.25 * r * r;
                s[0] += a;
                s[1] += a * m.x;
                s[2] += a * m.y;
                s[3] += a * (m.x * m.x + q);
                s[4] += a * m.x * m.y;
                s[5] += a * (m.y * m.y + q);
            }
            Curve::Circle { f, r } => conic(&mut s, f, *r, *r),
            Curve::Ellipse { f, a, b } => conic(&mut s, f, *a, *b),
            Curve::Hyperbola { f, a, b } => {
                let (m, x, y) = (flat(f.o - near), flat(f.x) * *a, flat(f.y) * *b);
                let (s0, c0, s1, c1) = (sinh(g.t0), cosh(g.t0), sinh(g.t1), cosh(g.t1));
                let half = 0.5 * (g.t1 - g.t0);
                let sc = 0.5 * (s1 * c1 - s0 * c0);
                let i =
                    [2.0 * half, s1 - s0, c1 - c0, half + sc, 0.5 * (s1 * s1 - s0 * s0), sc - half];
                sector(&mut s, m, x, y, i, sign);
                fan(&mut s, m);
            }
            Curve::Parabola { f, focal } => {
                // m + y t + x t^2, swept at the rate t^2 (y cross x).
                let (m, x, y) = (flat(f.o - near), flat(f.x) * (0.25 / focal), flat(f.y));
                let p = |n: i32| {
                    let pow = |t: f64| (0..n).fold(1.0, |a, _| a * t);
                    (pow(g.t1) - pow(g.t0)) / n as f64
                };
                sector(&mut s, m, y, x, [p(3), p(4), p(5), p(5), p(6), p(7)], sign);
                fan(&mut s, m);
            }
            Curve::Section(_) | Curve::Nurbs(_) => unreachable!(),
        }
    }
    let ([a, x, y, xx, xy, yy], to) = (s, flat(near - about));
    let (xx, xy) = (xx + (2.0 * x + a * to.x) * to.x, xy + x * to.y + (y + a * to.y) * to.x);
    let yy = yy + (2.0 * y + a * to.y) * to.y;
    let (x, y) = (x + a * to.x, y + a * to.y);
    [
        a,
        h * a,
        h * x,
        h * y,
        h * h * a,
        h * xx,
        h * xy,
        h * h * x,
        h * yy,
        h * h * y,
        h * h * h * a,
        0.0,
    ]
}

// ---------------------------------------------------- surfaces of revolution

/// Integrals or values of 1, c, s, cc, cs, ss, ccc, ccs, css, sss, where `c`
/// and `s` are the cosine and sine of the angle about the axis.
type Trig = [f64; 10];

/// Average over a full turn.
const MEAN: Trig = [1.0, 0.0, 0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0];

#[inline]
fn powers(c: f64, s: f64) -> Trig {
    let (cc, cs, ss) = (c * c, c * s, s * s);
    [1.0, c, s, cc, cs, ss, cc * c, cc * s, c * ss, ss * s]
}

/// Periodic antiderivative of `powers - MEAN`.
#[inline]
fn primitive(c: f64, s: f64) -> Trig {
    let (c3, s3) = (c * c * c / 3.0, s * s * s / 3.0);
    let cs = 0.5 * c * s;
    [0.0, s, -c, cs, 0.5 * s * s, -cs, s - s3, -c3, s3, c3 - c]
}

/// Integral over an arc between two directions, `sweep` radians long.
#[inline]
fn arc(from: (f64, f64), to: (f64, f64), sweep: f64) -> Trig {
    let (p, q) = (primitive(from.0, from.1), primitive(to.0, to.1));
    std::array::from_fn(|i| q[i] - p[i] + sweep * MEAN[i])
}

/// Integrals along `v`, as functions of `v`. With `rho` the distance from the
/// axis, `z` the height over the reference point, `nr` and `nz` the parts of
/// the normal and `J` the area element, `a[k]` integrates `nr m J` and `b[k]`
/// integrates `(nr rho + nz z) m J`, for `m` = 1, rho, z, rho², rho z, z².
#[derive(Clone, Copy, Default)]
struct Coef {
    area: f64,
    a: [f64; 6],
    b: [f64; 6],
}

/// Puts the `u` and `v` parts of the integrands together. `(cx, cy)` is the
/// position of the axis seen from the reference point.
#[inline]
fn combine(cx: f64, cy: f64, t: &Trig, k: &Coef) -> Sum {
    let Coef { area, a, b } = k;
    // The part of w.n that comes from the offset of the axis, times c and s.
    let l1 = cx * t[1] + cy * t[2];
    let (lc, ls) = (cx * t[3] + cy * t[4], cx * t[4] + cy * t[5]);
    let (lcc, lcs, lss) = (cx * t[6] + cy * t[7], cx * t[7] + cy * t[8], cx * t[8] + cy * t[9]);
    let v = a[0] * l1 + b[0] * t[0];
    let (x, y) = (a[1] * lc + b[1] * t[1], a[1] * ls + b[1] * t[2]);
    let z = a[2] * l1 + b[2] * t[0];
    [
        area * t[0],
        v,
        cx * v + x,
        cy * v + y,
        z,
        cx * (cx * v + 2.0 * x) + a[3] * lcc + b[3] * t[3],
        cx * cy * v + cx * y + cy * x + a[3] * lcs + b[3] * t[4],
        cx * z + a[4] * lc + b[4] * t[1],
        cy * (cy * v + 2.0 * y) + a[3] * lss + b[3] * t[5],
        cy * z + a[4] * ls + b[4] * t[2],
        a[5] * l1 + b[5] * t[0],
        0.0,
    ]
}

/// [`combine`] for the average over a full turn.
#[inline]
fn combine_turn(cx: f64, cy: f64, k: &Coef) -> Sum {
    let Coef { area, a, b } = k;
    let v = b[0] + a[1];
    let z = b[2] + 0.5 * a[4];
    let round = 0.5 * b[3];
    [
        *area,
        b[0],
        cx * (b[0] + 0.5 * a[1]),
        cy * (b[0] + 0.5 * a[1]),
        b[2],
        cx * cx * v + round,
        cx * cy * v,
        cx * z,
        cy * cy * v + round,
        cy * z,
        b[5],
        0.0,
    ]
}

/// The `v` part of a surface of revolution. `at` takes a point by its distance
/// from the axis and its height over the reference point.
trait Profile {
    fn at(&self, rho: f64, z: f64) -> Coef;
}

/// A cylinder or cone: the line `(k cos + t sin, -k sin + t cos)`.
struct Straight {
    k: f64,
    sin: f64,
    cos: f64,
    /// Coefficients of t, t²/2, t³/3, t⁴/4.
    poly: [[f64; 4]; 6],
    /// These four where the integral starts.
    from: [f64; 4],
}

impl Straight {
    /// `rho`, `z` is any point of the line.
    #[inline]
    fn new(rho: f64, z: f64, s: f64, c: f64) -> Straight {
        let k = c * rho - s * z;
        // The point closest to the origin, where t is zero.
        let (r, h) = (k * c, -k * s);
        let poly = [
            [r, s, 0.0, 0.0],
            [r * r, 2.0 * r * s, s * s, 0.0],
            [r * h, r * c + s * h, s * c, 0.0],
            [r * r * r, 3.0 * r * r * s, 3.0 * r * s * s, s * s * s],
            [r * r * h, r * r * c + 2.0 * r * s * h, 2.0 * r * s * c + s * s * h, s * s * c],
            [r * h * h, 2.0 * r * h * c + s * h * h, r * c * c + 2.0 * s * h * c, s * c * c],
        ];
        Straight { k, sin: s, cos: c, poly, from: [0.0; 4] }
    }

    /// t, t²/2, t³/3, t⁴/4 from the start to a point of the line.
    #[inline]
    fn powers(&self, rho: f64, z: f64) -> [f64; 4] {
        let t = (rho - self.k * self.cos) * self.sin + (z + self.k * self.sin) * self.cos;
        let (t2, from) = (t * t, &self.from);
        [t - from[0], t2 / 2.0 - from[1], t2 * t / 3.0 - from[2], t2 * t2 / 4.0 - from[3]]
    }

    #[inline]
    fn coef(&self, p: &[f64; 4]) -> Coef {
        let i: [f64; 6] = std::array::from_fn(|j| {
            let c = &self.poly[j];
            c[0] * p[0] + c[1] * p[1] + c[2] * p[2] + c[3] * p[3]
        });
        Coef { area: i[0], a: i.map(|x| x * self.cos), b: i.map(|x| x * self.k) }
    }
}

impl Profile for Straight {
    #[inline]
    fn at(&self, rho: f64, z: f64) -> Coef {
        self.coef(&self.powers(rho, z))
    }
}

/// A sphere, integrated from the south pole. `h` is the height of the centre.
struct Round {
    r: f64,
    h: f64,
}

impl Profile for Round {
    fn at(&self, rho: f64, z: f64) -> Coef {
        let (r, h) = (self.r, self.h);
        let z = z - h;
        let n = 1.0 / (rho * rho + z * z).sqrt();
        let (s, c) = (z * n, rho * n);
        let lat = atan2(s, c) + 0.5 * PI;
        let (ss, cc, sc) = (s * s, c * c, s * c);
        let quad = sc * (1.0 - 2.0 * ss) / 8.0;
        // Integrals of cos^i sin^j.
        let (k10, k11, k12, k13) =
            (1.0 + s, -0.5 * cc, (1.0 + ss * s) / 3.0, -0.25 * cc * (1.0 + ss));
        let (k20, k21, k22) = (0.5 * (lat + sc), -cc * c / 3.0, lat / 8.0 - quad);
        let (k30, k31, k40) =
            (s - ss * s / 3.0 + 2.0 / 3.0, -0.25 * cc * cc, 0.375 * lat + 0.5 * sc + quad);
        let r2 = r * r;
        let (r3, r4) = (r2 * r, r2 * r2);
        let (rh, sq) = (r * h, r2 + h * h);
        Coef {
            area: r2 * k10,
            a: [
                r2 * k20,
                r3 * k30,
                r2 * (h * k20 + r * k21),
                r4 * k40,
                r3 * (h * k30 + r * k31),
                r2 * (h * h * k20 + 2.0 * rh * k21 + r2 * k22),
            ],
            b: [
                r2 * (r * k10 + h * k11),
                r3 * (r * k20 + h * k21),
                r2 * (rh * k10 + sq * k11 + rh * k12),
                r4 * (r * k30 + h * k31),
                r3 * (rh * k20 + sq * k21 + rh * k22),
                r2 * (rh * h * k10
                    + h * (2.0 * r2 + h * h) * k11
                    + r * (r2 + 2.0 * h * h) * k12
                    + r2 * h * k13),
            ],
        }
    }
}

/// A torus. The integrands are trigonometric polynomials of degree 4 in the
/// tube angle; this holds their antiderivatives without the part that grows.
struct Ring {
    major: f64,
    h: f64,
    /// Average of the integrands.
    mean: Coef,
    sin: [[f64; 13]; 4],
    cos: [[f64; 13]; 4],
}

fn pack(k: &Coef) -> [f64; 13] {
    std::array::from_fn(|i| match i {
        0 => k.area,
        1..=6 => k.a[i - 1],
        _ => k.b[i - 7],
    })
}

fn unpack(v: &[f64; 13]) -> Coef {
    Coef { area: v[0], a: std::array::from_fn(|i| v[1 + i]), b: std::array::from_fn(|i| v[7 + i]) }
}

impl Ring {
    fn new(major: f64, r: f64, h: f64) -> Ring {
        // Ten equal steps give the exact coefficients up to degree 4.
        const N: usize = 10;
        let mut mean = [0.0; 13];
        let (mut sin, mut cos) = ([[0.0; 13]; 4], [[0.0; 13]; 4]);
        let turn: [(f64, f64); N] = std::array::from_fn(|i| sin_cos(TAU * i as f64 / N as f64));
        for i in 0..N {
            let (s, c) = turn[i];
            let (rho, z) = (major + r * c, h + r * s);
            let m = [1.0, rho, z, rho * rho, rho * z, z * z].map(|m| m * r * rho);
            let g = pack(&Coef {
                area: r * rho,
                a: m.map(|m| m * c),
                b: m.map(|m| m * (r + major * c + h * s)),
            });
            for j in 0..13 {
                mean[j] += g[j] / N as f64;
                for k in 1..=4 {
                    let (s, c) = turn[i * k % N];
                    let w = g[j] * 2.0 / (N * k) as f64;
                    sin[k - 1][j] += w * c;
                    cos[k - 1][j] -= w * s;
                }
            }
        }
        Ring { major, h, mean: unpack(&mean), sin, cos }
    }
}

impl Profile for Ring {
    fn at(&self, rho: f64, z: f64) -> Coef {
        let (x, y) = (rho - self.major, z - self.h);
        let n = 1.0 / (x * x + y * y).sqrt();
        let (c, s) = (x * n, y * n);
        let mut v = [0.0; 13];
        let (mut ck, mut sk) = (c, s);
        for k in 0..4 {
            for j in 0..13 {
                v[j] += self.sin[k][j] * sk + self.cos[k][j] * ck;
            }
            (ck, sk) = (ck * c - sk * s, sk * c + ck * s);
        }
        unpack(&v)
    }
}

/// An edge on a surface of revolution. For a torus the last output is the area
/// swept from the origin of the unrolled parameter plane.
struct Around<'a, P: Profile> {
    c: &'a Curve,
    f: &'a Frame,
    about: Point,
    /// Axis seen from the reference point.
    cx: f64,
    cy: f64,
    p: &'a P,
    torus: Option<Wrap<'a>>,
}

/// Position in the unrolled parameter plane of a torus.
struct Wrap<'a> {
    ring: &'a Ring,
    at: Vec2,
    torn: bool,
}

impl Wrap<'_> {
    fn step(&mut self, u: f64, v: f64) {
        let (du, dv) = (angle_diff(u, self.at.x), angle_diff(v, self.at.y));
        self.torn |= du.abs() > 1.5 || dv.abs() > 1.5;
        self.at += vec2(du, dv);
    }
}

impl<P: Profile> Around<'_, P> {
    fn local(&self, p: Point) -> Vec3 {
        let w = self.f.dir_to_local(p - self.about);
        vec3(w.x - self.cx, w.y - self.cy, w.z)
    }
    fn uv(&self, ring: &Ring, q: Vec3) -> (f64, f64) {
        let rho = (q.x * q.x + q.y * q.y).sqrt();
        (atan2(q.y, q.x), atan2(q.z - ring.h, rho - ring.major))
    }
}

impl<P: Profile> Integrand<12> for Around<'_, P> {
    fn at(&mut self, t: f64) -> Sum {
        let (p, d) = self.c.d1(t);
        let (q, d) = (self.local(p), self.f.dir_to_local(d));
        let rho2 = q.x * q.x + q.y * q.y;
        if rho2 == 0.0 {
            return [0.0; 12];
        }
        let du = (q.x * d.y - q.y * d.x) / rho2;
        let rho = rho2.sqrt();
        let (c, s) = (q.x / rho, q.y / rho);
        let mut out =
            combine(self.cx, self.cy, &powers(c, s), &self.p.at(rho, q.z)).map(|x| -x * du);
        if let Some(w) = &self.torus {
            let (x, y) = (rho - w.ring.major, q.z - w.ring.h);
            let dv = (x * d.z - y * (c * d.x + s * d.y)) / (x * x + y * y);
            let m = combine(self.cx, self.cy, &primitive(c, s), &w.ring.mean);
            for i in 0..11 {
                out[i] += m[i] * dv;
            }
            let (u, v) = self.uv(w.ring, q);
            let w = self.torus.as_mut().unwrap();
            w.step(u, v);
            out[11] = 0.5 * (w.at.x * dv - w.at.y * du);
        }
        out
    }
    fn mark(&mut self) -> [f64; 2] {
        self.torus.as_mut().map_or([0.0; 2], |w| {
            w.torn = false;
            [w.at.x, w.at.y]
        })
    }
    fn rewind(&mut self, m: [f64; 2]) {
        if let Some(w) = &mut self.torus {
            w.at = vec2(m[0], m[1]);
        }
    }
    fn done(&mut self, t: f64) -> bool {
        if self.torus.is_none() {
            return true;
        }
        let q = self.local(self.c.eval(t));
        let (u, v) = self.uv(self.torus.as_ref().unwrap().ring, q);
        let w = self.torus.as_mut().unwrap();
        w.step(u, v);
        !w.torn
    }
}

/// How a circle about the axis of `f` turns: +1 along the axis, -1 against it,
/// 0 when the circle is not square to the axis or not centred on it.
#[inline]
fn turns(c: &Curve, f: &Frame, size: f64) -> f64 {
    let Curve::Circle { f: g, .. } = c else { return 0.0 };
    // Nearly unit vectors, so this is the squared sine of the angle.
    let k = g.z.dot(f.z);
    let (tilt, d) = (g.z - f.z * k, g.o - f.o);
    let off = d - f.z * d.dot(f.z);
    if tilt.norm2() < 1e-28 && off.norm2() < 1e-28 * size * size { k.signum() } else { 0.0 }
}

/// Angle integrals over an edge that is a circle about the axis.
#[inline]
fn turn_arc<P: Profile>(a: &Around<P>, g: &EdgeGeom, fwd: bool, way: f64) -> Trig {
    let sweep = if fwd { way } else { -way } * (g.t1 - g.t0);
    if full_turn(g) {
        return MEAN.map(|m| m * sweep);
    }
    let (p, q) = if fwd { (g.t0, g.t1) } else { (g.t1, g.t0) };
    arc(direction(a, p), direction(a, q), sweep)
}

/// Cosine and sine of the angle about the axis.
fn direction<P: Profile>(a: &Around<P>, t: f64) -> (f64, f64) {
    let q = a.local(a.c.eval(t));
    let rho = (q.x * q.x + q.y * q.y).sqrt();
    (q.x / rho, q.y / rho)
}

#[inline]
fn add(s: &mut Sum, k: f64, v: &Sum) {
    for i in 0..11 {
        s[i] += k * v[i];
    }
}

/// Adds one edge of a cylinder, cone or sphere face to the sums.
fn along<P: Profile>(
    mut a: Around<P>,
    g: &EdgeGeom,
    fwd: bool,
    size: f64,
    s: &mut Sum,
    err: &mut Sum,
) {
    let way = turns(&g.curve, a.f, size);
    if way != 0.0 {
        let Curve::Circle { f: h, r } = &g.curve else { unreachable!() };
        let t = turn_arc(&a, g, fwd, way);
        let k = a.p.at(*r, (h.o - a.about).dot(a.f.z));
        add(s, -1.0, &combine(a.cx, a.cy, &t, &k));
    } else {
        integrate_edge(&mut a, g, fwd, &[], &scales(size, 0.0), (TARGET, size), s, err);
    }
}

/// A cylinder face between full circles about the axis, such as the wall of a
/// drilled hole. `None` for any other cylinder face.
///
/// This is what [`ruled_face`] comes to in that case, written with vectors so
/// that nothing has to be turned into another frame.
fn bore(b: &Body, f: &Face, fr: &Frame, r: f64, about: Point, size: f64) -> Option<MassPart> {
    let w = fr.o - about;
    let height = w.dot(fr.z);
    // Offset of the axis from the reference point.
    let c = w - fr.z * height;
    let (mut p1, mut p2, mut p3) = (0.0, 0.0, 0.0);
    for fin in f.fins() {
        let g = &*b.edge(fin.edge).geom;
        let Curve::Circle { f: h, .. } = &g.curve else { return None };
        let k = h.z.dot(fr.z);
        let d = h.o - fr.o;
        let z = d.dot(fr.z);
        let off = d - fr.z * z;
        if !full_turn(g) || (h.z - fr.z * k).norm2() > 1e-28 || off.norm2() > 1e-28 * size * size {
            return None;
        }
        let way = if (k > 0.0) == fin.fwd { -TAU } else { TAU };
        let t = z + height;
        p1 += way * t;
        p2 += way * t * t / 2.0;
        p3 += way * t * t * t / 3.0;
    }
    let r2 = r * r;
    let (v, z, zz, round) = (r2 * p1, 1.5 * r2 * p2, r2 * p3, 0.5 * r2 * r2 * p1);
    // Second moments: c p^T + z q^T + round times the identity.
    let (p, q) = (c * (2.0 * v) + fr.z * z, c * z + fr.z * (zz - round));
    let m = |i: usize, j: usize| 0.2 * (c[i] * p[j] + fr.z[i] * q[j]);
    let round = 0.2 * round;
    let area = r * p1;
    Some(MassPart {
        about,
        area: if f.sense { area } else { -area },
        volume: v / 3.0,
        first: (c * (1.5 * v) + fr.z * (r2 * p2)) * 0.25,
        second: [m(0, 0) + round, m(0, 1), m(0, 2), m(1, 1) + round, m(1, 2), m(2, 2) + round],
        error: 4.0 * f64::EPSILON * (area * size).abs(),
        area_error: 4.0 * f64::EPSILON * size * size,
    })
}

fn ruled_face(b: &Body, f: &Face, about: Point, size: f64, err: &mut Sum) -> Sum {
    let fr = f.surface.frame();
    let c = fr.dir_to_local(fr.o - about);
    let (r, sin, cos) = match &f.surface {
        Surface::Cylinder { r, .. } => (*r, 0.0, 1.0),
        Surface::Cone { r, sin, cos, .. } => (*r, *sin, *cos),
        _ => unreachable!(),
    };
    let mut p = Straight::new(r, c.z, sin, cos);
    // Where a face goes around the apex, or an edge runs into it, the integral along
    // v has to start there. Then nothing is left at the apex, where the angle about
    // the axis means nothing. No face gets to an apex that is farther away.
    let apex = c.z - r * cos / sin;
    if vec3(c.x, c.y, apex).norm() <= size {
        p.from = p.powers(0.0, apex);
    }
    let mut s = [0.0; 12];
    // Full circles about the axis differ in their powers of t only, so these
    // are added up first.
    let mut rings = [0.0; 4];
    for fin in f.fins() {
        let g = &*b.edge(fin.edge).geom;
        // The straight lines on these surfaces run along the axis.
        if let Curve::Line { .. } = g.curve {
            continue;
        }
        if let Curve::Circle { f: h, r } = &g.curve
            && full_turn(g)
        {
            let way = turns(&g.curve, fr, size) * if fin.fwd { TAU } else { -TAU };
            if way != 0.0 {
                let q = p.powers(*r, (h.o - about).dot(fr.z));
                for i in 0..4 {
                    rings[i] -= way * q[i];
                }
                continue;
            }
        }
        let a = Around { c: &g.curve, f: fr, about, cx: c.x, cy: c.y, p: &p, torus: None };
        let span = size.max((c.x * c.x + c.y * c.y).sqrt());
        along(a, g, fin.fwd, span, &mut s, err);
    }
    add(&mut s, 1.0, &combine_turn(c.x, c.y, &p.coef(&rings)));
    s
}

/// How many whole copies of its closed surface a face needs on top of `part`, which
/// is what the edges give for its share of the surface.
fn copies(b: &Body, f: &Face, part: f64) -> f64 {
    if f.loops.is_empty() {
        return 1.0;
    }
    if (part - part.round()).abs() > 1e-6 {
        return -part.floor();
    }
    // Next to nothing and next to everything are the same number. The place that is
    // farthest from the edges tells which one it is, since it is not in a sliver.
    let (u, v) = match &f.surface {
        Surface::Nurbs(s) => s.surface().domain(),
        Surface::Sphere { .. } => ((0.0, TAU), (-0.5 * PI, 0.5 * PI)),
        _ => ((0.0, TAU), (0.0, TAU)),
    };
    let at = |r: (f64, f64), k: usize| r.0 + (r.1 - r.0) * (k as f64 + 0.37) / 4.0;
    let places = (0..16).map(|k| f.surface.eval(vec2(at(u, k % 4), at(v, k / 4))));
    let room = |q: Point| {
        f.fins().map(|x| b.edge(x.edge).geom.nearest(q).1).fold(f64::INFINITY, f64::min)
    };
    let (_, q) = places.map(|q| (room(q), q)).max_by(|x, y| x.0.total_cmp(&y.0)).unwrap();
    if b.chart_of(f).contains(q) { 1.0 - part.round() } else { -part.round() }
}

fn sphere_face(b: &Body, f: &Face, s: &Surface, about: Point, size: f64, err: &mut Sum) -> Sum {
    let Surface::Sphere { f: fr, r } = s else { unreachable!() };
    let c = fr.dir_to_local(fr.o - about);
    let p = Round { r: *r, h: c.z };
    let mut out = [0.0; 12];
    for fin in f.fins() {
        let g = &*b.edge(fin.edge).geom;
        let a = Around { c: &g.curve, f: fr, about, cx: c.x, cy: c.y, p: &p, torus: None };
        along(a, g, fin.fwd, size.max(c.norm()), &mut out, err);
    }
    let sense = if f.sense { 1.0 } else { -1.0 };
    // The integral starts at the south pole, so a whole sphere is missing where the
    // face holds the north pole.
    let n = copies(b, f, out[0] * sense / (2.0 * TAU * r * r));
    if n != 0.0 {
        add(&mut out, TAU * sense * n, &combine_turn(c.x, c.y, &p.at(0.0, c.z + r)));
    }
    out
}

fn torus_face(b: &Body, f: &Face, about: Point, size: f64, err: &mut Sum) -> Sum {
    let Surface::Torus { f: fr, major, minor } = &f.surface else { unreachable!() };
    let c = fr.dir_to_local(fr.o - about);
    let ring = Ring::new(*major, *minor, c.z);
    let mut s = [0.0; 12];
    let scale = scales(size.max(major.abs() + minor), 1.0);
    // Area of the face in the parameter plane, up to whole tori. The loops are
    // strung together into one closed path through the unrolled plane, and the
    // links between them are taken off again.
    let mut flat = 0.0;
    let mut shift = vec2(0.0, 0.0);
    let mut last: Option<Vec2> = None;
    for l in &f.loops {
        let mut start = None;
        let mut at = vec2(0.0, 0.0);
        for fin in l.iter() {
            let g = &*b.edge(fin.edge).geom;
            let mut a =
                Around { c: &g.curve, f: fr, about, cx: c.x, cy: c.y, p: &ring, torus: None };
            if start.is_none() {
                let (u, v) = a.uv(&ring, a.local(if fin.fwd { g.start() } else { g.end() }));
                at = vec2(u, v);
                start = Some(at);
            }
            let way = turns(&g.curve, fr, size);
            if way != 0.0 {
                let Curve::Circle { f: h, r } = &g.curve else { unreachable!() };
                let t = turn_arc(&a, g, fin.fwd, way);
                add(&mut s, -1.0, &combine(c.x, c.y, &t, &ring.at(*r, (h.o - about).dot(fr.z))));
                s[11] -= 0.5 * at.y * t[0];
                at.x += t[0];
                continue;
            }
            a.torus = Some(Wrap { ring: &ring, at, torn: false });
            integrate_edge(&mut a, g, fin.fwd, &[], &scale, (TARGET, size), &mut s, err);
            at = a.torus.unwrap().at;
        }
        let start = start.unwrap_or(at);
        let turn = |x: f64| (x / TAU).round() * TAU;
        let round = vec2(turn(at.x - start.x), turn(at.y - start.y));
        if let Some(last) = last {
            flat += 0.5 * shift.cross(start - last);
        }
        flat += 0.5 * shift.cross(round);
        shift += round;
        last = Some(start);
    }
    let sense = if f.sense { 1.0 } else { -1.0 };
    let flat = (flat + s[11]) * sense;
    let flat = flat + copies(b, f, flat / (TAU * TAU)) * TAU * TAU;
    add(&mut s, flat * sense, &combine_turn(c.x, c.y, &ring.mean));
    s
}

// ------------------------------------------------------- free-form surfaces

/// An edge on a free-form surface. The inner integral runs along `v` and
/// starts at `from`.
struct OnFree<'a> {
    c: &'a Curve,
    s: &'a Free,
    m: Measure,
    from: f64,
    /// The last place, with `v` unrolled where it is closed.
    at: Vec2,
    torn: bool,
    /// The largest errors of the area and of the volume that the inner integral
    /// left, for each unit of the edge's parameter.
    miss: [f64; 2],
}

/// What the integrals over a free-form surface are measured from, the size of the
/// body, and the size of each output, turned over.
#[derive(Clone, Copy)]
struct Measure {
    about: Point,
    size: f64,
    scale: Sum,
}

/// The area of a free-form face is worked out to this part of its size. It has a
/// square root in it, so every further digit costs more points, and few ask for it.
const AREA: f64 = 1e-10;

/// Number of sample points in `v` that give the exact moments on one patch of a
/// polynomial surface. No smaller number does. The area and the moments of a rational
/// patch are never exact, so these are watched.
fn points_across(s: &NurbsSurface, degree: usize) -> usize {
    let n = (5 * degree).div_ceil(2).max(6);
    if s.is_rational() { n.max(12) } else { n }.min(63)
}

/// The integrals along `v` from `a` to `b` at a fixed `u`, and the errors of the area
/// and of the volume. `a` and `b` may be more than a period apart where `v` is closed.
fn column(s: &NurbsSurface, m: &Measure, u: f64, a: f64, b: f64) -> (Sum, [f64; 2]) {
    let (mut out, mut miss) = ([0.0; 12], [0.0; 2]);
    let (lo, hi, sign) = if a < b { (a, b, 1.0) } else { (b, a, -1.0) };
    let rule = Rule::with(points_across(s, s.degrees().1));
    let (breaks, n) = (s.breaks().1, rule.x.len());
    let period = if s.closed_v() { TAU } else { 0.0 };
    let mut turn = if period > 0.0 { ((lo - breaks[0]) / period).floor() * period } else { 0.0 };
    let mut spans: SmallVec<[(f64, f64); 8]> = SmallVec::new();
    loop {
        for w in breaks.windows(2) {
            let (x, y) = ((w[0] + turn).max(lo), (w[1] + turn).min(hi));
            if y > x {
                spans.push((x, y));
            }
        }
        turn += period;
        if period == 0.0 || breaks[0] + turn >= hi {
            break;
        }
    }
    let watched = if s.is_rational() { 11 } else { 1 };
    let mut vs: SmallVec<[f64; 64]> = SmallVec::new();
    let mut at: SmallVec<[(Point, Vec3, Vec3); 64]> = SmallVec::new();
    // The area of the whole column. All targets are relative to it.
    let mut full = 0.0;
    for level in 0..40 {
        vs.clear();
        for &(x, y) in &spans {
            vs.extend(rule.x.iter().map(|r| 0.5 * (x + y) + 0.5 * (y - x) * r));
        }
        at.resize(vs.len(), Default::default());
        s.d1_grid(&[u], &vs, &mut at);
        let mut halves: SmallVec<[(f64, f64); 8]> = SmallVec::new();
        for (&(x, y), at) in spans.iter().zip(at.chunks(n)) {
            let (mut sum, mut tail) = ([0.0; 11], [[0.0; 11]; 6]);
            for (i, (p, du, dv)) in at.iter().enumerate() {
                let (q, n) = (*p - m.about, du.cross(*dv));
                let h = q.dot(n);
                let g = [
                    n.norm(), h, h * q.x, h * q.y, h * q.z, h * q.x * q.x, h * q.x * q.y,
                    h * q.x * q.z, h * q.y * q.y, h * q.y * q.z, h * q.z * q.z,
                ];
                for j in 0..11 {
                    sum[j] += rule.w[i] * g[j];
                }
                for (tail, t) in tail.iter_mut().zip(&rule.tail[i]) {
                    for j in 0..watched {
                        tail[j] += t * g[j];
                    }
                }
            }
            let half = 0.5 * (y - x);
            if level == 0 {
                full += half * sum[0];
            }
            let error = |j: usize| half * rule.error(|k| tail[k][j]);
            // The scales are for integrals over the body, with its size squared as area.
            let rough = |j: usize| error(j) * m.scale[j] * m.size * m.size > 1e-15 * full;
            if level < 39 && (error(0) > AREA * full || (1..watched).any(rough)) {
                halves.extend([(x, 0.5 * (x + y)), (0.5 * (x + y), y)]);
                continue;
            }
            for j in 0..11 {
                out[j] += sign * half * sum[j];
            }
            miss[0] += error(0);
            miss[1] += error(1);
        }
        if halves.is_empty() {
            break;
        }
        spans = halves;
    }
    (out, miss)
}

/// The integrals over `v` at a fixed `u`, to be integrated over `u`.
struct Sheet<'a> {
    s: &'a NurbsSurface,
    m: &'a Measure,
    v: (f64, f64),
    miss: [f64; 2],
}

impl Integrand<12> for Sheet<'_> {
    fn at(&mut self, u: f64) -> Sum {
        let (out, miss) = column(self.s, self.m, u, self.v.0, self.v.1);
        self.miss = [0, 1].map(|j| self.miss[j].max(miss[j]));
        out
    }
}

/// The integrals over `u` from `a` to `b`, which may run over the seam, and over
/// the range `v`.
fn sheet(s: &NurbsSurface, m: &Measure, a: f64, b: f64, v: (f64, f64), err: &mut Sum) -> Sum {
    let mut out = [0.0; 12];
    let (lo, hi, sign) = if a < b { (a, b, 1.0) } else { (b, a, -1.0) };
    let rule = Rule::with(points_across(s, s.degrees().0));
    let mut f = Sheet { s, m, v, miss: [0.0; 2] };
    for turn in if s.closed_u() { -1..2 } else { 0..1 } {
        let turn = turn as f64 * TAU;
        for w in s.breaks().0.windows(2) {
            let (x, y) = ((w[0] + turn).max(lo), (w[1] + turn).min(hi));
            if y > x {
                integrate(&mut f, x, y, rule, &m.scale, TARGET, &mut out, err);
            }
        }
    }
    (0..2).for_each(|j| err[j] += f.miss[j] * (hi - lo));
    out.map(|x| x * sign)
}

impl OnFree<'_> {
    /// The point, the direction, and the place on the surface.
    fn place(&mut self, t: f64) -> (Point, Vec3, Vec2) {
        let known = match self.c {
            Curve::Section(c) => c.on_free(self.s, t),
            _ => None,
        };
        let (p, d, uv) = known.unwrap_or_else(|| {
            let hint = match self.c {
                Curve::Section(c) => c.foot_near(self.s, t),
                _ => None,
            };
            let (p, d) = self.c.d1(t);
            (p, d, self.s.foot_of(p, Some(hint.unwrap_or(self.at))))
        });
        let v = if self.s.surface().closed_v() {
            let step = angle_diff(uv.y, self.at.y);
            self.torn |= step.abs() > 1.5;
            self.at.y + step
        } else {
            uv.y
        };
        self.at = vec2(uv.x, v);
        (p, d, self.at)
    }

    /// Where the edge goes from one patch of the surface to the next. The integrands
    /// have a kink there, and no number of points gets over that.
    fn kinks(&mut self, g: &EdgeGeom) -> SmallVec<[f64; 8]> {
        let (mut out, start) = (SmallVec::new(), self.at);
        let s = self.s.surface();
        let axis = |k: usize, p: Vec2| if k == 0 { p.x } else { p.y };
        let axes = [(s.breaks().0, s.closed_u()), (s.breaks().1, s.closed_v())];
        if axes.iter().all(|x| x.0.len() < 3 && !x.1) {
            return out;
        }
        let cuts = pieces(g);
        let mut from = self.place(cuts[0]).2;
        for w in cuts.windows(2) {
            let to = self.place(w[1]).2;
            for (k, &(breaks, closed)) in axes.iter().enumerate() {
                let way = |x: f64, y: f64| if closed { angle_diff(x, y) } else { x - y };
                let pad = 1e-6 * (breaks[breaks.len() - 1] - breaks[0]);
                for &x in breaks {
                    let (a, b) = (way(axis(k, from), x), way(axis(k, to), x));
                    // On a closed surface the far side of the surface is no crossing.
                    if a.abs().min(b.abs()) < pad || a * b > 0.0 || closed && (a - b).abs() > PI {
                        continue;
                    }
                    let off = |t: f64| way(axis(k, self.place(t).2), x);
                    out.push(crossing(off, (w[0], a), (w[1], b)));
                }
            }
            from = to;
        }
        (self.at, self.torn) = (start, false);
        out
    }
}

/// Where `f` is zero between two places at which it has different signs.
fn crossing(mut f: impl FnMut(f64) -> f64, mut a: (f64, f64), mut b: (f64, f64)) -> f64 {
    let pad = 1e-13 * (b.0 - a.0).abs();
    for _ in 0..60 {
        let t = (a.0 * b.1 - b.0 * a.1) / (b.1 - a.1);
        let x = f(t);
        if x == 0.0 || (b.0 - a.0).abs() < pad || t == a.0 || t == b.0 {
            return t;
        }
        // The line through both ends would keep one of them for ever. Half of its
        // value brings the next place to the other side.
        if (x > 0.0) == (b.1 > 0.0) {
            (a.1, b) = (0.5 * a.1, (t, x));
        } else {
            (a, b.1) = ((t, x), 0.5 * b.1);
        }
    }
    0.5 * (a.0 + b.0)
}

impl Integrand<12> for OnFree<'_> {
    fn at(&mut self, t: f64) -> Sum {
        let (p, d, at) = self.place(t);
        let s = self.s.surface();
        let (_, du, dv) = s.d1(at.x, at.y);
        let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
        let det = e * g - f * f;
        if det <= 1e-14 * e * g {
            return [0.0; 12];
        }
        let speed = (d.dot(du) * g - d.dot(dv) * f) / det;
        // The place is known up to rounding. Next to a pole that turns the
        // directions of the parameters, so there the speed of a curve that
        // runs into the pole is all noise.
        let turn = 4e-16 * (1.0 + p.abs().max_elem()) / e.sqrt();
        if speed.abs() * e.sqrt() <= (1e-15 + 8.0 * turn) * d.norm() {
            return [0.0; 12];
        }
        let (out, miss) = column(s, &self.m, at.x, self.from, at.y);
        self.miss = [0, 1].map(|j| self.miss[j].max(miss[j] * speed.abs()));
        out.map(|x| -x * speed)
    }
    fn mark(&mut self) -> [f64; 2] {
        self.torn = false;
        [self.at.x, self.at.y]
    }
    fn rewind(&mut self, m: [f64; 2]) {
        self.at = vec2(m[0], m[1]);
    }
    fn done(&mut self, t: f64) -> bool {
        self.place(t);
        !self.torn
    }
}

fn free_face(b: &Body, f: &Face, s: &Free, about: Point, size: f64, err: &mut Sum) -> Sum {
    let surface = s.surface();
    let ((u0, u1), (v0, v1)) = surface.domain();
    let (closed, twice) = (surface.closed_u(), surface.closed_u() && surface.closed_v());
    // Nothing is left over at the pole where the integral starts.
    let (low, top) = s.ends();
    let from = low.or(top).unwrap_or(0.5 * (v0 + v1));
    let mut out = [0.0; 12];
    let mut scale = scales(size, 0.0);
    // The area has a target of its own, next to the size of the face.
    let edges = f.fins().fold(Aabb::EMPTY, |x, fin| x.union(b.edge(fin.edge).geom.bbox));
    let wide = if f.loops.is_empty() { size } else { edges.diagonal() };
    scale[0] = TARGET / AREA / (wide * wide);
    let m = Measure { about, size, scale };
    // On a surface that closes both ways the loops are strung together into one
    // closed path through the unrolled plane, as on a torus.
    let (mut turns, mut last) = (0.0, None::<f64>);
    for l in &f.loops {
        let mut at: Option<Vec2> = None;
        let mut start = vec2(0.0, 0.0);
        for fin in l.iter() {
            let g = &*b.edge(fin.edge).geom;
            let p = if fin.fwd { g.start() } else { g.end() };
            let here = at.unwrap_or_else(|| {
                start = s.foot_of(p, None);
                start
            });
            let mut a = OnFree { c: &g.curve, s, m, from, at: here, torn: false, miss: [0.0; 2] };
            let kinks = a.kinks(g);
            integrate_edge(&mut a, g, fin.fwd, &kinks, &scale, (TARGET, size), &mut out, err);
            (0..2).for_each(|j| err[j] += a.miss[j] * (g.t1 - g.t0));
            at = Some(a.at);
        }
        if twice && let Some(at) = at {
            if let Some(u) = last {
                add(&mut out, -turns, &sheet(surface, &m, u, start.x, (v0, v1), err));
            }
            turns += ((at.y - start.y) / TAU).round();
            last = Some(start.x);
        }
    }
    let sense = if f.sense { 1.0 } else { -1.0 };
    let mut round = closed && low.is_some() && top.is_some();
    if let Some(top) = top.filter(|_| low.is_some()) {
        // Where the boundary turns in the pole, that turn belongs to it too.
        for (a, way) in b.chart_of(f).turns_at(top) {
            add(&mut out, -1.0, &sheet(surface, &m, a, a + way, (from, top), err));
            round = false;
        }
    }
    let area = out[0] * sense;
    // Without the top pole the area comes out positive, with it negative.
    if twice || round && area < 1e-6 * size * size {
        let whole = sheet(surface, &m, u0, u1, (v0, v1), err);
        add(&mut out, sense * copies(b, f, area / whole[0]), &whole);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Transform;
    use crate::primitives::*;
    use crate::topo::{EdgeId, Fin, VertId};
    use std::sync::Arc;

    fn near(got: f64, want: f64, tol: f64, what: &str) {
        assert!(
            (got - want).abs() <= tol,
            "{what}: got {got}, want {want}, off by {:e}",
            got - want
        );
    }

    fn tilted() -> Frame {
        Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0))
    }

    /// Volume, area, centroid height and moments of inertia (about the
    /// centroid, square to the axis and along it) against closed forms.
    fn check_turned(b: &Body, f: &Frame, v: f64, a: f64, z: f64, across: f64, along: f64) {
        let m = mass(b);
        near(m.volume, v, 1e-12 * v, "volume");
        near(m.area, a, 1e-12 * a, "area");
        near(m.centroid.dist(f.o + f.z * z), 0.0, 1e-12 * v.cbrt().max(1.0), "centroid");
        let i = |d: Vec3| {
            (0..3).map(|r| (0..3).map(|c| d[r] * m.inertia[r][c] * d[c]).sum::<f64>()).sum::<f64>()
        };
        near(i(f.x), across, 1e-11 * across, "inertia about x");
        near(i(f.y), across, 1e-11 * across, "inertia about y");
        near(i(f.z), along, 1e-11 * along, "inertia about z");
        assert!((m.volume - v).abs() <= m.error * 4.0, "error estimate {:e} is too small", m.error);
    }

    #[test]
    fn primitives_match_their_closed_forms() {
        for f in [Frame::WORLD, tilted()] {
            let (r, h): (f64, f64) = (2.0, 5.0);
            let v = PI * r * r * h;
            check_turned(
                &cylinder(&f, r, h),
                &f,
                v,
                TAU * r * (r + h),
                h / 2.0,
                v * (3.0 * r * r + h * h) / 12.0,
                v * r * r / 2.0,
            );
            let v = 4.0 / 3.0 * PI * r * r * r;
            let i = 0.4 * v * r * r;
            check_turned(&sphere(&f, r), &f, v, 4.0 * PI * r * r, 0.0, i, i);
            let (big, r): (f64, f64) = (4.0, 1.5);
            let v = 2.0 * PI * PI * big * r * r;
            check_turned(
                &torus(&f, big, r),
                &f,
                v,
                4.0 * PI * PI * big * r,
                0.0,
                v * (4.0 * big * big + 5.0 * r * r) / 8.0,
                v * (4.0 * big * big + 3.0 * r * r) / 4.0,
            );
            for (r0, r1) in [(3.0, 0.0), (0.0, 3.0), (3.0, 1.0), (1.0, 3.0), (3.0, 2.9999)] {
                let (r0, r1, h): (f64, f64, f64) = (r0, r1, 4.0);
                // Moments of r(z)^2 and r(z)^4 along the axis.
                let q = |k: i32, p: i32| {
                    let n = Rule::long();
                    (0..10).fold(0.0, |s, i| {
                        let z = 0.5 * h * (1.0 + n.x[i]);
                        s + 0.5 * h * n.w[i] * (r0 + (r1 - r0) * z / h).powi(p) * z.powi(k)
                    })
                };
                let v = PI * q(0, 2);
                let z = PI * q(1, 2) / v;
                let slant = (h * h + (r1 - r0) * (r1 - r0)).sqrt();
                check_turned(
                    &cone(&f, r0, r1, h),
                    &f,
                    v,
                    PI * (r0 * r0 + r1 * r1 + (r0 + r1) * slant),
                    z,
                    PI * (q(0, 4) / 4.0 + q(2, 2)) - v * z * z,
                    PI * q(0, 4) / 2.0,
                );
            }
        }
    }

    #[test]
    fn a_block_and_its_moved_scaled_and_mirrored_copies() {
        let s = vec3(1.0, 2.0, 3.0);
        let b = block(&Frame::WORLD, s);
        let m = mass(&b);
        assert_eq!(m.volume, 6.0);
        assert_eq!(m.area, 22.0);
        near(m.centroid.dist(s * 0.5), 0.0, 1e-15, "centroid");
        near(m.inertia[0][0], 6.0 * 13.0 / 12.0, 1e-14, "ixx");
        near(m.inertia[2][2], 6.0 * 5.0 / 12.0, 1e-14, "izz");
        near(m.inertia[0][1], 0.0, 1e-14, "ixy");
        let t = Transform::mirror(vec3(1.0, 0.0, 0.0), vec3(1.0, 2.0, 0.3))
            .after(&Transform::rotate(Vec3::ZERO, vec3(1.0, 1.0, 0.0), 1.1))
            .after(&Transform::scale(vec3(100.0, 0.0, 0.0), 2.5));
        let n = mass(&b.transformed(&t));
        near(n.volume, 6.0 * 2.5f64.powi(3), 1e-11, "moved volume");
        near(n.centroid.dist(t.point(s * 0.5)), 0.0, 1e-12, "moved centroid");
        let trace = |m: &Mass| m.inertia[0][0] + m.inertia[1][1] + m.inertia[2][2];
        near(trace(&n), trace(&m) * 2.5f64.powi(5), 1e-9, "moved inertia");
    }

    fn fin(edge: EdgeId, fwd: bool) -> Fin {
        Fin { edge, fwd }
    }

    fn ring(b: &mut Body, c: Curve) -> EdgeId {
        b.add_edge(Arc::new(EdgeGeom::new(c, 0.0, TAU)), [VertId::NONE; 2])
    }

    /// A body of two spheres, as one lens with a sharp rim.
    fn lens(axis: Vec3) -> Body {
        // Unit spheres centred at 0 and at 1 along the axis.
        let f = Frame { x: Vec3::X, ..Frame::WORLD };
        let mut b = Body::new();
        let g = Frame::from_z(axis * 0.5, axis);
        let e = ring(&mut b, Curve::circle(g, 0.75f64.sqrt()));
        b.add_face(Face::new(Surface::Sphere { f, r: 1.0 }, true, [vec![fin(e, true)]]));
        b.add_face(Face::new(
            Surface::Sphere { f: f.at(axis), r: 1.0 },
            true,
            [vec![fin(e, false)]],
        ));
        b
    }

    #[test]
    fn sphere_caps_at_any_angle_to_the_poles() {
        let v = PI * 5.0 / 12.0;
        for a in [Vec3::Z, Vec3::X, -Vec3::Z, vec3(0.3, 0.2, 0.9), vec3(0.6, -0.5, -0.4)] {
            let a = a.unit();
            let m = mass(&lens(a));
            near(m.volume, v, 1e-14, "lens volume");
            near(m.area, TAU, 1e-14, "lens area");
            near(m.centroid.dist(a * 0.5), 0.0, 1e-14, "lens centroid");
            // The union: a sphere pair without the lens.
            let mut u = Body::new();
            let e = ring(&mut u, Curve::circle(Frame::from_z(a * 0.5, a), 0.75f64.sqrt()));
            let s = |o| Surface::Sphere { f: Frame::WORLD.at(o), r: 1.0 };
            u.add_face(Face::new(s(Vec3::ZERO), true, [vec![fin(e, false)]]));
            u.add_face(Face::new(s(a), true, [vec![fin(e, true)]]));
            let m = mass(&u);
            near(m.volume, 8.0 / 3.0 * PI - v, 1e-13, "union volume");
            near(m.area, 6.0 * PI, 1e-13, "union area");
        }
    }

    /// An octant of a ball: arcs that run through both kinds of pole.
    #[test]
    fn a_sphere_face_with_corners_on_the_poles() {
        for f in [Frame::WORLD, tilted()] {
            let mut b = Body::new();
            let o = b.add_vertex(f.o);
            let ax = [f.x, f.y, f.z];
            let v = ax.map(|a| b.add_vertex(f.o + a * 2.0));
            let l = v.map(|v| b.add_line(o, v));
            let arcs: Vec<EdgeId> = (0..3)
                .map(|i| {
                    let (x, y) = (ax[i], ax[(i + 1) % 3]);
                    let c = Curve::circle(Frame { o: f.o, x, y, z: x.cross(y) }, 2.0);
                    b.add_edge(Arc::new(EdgeGeom::new(c, 0.0, PI / 2.0)), [v[i], v[(i + 1) % 3]])
                })
                .collect();
            let ball = Surface::Sphere { f, r: 2.0 };
            b.add_face(Face::new(ball, true, [arcs.iter().map(|&a| fin(a, true)).collect()]));
            for i in 0..3 {
                let (x, y) = (ax[i], ax[(i + 1) % 3]);
                let s = Surface::Plane(Frame { o: f.o, x: y, y: x, z: y.cross(x) });
                let j = (i + 1) % 3;
                b.add_face(Face::new(
                    s,
                    true,
                    [vec![fin(l[j], true), fin(arcs[i], false), fin(l[i], false)]],
                ));
            }
            crate::topo::check(&b, 1e-9).unwrap();
            let m = mass(&b);
            near(m.volume, 4.0 / 3.0 * PI, 1e-13, "octant volume");
            near(m.area, TAU + 3.0 * PI, 1e-13, "octant area");
            let c = f.dir_to_local(m.centroid - f.o);
            near((c - Vec3::splat(0.75)).norm(), 0.0, 1e-13, "octant centroid");
        }
    }

    /// A tube bent through `turn` radians with flat ends.
    fn elbow(f: &Frame, big: f64, r: f64, turn: f64) -> Body {
        let mut b = Body::new();
        let section = |u: f64| {
            let (s, c) = sin_cos(u);
            let e = f.x * c + f.y * s;
            Frame { o: f.o + e * big, x: e, y: f.z, z: e.cross(f.z) }
        };
        let (g, h) = (section(0.0), section(turn));
        let (e0, e1) = (ring(&mut b, Curve::circle(g, r)), ring(&mut b, Curve::circle(h, r)));
        let t = Surface::Torus { f: *f, major: big, minor: r };
        b.add_face(Face::new(t, true, [vec![fin(e0, false)], vec![fin(e1, true)]]));
        b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(e0, true)]]));
        b.add_face(Face::new(Surface::Plane(h.flipped()), true, [vec![fin(e1, false)]]));
        b
    }

    #[test]
    fn torus_faces_that_wrap_either_way() {
        for f in [Frame::WORLD, tilted()] {
            for turn in [0.3, 2.0, PI, 5.9] {
                let b = elbow(&f, 5.0, 1.0, turn);
                crate::topo::check(&b, 1e-9).unwrap();
                let m = mass(&b);
                near(m.volume, turn * 5.0 * PI, 1e-12 * 5.0, "elbow volume");
                near(m.area, turn * 5.0 * TAU + TAU, 1e-12 * 30.0, "elbow area");
            }
            // The upper half of a ring, cut at half height: wraps along u.
            let mut b = Body::new();
            let (big, r) = (5.0, 1.0);
            let (o, i) =
                (ring(&mut b, Curve::circle(f, big + r)), ring(&mut b, Curve::circle(f, big - r)));
            let t = Surface::Torus { f, major: big, minor: r };
            b.add_face(Face::new(t, true, [vec![fin(o, true)], vec![fin(i, false)]]));
            b.add_face(Face::new(
                Surface::Plane(f.flipped()),
                true,
                [vec![fin(o, false)], vec![fin(i, true)]],
            ));
            let m = mass(&b);
            near(m.volume, PI * PI * big * r * r, 1e-12 * 50.0, "half ring volume");
            near(m.area, TAU * PI * big * r + PI * 4.0 * big * r, 1e-11, "half ring area");
            let z = f.dir_to_local(m.centroid - f.o);
            near((z - Vec3::Z * (4.0 * r / (3.0 * PI))).norm(), 0.0, 1e-13, "half ring centroid");
        }
    }

    /// A ball resting in a dent: a torus face that is almost everything.
    #[test]
    fn a_torus_with_one_small_hole() {
        let f = tilted();
        let t = Surface::Torus { f, major: 5.0, minor: 1.0 };
        let ball =
            Surface::Sphere { f: Frame::from_z(f.to_world(vec3(5.9, 0.3, 0.4)), Vec3::Z), r: 0.4 };
        let region = crate::math::Aabb { min: Vec3::splat(-20.0), max: Vec3::splat(20.0) };
        let crate::intersect::SurfacePair::Meets { curves, .. } =
            crate::intersect::intersect_surfaces(&t, &ball, &region, 1e-7)
        else {
            panic!()
        };
        assert_eq!(curves.len(), 1);
        let c = &curves[0];
        let build = |fwd: bool, sense: bool| {
            let mut b = Body::new();
            let e =
                b.add_edge(Arc::new(EdgeGeom::new(c.curve.clone(), c.t0, c.t1)), [VertId::NONE; 2]);
            b.add_face(Face::new(t.clone(), true, [vec![fin(e, fwd)]]));
            b.add_face(Face::new(ball.clone(), sense, [vec![fin(e, !fwd)]]));
            mass(&b)
        };
        // Union and intersection of the two come from both ways round.
        let whole = 2.0 * PI * PI * 5.0 + 4.0 / 3.0 * PI * 0.064;
        let area = 4.0 * PI * PI * 5.0 + 4.0 * PI * 0.16;
        let (x, y) = (build(true, true), build(false, true));
        let (union, common) = if x.volume > y.volume { (x, y) } else { (y, x) };
        assert!(common.volume > 0.0 && common.volume < 0.27);
        near(union.volume + common.volume, whole, 1e-12 * whole, "volumes");
        near(union.area + common.area, area, 1e-12 * area, "areas");
        // Subtraction turns the ball inside out and keeps the torus face.
        let cut = if x.volume > y.volume { build(true, false) } else { build(false, false) };
        near(cut.volume, 2.0 * PI * PI * 5.0 - common.volume, 1e-12 * whole, "cut volume");
    }

    /// Two crossed cylinders of the same radius: elliptic edges on cylinders.
    #[test]
    fn a_cylinder_cut_by_a_slanted_plane() {
        for f in [Frame::WORLD, tilted()] {
            let (r, h): (f64, f64) = (1.5, 4.0);
            let mut b = Body::new();
            let lo = ring(&mut b, Curve::circle(f, r));
            // Plane z = h + x / 2.
            let n = (f.z - f.x * 0.5).unit();
            let (x, y) = ((f.x + f.z * 0.5).unit(), f.y);
            let o = f.o + f.z * h;
            let top = Frame { o, x, y, z: n };
            let hi = ring(&mut b, Curve::Ellipse { f: top, a: r * 1.25f64.sqrt(), b: r });
            let s = Surface::Cylinder { f, r };
            b.add_face(Face::new(s, true, [vec![fin(lo, true)], vec![fin(hi, false)]]));
            b.add_face(Face::new(Surface::Plane(f.flipped()), true, [vec![fin(lo, false)]]));
            b.add_face(Face::new(Surface::Plane(top), true, [vec![fin(hi, true)]]));
            crate::topo::check(&b, 1e-9).unwrap();
            let m = mass(&b);
            near(m.volume, PI * r * r * h, 1e-12 * 30.0, "slanted volume");
            near(m.area, PI * r * r * (1.0 + 1.25f64.sqrt()) + TAU * r * h, 1e-12 * 60.0, "area");
            let c = f.dir_to_local(m.centroid - f.o);
            near(c.x, r * r / 8.0 / h, 1e-13, "slanted centroid x");
            near(c.z, h / 2.0 + r * r / 32.0 / h, 1e-13, "slanted centroid z");
        }
    }

    /// Half a cone, cut along its axis: the boundary runs through the apex.
    #[test]
    fn a_cone_face_with_a_corner_at_the_apex() {
        for f in [Frame::WORLD, tilted()] {
            let mut b = Body::new();
            let (r, h): (f64, f64) = (2.0, 3.0);
            let tip = f.o + f.z * h;
            let (p, q) = (f.o + f.x * r, f.o - f.x * r);
            let (a, vp, vq) = (b.add_vertex(tip), b.add_vertex(p), b.add_vertex(q));
            let (lp, lq, pq) = (b.add_line(a, vp), b.add_line(a, vq), b.add_line(vq, vp));
            let arc = b.add_edge(Arc::new(EdgeGeom::new(Curve::circle(f, r), 0.0, PI)), [vp, vq]);
            let s = Surface::cone(f, r, -crate::math::atan2(r, h));
            b.add_face(Face::new(s, true, [vec![fin(lp, true), fin(arc, true), fin(lq, false)]]));
            b.add_face(Face::new(
                Surface::Plane(f.flipped()),
                true,
                [vec![fin(arc, false), fin(pq, false)]],
            ));
            let cut = Frame { o: f.o, x: f.x, y: f.z, z: -f.y };
            b.add_face(Face::new(
                Surface::Plane(cut),
                true,
                [vec![fin(pq, true), fin(lp, false), fin(lq, true)]],
            ));
            crate::topo::check(&b, 1e-9).unwrap();
            let m = mass(&b);
            near(m.volume, PI * r * r * h / 6.0, 1e-13, "half cone volume");
            near(m.area, PI * r * r / 2.0 + PI * r * 13f64.sqrt() / 2.0 + r * h, 1e-13, "area");
            let c = f.dir_to_local(m.centroid - f.o);
            near((c - vec3(0.0, r / PI, h / 4.0)).norm(), 0.0, 1e-13, "half cone centroid");
        }
    }

    /// Flat faces bounded by a parabola and by a hyperbola.
    #[test]
    fn flat_faces_with_open_conics() {
        let build = |c: Curve, t: f64, end: f64| {
            let mut b = Body::new();
            let g = EdgeGeom::new(c, -t, t);
            let (p, q) = (b.add_vertex(g.start()), b.add_vertex(g.end()));
            assert!((g.start().x - end).abs() < 1e-14);
            let e = b.add_edge(Arc::new(g), [p, q]);
            let l = b.add_line(q, p);
            let f = Frame::WORLD.at(vec3(0.0, 0.0, 2.0));
            // Runs from low y to high y along the curve, which lies at small x.
            let id =
                b.add_face(Face::new(Surface::Plane(f), false, [vec![fin(e, true), fin(l, true)]]));
            // Moves the reference point out of the plane of the face.
            b.append(&sphere(&Frame::WORLD.at(vec3(0.0, 0.0, -4.0)), 1.0));
            face_mass(&b, id)
        };
        let f = Frame::WORLD.at(vec3(0.0, 0.0, 2.0));
        let p = build(Curve::Parabola { f, focal: 1.0 }, 2.0, 1.0);
        near(p.area, 8.0 / 3.0, 1e-14, "parabola area");
        let p = build(Curve::Hyperbola { f, a: 1.0, b: 2.0 }, 1.0, cosh(1.0));
        near(p.area, 2.0 * (sinh(1.0) * cosh(1.0) - 1.0), 1e-14, "hyperbola area");
        // First moment in x: 2 b ∫ x sqrt(x^2 - 1) dx = 2 b / 3 sinh^3.
        let x = p.first.x * 4.0 / (3.0 * p.volume) + p.about.x;
        near(x * p.area, 4.0 / 3.0 * sinh(1.0).powi(3), 1e-14, "hyperbola moment");
    }

    #[test]
    fn parts_add_up_and_survive_an_edit() {
        let mut b = block(&Frame::WORLD, vec3(10.0, 10.0, 10.0));
        let parts: Vec<_> = b.faces().map(|(id, _)| (id, face_mass(&b, id))).collect();
        assert_eq!(Mass::from_parts(parts.iter().map(|p| p.1)), mass(&b));
        b.append(&sphere(&Frame::WORLD.at(Vec3::splat(5.0)), 1.0));
        for (id, p) in &parts {
            assert_eq!(face_mass(&b, *id), *p);
        }
        near(volume(&b), 1000.0 + 4.0 / 3.0 * PI, 1e-10, "two lumps");
        assert_eq!(volume(&Body::new()), 0.0);
    }

    /// Whatever was worked out before for this body, for its older versions or
    /// for other bodies with the same faces, the result has the same bits.
    #[test]
    fn mass_does_not_depend_on_history() {
        // The same faces under the same handles, with nothing kept.
        let fresh = |b: &Body| {
            let mut out = b.clone();
            let faces: Vec<_> = b.faces().map(|(id, f)| (id, f.clone())).collect();
            faces.into_iter().for_each(|(id, f)| out.swap_face(id, Arc::new(f)));
            out
        };
        let check = |b: &Body, note: &str| {
            assert_eq!(mass(b), mass(&fresh(b)), "{note}");
            let parts: Vec<_> = b.faces().map(|(id, _)| (face_mass(b, id), id)).collect();
            let f = fresh(b);
            parts.iter().for_each(|(p, id)| assert_eq!(*p, face_mass(&f, *id), "{note}"));
        };
        let mut bodies = crate::query::tests::random_bodies(51, 8);
        bodies.push(crate::query::tests::plate(9));
        for b in bodies {
            check(&b, "first");
            // Far away, so that the reference point moves for all faces.
            let mut c = b.clone();
            c.append(&block(&Frame::WORLD.at(Vec3::splat(300.0)), Vec3::splat(90.0)));
            check(&c, "grown");
            assert!(reference_point(&b) != reference_point(&c));
            check(&b, "after another body used the faces");
            let new: Vec<_> = c.faces().map(|f| f.0).filter(|f| b.get_face(*f).is_none()).collect();
            new.iter().for_each(|f| _ = c.remove_face(*f));
            check(&c, "back again");
            assert_eq!(mass(&c), mass(&b));
            let at = b.bbox().center() - Vec3::Z * 50.0;
            if let Ok(d) = crate::boolean::subtract(&b, &cylinder(&Frame::WORLD.at(at), 0.1, 99.0))
            {
                check(&d, "drilled");
            }
        }
    }

    #[test]
    fn a_plate_far_from_the_origin_keeps_its_digits() {
        let f = Frame::WORLD.at(vec3(1e5, -2e5, 3e5));
        let v = volume(&cylinder(&f, 0.5, 2.0));
        near(v, PI * 0.5, 1e-10, "far cylinder");
    }

    #[test]
    fn lengths_of_edges() {
        // Around an ellipse, by the mean of its half axes that Gauss found.
        let around = |a: f64, b: f64| {
            let (mut x, mut y, mut k, mut sum) = (a, b, 0.5, 0.5 * (a * a - b * b));
            while (x - y).abs() > 1e-15 * x {
                (x, y, k) = (0.5 * (x + y), (x * y).sqrt(), 2.0 * k);
                sum += k * (x * x - y * y);
            }
            2.0 * PI * (a * a - sum) / x
        };
        for (a, b) in [(1.0, 1.0), (5.0, 2.0), (300.0, 1.0)] {
            let g = EdgeGeom::new(Curve::Ellipse { f: tilted(), a, b }, 0.0, TAU);
            near(edge_length(&g), around(a, b), 1e-12 * a, "ellipse");
            let g = EdgeGeom::new(Curve::Ellipse { f: tilted(), a, b }, 0.5 * PI, PI);
            near(edge_length(&g), around(a, b) / 4.0, 1e-12 * a, "quarter of an ellipse");
        }
        // Two pipes that cross have edges without a formula.
        let across = Frame::from_z(vec3(-4.0, 0.3, 4.0), Vec3::X);
        let (wide, thin) = (cylinder(&Frame::WORLD, 2.0, 8.0), cylinder(&across, 1.0, 8.0));
        let b = crate::boolean::union(&wide, &thin).unwrap();
        let mut seen = 0;
        for (_, e) in b.edges().filter(|(_, e)| matches!(e.geom.curve, Curve::Section(_))) {
            let g = &e.geom;
            let at = |i: usize| g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 40_000.0);
            let chain: f64 = (0..40_000).map(|i| at(i).dist(at(i + 1))).sum();
            near(edge_length(g), chain, 1e-7, "crossing");
            seen += 1;
        }
        assert!(seen >= 2);
    }

    /// `cargo test --release -p heartwood mass_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "prints timings"]
    fn mass_speed() {
        for n in [10, 32] {
            let b = crate::query::tests::plate(n);
            let want = 500.0 * (n * n) as f64 - 45.0 * PI * (n * n) as f64;
            let t = std::time::Instant::now();
            let first = mass(&b);
            let cold = t.elapsed();
            let mut times: Vec<_> = (0..201)
                .map(|_| {
                    let t = std::time::Instant::now();
                    std::hint::black_box(mass(std::hint::black_box(&b)));
                    t.elapsed()
                })
                .collect();
            times.sort();
            println!(
                "plate with {} holes: first {cold:?}, median {:?}, relative error {:e}, estimate {:e}",
                n * n,
                times[100],
                (first.volume - want) / want,
                first.error / want
            );
        }
    }

    /// Area, volume, and the trace of the inertia, which no motion changes.
    fn still(m: &Mass) -> [f64; 3] {
        [m.area, m.volume, m.inertia[0][0] + m.inertia[1][1] + m.inertia[2][2]]
    }

    /// A plane that is almost parallel to the side of a cone cuts it in a conic
    /// that is far larger than the cone.
    #[test]
    fn a_short_piece_of_a_huge_conic_keeps_the_inertia_exact() {
        for lean in [1e-2, 1e-3, 1e-4, 1e-5, -1e-3, -1e-5] {
            let f = Frame::from_zx(vec3(0.9, 0.0, 2.0), vec3(1.0, 0.0, 0.25 + lean), Vec3::Y);
            let tool = block(&f.at(f.o - (f.x + f.y) * 20.0), vec3(40.0, 40.0, 20.0));
            let b = crate::boolean::subtract(&cone(&Frame::WORLD, 2.0, 1.0, 4.0), &tool).unwrap();
            let want = still(&mass(&b));
            for k in 1..6 {
                let k = k as f64;
                let t = Transform::rotate(vec3(0.1 * k, 0.2, -0.3), vec3(0.3, 0.5, 0.1 * k), k);
                let got = still(&mass(&b.transformed(&t)));
                for (g, w) in got.iter().zip(want) {
                    near(*g, w, 1e-11 * w, &format!("cone cut at a lean of {lean}, turn {k}"));
                }
            }
        }
    }

    /// The tip of a cone in the wall of a rod, where a section edge runs into
    /// the tip at an angle to the side of the cone.
    #[test]
    fn a_cone_with_its_tip_in_the_wall_of_a_rod() {
        use crate::boolean::{intersect, subtract, union};
        let rod = cylinder(&Frame::WORLD, 1.0, 5.0);
        let tip = cone(&Frame::WORLD.at(vec3(0.0, 1.0, 1.0)), 0.0, 1.0, 3.0);
        let common = 1.316_352_172_179_657_4;
        near(volume(&intersect(&rod, &tip).unwrap()), common, 1e-12, "common part");
        near(volume(&subtract(&tip, &rod).unwrap()), PI - common, 1e-12, "cone less rod");
        near(volume(&union(&rod, &tip).unwrap()), 6.0 * PI - common, 1e-11, "both");
    }

    /// Balls and rings that are whole but for a hole that is next to nothing, and the
    /// plug from the hole. To the edges the two look the same.
    #[test]
    fn a_ball_or_a_ring_with_a_tiny_hole_is_still_whole() {
        use crate::boolean::{intersect, subtract};
        let f = Frame::WORLD;
        let nurbs = |b: &Body| crate::convert::to_nurbs(b).unwrap();
        for (whole, at, side) in [
            (sphere(&f, 1.0), vec3(0.3, 0.2, 0.5), 1e-3),
            (sphere(&f, 1.0), vec3(0.3, 0.2, 0.5), 1e-5),
            (sphere(&f, 1e3), vec3(300.0, 200.0, 500.0), 1e-4),
            (torus(&f, 3.0, 1.0), vec3(2.9, 0.3, 0.5), 1e-5),
            (torus(&f, 1e3, 300.0), vec3(960.0, 100.0, 150.0), 1e-4),
            (torus(&f, 1e4, 3e3), vec3(9600.0, 1000.0, 1500.0), 2e-5),
            (nurbs(&sphere(&f, 1.0)), vec3(0.3, 0.2, 0.5), 1e-4),
            (nurbs(&sphere(&f, 1.0)), vec3(0.3, 0.2, 0.5), 3e-6),
            (nurbs(&sphere(&f, 10.0)), vec3(3.0, 2.0, 5.0), 1e-5),
            (nurbs(&torus(&f, 3.0, 1.0)), vec3(2.9, 0.3, 0.5), 1e-5),
        ] {
            let what = format!("hole of {side} at {at:?}");
            let tool = block(&f.at(at), vec3(side, side, 9.0 * at.z));
            let v = volume(&whole);
            // The plug is as long as the way from its foot up to the surface.
            let up = crate::query::first_hit(&whole, at, Vec3::Z).unwrap().t;
            let (hole, room) = (side * side * up, 0.01 * side * side * up);
            let b = subtract(&whole, &tool).unwrap();
            near(volume(&b), v - hole, room + 1e-12 * v, &what);
            crate::audit::audit_body(&b).unwrap_or_else(|e| panic!("{what}: {e}"));
            let plug = intersect(&whole, &tool).unwrap();
            near(volume(&plug), hole, room + 1e-15 * v, &what);
        }
    }

    /// The edge of a box that dips into a ring by very little. The piece between has two
    /// corners and next to no area. On the inner side the ring bends away from the edge, and
    /// there the piece gets longer, but still not as large as one part in 400 of the ring.
    #[test]
    fn a_sliver_of_a_ring_is_not_the_whole_ring() {
        let ring = torus(&Frame::WORLD, 5.0, 2.0);
        for i in 0..100 {
            let ((s, c), k) = (sin_cos(0.7 * i as f64), i as f64);
            let ((t, d), (g, h)) = (sin_cos(0.37 * k), sin_cos(1.3 * k));
            let n = vec3(c * d, s * d, t);
            let (x, y) = (vec3(-s, c, 0.0), n.cross(vec3(-s, c, 0.0)));
            // The edge runs along `z`, with both sides at 45 degrees to the normal.
            let (z, side) = (x * h + y * g, y * h - x * g);
            let low = vec3(5.0 * c, 5.0 * s, 0.0) + n * (2.0 - 3e-4);
            let f = Frame { o: low - z * 2.0, x: (n + side).unit(), y: (n - side).unit(), z };
            let tool = block(&f, vec3(4.0, 4.0, 4.0));
            let Ok(b) = crate::boolean::intersect(&ring, &tool) else { continue };
            assert!(volume(&b).abs() < 1.0, "place {i}: {}", volume(&b));
        }
    }

    /// The solid under a steep sheet, and under one with uneven weights. Across the
    /// sheet the area is no polynomial, and with weights nothing is.
    #[test]
    fn a_solid_under_a_steep_or_uneven_sheet() {
        const DEEP: f64 = 2.0;
        let wave = |h: f64| vec![(0.0, 1.0), (h, 1.0), (-h, 1.0), (0.0, 1.0)];
        let hill = |w: f64| vec![(0.0, 1.0), (0.8, w), (0.0, 1.0)];
        let hills = [0.7, 10.0, 100.0].map(hill);
        let all: Vec<_> = [0.3, 1.0].map(wave).into_iter().chain(hills).collect();
        for (rows, along) in all.iter().flat_map(|r| [(r, false), (r, true)]) {
            let n = rows.len() - 1;
            let y = |j: usize| j as f64 / n as f64;
            // The length of the profile and the area under it, by many small steps.
            let place = |v: f64| {
                let row_at = |j: usize| vec3(y(j), rows[j].0, 1.0) * rows[j].1;
                let mut p: Vec<Vec3> = (0..=n).map(row_at).collect();
                let mut last = [p[0]; 2];
                for k in (1..=n).rev() {
                    last = [p[0], p[1]];
                    p = (0..k).map(|i| p[i].lerp(p[i + 1], v)).collect();
                }
                let (q, d) = (p[0] / p[0].z, (last[1] - last[0]) * n as f64 / p[0].z);
                (q, d - q * d.z)
            };
            let (mut length, mut under) = (0.0, 0.0);
            let (rule, steps) = (Rule::long(), 4000);
            for i in 0..steps * 10 {
                let v = ((i / 10) as f64 + 0.5 + 0.5 * rule.x[i % 10]) / steps as f64;
                let (q, d) = place(v);
                let w = 0.5 * rule.w[i % 10] / steps as f64;
                length += w * vec2(d.x, d.y).norm();
                under += w * q.y * d.x;
            }
            // The sheet runs across in `v`, or in `u` when `along`.
            let row = |i: usize, j: usize| vec3(i as f64, y(j), rows[j].0);
            let ends = |n: usize| [vec![0.0; n + 1], vec![1.0; n + 1]].concat();
            let at: Vec<(usize, usize)> = if along {
                // The normal has to point up here too.
                (0..2).flat_map(|i| (0..=n).map(move |j| (1 - i, j))).collect()
            } else {
                (0..=n).flat_map(|j| (0..2).map(move |i| (i, j))).collect()
            };
            let points = at.iter().map(|&(i, j)| row(i, j)).collect();
            let weights = at.iter().map(|&(_, j)| rows[j].1).collect();
            let (p, q) = if along { (n, 1) } else { (1, n) };
            let s = NurbsSurface::new(p, q, ends(p), ends(q), points, Some(weights)).unwrap();
            let b = crate::sweep::extrude_surface(&s, vec3(0.0, 0.0, -DEEP)).unwrap();
            let m = mass(&b);
            let what = format!("{rows:?} {along}");
            near(m.volume, DEEP, 1e-13, &what);
            near(m.centroid.z, under - 0.5 * DEEP, 1e-12, &what);
            let area = 2.0 * length + 4.0 * DEEP;
            near(m.area, area, 1e-10 * area, &what);
            near(m.area, area, m.area_error + 1e-12, &what);
            assert!(m.area_error < 1e-9 * area && m.error < 1e-12, "{what}: {m:?}");
        }
    }

    /// A free-form surface that closes in a point at the end of `v` only.
    #[test]
    fn a_free_form_cone_can_have_its_tip_at_either_end() {
        for f in [Frame::WORLD, tilted()] {
            for (b, v) in [(cone(&f, 1.0, 0.0, 3.0), PI), (cone(&f, 0.0, 1.0, 3.0), PI)] {
                near(volume(&crate::convert::to_nurbs(&b).unwrap()), v, 1e-12, "cone");
            }
        }
    }
}
