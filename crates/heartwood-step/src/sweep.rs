//! Swept surfaces that are none of the analytic ones, as NURBS patches.
//!
//! A file gives such a surface without its ends. How much of it is needed shows
//! only when the edges of the face are known, so it stays a [`Sweep`] until then.

use heartwood::geom::Curve;
use heartwood::geom::nurbs::{Hom, NurbsCurve, NurbsError, NurbsSurface};
use heartwood::math::poly::find_root;
use heartwood::math::{Frame, Point, Vec3, asinh};
use std::f64::consts::TAU;

/// A curve that moves along a line or about an axis. The natural normal is that
/// of the file: along the profile times the motion for the first, the motion
/// times along the profile for the second.
#[derive(Clone, Debug)]
pub enum Sweep {
    /// `profile(u) + v d`, `d` a unit vector.
    Along { profile: Curve, d: Vec3 },
    /// The profile at height `v`, turned by the angle `u` about the z axis.
    About { profile: Curve, axis: Frame },
}

type Range = (f64, f64);

fn range(list: impl Iterator<Item = f64>) -> Range {
    list.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| {
        (r.0.min(x), r.1.max(x))
    })
}

impl Sweep {
    /// The part of the surface that reaches all of `points`. The points of a
    /// face without edges are none; its surface has ends of its own then.
    pub fn patch(&self, points: &[Point]) -> Result<NurbsSurface, NurbsError> {
        match self {
            Sweep::Along { profile, d } => along(profile, *d, points),
            Sweep::About { profile, axis } => about(profile, axis, points),
        }
    }

    /// Whether the closed profile of a whole ring has nothing inside it when it is turned
    /// into one plane with the axis. A tilted ellipse around the axis runs there and back on
    /// one line.
    pub fn runs_back(&self, whole: &NurbsSurface) -> bool {
        let Sweep::About { axis, .. } = self else { return false };
        if !whole.closed_v() {
            return false;
        }
        let ((u, _), (lo, hi)) = whole.domain();
        let n = 24 * whole.patches().count();
        let place = |i: usize| {
            let p = whole.eval(u, lo + (hi - lo) * i as f64 / n as f64) - axis.o;
            Vec3::new(p.reject(axis.z).norm(), p.dot(axis.z), 0.0)
        };
        let (mut area, mut length) = (0.0, 0.0);
        let mut last = place(0);
        for i in 1..=n {
            let next = place(i);
            area += 0.5 * last.cross(next).z;
            length += last.dist(next);
            last = next;
        }
        area.abs() < 1e-6 * length * length
    }
}

fn along(profile: &Curve, d: Vec3, points: &[Point]) -> Result<NurbsSurface, NurbsError> {
    if points.is_empty() {
        return Err(NurbsError::EmptyDomain);
    }
    // Where a point is on a conic when it is seen along the direction.
    let seen = |f: &Frame, p: Point| f.to_local(p - d * ((p - f.o).dot(f.z) / d.dot(f.z)));
    let wide = |r: Range| {
        let pad = 0.05 * (r.1 - r.0) + 1e-9 * (r.0.abs() + r.1.abs());
        (r.0 - pad, r.1 + pad)
    };
    let c = match profile {
        Curve::Parabola { f, focal } => {
            let r = wide(range(points.iter().map(|&p| seen(f, p).y / (2.0 * focal))));
            NurbsCurve::parabola_arc(f, *focal, r.0, r.1)?
        }
        Curve::Hyperbola { f, a, b } => {
            let r = wide(range(points.iter().map(|&p| asinh(seen(f, p).y / b))));
            NurbsCurve::hyperbola_arc(f, *a, *b, r.0, r.1)?
        }
        c => whole(c)?,
    };
    let own = range(c.control_points().iter().map(|h| place(h).dot(d)));
    let all = range(points.iter().map(|p| p.dot(d)));
    NurbsSurface::extrude(&c, d, all.0 - own.1, all.1 - own.0)
}

/// All of a curve that has ends or is closed.
fn whole(c: &Curve) -> Result<NurbsCurve, NurbsError> {
    match c {
        Curve::Circle { f, r } => NurbsCurve::arc(f, *r, 0.0, TAU),
        Curve::Ellipse { f, a, b } => NurbsCurve::ellipse_arc(f, *a, *b, 0.0, TAU),
        Curve::Nurbs(c) => Ok((**c).clone()),
        _ => Err(NurbsError::EmptyDomain),
    }
}

fn about(profile: &Curve, axis: &Frame, points: &[Point]) -> Result<NurbsSurface, NurbsError> {
    let (o, z) = (axis.o, axis.z);
    let c = match profile {
        Curve::Line { o: p, d } => {
            let at = |q: &Point| (*q - *p).dot(z) / d.dot(z);
            let (a, b) = range(points.iter().map(at));
            NurbsCurve::line(*p + *d * a, *p + *d * b, a, b)?
        }
        Curve::Parabola { f, focal } => {
            let t = far_enough(profile, o, points, 2.0 * focal)? / (2.0 * focal);
            NurbsCurve::parabola_arc(f, *focal, -t, t)?
        }
        Curve::Hyperbola { f, a, b } => {
            let t = far_enough(profile, o, points, 0.5)?;
            NurbsCurve::hyperbola_arc(f, *a, *b, -t, t)?
        }
        c => whole(c)?,
    };
    let c = one_side(&c, axis, points)?;
    NurbsSurface::revolve(&c, o, z, 0.0, TAU)
}

