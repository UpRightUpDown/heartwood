//! Outlines: the curves on a face along which it turns away from the viewer.
//!
//! On planes there are none. On cylinders and cones they are rulings, on balls a
//! great circle, and on rings one closed formula in the angle around the axis. On
//! free-form surfaces the zero set of a polynomial is searched with proof, see
//! [`contour`](super::contour).
//!
//! An outline ends at the edges of its face. Those ends are found on the edges, where
//! the face turns, and not by a second measurement on the outline. Walking along an
//! edge with the face on the left, the outline goes out of the face where the edge
//! comes to the front and into the face where the edge turns away. So the ends along
//! an outline have to alternate, and if they do not, something was measured wrongly.

use super::contour;
use super::look::{Flips, Look, SIDE, Turn};
use crate::TOL;
use crate::geom::{Curve, Free, Surface};
use crate::math::poly::{Params, turning_points_of, zeros};
use crate::math::{Frame, Point, Vec2, Vec3, acos, atan2, hypot, powf, sin_cos, wrap_angle};
use crate::topo::{Body, FaceId, Spot};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// A curve in space that a line of a drawing shows.
#[derive(Clone, Debug)]
pub enum Path {
    /// The curve of an edge, or an outline that is a line or a circle.
    Curve(Curve),
    /// The outline of a ring or of a free-form surface.
    Rim(Arc<Rim>),
}

/// The curve on a ring or on a free-form surface where it turns away from the viewer.
/// Every point that it gives is on the surface and has a normal square to the view.
#[derive(Debug)]
pub enum Rim {
    Ring(Ring),
    Free(FreeRim),
}

/// The outline of a ring, as a function of the angle around its axis.
#[derive(Clone, Debug)]
pub struct Ring {
    /// Its `x` points towards the viewer as far as it can.
    f: Frame,
    major: f64,
    minor: f64,
    /// Sines of the view across and along the axis.
    a: f64,
    b: f64,
    level: f64,
    /// One of the two outlines.
    side: f64,
}

