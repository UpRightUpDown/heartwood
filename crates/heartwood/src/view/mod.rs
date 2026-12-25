//! Drawings: the edges and outlines of bodies as lines in a plane, each cut into the
//! parts that are visible and those that are hidden.
//!
//! ```
//! use heartwood::math::{Frame, vec::vec3};
//! use heartwood::primitives::cylinder;
//! use heartwood::view::{Options, View, draw, svg};
//!
//! let rod = cylinder(&Frame::WORLD, 2.0, 5.0);
//! let drawing = draw(&[rod.into()], &View::ISO, &Options::default()).unwrap();
//! // Two outlines, the round edge on top, and the one below in two halves.
//! assert_eq!(drawing.lines.len(), 5);
//! assert_eq!(drawing.lines.iter().filter(|l| !l.visible).count(), 1);
//! let page = svg(&drawing);
//! ```
//!
//! # How it works
//!
//! 1. `look` says which part of each face turns towards the viewer, and `rim` finds the
//!    curves inside the faces where that changes: the outlines. On free-form surfaces
//!    `contour` finds them with proof.
//! 2. `scene` cuts all edges and outlines into pieces that have no cusp in the picture
//!    and the same sheets of the front beside them.
//! 3. `arc` finds where the pictures of two pieces cross, touch or fall onto each other.
//!    A tree of boxes leaves only pairs that are close.
//! 4. `see` counts the sheets in front of each piece once and carries the number along.
//! 5. `merge` lets one line stand for all that fall onto it.
//!
//! The research behind it is in `docs/research/19-drawings.md`.

mod arc;
mod contour;
mod eye;
mod look;
mod merge;
mod page;
mod pierce;
mod rim;
mod scene;
mod see;
#[cfg(test)]
mod tests;

pub use page::{dxf, svg};
pub use rim::{FreeRim, Path, Rim, Ring};

use crate::geom::Curve;
use crate::geom::nurbs::NurbsCurve;
use crate::math::vec::{vec2, vec3};
use crate::math::{Aabb, Frame, Point, Transform, Vec2, Vec3, atan2, sin_cos};
use crate::topo::{EdgeId, FaceId};
use crate::{Placed, REACH, TOL, par};
use arc::{Form, Found, Lap, axes};
use scene::Scene;
use std::f64::consts::TAU;
use std::fmt;

/// From where to look. The view is parallel: all lines of sight have one direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Where the viewer looks, of any length.
    pub direction: Vec3,
    /// What is upwards in the picture. When it runs along the view, a direction is chosen
    /// that is the same every time.
    pub up: Vec3,
}

impl View {
    /// From the front: `x` to the right and `z` upwards.
    pub const FRONT: View = View { direction: vec3(0.0, 1.0, 0.0), up: Vec3::Z };
    pub const BACK: View = View { direction: vec3(0.0, -1.0, 0.0), up: Vec3::Z };
    /// From the right side of the front: `y` to the right and `z` upwards.
    pub const RIGHT: View = View { direction: vec3(-1.0, 0.0, 0.0), up: Vec3::Z };
    pub const LEFT: View = View { direction: vec3(1.0, 0.0, 0.0), up: Vec3::Z };
    /// From above: `x` to the right and `y` upwards.
    pub const TOP: View = View { direction: vec3(0.0, 0.0, -1.0), up: Vec3::Y };
    pub const BOTTOM: View = View { direction: vec3(0.0, 0.0, 1.0), up: Vec3::Y };
    /// From the front, the right and above, with equal angles to all axes.
    pub const ISO: View = View { direction: vec3(-1.0, 1.0, -1.0), up: Vec3::Z };

    /// A view along a direction with `z` upwards.
    pub fn along(direction: Vec3) -> View {
        View { direction, up: Vec3::Z }
    }

    /// The axes of the picture in space: `x` to the right, `y` upwards and `z` towards
    /// the viewer. `None` for a direction without length.
    pub fn frame(&self) -> Option<Frame> {
        let z = -self.direction.try_unit()?;
        let up = if self.up.is_finite() { self.up } else { Vec3::ZERO };
        let up = [up, Vec3::Y, Vec3::X]
            .into_iter()
            .find(|u| u.reject(z).norm() > 1e-6 * u.norm().max(1e-300))?;
        let y = up.reject(z).unit();
        Some(Frame { o: Vec3::ZERO, x: y.cross(z), y, z })
    }
}

