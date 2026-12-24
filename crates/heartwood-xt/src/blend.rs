//! Surfaces that a ball leaves behind when it rolls along two others.
//!
//! When its centre moves on a line or a circle, the surface is a cylinder or a
//! ring. Else it has no formula. Then the ball is placed so that it touches both
//! surfaces, at as many places as it takes for a spline to follow the arcs
//! between the points where it does.

use crate::curve::{RESOLUTION, through};
use crate::error::{ErrorKind, Result};
use crate::file::Node;
use crate::surface::{CLOSE, Fitted, Geometry};
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface, Spacing};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, Point, Vec3, sin_cos};
use heartwood_step::given::SurfaceIn;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// How far the surface goes on beyond the face, as a part of its size.
const MARGIN: f64 = 0.02;
/// A blend that a spline cannot follow this closely, in millimetres, is refused.
const LOOSE: f64 = 1e-4;

pub struct Blend {
    /// The cylinder or ring that it is.
    exact: Option<Surface>,
    /// Nothing if one of the two surfaces cannot be had.
    ball: Option<Ball>,
}

/// A ball between two surfaces.
struct Ball {
    r: f64,
    sides: [Surface; 2],
    /// The distances of its centre from them, which have signs.
    at: [f64; 2],
    /// The path of the centre, smooth in its first four derivatives.
    path: NurbsCurve,
    closed: bool,
}

/// The ball in one place.
#[derive(Clone, Copy)]
struct Touch {
    centre: Point,
    /// Where it touches the two surfaces.
    feet: [Point; 2],
}

/// The ring or cylinder that a ball leaves when its centre moves on a line or
/// circle.
fn simple(spine: &Curve, r: f64) -> std::result::Result<Option<Surface>, &'static str> {
    Ok(match spine {
        Curve::Line { o, d } => Some(Surface::Cylinder { f: Frame::from_z(*o, *d), r }),
        Curve::Circle { f, r: major } => {
            let r = if (r - major).abs() < 1e-9 * major { *major } else { r };
            if r > *major {
                return Err("a ball that rolls around a circle smaller than itself is not supported");
            }
            Some(Surface::Torus { f: *f, major: *major, minor: r })
        }
        _ => None,
    })
}

/// Moves a point within a plane until it has the distances `at` from both
/// surfaces.
fn touch(sides: &[Surface; 2], at: [f64; 2], guess: Point, across: Vec3) -> Option<Touch> {
    let mut c = guess;
    for _ in 0..30 {
        let near = [sides[0].near(c), sides[1].near(c)];
        let miss = [at[0] - near[0].0, at[1] - near[1].0];
        if miss[0].abs().max(miss[1].abs()) < 1e-10 * (1.0 + at[0].abs()) {
            let feet = [0, 1].map(|i| c - near[i].1 * near[i].0);
            return Some(Touch { centre: c, feet });
        }
        let (m, n) = (near[0].1, near[1].1);
        let det = m.dot(n.cross(across));
        if !(det.abs() > 1e-6) {
            return None;
        }
        let step = (n.cross(across) * miss[0] + across.cross(m) * miss[1]) / det;
        // A long step says that the ball was not near a place where it fits.
        if !(step.norm() < 4.0 * at[0].abs()) {
            return None;
        }
        c = c + step;
    }
    None
}

