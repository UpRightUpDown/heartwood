//! Which parts of a face turn towards the viewer.
//!
//! A point of a face is in front where its outward normal and the direction to the
//! viewer have a product above a tiny number `eps`, and not above zero. This one
//! choice takes every special position away. A wall that stands exactly along the
//! view is not in front, and no rounding can make parts of it so. The border of
//! the front part is a level line of a smooth function at a value that has nothing
//! to do with the model, so it runs past corners and crossings instead of through
//! them.
//!
//! The price is small. Between the level zero and the level `eps` the surface is
//! seen under a sine of at most `eps`, so in the picture the border moves by at most
//! `eps` times the length of the way there.

use super::eye::Eye;
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::math::poly::{Params, find_root, turning_points_of};
use crate::math::{Point, Vec2, Vec3};
use crate::topo::{Body, EdgeGeom, Face, FaceId};
use smallvec::SmallVec;
use std::cell::Cell;

/// Below this sine a ring counts as seen from the side. In the picture its outline differs
/// from that of a ring seen exactly from the side by the square of this times its size.
pub(super) const SIDE: f64 = 1e-8;
/// Seen exactly from the side, a ring has outlines that cross each other. So the direction
/// that decides about its front is tilted by at least this sine, which takes the place of
/// `eps`. It is far above rounding and so small that an outline that only touches an edge
/// does not go past it by more than the tolerance.
const TILT: f64 = 1e-11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    /// All of it is in front.
    Front,
    /// None of it is, because it turns away or stands along the view.
    Back,
    /// It depends on the point.
    Both,
}

/// How a face lies to the viewer.
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    pub turn: Turn,
    /// The direction towards the viewer that decides which part is in front.
    pub w: Vec3,
    pub eps: f64,
    /// 1 when the outward normal is that of the surface, otherwise -1.
    pub out: f64,
}

/// Where a face turns along an edge.
#[derive(Clone, Debug, Default)]
pub(super) struct Flips {
    /// Whether the face is in front at the start of the edge.
    pub start: bool,
    pub at: SmallVec<[f64; 2]>,
}

impl Flips {
    pub fn front(&self, t: f64) -> bool {
        self.start != (self.at.iter().filter(|&&x| x < t).count() % 2 == 1)
    }
}

impl Look {
    /// `size` is that of the whole picture, and `far` the largest coordinate of the
    /// body.
    pub fn new(face: &Face, eye: &Eye, size: f64, far: f64, attempt: usize) -> Look {
        let out = if face.sense { 1.0 } else { -1.0 };
        let mut w = eye.w;
        // A tenth of the tolerance is the most that a border may move.
        let least = (0.1 * TOL / size.max(1e-9)).clamp(1e-12, 1e-7);
        // The normal of a curved surface is as uncertain as the point over the radius.
        let rough = |r: f64| least.max(8.0 * f64::EPSILON * far / r.abs().max(1e-9)).min(1e-5);
        let mut turn = Turn::Both;
        let mut eps = least;
        match &face.surface {
            Surface::Plane(f) => {
                turn = if out * f.z.dot(w) > eps { Turn::Front } else { Turn::Back };
            }
            Surface::Cylinder { f, r } => {
                eps = rough(*r);
                if w.reject(f.z).norm() <= eps {
                    turn = Turn::Back;
                }
            }
            Surface::Cone { f, sin, cos, .. } => {
                eps = rough(size);
                let (a, b) = (cos * w.reject(f.z).norm(), -sin * w.dot(f.z));
                // Over all angles the product runs from b - a to b + a.
                let (lo, hi) = if out > 0.0 { (b - a, b + a) } else { (-b - a, a - b) };
                if lo > eps {
                    turn = Turn::Front;
                } else if hi <= eps {
                    turn = Turn::Back;
                }
            }
            Surface::Sphere { r, .. } => eps = rough(*r),
            Surface::Torus { f, minor, .. } => {
                eps = rough(*minor);
                let (up, across) = (w.dot(f.z), w.reject(f.z));
                if up.abs() <= SIDE {
                    eps = 0.0;
                    w = across.unit() + f.z * if up < 0.0 { up.min(-TILT) } else { up.max(TILT) };
                } else if across.norm() <= 10.0 * SIDE {
                    w = f.z * up.signum();
                }
            }
            Surface::Nurbs(_) => {
                // Here the direction itself is moved, which keeps the function a
                // polynomial. The numbers only have to be unlike those of any model.
                const WAYS: [Vec3; 4] = [
                    Vec3::new(0.5377, 0.6121, 0.5798),
                    Vec3::new(-0.3301, 0.4517, 0.8288),
                    Vec3::new(0.7713, -0.5179, 0.3699),
                    Vec3::new(0.2917, 0.8063, -0.5146),
                ];
                let way = WAYS[attempt % WAYS.len()].reject(w).unit();
                w = (w + way * (least * (1.0 + 0.7 * attempt as f64))).unit();
                eps = 0.0;
            }
        }
        Look { turn, w, eps, out }
    }