/// The outline of a free-form surface: places on it, between which one parameter runs
/// evenly and the other one is solved for.
#[derive(Debug)]
pub struct FreeRim {
    pub(super) s: Arc<Free>,
    pub(super) w: Vec3,
    pub(super) nodes: Vec<Knot>,
    pub(super) closed: bool,
    /// Whether an end is where the surface closes in a point.
    pub(super) tips: [bool; 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Knot {
    pub t: f64,
    pub p: Point,
    /// Parameters of the surface here, and at the next knot as this stretch sees them.
    pub from: Vec2,
    pub to: Vec2,
    /// The parameter that runs evenly up to the next knot: 0 for `u`.
    pub axis: u8,
    /// Range of the other one, in which there is exactly one solution.
    pub range: (f64, f64),
    /// Whether the product of normal and view rises along it.
    pub up: bool,
}

impl Ring {
    /// The place on the tube at the angle `t`, as cosine and sine.
    fn tube(&self, t: f64) -> (f64, f64, f64) {
        let a = self.a * sin_cos(t).1;
        let n = hypot(a, self.b);
        let v = atan2(self.b, a) + self.side * acos(self.level / n);
        let (s, c) = sin_cos(v);
        (s, c, a)
    }
    fn d1(&self, t: f64) -> (Point, Vec3) {
        let (sn, cs) = sin_cos(t);
        let (s, c, a) = self.tube(t);
        let (e, around) = (self.f.x * cs + self.f.y * sn, self.f.y * cs - self.f.x * sn);
        let rho = self.major + self.minor * c;
        let p = self.f.o + e * rho + self.f.z * (self.minor * s);
        // From a cos v + b sin v = level.
        let dv = self.a * sn * c / (self.b * c - a * s);
        let d = around * rho + (self.f.z * c - e * s) * (self.minor * dv);
        (p, d)
    }
}

impl FreeRim {
    fn locate(&self, t: f64) -> usize {
        self.nodes.partition_point(|n| n.t <= t).clamp(1, self.nodes.len() - 1) - 1
    }
    fn length(&self) -> f64 {
        self.nodes[self.nodes.len() - 1].t
    }
    /// Parameters of the surface at `t`, and how they change.
    pub(super) fn uv(&self, t: f64) -> (Vec2, Vec2) {
        let len = self.length();
        let t = if self.closed && !(0.0..=len).contains(&t) { wrap(t, 0.0, len) } else { t };
        let i = self.locate(t);
        let (n, step) = (&self.nodes[i], self.nodes[i + 1].t - self.nodes[i].t);
        let x = ((t - n.t) / step.max(1e-300)).clamp(0.0, 1.0);
        if n.axis == contour::BRIDGE {
            return (if x < 0.5 { n.from } else { n.to }, Vec2::default());
        }
        contour::solve(&self.s, self.w, n, x, step)
    }
    fn d1(&self, t: f64) -> (Point, Vec3) {
        let len = self.length();
        let s = if self.closed && !(0.0..=len).contains(&t) { wrap(t, 0.0, len) } else { t };
        let n = &self.nodes[self.locate(s)..][..2];
        if n[0].axis == contour::BRIDGE {
            let d = (n[1].p - n[0].p) / (n[1].t - n[0].t);
            return (n[0].p + d * (s - n[0].t), d);
        }
        let (uv, d) = self.uv(t);
        let (p, du, dv) = self.s.surface().d1(uv.x, uv.y);
        (p, du * d.x + dv * d.y)
    }
}

fn wrap(t: f64, lo: f64, period: f64) -> f64 {
    t - ((t - lo) / period).floor() * period
}

impl Path {
    pub fn eval(&self, t: f64) -> Point {
        match self {
            Path::Curve(c) => c.eval(t),
            Path::Rim(r) => match &**r {
                Rim::Ring(r) => r.d1(t).0,
                Rim::Free(r) => r.d1(t).0,
            },
        }
    }
    pub fn d1(&self, t: f64) -> (Point, Vec3) {
        match self {
            Path::Curve(c) => c.d1(t),
            Path::Rim(r) => match &**r {
                Rim::Ring(r) => r.d1(t),
                Rim::Free(r) => r.d1(t),
            },
        }
    }
    /// About the same, in less time where that is possible. For deciding where to look
    /// more closely, never for a result.
    pub(super) fn rough(&self, t: f64) -> (Point, Vec3) {
        match self {
            Path::Curve(Curve::Section(s)) => s.rough(t),
            _ => self.d1(t),
        }
    }
    /// Places where a closer look at the path may begin: between two of them it does
    /// not turn far.
    pub(super) fn cuts(&self, t0: f64, t1: f64) -> SmallVec<[f64; 32]> {
        let mut out = SmallVec::new();
        match self {
            Path::Curve(c) => c.smooth_cuts(t0, t1, &mut out),
            Path::Rim(r) => {
                out.push(t0);
                let pad = 1e-9 * (t1 - t0);
                match &**r {
                    Rim::Ring(r) => {
                        // The outline runs around the tube where the ring turns from
                        // front to back, and quickly if it is seen from the side.
                        let mut all: SmallVec<[f64; 32]> = SmallVec::new();
                        for k in 0..8 {
                            all.push(k as f64 * PI / 4.0);
                        }
                        let mut c = r.b.abs() / r.a * 0.3;
                        while c < 0.6 {
                            let x = acos(c);
                            all.extend([x, PI - x, PI + x, TAU - x]);
                            c *= 3.0;
                        }
                        let mut all: SmallVec<[f64; 32]> =
                            all.into_iter().map(|x| wrap_angle(x, t0)).collect();
                        all.sort_unstable_by(f64::total_cmp);
                        out.extend(all.into_iter().filter(|x| *x > t0 + pad && *x < t1 - pad));
                    }
                    Rim::Free(r) => {
                        let len = r.length();
                        for turn in 0..if r.closed { 2 } else { 1 } {
                            for n in &r.nodes {
                                let t = n.t + turn as f64 * len;
                                if t > out[out.len() - 1] + pad && t < t1 - pad {
                                    out.push(t);
                                }
                            }
                        }
                    }
                }
                out.push(t1);
            }
        }
        out
    }
    /// How the surface bends along the view at a point of its outline, positive
    /// towards the normal of the surface.
    fn bend(&self, s: &Surface, w: Vec3, t: f64) -> f64 {
        match (self, s) {
            (Path::Rim(r), Surface::Nurbs(f)) => match &**r {
                Rim::Free(r) => f.bend(r.uv(t).0, w),
                Rim::Ring(_) => 0.0,
            },
            _ => s.normal_curvature(self.eval(t), w),
        }
    }
    /// Parameter of the closest point between `t0` and `t1`, and its distance.
    fn nearest(&self, p: Point, t0: f64, t1: f64) -> (f64, f64) {
        let t = match self {
            Path::Curve(c) => {
                let t = c.project(p, t0);
                // Past the end, it may be before the start by a little.
                let over = c.period().map_or(0.0, |x| if t - t1 > t0 + x - t { x } else { 0.0 });
                (t - over).clamp(t0, t1)
            }
            Path::Rim(r) => match &**r {
                Rim::Ring(r) => {
                    let q = p - r.f.o;
                    wrap_angle(atan2(q.dot(r.f.y), q.dot(r.f.x)), t0)
                }
                Rim::Free(r) => {
                    let mut best = (f64::INFINITY, 0.0);
                    for w in r.nodes.windows(2) {
                        let e = w[1].p - w[0].p;
                        let k = ((p - w[0].p).dot(e) / e.norm2().max(1e-300)).clamp(0.0, 1.0);
                        let d = (w[0].p + e * k).dist2(p);
                        if d < best.0 {
                            best = (d, w[0].t + k * (w[1].t - w[0].t));
                        }
                    }
                    let mut t = best.1;
                    for _ in 0..20 {
                        let (q, d) = r.d1(t);
                        let step = (p - q).dot(d) / d.norm2().max(1e-300);
                        t += step;
                        if !r.closed {
                            t = t.clamp(0.0, r.length());
                        }
                        if step.abs() * d.norm() < 1e-13 * (1.0 + q.norm()) {
                            break;
                        }
                    }
                    if r.closed { wrap(t, 0.0, r.length()) } else { t }
                }
            },
        };
        (t, self.eval(t).dist(p))
    }
}

/// A piece of an outline inside its face.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub path: Path,
    pub t0: f64,
    pub t1: f64,
    /// Places where its picture has a cusp.
    pub cusps: SmallVec<[f64; 4]>,
}

/// An outline of the whole surface, cut into stretches where its formula changes.
struct Whole {
    parts: SmallVec<[(Path, f64, f64); 1]>,
    closed: bool,
    /// Whether the start is the tip of a cone or a closed end of a surface, so that the
    /// outline may begin there inside the face.
    tips: [bool; 2],
    ring: Option<Side>,
}

/// One of the two outlines of a ring that is seen from the side. It runs along the top of the
/// ring in front, goes around half of the tube where the ring turns to the back, runs along
/// the bottom there, and comes back around the tube on the other side. The other one begins
/// at the bottom. All of these are circles.
struct Side {
    f: Frame,
    major: f64,
    minor: f64,
    /// The sign of the height in front.
    start: f64,
    /// Whether it goes around the inner half of the tube.
    inner: bool,
}

impl Side {
    /// The place on the tube where the ring turns. Its `x` points to where the outline comes
    /// from and its `y` to where it goes around.
    fn turn(&self, right: bool) -> Frame {
        let (e, sign) = if right { (self.f.y, 1.0) } else { (-self.f.y, -1.0) };
        let from = self.f.z * (self.start * sign);
        let by = if self.inner { -e } else { e };
        Frame { o: self.f.o + e * self.major, x: from, y: by, z: from.cross(by) }
    }