/// What a line of a drawing shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// An edge at which two faces meet at an angle.
    Sharp,
    /// Where a surface turns away from the viewer. This can be in the middle of a face or
    /// along a smooth edge.
    Outline,
    /// An edge at which one face goes on smoothly into the next.
    Smooth,
}

/// What a line comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum From {
    Edge(EdgeId),
    /// An outline inside a face.
    Face(FaceId),
}

/// The shape of a line in the plane of the picture.
#[derive(Clone, Debug)]
pub enum Shape {
    Segment {
        a: Vec2,
        b: Vec2,
    },
    /// `center + radius (cos t, sin t)` from `a0` to `a1`. It runs clockwise when `a1` is
    /// less than `a0`. A whole circle runs over 2π.
    Arc {
        center: Vec2,
        radius: f64,
        a0: f64,
        a1: f64,
    },
    /// `center + major cos t + minor sin t`, where `minor` is `major` turned to the left by
    /// a quarter and made shorter by `ratio`.
    Ellipse {
        center: Vec2,
        major: Vec2,
        ratio: f64,
        a0: f64,
        a1: f64,
    },
    /// An exact spline in the plane, with `z` zero everywhere.
    Spline(NurbsCurve),
    /// Points on the exact line. Straight lines between them stay within the tolerance that
    /// was asked for.
    Points(Vec<Vec2>),
}

/// A line of a drawing, or a part of one that is visible or hidden as a whole.
#[derive(Clone, Debug)]
pub struct Line {
    pub shape: Shape,
    pub visible: bool,
    pub kind: Kind,
    /// The body that it belongs to, by its place in the list.
    pub body: usize,
    pub from: From,
    /// The exact curve in the coordinates of the body that the copies share.
    pub path: Path,
    /// The part of the curve that the line shows. For a curve that closes on itself, `t1`
    /// can lie beyond one period.
    pub t0: f64,
    pub t1: f64,
}

/// The lines that show some bodies from one side.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub lines: Vec<Line>,
    /// The axes of the picture. A point `p` of space is at `(p·x, p·y)`.
    pub frame: Frame,
    /// Where each body stands.
    places: Vec<Transform>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How far straight lines between points may be from a curve that is no line, arc,
    /// ellipse or spline.
    pub tolerance: f64,
    /// Whether to report hidden lines.
    pub hidden: bool,
    /// Whether to report edges where faces go on smoothly.
    pub smooth: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { tolerance: 0.01, hidden: true, smooth: true }
    }
}

/// Why there is no drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawError {
    /// The direction of view has no length or is not a number.
    Direction,
    /// The tolerance is not a positive number.
    Tolerance,
    /// A body is too far from the origin.
    TooFar { body: usize },
    /// An edge does not have two faces that run along it in opposite directions, so the
    /// body is no solid.
    Open { body: usize, edge: EdgeId },
    /// The outline of a face could not be worked out with certainty.
    Outline { body: usize, face: FaceId },
    /// Two ways to count what lies in front of a line did not agree near this point of the
    /// body, or none of them gave an answer.
    Unclear { body: usize, at: Point },
}

impl fmt::Display for DrawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DrawError::Direction => write!(f, "the direction of view has no length"),
            DrawError::Tolerance => write!(f, "the tolerance has to be a positive number"),
            DrawError::TooFar { body } => {
                write!(f, "body {body} reaches farther than 10 km from the origin")
            }
            DrawError::Open { body, edge } => {
                write!(f, "body {body} is not a solid, because edge {} is open", edge.0)
            }
            DrawError::Outline { body, face } => write!(
                f,
                "the outline of face {} of body {body} could not be worked out with certainty",
                face.0
            ),
            DrawError::Unclear { body, at } => write!(
                f,
                "it is not certain what is visible of body {body} around ({}, {}, {})",
                at.x, at.y, at.z
            ),
        }
    }
}

impl std::error::Error for DrawError {}

#[inline]
fn flat(p: Vec3) -> Vec2 {
    vec2(p.x, p.y)
}