/// A parameter beyond which a conic is further from `o` than all the points.
fn far_enough(c: &Curve, o: Point, points: &[Point], step: f64) -> Result<f64, NurbsError> {
    let reach = range(points.iter().map(|p| p.dist(o))).1;
    let out = |t: f64| c.eval(t).dist(o) > reach && c.eval(-t).dist(o) > reach;
    let mut t = step;
    for _ in 0..60 {
        if out(t) && out(2.0 * t) {
            return Ok(t);
        }
        t *= 1.5;
    }
    Err(NurbsError::Geometry)
}

/// A profile that crosses the axis makes every point of the surface twice. This
/// keeps one of its pieces between the axis and the axis: the one that reaches
/// the points, and of two that do, the one with the parameter zero.
fn one_side(c: &NurbsCurve, axis: &Frame, points: &[Point]) -> Result<NurbsCurve, NurbsError> {
    let (o, z) = (axis.o, axis.z);
    let away = |p: Point| (p - o).reject(z);
    let nets: Vec<Point> = c.control_points().iter().map(place).collect();
    let far = nets.iter().map(|&p| away(p));
    let far = far.fold(Vec3::ZERO, |a, b| if b.norm2() > a.norm2() { b } else { a });
    let Some(e) = far.try_unit() else {
        return Err(NurbsError::Geometry);
    };
    let size = c.bbox(c.domain().0, c.domain().1).diagonal() + far.norm();
    let near = (1e-9 * size).max(1e-7).min(1e-4 * size);
    let side = z.cross(e);
    if nets.iter().any(|&p| (p - o).dot(side).abs() > near) {
        // Not in one plane with the axis, so it does not reach the axis.
        return Ok(onto_axis(c, axis, near));
    }
    let height = |t: f64| (c.eval(t) - o).dot(e);
    let (lo, hi) = c.domain();
    let mut cuts: Vec<f64> = Vec::new();
    for w in c.breaks().windows(2) {
        let n = 4 * c.degree();
        let at = |i: usize| w[0] + (w[1] - w[0]) * i as f64 / n as f64;
        for i in 0..n {
            let (a, b) = (at(i), at(i + 1));
            let (x, y) = (height(a), height(b));
            if x.abs() <= near {
                if i == 0 {
                    cuts.push(a);
                }
            } else if y.abs() > near && (x > 0.0) != (y > 0.0) {
                cuts.push(find_root(height, a, x, b, y));
            } else if y.abs() <= near && i + 1 < n {
                cuts.push(b);
            }
        }
    }
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9 * (hi - lo));
    let mut pieces: Vec<Range> = Vec::new();
    if c.is_closed() {
        if let (Some(&first), Some(&last)) = (cuts.first(), cuts.last()) {
            pieces.extend(cuts.windows(2).map(|w| (w[0], w[1])));
            pieces.push((last, first + (hi - lo)));
        }
    } else {
        cuts.retain(|&t| t > lo + 1e-9 * (hi - lo) && t < hi - 1e-9 * (hi - lo));
        cuts.insert(0, lo);
        cuts.push(hi);
        pieces.extend(cuts.windows(2).map(|w| (w[0], w[1])));
    }
    if pieces.len() < 2 {
        return Ok(onto_axis(c, axis, near));
    }
    let mut best: Option<(f64, NurbsCurve)> = None;
    for (a, b) in pieces {
        let part = c.trimmed(a, b)?;
        let out = if height(0.5 * (a + b)) > 0.0 { e } else { -e };
        // The points brought into the plane of the profile.
        let off = points.iter().map(|&p| {
            let q = o + z * (p - o).dot(z) + out * away(p).norm();
            part.eval(part.project(q, None, (a, b))).dist(q)
        });
        let off = off.fold(0.0, f64::max);
        let zero = c.is_closed() && (a..b).contains(&(hi - 1e-9)) || (a..b).contains(&0.0);
        let cost = off.max(1e-3 * size) - if zero { 1e-6 * size } else { 0.0 };
        if best.as_ref().is_none_or(|x| cost < x.0) {
            best = Some((cost, part));
        }
    }
    let (_, c) = best.ok_or(NurbsError::Geometry)?;
    Ok(onto_axis(&c, axis, near))
}

/// The curve with ends that are on the axis up to rounding put exactly there.
fn onto_axis(c: &NurbsCurve, axis: &Frame, near: f64) -> NurbsCurve {
    let mut points = c.control_points().to_vec();
    let last = points.len() - 1;
    let mut moved = false;
    for i in [0, last] {
        let p = place(&points[i]);
        let q = axis.o + axis.z * (p - axis.o).dot(axis.z);
        if p != q && p.dist(q) <= near {
            let w = points[i][3];
            points[i] = [q.x * w, q.y * w, q.z * w, w];
            moved = true;
        }
    }
    if !moved {
        return c.clone();
    }
    NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), points)
        .unwrap_or_else(|_| c.clone())
}

fn place(h: &Hom) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}
