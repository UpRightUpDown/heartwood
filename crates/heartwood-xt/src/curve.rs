//! Curves of a file, turned into curves of the kernel in millimetres.

use crate::error::{ErrorKind, Result};
use crate::file::Node;
use crate::surface::{CLOSE, Geometry, Shape, unit};
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::geom::section::slide;
use heartwood::geom::{Curve, Surface};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Point, Vec3};
use heartwood_step::nurbs::{BsplineCurve, line_or_circle, tidy_curve};
use std::sync::Arc;

const BLEND_BOUND: u16 = 59;

/// Parasolid takes points closer than this for the same, in millimetres.
pub const RESOLUTION: f64 = 1e-5;

/// How far a spline may be from the curve that it stands for until the exact one
/// takes its place. The search for that one allows ten times as much.
const STRAY: f64 = 1e-3;

/// Curves may refer to each other this many times, one through the other.
pub const MAX_DEPTH: u32 = 12;

/// A B-spline of the file: control points with their weights in front, and
/// knots written out.
struct Spline {
    degree: usize,
    /// Numbers for each control point, the weight included.
    dim: usize,
    rational: bool,
    values: Vec<f64>,
    knots: Vec<f64>,
}

/// Knots with each repeated as often as its multiplicity says.
pub fn knots(n: Node, number: &str, mults: &str, values: &str, count: usize) -> Result<Vec<f64>> {
    let (m, k) = (n.need(mults)?, n.need(values)?);
    let wrong = || n.error(ErrorKind::Value, "its knots do not fit its control points");
    // Some programs leave room behind the knots.
    let many = n.int(number).max(0) as usize;
    let (Some(m), Some(k)) = (m.list("mult").get(..many), k.list("knots").get(..many)) else {
        return Err(wrong());
    };
    let mut out = Vec::with_capacity(count);
    for (&m, &k) in m.iter().zip(k) {
        if !(m >= 1.0 && m as usize <= count - out.len()) || k.is_nan() {
            return Err(wrong());
        }
        out.resize(out.len() + m as usize, k);
    }
    if out.len() == count { Ok(out) } else { Err(wrong()) }
}

fn spline(n: Node) -> Result<Spline> {
    let c = n.need("nurbs")?;
    let degree = c.int("degree").max(0) as usize;
    let count = c.int("n_vertices").max(0) as usize;
    let dim = c.int("vertex_dim").max(0) as usize;
    let values = c.need("bspline_vertices")?.list("vertices");
    let fits = count.checked_mul(dim) == Some(values.len());
    if !fits || !(2..=4).contains(&dim) || degree < 1 || count <= degree {
        return Err(c.error(ErrorKind::Value, "its control points do not fit its sizes"));
    }
    if values.iter().any(|x| x.is_nan()) {
        return Err(c.error(ErrorKind::Value, "a coordinate of a control point is missing"));
    }
    if c.logical("periodic") && !c.logical("closed") {
        return Err(c.error(ErrorKind::Value, "a periodic curve has to be closed"));
    }
    Ok(Spline {
        degree,
        dim,
        rational: c.logical("rational"),
        values: values.to_vec(),
        knots: knots(c, "n_knots", "knot_mult", "knots", count + degree + 1)?,
    })
}

impl Spline {
    /// A curve whose points are `size` times those in the file. Without a third
    /// coordinate it is 0.
    fn curve(self, n: Node, size: f64) -> Result<NurbsCurve> {
        let flat = self.dim - self.rational as usize;
        if !(2..=3).contains(&flat) {
            return Err(n.error(ErrorKind::Value, "its control points have too few coordinates"));
        }
        let mut points = Vec::with_capacity(self.values.len() / self.dim);
        let mut weights = self.rational.then(Vec::new);
        for p in self.values.chunks_exact(self.dim) {
            let mut w = 1.0;
            if let Some(list) = &mut weights {
                w = p[flat];
                if !(w > 0.0) {
                    return Err(n.error(ErrorKind::Value, "a weight is not positive"));
                }
                list.push(w);
            }
            let z = if flat == 3 { p[2] } else { 0.0 };
            points.push(vec3(p[0], p[1], z) * (size / w));
        }
        let c = BsplineCurve { degree: self.degree, points, weights, knots: self.knots };
        c.to_nurbs().map_err(|m| n.error(ErrorKind::Value, m.to_string()))
    }
}