/// Draws bodies as seen from one side.
///
/// The bodies hide each other. They may touch, and they may reach into each other. Where
/// they do, the visible parts are right, but the curve where one goes into the other is no
/// edge of any of them, so it is not drawn. Unite them first to have it.
///
/// Lines that fall onto each other within the tolerance of the kernel are reported once. A
/// visible line comes before a hidden one, a sharp edge before an outline and an outline
/// before a smooth edge, a line closer to the viewer before one behind it, and an earlier
/// body or edge before a later one. Edges that are seen as a point are left out.
///
/// The lines come in the order of the bodies. Those of a body come from its edges first
/// and then from its faces, in the order of their numbers.
///
/// Refuses when a body is not a closed solid, and when it cannot be sure about a line.
pub fn draw(bodies: &[Placed], view: &View, opt: &Options) -> Result<Drawing, DrawError> {
    let frame = view.frame().ok_or(DrawError::Direction)?;
    if !(opt.tolerance > 0.0 && opt.tolerance.is_finite()) {
        return Err(DrawError::Tolerance);
    }
    if let Some(body) = bodies.iter().position(|b| {
        let b = b.around();
        !b.is_empty() && !(b.max_abs() <= 1.01 * REACH)
    }) {
        return Err(DrawError::TooFar { body });
    }
    let mut out =
        Drawing { lines: Vec::new(), frame, places: bodies.iter().map(|b| *b.at()).collect() };
    let (around, size) = scene::extent(bodies);
    if around.is_empty() {
        return Ok(out);
    }
    // Measured from the middle of the bodies, the numbers have more digits to spare.
    let picture = frame.at(around.center());
    let scene = scene::build(bodies, &picture, size)?;
    let (events, laps) = meetings(&scene);
    let events = ByArc::new(events, scene.arcs.len(), |e| e.arc);
    let laps = ByArc::new(laps, scene.arcs.len(), |l| l.arc);

    let sky = see::Sky::new(&scene);
    let ids: Vec<u32> = (0..scene.sources.len() as u32).collect();
    let seen = par::map(&ids, 4_000, |i| {
        let arcs = scene.sources[*i as usize].arcs.clone();
        see::stretches(&scene, &sky, arcs, |a| events.of(a), |a| laps.of(a))
    });
    let mut all = Vec::with_capacity(scene.arcs.len());
    for s in seen {
        all.extend(s?);
    }
    let origin = vec2(around.center().dot(frame.x), around.center().dot(frame.y));
    // Below this, more points say nothing more about the picture, and there would be a lot.
    let opt = &Options { tolerance: opt.tolerance.max(1e-7 * size), ..*opt };
    let lines = par::map(&ids, 2_000, |i| finish(&scene, opt, *i, &laps, &all, origin));
    out.lines = lines.into_iter().flatten().collect();
    Ok(out)
}

/// Things that belong to pieces, sorted by them.
struct ByArc<T> {
    items: Vec<T>,
    from: Vec<u32>,
}

impl<T: Copy> ByArc<T> {
    fn new(items: Vec<T>, arcs: usize, of: impl Fn(&T) -> u32) -> ByArc<T> {
        let mut from = vec![0u32; arcs + 2];
        items.iter().for_each(|x| from[of(x) as usize + 2] += 1);
        for i in 2..from.len() {
            from[i] += from[i - 1];
        }
        let Some(first) = items.first() else { return ByArc { items, from } };
        let mut out = vec![*first; items.len()];
        for x in &items {
            let at = &mut from[of(x) as usize + 1];
            out[*at as usize] = *x;
            *at += 1;
        }
        ByArc { items: out, from }
    }
    fn of(&self, arc: u32) -> &[T] {
        &self.items[self.from[arc as usize] as usize..self.from[arc as usize + 1] as usize]
    }
}