    /// A number that is above zero where the face is in front. For planes, balls,
    /// cylinders and cones it is linear in the point.
    pub fn height(&self, s: &Surface, p: Point, foot: &mut Option<Vec2>) -> f64 {
        match s {
            Surface::Plane(f) => self.out * f.z.dot(self.w) - self.eps,
            Surface::Cylinder { f, r } => {
                self.out * (p - f.o).dot(self.w.reject(f.z)) - self.eps * r
            }
            Surface::Cone { f, r, sin, cos } => {
                let q = p - f.o;
                let rho = r + q.dot(f.z) * sin / cos;
                let level = cos * q.dot(self.w.reject(f.z)) - sin * rho * self.w.dot(f.z);
                self.out * level - self.eps * rho
            }
            Surface::Sphere { f, r } => self.out * (p - f.o).dot(self.w) - self.eps * r,
            Surface::Torus { f, major, minor } => {
                let q = p - f.o;
                let e = q.reject(f.z).unit();
                self.out * (q.dot(self.w) - major * e.dot(self.w)) - self.eps * minor
            }
            Surface::Nurbs(f) => {
                // The point is on the surface. The closest place near the last one can be on
                // another part of it.
                let uv = f.foot_of(p, *foot);
                *foot = Some(uv);
                self.out * f.near_at(p, uv).1.dot(self.w) - self.eps
            }
        }
    }

    /// Whether the outward normal `n` belongs to a part in front.
    #[inline]
    pub fn faces(&self, n: Vec3) -> bool {
        n.dot(self.w) > self.eps
    }