/// A smooth curve through points with the directions that it has there. Each
/// piece is as good as a cubic can follow a circle.
pub fn through(points: &[Point], along: &[Vec3], closed: bool) -> Option<NurbsCurve> {
    let last = points.len().checked_sub(1).filter(|&n| n > 0)?;
    let mut net = vec![points[0]];
    let mut knots = vec![0.0; 4];
    let mut at = 0.0;
    for i in 0..last {
        let (p, q, a, b) = (points[i], points[i + 1], along[i], along[i + 1]);
        let cos = a.dot(b).clamp(-1.0, 1.0);
        // The length that makes a cubic follow the arc with these ends.
        let arm = p.dist(q) * (2.0 / 3.0) / (1.0 + ((1.0 + cos) / 2.0).sqrt());
        net.extend([p + a * arm, q - b * arm]);
        at += 3.0 * arm;
        // Both sides of a joint have the same derivative, so the joint itself
        // follows from its neighbours, and two knots are enough.
        if i + 1 < last {
            knots.extend([at; 2]);
        } else {
            knots.extend([at; 4]);
            net.push(if closed { points[0] } else { q });
        }
    }
    NurbsCurve::new(3, knots, net, None).ok()
}

/// Directions of a curve that is known at some points only: at each one that of
/// the circle through it and its neighbours.
pub fn directions(points: &[Point], closed: bool) -> Option<Vec<Vec3>> {
    let last = points.len().checked_sub(1).filter(|&n| n > 0)?;
    let bend = |p: Point, q: Point, r: Point| {
        let (a, b) = (q - p, r - q);
        let (la, lb) = (a.norm(), b.norm());
        (a * (lb / la) + b * (la / lb)).try_unit().filter(|d| d.is_finite())
    };
    let mut out = Vec::with_capacity(points.len());
    for i in 0..=last {
        let ends = i == 0 || i == last;
        out.push(if last == 1 {
            (points[1] - points[0]).try_unit()?
        } else if ends && closed {
            bend(points[last - 1], points[0], points[1])?
        } else if ends {
            // The circle through the last three points goes on past the middle one.
            let (p, q, r) = if i == 0 {
                (points[0], points[1], points[2])
            } else {
                (points[i], points[i - 1], points[i - 2])
            };
            let chord = (q - p).try_unit()?;
            let d = bend(p, q, r)?;
            let d = chord * (2.0 * chord.dot(d)) - d;
            if i == 0 { d } else { -d }
        } else {
            bend(points[i - 1], points[i], points[i + 1])?
        });
    }
    Some(out)
}

/// The points of an intersection curve that are in the file, from its start to
/// its end.
fn chart(n: Node) -> Result<(Vec<Point>, bool)> {
    if !n.has("chart") || n.pointer("chart") == 0 {
        let m = "this intersection curve has no points on it";
        return Err(n.error(ErrorKind::Unsupported, m));
    }
    let list = n.need("chart")?.list("hvec");
    let mut points = Vec::with_capacity(list.len() / 3 + 2);
    let limit = |field: &str| -> Result<(u8, Option<Point>)> {
        let l = n.need(field)?;
        let p = l.list("hvec").first_chunk::<3>().map(|p| vec3(p[0], p[1], p[2]) * 1e3);
        Ok((l.letter("type"), p.filter(|p| p.is_finite())))
    };
    let (start, end) = (limit("start")?, limit("end")?);
    if let (b'T', Some(p)) = start {
        points.push(p);
    }
    for &[x, y, z] in list.as_chunks().0 {
        points.push(vec3(x, y, z) * 1e3);
    }
    if let (b'T', Some(p)) = end {
        points.push(p);
    }
    if points.iter().any(|p| !p.is_finite()) {
        return Err(n.error(ErrorKind::Value, "a point on this curve is missing"));
    }
    points.dedup_by(|a, b| a.dist(*b) < 2.0 * RESOLUTION);
    if points.len() < 2 {
        return Err(n.error(ErrorKind::Value, "this curve has fewer than two points"));
    }
    let ring = start.0 == b'H' && end.0 == b'H';
    let (a, b) = (points[0], points[points.len() - 1]);
    if ring && a.dist(b) >= 2.0 * RESOLUTION {
        points.push(a);
    }
    if ring && points.len() < 4 {
        return Err(n.error(ErrorKind::Value, "this closed curve has too few points"));
    }
    Ok((points, ring))
}