/// Everything that happens where the pictures of two pieces meet.
fn meetings(scene: &Scene) -> (Vec<arc::Event>, Vec<Lap>) {
    let arcs = &scene.arcs;
    // The heights play no part in this search.
    let low =
        |b: &Aabb| Aabb { min: vec3(b.min.x, b.min.y, 0.0), max: vec3(b.max.x, b.max.y, 0.0) };
    let items = arcs.iter().enumerate().map(|(i, a)| (low(&a.bbox), i as u32)).collect();
    let tree = crate::bvh::Bvh::new(items);
    // In blocks, as each block has lists of its own.
    let blocks: Vec<(u32, u32)> =
        (0..arcs.len() as u32).step_by(64).map(|i| (i, (i + 64).min(arcs.len() as u32))).collect();
    let found = par::map(&blocks, 60_000, |&(from, to)| {
        let mut out = Found::default();
        let mut near = Vec::new();
        for i in from..to {
            let a = &arcs[i as usize];
            let b = low(&a.bbox);
            near.clear();
            tree.visit(
                |x| x.overlaps(&b) && !a.misses(x),
                |j| {
                    if j > i {
                        near.push(j);
                    }
                },
            );
            near.iter().for_each(|j| arc::meet(arcs, i, *j, &mut out));
        }
        out
    });
    let (mut events, mut laps) = (Vec::new(), Vec::new());
    for f in found {
        events.extend(f.events);
        laps.extend(f.laps);
    }
    pierce::stops(scene, &mut events);
    (events, laps)
}

/// The lines of one curve.
fn finish(
    scene: &Scene,
    opt: &Options,
    i: u32,
    laps: &ByArc<Lap>,
    seen: &[Vec<see::Stretch>],
    origin: Vec2,
) -> Vec<Line> {
    let source = &scene.sources[i as usize];
    let mut parts: Vec<(f64, f64, bool, Kind, u32)> = Vec::new();
    let mut joins = false;
    for a in source.arcs.clone() {
        let kind = merge::kind(scene, a);
        let arc = &scene.arcs[a as usize];
        for d in merge::drawn(scene, opt, a, laps.of(a), seen) {
            match parts.last_mut() {
                // A line does not end where only what lies beside it changes.
                Some(l)
                    if l.1 == d.t0 && l.2 == d.visible && l.3 == kind && (l.4 == a || joins) =>
                {
                    (l.1, l.4) = (d.t1, a);
                }
                _ => parts.push((d.t0, d.t1, d.visible, kind, a)),
            }
        }
        // Not over a place where the picture turns back.
        let next = scene.arcs.get(a as usize + 1).filter(|_| a + 1 < source.arcs.end);
        joins = arc.goes_on
            || next.is_some_and(|n| {
                n.t0 == arc.t1 && !matches!(arc.form, Form::Flat { .. }) && smooth_on(arc, n)
            });
    }
    // A ring starts anywhere, so what ends there may go on.
    let period = match &source.path {
        Path::Curve(c) => c.period(),
        Path::Rim(_) => None,
    };
    if let (Some(period), [first, .., last]) = (period, &parts[..])
        && (last.1 - first.0 - period).abs() < 1e-9 * period
        && (last.2, last.3) == (first.2, first.3)
        && smooth_on(&scene.arcs[last.4 as usize], &scene.arcs[source.arcs.start as usize])
    {
        let end = first.1 + period;
        parts.remove(0);
        if let Some(l) = parts.last_mut() {
            l.1 = end;
        }
    }
    let part = &scene.parts[source.part as usize];
    // A line shorter than the tolerance is a point.
    let long = |(t0, t1, ..): &(f64, f64, bool, Kind, u32)| {
        let [a, b, c] = [*t0, 0.5 * (t0 + t1), *t1].map(|t| source.path.eval(t));
        a.dist(b) + b.dist(c) > TOL
    };
    parts
        .into_iter()
        .filter(long)
        .map(|(t0, t1, visible, kind, a)| Line {
            shape: shape(
                &source.path,
                &part.eye,
                &scene.arcs[a as usize].form,
                t0,
                t1,
                origin,
                opt.tolerance,
            ),
            visible,
            kind,
            body: source.part as usize,
            from: source.from,
            path: source.path.clone(),
            t0,
            t1,
        })
        .collect()
}

/// Whether the picture goes on straight from the end of one piece to the next.
fn smooth_on(a: &arc::Arc, b: &arc::Arc) -> bool {
    let (u, v) = (a.form.along(a.t1), b.form.along(b.t0));
    let (p, q) = (flat(u), flat(v));
    // Where the picture turns back the line runs along the view.
    let moves = p.norm() > 1e-6 * u.norm() && q.norm() > 1e-6 * v.norm();
    moves && p.dot(q) > 0.9 * p.norm() * q.norm()
}