impl Ball {
    fn new(sides: [Surface; 2], r: f64, points: &[Point], closed: bool) -> Option<Ball> {
        let at = [0, 1].map(|i| r * sides[i].dist(points[0]).signum());
        // The centres in the file have to be those of balls that touch.
        let fits = |p: &Point| (0..2).all(|i| (sides[i].dist(*p) - at[i]).abs() < 1e-3 * r + RESOLUTION);
        if !points.iter().all(fits) {
            return None;
        }
        let along = crate::curve::directions(points, closed)?;
        let guide = through(points, &along, closed)?;
        // Points on the path itself, more of them until a smooth curve stays close.
        let mut each = 2;
        loop {
            let mut centres = Vec::new();
            for w in guide.breaks().windows(2) {
                for i in 0..each {
                    let (p, d) = guide.d1(w[0] + (w[1] - w[0]) * i as f64 / each as f64);
                    centres.push(touch(&sides, at, p, d.try_unit()?)?.centre);
                }
            }
            if closed {
                centres.push(centres[0]);
            } else {
                let (p, d) = guide.d1(guide.domain().1);
                centres.push(touch(&sides, at, p, d.try_unit()?)?.centre);
            }
            let along = crate::curve::directions(&centres, closed)?;
            let ends = (Some(along[0]), Some(along[along.len() - 1]));
            let path = NurbsCurve::interpolate(&centres, 5, Spacing::Chord, ends).ok()?;
            let mut off = 0.0f64;
            for w in path.breaks().windows(2) {
                let (p, d) = path.d1(0.5 * (w[0] + w[1]));
                off = off.max(touch(&sides, at, p, d.try_unit()?)?.centre.dist(p));
            }
            if off < 1e-3 * r || each >= 16 {
                return (off < 0.05 * r).then_some(Ball { r, sides, at, path, closed });
            }
            each *= 2;
        }
    }

    /// The ball where its path has the parameter `u`, or straight on beyond the
    /// ends of the path.
    fn place(&self, u: f64) -> Option<Touch> {
        let (lo, hi) = self.path.domain();
        let t = u.clamp(lo, hi);
        let (p, d) = self.path.d1(t);
        touch(&self.sides, self.at, p + d * (u - t), d.try_unit()?)
    }

    /// The point where the ball touches the surface that `p` is close to.
    fn contact(&self, p: Point, along: Vec3) -> Option<Point> {
        let off = [0, 1].map(|i| self.sides[i].dist(p).abs());
        let i = if off[0] <= off[1] { 0 } else { 1 };
        let q = self.sides[i].closest(p);
        let c = q + self.sides[i].normal(q) * self.at[i];
        // Seen across the edge, not across the path, to come out close to `p`.
        Some(touch(&self.sides, self.at, c, along)?.feet[i])
    }

    /// A point of the arc between the contacts, from 0 at the first to 1 at the
    /// second.
    fn arc(&self, t: &Touch, v: f64) -> Option<Point> {
        let [a, b] = t.feet.map(|q| (q - t.centre) / self.r);
        let angle = a.angle(b);
        let across = b.reject(a).try_unit()?;
        let (s, c) = sin_cos(v * angle);
        Some(t.centre + (a * c + across * s) * self.r)
    }

    fn fitted(&self, points: &[Point]) -> std::result::Result<Fitted, String> {
        let (lo, hi) = self.path.domain();
        let mut range = (lo, hi);
        if !self.closed && !points.is_empty() {
            let at = points.iter().map(|&p| self.path.project(p, None, (lo, hi)));
            let far = at.fold((hi, lo), |r, t| (r.0.min(t), r.1.max(t)));
            let more = MARGIN * (far.1 - far.0);
            if !(more > 0.0) {
                return Err("the face on this blend has no length".into());
            }
            range = (far.0 - more, far.1 + more);
            // Beyond the ends of a surface the ball may find no place.
            for (end, inner) in [(&mut range.0, far.0), (&mut range.1, far.1)] {
                if self.place(*end).is_none() {
                    *end = inner;
                }
            }
        }
        let known: RefCell<HashMap<u64, Option<Touch>>> = RefCell::default();
        let lost = std::cell::Cell::new(false);
        let at = |u: f64, v: f64| {
            let t = *known.borrow_mut().entry(u.to_bits()).or_insert_with(|| self.place(u));
            t.and_then(|t| self.arc(&t, v)).unwrap_or_else(|| {
                lost.set(true);
                points.first().copied().unwrap_or(Vec3::ZERO)
            })
        };
        let across = (-MARGIN, 1.0 + MARGIN);
        let tried = at(range.0, 0.5).dist(at(range.1, 0.5));
        let none = || "the ball of this blend finds no place between its surfaces".to_string();
        if lost.get() || !tried.is_finite() {
            return Err(none());
        }
        let made = NurbsSurface::approximate(at, range, across, 5, CLOSE);
        if lost.get() {
            return Err(none());
        }
        let (s, report) = made.map_err(|e| format!("this blend cannot be followed: {e}"))?;
        if !(report.max_error <= LOOSE) {
            let m = format!("a spline follows this blend only within {:.1e} mm", report.max_error);
            return Err(m);
        }
        let (u, v) = (0.5 * (range.0 + range.1), 0.5);
        let t = self.place(u).ok_or_else(none)?;
        let same = s.normal(u, v).dot(s.eval(u, v) - t.centre) > 0.0;
        let surface = SurfaceIn::Patch(Arc::new(s));
        Ok(Fitted { surface, same, off: report.max_error })
    }
}