/// The joints of a spline and the points of the curve that it stands for halfway
/// between them, with the largest distance that these had from the spline. `snap`
/// finds a point of the curve near another one, from the direction there and the
/// distance between the joints. Nothing if that fails, or leads somewhere else.
fn halfway(
    c: &NurbsCurve,
    snap: &mut dyn FnMut(Point, Vec3, f64) -> Option<Point>,
) -> Option<(Vec<Point>, f64)> {
    let mut out = vec![c.eval(c.domain().0)];
    let mut off = 0.0f64;
    for w in c.breaks().windows(2) {
        let (p, d) = c.d1(0.5 * (w[0] + w[1]));
        let apart = w[1] - w[0];
        let q = snap(p, d.try_unit()?, apart)?;
        if !(q.dist(p) < 0.1 * apart) {
            return None;
        }
        off = off.max(q.dist(p));
        out.extend([q, c.eval(w[1])]);
    }
    Some((out, off))
}

/// Where both surfaces are known, their normals tell the direction of the curve
/// better than its neighbours do.
fn sharpen(points: &[Point], along: &mut [Vec3], a: &Surface, b: &Surface) {
    for (p, d) in points.iter().zip(along) {
        if a.dist(*p).abs().max(b.dist(*p).abs()) > 1e-5 {
            continue;
        }
        let n = a.normal(*p).cross(b.normal(*p));
        let Some(t) = n.try_unit().filter(|t| n.norm() > 1e-3 && t.dot(*d).abs() > 0.8) else {
            continue;
        };
        *d = if t.dot(*d) > 0.0 { t } else { -t };
    }
}

impl<'f> Geometry<'f> {
    /// A curve in the direction of its parameter. The sense that is stored with
    /// it is not looked at.
    pub fn curve(&self, n: Node<'f>, depth: u32) -> Result<Curve> {
        if depth > MAX_DEPTH {
            return Err(n.error(ErrorKind::Value, "this curve refers to itself"));
        }
        let at = |field: &str| self.point(n, field);
        match n.kind() {
            30 => Ok(Curve::Line { o: at("pvec")?, d: unit(n, "direction")? }),
            31 | 32 => {
                let f = self.frame(n, "centre", "normal")?;
                if n.kind() == 31 {
                    return Ok(Curve::Circle { f, r: self.size(n, "radius")? });
                }
                let (a, b) = (self.size(n, "major_radius")?, self.size(n, "minor_radius")?);
                Ok(if a == b { Curve::Circle { f, r: a } } else { Curve::Ellipse { f, a, b } })
            }
            38 => {
                let c = self.intersection(n, depth)?;
                Ok(Curve::Nurbs(Arc::new(c)))
            }
            133 => self.curve(n.need("basis_curve")?, depth + 1),
            134 => {
                let s = spline(n)?;
                self.spend(n, s.values.len())?;
                let c = s.curve(n, 1e3)?;
                Ok(line_or_circle(&c).unwrap_or_else(|| Curve::Nurbs(Arc::new(tidy_curve(c)))))
            }
            137 => {
                let c = self.on_surface(n, depth)?;
                Ok(line_or_circle(&c).unwrap_or_else(|| Curve::Nurbs(Arc::new(c))))
            }
            _ => Err(n.error(ErrorKind::Unsupported, "curves of this type are not supported")),
        }
    }

    /// A spline along an intersection curve. It tells which of the curves between
    /// two surfaces is meant, and the exact one takes its place later.
    fn intersection(&self, n: Node<'f>, depth: u32) -> Result<NurbsCurve> {
        let (points, ring) = chart(n)?;
        self.spend(n, 3 * points.len())?;
        let bad = || n.error(ErrorKind::Value, "the points on this curve do not form a curve");
        let mut along = directions(&points, ring).ok_or_else(bad)?;
        let sides = self.sides(n, depth);
        let bound = if sides.is_none() { self.bound(n, depth) } else { None };
        if let Some([a, b]) = &sides {
            sharpen(&points, &mut along, a, b);
        }
        let first = through(&points, &along, ring).ok_or_else(bad)?;
        let mut feet = None;
        let mut snap = |p: Point, d: Vec3, apart: f64| match (&sides, &bound) {
            (Some([a, b]), _) => {
                let (q, na, nb) = slide(a, b, p, d, apart, &mut feet);
                let on = a.dist(q).abs().max(b.dist(q).abs()) < 1e-6;
                (on && na.cross(nb).norm() >= 1e-3).then_some(q)
            }
            (_, Some(blend)) => match &**blend {
                Shape::Blend(b) => b.contact(p, d),
                _ => None,
            },
            _ => None,
        };
        // The points in the file can be so far apart that a spline through them
        // strays between them. The surfaces tell where the curve is there.
        let mut best = first;
        // Where surfaces touch, no exact curve takes the place of this one.
        let (stray, rounds) = if bound.is_some() { (CLOSE, 7) } else { (STRAY, 4) };
        for _ in 0..rounds {
            let Some((points, off)) = halfway(&best, &mut snap) else { break };
            if off < stray {
                break;
            }
            self.spend(n, 8 * points.len())?;
            let Some(mut along) = directions(&points, ring) else { break };
            if let Some([a, b]) = &sides {
                sharpen(&points, &mut along, a, b);
            }
            match through(&points, &along, ring) {
                Some(c) => best = c,
                None => break,
            }
        }
        Ok(best)
    }