/// The shape of a line in the picture.
fn shape(path: &Path, eye: &eye::Eye, form: &Form, t0: f64, t1: f64, o: Vec2, tol: f64) -> Shape {
    let at = |t: f64| flat(eye.to(path.eval(t))) + o;
    match form {
        Form::Line { .. } | Form::Flat { .. } => Shape::Segment { a: at(t0), b: at(t1) },
        Form::Round { c, u, v, .. } => round(flat(*c) + o, flat(*u), flat(*v), t0, t1),
        // The picture of a curve on a cylinder that is seen along its axis.
        Form::Free { disc: Some(d), .. } => {
            let center = d.c + o;
            let [p, q] = [t0, t1].map(|t| at(t) - center);
            let start = crate::math::wrap_angle(atan2(p.y, p.x), 0.0);
            // A step over the start by rounding is no turn around the circle.
            let turn = if d.ccw { p.cross(q) } else { q.cross(p) };
            let turn = crate::math::wrap_angle(atan2(turn, p.dot(q)), 1e-3 * TOL / d.r);
            let a1 = start + if d.ccw { turn } else { -turn };
            Shape::Arc { center, radius: d.r, a0: start, a1 }
        }
        Form::Free { .. } if arc::from_side(path, eye) => Shape::Segment { a: at(t0), b: at(t1) },
        Form::Free { .. } => {
            let flat_dir = |d: Vec3| flat(eye.dir(d));
            match path {
                Path::Curve(Curve::Circle { f, r }) => {
                    let (u, v) = (flat_dir(f.x) * *r, flat_dir(f.y) * *r);
                    return round(flat(eye.to(f.o)) + o, u, v, t0, t1);
                }
                Path::Curve(Curve::Ellipse { f, a, b }) => {
                    let (u, v) = (flat_dir(f.x) * *a, flat_dir(f.y) * *b);
                    return round(flat(eye.to(f.o)) + o, u, v, t0, t1);
                }
                _ => {}
            }
            if let Path::Curve(Curve::Nurbs(c)) = path
                && let Some(s) = spline(c, eye, t0, t1, o)
            {
                return Shape::Spline(s);
            }
            Shape::Points(points(path, &at, t0, t1, tol))
        }
    }
}

/// The arc `center + u cos t + v sin t`.
fn round(center: Vec2, u: Vec2, v: Vec2, t0: f64, t1: f64) -> Shape {
    let (long, mid, short) = axes(u, v);
    let (a, b) = (long.norm(), short.norm());
    let ccw = long.cross(short) > 0.0;
    let turn = |x: f64| if ccw { x } else { -x };
    if a - b <= 1e-9 * a.max(1.0) {
        // The angle of the first axis, and then around.
        let start = crate::math::wrap_angle(atan2(u.y, u.x) + turn(t0), 0.0);
        return Shape::Arc { center, radius: 0.5 * (a + b), a0: start, a1: start + turn(t1 - t0) };
    }
    let start = crate::math::wrap_angle(turn(t0 - mid), 0.0);
    Shape::Ellipse { center, major: long, ratio: b / a, a0: start, a1: start + turn(t1 - t0) }
}

/// A free-form curve seen in the plane. Parallel views keep splines what they are.
fn spline(c: &NurbsCurve, eye: &eye::Eye, t0: f64, t1: f64, o: Vec2) -> Option<NurbsCurve> {
    let (a, b) = c.domain();
    let c = if t0 == a && t1 == b { c.clone() } else { c.trimmed(t0, t1).ok()? };
    let net = c.control_points().iter().map(|h| {
        let w = h[3];
        let p = flat(eye.to(vec3(h[0], h[1], h[2]) / w)) + o;
        [p.x * w, p.y * w, 0.0, w]
    });
    NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), net.collect()).ok()
}