impl Blend {
    /// The cylinder or ring that it is.
    pub fn surface(&self) -> Option<&Surface> {
        self.exact.as_ref()
    }

    /// A surface with the normal that points away from the centre of the ball.
    pub fn fitted(&self, points: &[Point]) -> std::result::Result<Fitted, String> {
        if let Some(s) = &self.exact {
            let surface = SurfaceIn::Exact { surface: s.clone(), same: true };
            return Ok(Fitted { surface, same: true, off: 0.0 });
        }
        let ball = self.ball.as_ref();
        ball.ok_or("the two surfaces of this blend are not supported")?.fitted(points)
    }

    /// The point near `p` where the ball touches one of its surfaces.
    pub fn contact(&self, p: Point, along: Vec3) -> Option<Point> {
        self.ball.as_ref()?.contact(p, along)
    }
}

impl<'f> Geometry<'f> {
    pub fn blend(&self, n: Node<'f>, depth: u32) -> Result<Blend> {
        let unsupported = |m: &str| n.error(ErrorKind::Unsupported, m);
        if n.letter("blend_type") != b'R' {
            return Err(unsupported("blends along an edge that stays are not supported"));
        }
        let range = n.list("range");
        let r = range.first().copied().unwrap_or(0.0).abs() * 1e3;
        let same = range.len() == 2 && (range[0].abs() - range[1].abs()).abs() * 1e3 < 1e-9;
        if !same || !n.list("thumb_weight").iter().all(|&w| w == 1.0) {
            return Err(unsupported("only blends of a ball with a fixed radius are supported"));
        }
        if !(r > 1e-9) {
            return Err(n.error(ErrorKind::Value, "the radius of this blend is missing"));
        }
        let spine = n.need("spine")?;
        let curve = self.curve(spine, depth + 1)?;
        let exact = simple(&curve, r).map_err(unsupported)?;
        let points = match &curve {
            Curve::Nurbs(c) => c.breaks().iter().map(|&t| c.eval(t)).collect(),
            Curve::Circle { .. } => {
                let turn = |i: usize| curve.eval(std::f64::consts::TAU * (i % 16) as f64 / 16.0);
                (0..=16).map(turn).collect()
            }
            Curve::Line { .. } => Vec::new(),
            _ => return Err(unsupported("the path of the ball has a shape that is not supported")),
        };
        // An exact blend needs the ball for its edges only, and lines need no help.
        let ball = if points.len() < 2 {
            None
        } else {
            self.spend(n, 64 * points.len())?;
            let closed = points[0] == points[points.len() - 1];
            let side = |i: usize| {
                let s = n.need_at("surface", i).ok()?;
                self.reaching(s, &points, depth + 1)
            };
            match (side(0), side(1)) {
                (Some(a), Some(b)) => Ball::new([a, b], r, &points, closed),
                _ => None,
            }
        };
        if exact.is_none() && ball.is_none() {
            return Err(unsupported("the ball of this blend does not touch its two surfaces"));
        }
        Ok(Blend { exact, ball })
    }

    /// A surface of the kernel that reaches some points.
    fn reaching(&self, n: Node<'f>, points: &[Point], depth: u32) -> Option<Surface> {
        if let Some(s) = self.kernel_surface(n, depth) {
            return Some(s);
        }
        match self.surface(n, depth).ok()?.fitted(points).ok()?.surface {
            SurfaceIn::Exact { surface, .. } => Some(surface),
            SurfaceIn::Patch(s) => Surface::nurbs(&s).ok(),
            SurfaceIn::Swept(s) => Surface::nurbs(&s.patch(points).ok()?).ok(),
        }
    }
}