    /// Where the face turns along an edge. The signs at the ends come from the
    /// vertices, so that all edges of a vertex agree about them and each loop of a
    /// face turns an even number of times.
    pub fn flips(&self, body: &Body, id: FaceId, e: &EdgeGeom, ends: [Option<Point>; 2]) -> Flips {
        match self.turn {
            Turn::Front => return Flips { start: true, at: SmallVec::new() },
            Turn::Back => return Flips::default(),
            Turn::Both => {}
        }
        let s = &body.face(id).surface;
        let foot = Cell::new(None);
        let g = |t: f64| {
            let mut f = foot.get();
            let h = self.height(s, e.curve.eval(t), &mut f);
            foot.set(f);
            h
        };
        let (mut t0, mut t1) = (e.t0, e.t1);
        let mut turning = Params::new();
        self.turning(s, e, &g, &mut turning);
        // There is no normal in the tip of a cone. The edge decides for itself a
        // little way from it.
        let tip = |p: Point| s.singular_points().iter().any(|q| q.dist(p) < 10.0 * TOL);
        let conic = !matches!(s, Surface::Sphere { .. });
        let mut known = [None; 2];
        for k in 0..2 {
            let Some(p) = ends[k] else { continue };
            if conic && tip(p) {
                let step = 1e-3 * (e.t1 - e.t0);
                if k == 0 { t0 += step } else { t1 -= step }
            } else {
                known[k] = Some(self.height(s, p, &mut None) > 0.0);
            }
        }
        turning.retain(|t| *t > t0 && *t < t1);
        turning.sort_unstable_by(f64::total_cmp);
        let first = g(t0);
        let start = known[0].unwrap_or(first > 0.0);
        let mut at = SmallVec::new();
        if (first > 0.0) != start {
            at.push(e.t0);
        }
        let mut last = (t0, first);
        for t in turning.into_iter().chain([t1]) {
            let h = g(t);
            if (h > 0.0) != (last.1 > 0.0) {
                at.push(find_root(g, last.0, last.1, t, h));
            }
            last = (t, h);
        }
        let end = match ends[1] {
            None => start,
            Some(_) => known[1].unwrap_or(last.1 > 0.0),
        };
        if (last.1 > 0.0) != end {
            at.push(e.t1);
        }
        let out = Flips { start, at };
        if std::env::var("TRACE").is_ok() {
            for k in 0..4000 {
                let t = e.t0 + (e.t1 - e.t0) * (k as f64 + 0.5) / 4000.0;
                let h = self.height(s, e.curve.eval(t), &mut None);
                if (h > 0.0) != out.front(t) && h.abs() > 1e-9 { eprintln!("FLIP {id:?} t {t} of {}..{} h {h:e} flips {out:?}", e.t0, e.t1); break; }
            }
        }
        out
    }

    /// Places between which the height only rises or only falls along an edge.
    fn turning(&self, s: &Surface, e: &EdgeGeom, g: &impl Fn(f64) -> f64, out: &mut Params) {
        let linear = match (s, &e.curve) {
            (Surface::Torus { f, major, minor }, Curve::Circle { f: c, r }) => {
                let q = c.o - f.o;
                let (up, off) = (q.dot(f.z).abs(), q.reject(f.z).norm());
                let along = c.z.cross(f.z).norm() < 1e-9 && off < 1e-9 * major;
                let round = c.z.dot(f.z).abs() < 1e-9
                    && up < 1e-9 * major
                    && (off - major).abs() < 1e-9 * major
                    && (r - minor).abs() < 1e-9 * major
                    && c.z.dot(q).abs() < 1e-9 * major * major;
                along || round
            }
            (Surface::Torus { .. } | Surface::Nurbs(_), _) => false,
            (_, Curve::Section(_) | Curve::Nurbs(_)) => false,
            _ => true,
        };
        if linear {
            let h = |p: Point| self.height(s, p, &mut None);
            *out = e.curve.turning_params(h, 1, e.t0, e.t1, 0.0);
            return;
        }
        let mut cuts: SmallVec<[f64; 32]> = SmallVec::new();
        e.curve.smooth_cuts(e.t0, e.t1, &mut cuts);
        // The direction in which the height grows, where that is the same everywhere.
        let grows = match s {
            Surface::Cylinder { f, .. } => Some(self.w.reject(f.z)),
            Surface::Cone { f, sin, cos, .. } => {
                Some(self.w.reject(f.z) * *cos - f.z * (sin * sin / cos * self.w.dot(f.z)))
            }
            Surface::Sphere { .. } => Some(self.w),
            _ => None,
        };
        let size = match s {
            Surface::Nurbs(_) => 1.0,
            Surface::Torus { minor, .. } => *minor,
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
            _ => e.bbox.diagonal(),
        };
        for c in cuts.windows(2) {
            if let Some(d) = grows {
                let [a, b] = [c[0], c[1]].map(|t| e.curve.tangent(t));
                let turn = 1.5 * a.angle(b) + 1e-6;
                let (x, y) = (a.dot(d), b.dot(d));
                if x * y > 0.0 && x.abs().min(y.abs()) > turn * d.norm() {
                    out.push(c[1]);
                    continue;
                }
            }
            turning_points_of(g, c[0], c[1], 1e-10 * size, out);
            out.push(c[1]);
        }
    }
}