    /// The four circles, one after the other.
    fn parts(&self) -> SmallVec<[(Path, f64, f64); 1]> {
        let circle = |f: Frame, r: f64| Path::Curve(Curve::Circle { f, r });
        let level = |h: f64| self.f.at(self.f.o + self.f.z * (h * self.minor));
        let h = FRAC_PI_2;
        smallvec![
            (circle(level(self.start), self.major), -h, h),
            (circle(self.turn(true), self.minor), 0.0, PI),
            (circle(level(-self.start), self.major), h, 3.0 * h),
            (circle(self.turn(false), self.minor), 0.0, PI),
        ]
    }

    /// The place on the outline of a point of the ring, counted in parts, and how far away it
    /// is.
    ///
    /// Next to a corner the exact outline keeps away from both circles that meet there. The
    /// product of the angles to them is as small as the tilt. The order along the outline is
    /// right if the closer one of them is taken.
    fn place(&self, p: Point) -> (f64, f64) {
        let q = p - self.f.o;
        let (x, y, z) = (q.dot(self.f.x), q.dot(self.f.y), q.dot(self.f.z));
        let around = wrap_angle(atan2(y, x), -FRAC_PI_2);
        let out = hypot(x, y) - self.major;
        let behind = around > FRAC_PI_2;
        let h = if behind { -self.start } else { self.start };
        // The angle on the tube from the top or bottom where the outline is here.
        let off = atan2(out.abs(), h * z);
        let level = off * self.minor;
        let right = y > 0.0;
        let turn = atan2(x.abs(), y.abs()) * self.major;
        let mine = (out < 0.0) == self.inner;
        if mine && turn < level {
            let g = self.turn(right);
            let d = p - g.o;
            let k = atan2(d.dot(g.y), d.dot(g.x)).clamp(0.0, PI) / PI;
            return (if right { 1.0 } else { 3.0 } + k, turn);
        }
        let k = (around + if behind { -FRAC_PI_2 } else { FRAC_PI_2 }) / PI;
        (if behind { 2.0 } else { 0.0 } + k.clamp(0.0, 1.0), level)
    }
}

/// Why the outline of a face could not be made.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lost;

/// An end of an outline on an edge, and whether the outline leaves the face there.
struct End {
    p: Point,
    leaves: bool,
}

/// All outlines in a face. `flips` tells where the face turns along an edge.
pub(super) fn rims<'a>(
    body: &Body,
    id: FaceId,
    look: &Look,
    view: Vec3,
    flips: impl Fn(usize, bool) -> &'a Flips,
) -> Result<Vec<Piece>, Lost> {
    let face = body.face(id);
    let s = &face.surface;
    if look.turn != Turn::Both || s.is_plane() {
        return Ok(Vec::new());
    }
    let mut ends: Vec<End> = Vec::new();
    for fin in face.fins() {
        let f = flips(fin.edge.0 as usize, fin.fwd);
        let g = &body.edge(fin.edge).geom;
        let mut front = f.start;
        for &t in &f.at {
            front = !front;
            ends.push(End { p: g.curve.eval(t), leaves: front == fin.fwd });
        }
    }
    let wholes = whole(s, look, body, id)?;
    let mut out = Vec::new();
    // Each end belongs to the outline that it is closest to.
    let mut on: Vec<Vec<(f64, bool, Point)>> = wholes.iter().map(|_| Vec::new()).collect();
    for e in &ends {
        let mut best = (f64::INFINITY, 0, 0.0);
        for (k, w) in wholes.iter().enumerate() {
            if let Some(ring) = &w.ring {
                let (at, d) = ring.place(e.p);
                if d < best.0 {
                    best = (d, k, at);
                }
                continue;
            }
            for (i, (path, t0, t1)) in w.parts.iter().enumerate() {
                let (t, d) = path.nearest(e.p, *t0, *t1);
                if d < best.0 {
                    best = (d, k, i as f64 + (t - t0) / (t1 - t0));
                }
            }
        }
        if best.0 == f64::INFINITY {
            return Err(Lost);
        }
        on[best.1].push((best.2, e.leaves, e.p));
    }
    for (w, mut on) in wholes.iter().zip(on) {
        // Running along the outline, the front has to be on the left.
        let turned = !front_on_left(s, look, w);
        on.iter_mut().for_each(|e| e.1 ^= turned);
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        settle(&mut on, w.closed);
        let n = w.parts.len() as f64;
        if on.is_empty() {
            let edge = |e: usize, fwd: bool| flips(e, fwd).start;
            if inside(body, id, w, look, &edge)? {
                cut_out(w, 0.0, n, &mut out);
            }
            continue;
        }
        if w.closed {
            // Begin where the outline comes into the face.
            let Some(first) = on.iter().position(|e| !e.1) else { return Err(Lost) };
            on.rotate_left(first);
        } else {
            if on[0].1 {
                if !w.tips[0] {
                    return Err(Lost);
                }
                on.insert(0, (0.0, false, Vec3::ZERO));
            }
            if !on[on.len() - 1].1 {
                if !w.tips[1] {
                    return Err(Lost);
                }
                on.push((n, true, Vec3::ZERO));
            }
        }
        if on.len() % 2 == 1 || on.iter().enumerate().any(|(i, e)| e.1 != (i % 2 == 1)) {
            return Err(Lost);
        }
        for c in on.chunks(2) {
            let (a, b) = (c[0].0, c[1].0);
            if b >= a {
                cut_out(w, a, b, &mut out);
            } else if w.parts.len() == 1 {
                cut_out(w, a, b + 1.0, &mut out);
            } else {
                cut_out(w, a, n, &mut out);
                cut_out(w, 0.0, b, &mut out);
            }
        }
    }
    for p in &mut out {
        cusps(s, view, p)?;
    }
    Ok(out)
}