    /// The blend whose ball touches a surface along this curve.
    fn bound(&self, n: Node<'f>, depth: u32) -> Option<Arc<Shape>> {
        let side = |i: usize| n.need_at("surface", i).ok().filter(|s| s.kind() == BLEND_BOUND);
        let blend = side(0).or_else(|| side(1))?.need("blend").ok()?;
        self.surface(blend, depth + 1).ok()
    }

    /// The two surfaces of an intersection curve, if the kernel has both.
    fn sides(&self, n: Node<'f>, depth: u32) -> Option<[Surface; 2]> {
        let side = |i: usize| self.kernel_surface(n.need_at("surface", i).ok()?, depth + 1);
        Some([side(0)?, side(1)?])
    }

    /// A curve that is drawn in the parameters of a surface.
    fn on_surface(&self, n: Node<'f>, depth: u32) -> Result<NurbsCurve> {
        let surface = self.surface(n.need("surface")?, depth + 1)?;
        let flat = n.need("b_curve")?;
        if flat.kind() != 134 {
            return Err(flat.error(ErrorKind::Missing, "expected a B_CURVE in a surface"));
        }
        let c = spline(flat)?.curve(flat, 1.0)?;
        let at = |t: f64| -> Option<Point> {
            let p = c.eval(t);
            surface.eval(vec2(p.x, p.y)).filter(|p| p.is_finite())
        };
        // Twice as many points until the curve goes through those in between.
        let mut each = 4;
        loop {
            let mut ts = vec![c.domain().0];
            for w in c.breaks().windows(2) {
                ts.extend((1..=each).map(|i| w[0] + (w[1] - w[0]) * i as f64 / each as f64));
            }
            self.spend(n, 4 * ts.len())?;
            let bad = || n.error(ErrorKind::Unsupported, "this curve cannot be put on its surface");
            let mut points = Vec::with_capacity(ts.len());
            for &t in &ts {
                points.push(at(t).ok_or_else(bad)?);
            }
            points.dedup_by(|a, b| a.dist(*b) < 1e-7);
            let ends = points[0].dist(points[points.len() - 1]);
            let closed = points.len() > 3 && ends < 1e-7;
            let along = directions(&points, closed).ok_or_else(bad)?;
            let made = through(&points, &along, closed).ok_or_else(bad)?;
            let mut off = 0.0f64;
            for w in ts.windows(2) {
                let p = at(0.5 * (w[0] + w[1])).ok_or_else(bad)?;
                let (lo, hi) = made.domain();
                let guess =
                    lo + (hi - lo) * (0.5 * (w[0] + w[1]) - ts[0]) / (ts[ts.len() - 1] - ts[0]);
                let near = made.eval(made.project(p, Some(guess), (lo, hi))).dist(p);
                let near = if near < 1e-6 {
                    near
                } else {
                    made.eval(made.project(p, None, (lo, hi))).dist(p)
                };
                off = off.max(near);
            }
            if off < 1e-6 || each >= 64 {
                return Ok(made);
            }
            each *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::Frame;
    use std::f64::consts::TAU;

    #[test]
    fn a_curve_through_points_follows_a_circle() {
        let f = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(0.3, 1.0, -0.2));
        let points: Vec<Point> =
            (0..=16).map(|i| Curve::Circle { f, r: 10.0 }.eval(i as f64 * TAU / 16.0)).collect();
        let c = through(&points, &directions(&points, true).unwrap(), true).unwrap();
        let (lo, hi) = c.domain();
        for i in 0..1000 {
            let p = c.eval(lo + (hi - lo) * i as f64 / 1000.0);
            assert!((p.dist(f.o) - 10.0).abs() < 2e-5);
        }
        let open = &points[..9];
        let c = through(open, &directions(open, false).unwrap(), false).unwrap();
        for i in 0..=100 {
            let p = c.eval(c.domain().1 * i as f64 / 100.0);
            assert!((p.dist(f.o) - 10.0).abs() < 2e-5);
        }
    }
}