/// Points on a curve such that straight lines between them are within `tol` of it.
fn points(path: &Path, at: &impl Fn(f64) -> Vec2, t0: f64, t1: f64, tol: f64) -> Vec<Vec2> {
    let cuts = path.cuts(t0, t1);
    let mut out = vec![at(t0)];
    for w in cuts.windows(2) {
        let mut stack = vec![(w[0], at(w[0]), w[1], at(w[1]), 0)];
        while let Some((a, p, b, q, depth)) = stack.pop() {
            let quarter = |x: f64| {
                let m = at(a + (b - a) * x);
                let e = q - p;
                let k = ((m - p).dot(e) / e.dot(e).max(1e-300)).clamp(0.0, 1.0);
                ((p + e * k) - m).norm()
            };
            // The third of the distance covers what lies between the three places.
            if depth < 16 && quarter(0.5).max(quarter(0.25)).max(quarter(0.75)) > 0.7 * tol {
                let m = 0.5 * (a + b);
                let r = at(m);
                stack.push((m, r, b, q, depth + 1));
                stack.push((a, p, m, r, depth + 1));
                continue;
            }
            out.push(q);
        }
    }
    // Leave out points that change nothing.
    let mut i = 1;
    let mut slim = vec![out[0]];
    while i + 1 < out.len() {
        let (p, m, q) = (slim[slim.len() - 1], out[i], out[i + 1]);
        let e = q - p;
        let k = ((m - p).dot(e) / e.dot(e).max(1e-300)).clamp(0.0, 1.0);
        if ((p + e * k) - m).norm() > 0.02 * tol {
            slim.push(m);
        }
        i += 1;
    }
    slim.extend(out.last().filter(|_| out.len() > 1));
    slim
}

impl Drawing {
    /// The exact point in space that a line shows, from its start at 0 to its end at 1.
    pub fn point(&self, line: &Line, x: f64) -> Point {
        let t = if x == 1.0 { line.t1 } else { line.t0 + (line.t1 - line.t0) * x };
        self.places[line.body].point(line.path.eval(t))
    }

    /// Where a point of space is in the picture.
    pub fn project(&self, p: Point) -> Vec2 {
        vec2(p.dot(self.frame.x), p.dot(self.frame.y))
    }

    /// The lowest and the highest corner of the picture. `None` when it is empty.
    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let mut b = Aabb::EMPTY;
        for l in &self.lines {
            l.shape.outline(0.01, &mut |p| b.add(vec3(p.x, p.y, 0.0)));
        }
        (!b.is_empty()).then(|| (flat(b.min), flat(b.max)))
    }
}

impl Shape {
    /// The place from the start at 0 to the end at 1.
    pub fn at(&self, x: f64) -> Vec2 {
        match self {
            Shape::Segment { a, b } => a.lerp(*b, x),
            Shape::Arc { center, radius, a0, a1 } => {
                let (s, c) = sin_cos(a0 + (a1 - a0) * x);
                *center + vec2(c, s) * *radius
            }
            Shape::Ellipse { center, major, ratio, a0, a1 } => {
                let (s, c) = sin_cos(a0 + (a1 - a0) * x);
                *center + *major * c + vec2(-major.y, major.x) * (ratio * s)
            }
            Shape::Spline(c) => {
                let (a, b) = c.domain();
                flat(c.eval(a + (b - a) * x))
            }
            Shape::Points(p) => {
                let s = x.clamp(0.0, 1.0) * (p.len() - 1) as f64;
                let i = (s as usize).min(p.len().saturating_sub(2));
                p[i].lerp(p[(i + 1).min(p.len() - 1)], s - i as f64)
            }
        }
    }

    /// Calls `f` with points along the shape. Straight lines between them stay within `tol`
    /// of an arc or ellipse, and about so for a spline.
    pub fn outline(&self, tol: f64, f: &mut impl FnMut(Vec2)) {
        let round = |r: f64, turn: f64| {
            let step = 2.0 * crate::math::acos((1.0 - tol / r).clamp(0.0, 1.0));
            (turn.abs() / step.clamp(1e-3, TAU / 8.0)).ceil().clamp(1.0, 1e5) as usize
        };
        let n = match self {
            Shape::Segment { .. } => 1,
            Shape::Arc { radius, a0, a1, .. } => round(*radius, a1 - a0),
            Shape::Ellipse { major, a0, a1, .. } => round(major.norm(), a1 - a0),
            Shape::Spline(c) => {
                let net: Vec<Vec2> =
                    c.control_points().iter().map(|h| vec2(h[0], h[1]) / h[3]).collect();
                let long: f64 = net.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
                let spans = c.breaks().len() as f64;
                ((long / tol).sqrt().min(64.0 * spans) as usize).max(8 * spans as usize)
            }
            Shape::Points(p) => return p.iter().for_each(|p| f(*p)),
        };
        (0..=n).for_each(|i| f(self.at(i as f64 / n as f64)));
    }
}
