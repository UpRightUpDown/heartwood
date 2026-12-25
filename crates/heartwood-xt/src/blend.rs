//! Surfaces that a ball leaves behind when it rolls along two others.
//!
//! When its centre moves on a line or a circle, the surface is a cylinder or a
//! ring. Else it has no formula. Then the ball is placed so that it touches both
//! surfaces, at as many places as it takes for a spline to follow the arcs
//! between the points where it does.

use crate::curve::{RESOLUTION, through};
use crate::error::{ErrorKind, Result};
use crate::file::Node;
use crate::surface::{Fitted, Geometry};
use heartwood::TOL;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface, Spacing};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, Point, Vec3, sin_cos};
use heartwood_step::given::SurfaceIn;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

/// How far the surface goes on beyond the face, as a part of its size.
const MARGIN: f64 = 0.02;
/// How close a spline has to come to the true surface, in millimetres. The first is
/// a hundredth of the tolerance of the kernel, and the others are for blends whose
/// path is not smooth enough for that.
const CLOSER: [f64; 3] = [0.01 * TOL, 1e-7, 0.1 * LOOSE];
/// A blend that a spline cannot follow this closely is refused.
const LOOSE: f64 = 1e-4;
const DEGREE: usize = 7;
/// How far the path that numbers the places may be from the centres themselves, as a
/// part of the radius. The places are then moved to where they belong, so this only
/// keeps the numbering smooth.
const SMOOTH: f64 = 1e-6;
/// The ball is put into no more places than this for one spline.
const PLACES: usize = 300;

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
                return Err(
                    "a ball that rolls around a circle smaller than itself is not supported",
                );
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
        c += step;
    }
    None
}

impl Ball {
    fn new(sides: [Surface; 2], r: f64, points: &[Point], closed: bool) -> Option<Ball> {
        let middle = points[points.len() / 2];
        let at = [0, 1].map(|i| r * sides[i].dist(middle).signum());
        // The centres in the file have to be those of balls that touch. The path can go
        // on beyond the end of a surface, where nothing is left to touch.
        let fits =
            |p: &Point| (0..2).all(|i| (sides[i].dist(*p) - at[i]).abs() < 1e-3 * r + RESOLUTION);
        let runs = points.split(|p| !fits(p));
        let run = runs.max_by_key(|run| run.len()).filter(|run| run.len() > 1)?;
        let closed = closed && run.len() == points.len();
        let points = run;
        let along = crate::curve::directions(points, closed)?;
        let guide = through(points, &along, closed)?;
        // Points on the path itself, and more of them where a smooth curve through
        // them strays from it.
        let place = |t: f64| {
            let (p, d) = guide.d1(t);
            Some(touch(&sides, at, p, d.try_unit()?)?.centre)
        };
        let mut known: Vec<(f64, Point)> = Vec::new();
        for w in guide.breaks().windows(2) {
            for t in [w[0], 0.5 * (w[0] + w[1])] {
                known.push((t, place(t)?));
            }
        }
        let end = guide.domain().1;
        known.push((end, if closed { known[0].1 } else { place(end)? }));
        loop {
            let centres: Vec<Point> = known.iter().map(|k| k.1).collect();
            let along = crate::curve::directions(&centres, closed)?;
            let ends = (Some(along[0]), Some(along[along.len() - 1]));
            let path = NurbsCurve::interpolate(&centres, 5, Spacing::Chord, ends).ok()?;
            let (mut from, mut off) = (0.0, 0.0f64);
            let mut more = Vec::with_capacity(2 * known.len());
            for w in known.windows(2) {
                let to = from + w[0].1.dist(w[1].1);
                let (p, d) = path.d1(0.5 * (from + to));
                let t = d.try_unit().and_then(|d| touch(&sides, at, p, d));
                let miss = t.map_or(f64::INFINITY, |t| t.centre.dist(p));
                off = off.max(miss);
                more.push(w[0]);
                if miss > SMOOTH * r {
                    let t = 0.5 * (w[0].0 + w[1].0);
                    more.push((t, place(t)?));
                }
                from = to;
            }
            if off <= SMOOTH * r || more.len() > PLACES {
                return (off < 0.05 * r).then_some(Ball { r, sides, at, path, closed });
            }
            more.push((end, known[known.len() - 1].1));
            known = more;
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
        let mut face = (lo, hi);
        if !self.closed && !points.is_empty() {
            let at = points.iter().map(|&p| self.path.project(p, None, (lo, hi)));
            face = at.fold((hi, lo), |r, t| (r.0.min(t), r.1.max(t)));
        }
        if !(face.1 > face.0) {
            return Err("the face on this blend has no length".into());
        }
        // Beyond the ends of a surface the ball may find no place.
        for margin in [MARGIN, 0.1 * MARGIN, 0.0] {
            let more = if self.closed { 0.0 } else { margin * (face.1 - face.0) };
            for close in CLOSER {
                match self.spline((face.0 - more, face.1 + more), close)? {
                    Tried::Done(s) => return Ok(*s),
                    Tried::Rough => {}
                    Tried::Lost => break,
                }
            }
        }
        let m = "a ball cannot be followed between the surfaces of this blend";
        Err(format!("{m} within {LOOSE:.0e} mm"))
    }

    /// A spline for a part of the path that stays as close as asked, or nearly.
    fn spline(&self, range: (f64, f64), close: f64) -> std::result::Result<Tried, String> {
        let known: RefCell<HashMap<u64, Option<Touch>>> = RefCell::default();
        let lost = Cell::new(false);
        let many = Cell::new(false);
        let at = |u: f64, v: f64| {
            many.set(many.get() || known.borrow().len() > PLACES);
            if !lost.get() && !many.get() {
                let t = *known.borrow_mut().entry(u.to_bits()).or_insert_with(|| self.place(u));
                if let Some(p) = t.and_then(|t| self.arc(&t, v)) {
                    return p;
                }
                lost.set(true);
            }
            Vec3::new(u, v, 0.0)
        };
        let across = (-MARGIN, 1.0 + MARGIN);
        let made = NurbsSurface::approximate(at, range, across, DEGREE, close);
        if lost.get() {
            return Ok(Tried::Lost);
        }
        if many.get() {
            return Ok(Tried::Rough);
        }
        let Ok((s, report)) = made else { return Ok(Tried::Rough) };
        if !(report.max_error <= 10.0 * close) {
            return Ok(Tried::Rough);
        }
        let (u, v) = (0.5 * (range.0 + range.1), 0.5);
        let Some(t) = self.place(u) else { return Ok(Tried::Lost) };
        let same = s.normal(u, v).dot(s.eval(u, v) - t.centre) > 0.0;
        let surface = SurfaceIn::Patch(Arc::new(s));
        Ok(Tried::Done(Box::new(Fitted { surface, same, off: report.max_error })))
    }
}

/// What became of a spline.
enum Tried {
    Done(Box<Fitted>),
    Rough,
    /// The ball found no place somewhere.
    Lost,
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
            // The surfaces have to reach everything that the ball does.
            let steps = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| d * (1.5 * r));
            let round = |&p: &Point| steps.into_iter().flat_map(move |d| [p + d, p - d]);
            let near: Vec<Point> = points.iter().flat_map(round).collect();
            let side = |i: usize| {
                let s = n.need_at("surface", i).ok()?;
                self.reaching(s, &near, depth + 1)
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