/// Takes out pairs of ends that lie in one place within tolerance, where the outline goes
/// out of the face and in again. An outline that only touches an edge has such pairs, and
/// rounding decides which of the two comes first.
fn settle(on: &mut Vec<(f64, bool, Point)>, closed: bool) {
    let close =
        |a: &(f64, bool, Point), b: &(f64, bool, Point)| a.1 != b.1 && a.2.dist(b.2) <= 3.0 * TOL;
    let mut i = 0;
    while i + 1 < on.len() {
        if close(&on[i], &on[i + 1]) {
            on.drain(i..i + 2);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    while closed && on.len() > 1 && close(&on[0], &on[on.len() - 1]) {
        on.pop();
        on.remove(0);
    }
}

/// The piece between two places, counted in parts and fractions of them.
fn cut_out(w: &Whole, a: f64, b: f64, out: &mut Vec<Piece>) {
    for (i, (path, t0, t1)) in w.parts.iter().enumerate() {
        let wide = if w.parts.len() == 1 { 2.0 } else { 1.0 };
        let (x, y) = ((a - i as f64).clamp(0.0, wide), (b - i as f64).clamp(0.0, wide));
        if y > x {
            let at = |x: f64| if x == 1.0 { *t1 } else { t0 + (t1 - t0) * x };
            out.push(Piece { path: path.clone(), t0: at(x), t1: at(y), cusps: SmallVec::new() });
        }
    }
}

/// Whether an outline without ends on the edges is in the face. `edge` says whether the face
/// is in front along an edge.
fn inside(
    body: &Body,
    id: FaceId,
    w: &Whole,
    look: &Look,
    edge: &impl Fn(usize, bool) -> bool,
) -> Result<bool, Lost> {
    let places = (0..24).map(|k| {
        let (path, t0, t1) = &w.parts[k % w.parts.len()];
        let x = (0.37 + 0.618_033_988 * k as f64).fract();
        path.d1(t0 + (t1 - t0) * x)
    });
    for (p, _) in places.clone() {
        match body.locate(id, p, TOL) {
            Spot::In => return Ok(true),
            Spot::Out => return Ok(false),
            Spot::On => {}
        }
    }
    // The outline runs along an edge all the way, as that of a round does when it is seen
    // along its axis. The edge knows its side. If the face has the other side next to it, the
    // outline is between the two and so in the face.
    let face = body.face(id);
    for (p, d) in places {
        let near = face.fins().map(|f| (body.edge(f.edge).geom.nearest(p).1, f));
        let Some((_, fin)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else { break };
        let across = face.normal(p).cross(d).unit();
        for step in [1e-4, 1e-3, 1e-2, 1e-1] {
            let step = step * body.face_bbox(id).diagonal();
            for q in [p + across * step, p - across * step] {
                let q = face.surface.closest(q);
                if step > 10.0 * TOL && body.locate(id, q, TOL) == Spot::In {
                    let front = look.height(&face.surface, q, &mut None) > 0.0;
                    return Ok(front != edge(fin.edge.0 as usize, fin.fwd));
                }
            }
        }
    }
    Err(Lost)
}

/// Whether the front of the surface is to the left of an outline, seen from outside.
fn front_on_left(s: &Surface, look: &Look, w: &Whole) -> bool {
    let (path, t0, t1) = &w.parts[0];
    let t = t0 + 0.4831 * (t1 - t0);
    if let (Path::Rim(r), Surface::Nurbs(f)) = (path, s)
        && let Rim::Free(r) = &**r
    {
        let (uv, d) = r.uv(t);
        let g = contour::slope(f, look.w, uv);
        // Left of the outline in the parameters is left on the surface, seen from the
        // side of its normal. The outward normal turns both the side and the sign.
        return g.y * d.x - g.x * d.y > 0.0;
    }
    let (p, d) = path.d1(t);
    let left = (s.normal(p) * look.out).cross(d).unit();
    let step = match s {
        Surface::Torus { minor, .. } => 1e-3 * minor,
        Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => 1e-2 * r,
        _ => 1e-2 * (1.0 + t.abs()),
    };
    let at = |x: f64| look.height(s, p + left * x, &mut None);
    at(step) > at(-step)
}

/// The outlines of a whole surface.
fn whole(s: &Surface, look: &Look, body: &Body, id: FaceId) -> Result<Vec<Whole>, Lost> {
    let one = |path: Path, t0: f64, t1: f64, closed: bool| Whole {
        parts: smallvec![(path, t0, t1)],
        closed,
        tips: [false; 2],
        ring: None,
    };
    let w = look.w;
    // The normal of the surface reaches this level where the outward one reaches `eps`.
    let level = look.out * look.eps;
    Ok(match s {
        Surface::Plane(_) => Vec::new(),
        Surface::Cylinder { f, r } => {
            let across = w.reject(f.z);
            let k = level / across.norm();
            if k.abs() >= 1.0 {
                return Ok(Vec::new());
            }
            let g = Frame::from_zx(f.o, f.z, across);
            let q = (1.0 - k * k).sqrt();
            let reach = far(body, id, f.o);
            [1.0, -1.0]
                .map(|side| {
                    let o = f.o + (g.x * k + g.y * (side * q)) * *r;
                    one(Path::Curve(Curve::Line { o, d: f.z }), -reach, reach, false)
                })
                .into()
        }
        Surface::Cone { f, sin, cos, .. } => {
            let across = w.reject(f.z);
            let k = (level + sin * w.dot(f.z)) / (cos * across.norm());
            // Also when the view is along the axis and this is not a number.
            if !(k.abs() < 1.0) {
                return Ok(Vec::new());
            }
            let g = Frame::from_zx(f.o, f.z, across);
            let q = (1.0 - k * k).sqrt();
            let o = s.apex().ok_or(Lost)?;
            let reach = far(body, id, o);
            [1.0, -1.0]
                .map(|side| {
                    let d = (g.x * k + g.y * (side * q)) * *sin + f.z * *cos;
                    let mut w = one(Path::Curve(Curve::Line { o, d }), 0.0, reach, false);
                    w.tips[0] = true;
                    w
                })
                .into()
        }
        Surface::Sphere { f, r } => {
            let g = Frame::from_z(f.o + w * (level * r), w);
            let r = r * (1.0 - level * level).sqrt();
            vec![one(Path::Curve(Curve::Circle { f: g, r }), 0.0, TAU, true)]
        }
        Surface::Torus { f, major, minor } => {
            let (b, across) = (w.dot(f.z), w.reject(f.z));
            let a = across.norm();
            let circle = |f: Frame, r: f64| Path::Curve(Curve::Circle { f, r });
            if a == 0.0 || across.norm2() < 1e-20 {
                return Ok([major + minor, major - minor]
                    .into_iter()
                    .filter(|r| *r > 0.0)
                    .map(|r| one(circle(*f, r), 0.0, TAU, true))
                    .collect());
            }
            let g = Frame::from_zx(f.o, f.z, across);
            if b.abs() <= SIDE {
                return Ok([1.0, -1.0]
                    .map(|start| {
                        let (major, minor) = (*major, *minor);
                        let ring = Side { f: g, major, minor, start, inner: start * b > 0.0 };
                        Whole {
                            parts: ring.parts(),
                            closed: true,
                            tips: [false; 2],
                            ring: Some(ring),
                        }
                    })
                    .into());
            }
            [1.0, -1.0]
                .map(|side| {
                    let r = Ring { f: g, major: *major, minor: *minor, a, b, level, side };
                    one(Path::Rim(Arc::new(Rim::Ring(r))), 0.0, TAU, true)
                })
                .into()
        }
        Surface::Nurbs(f) => {
            let region = body.face_bbox(id).grow(1e-3 * body.face_bbox(id).diagonal() + 10.0 * TOL);
            contour::trace(f, w, &region)
                .ok_or(Lost)?
                .into_iter()
                .map(|r| {
                    let (len, closed, tips) = (r.length(), r.closed, r.tips);
                    let mut w = one(Path::Rim(Arc::new(Rim::Free(r))), 0.0, len, closed);
                    w.tips = tips;
                    w
                })
                .collect()
        }
    })
}

/// A distance from `o` beyond which there is nothing of the face.
fn far(body: &Body, id: FaceId, o: Point) -> f64 {
    let b = body.face_bbox(id);
    1.0 + b.center().dist(o) + b.diagonal()
}

/// Finds where the picture of an outline has a cusp: where the surface bends neither
/// towards the viewer nor away along the view.
fn cusps(s: &Surface, view: Vec3, p: &mut Piece) -> Result<(), Lost> {
    let Path::Rim(r) = &p.path else { return Ok(()) };
    let mut out = Params::new();
    match (&**r, s) {
        (Rim::Ring(r), Surface::Torus { major, minor, .. }) => {
            // On the inside of the tube they are where (a cos t)² + b² is the square of
            // the cube root of |b| times the thin radius over the wide one.
            let n = powf(r.b.abs() * minor / major, 1.0 / 3.0);
            let c2 = (n * n - r.b * r.b) / (r.a * r.a);
            let inner = r.tube(0.5).1 < 0.0;
            if inner && c2 > 0.0 && c2 < 1.0 {
                let x = acos(c2.sqrt());
                for t in [x, PI - x, PI + x, TAU - x] {
                    let mut t = wrap_angle(t, p.t0);
                    while t < p.t1 {
                        out.push(t);
                        t += TAU;
                    }
                }
            }
        }
        _ => {
            let bend = |t: f64| p.path.bend(s, view, t);
            let cuts = p.path.cuts(p.t0, p.t1);
            let mut last = (cuts[0], bend(cuts[0]));
            for c in cuts.windows(2) {
                let mid = bend(0.5 * (c[0] + c[1]));
                let end = bend(c[1]);
                let (lo, hi) = (last.1.min(mid).min(end), last.1.max(mid).max(end));
                if lo.abs().min(hi.abs()) < hi - lo || lo * hi <= 0.0 {
                    let mut turning = Params::new();
                    let size = lo.abs().max(hi.abs()).max(1e-9);
                    turning_points_of(&bend, c[0], c[1], 1e-6 * size, &mut turning);
                    let found = zeros(bend, c[0], c[1], &turning, 0.0);
                    if found.points().is_empty() && size <= 1e-9 {
                        return Err(Lost);
                    }
                    out.extend(found.points().iter().filter(|z| z.crosses()).map(|z| z.t));
                }
                last = (c[1], end);
            }
            // A change of sign exactly between two stretches.
            for t in &cuts[1..cuts.len() - 1] {
                let h = 1e-7 * (p.t1 - p.t0);
                let near = out.iter().any(|x| (x - t).abs() < 2.0 * h);
                if !near && bend(t - h) * bend(t + h) < 0.0 {
                    out.push(*t);
                }
            }
        }
    }
    out.sort_unstable_by(f64::total_cmp);
    p.cusps = out.into_iter().filter(|t| *t > p.t0 && *t < p.t1).collect();
    Ok(())
}

/// Whether the two sheets that meet in an outline are to its left in the picture, for a
/// point with the outward normal `n`. `along` is the outline and `view` points to the
/// viewer, all in the body.
///
/// Where the surface bends away from its normal along the view, both sheets are on the
/// other side of the normal. In a hollow they are on its side.
pub(super) fn sheets_left(path: &Path, s: &Surface, out: f64, view: Vec3, t: f64) -> bool {
    let (p, d) = path.d1(t);
    let n = match (path, s) {
        (Path::Rim(r), Surface::Nurbs(f)) => match &**r {
            Rim::Free(r) => {
                let uv = r.uv(t).0;
                f.surface().normal(uv.x, uv.y)
            }
            Rim::Ring(_) => s.normal(p),
        },
        _ => s.normal(p),
    };
    let bend = path.bend(s, view, t);
    let _ = out;
    // The bend and the normal both turn with the side of the surface that is taken.
    let to = if bend > 0.0 { n } else { -n };
    view.cross(d).dot(to) > 0.0
}
