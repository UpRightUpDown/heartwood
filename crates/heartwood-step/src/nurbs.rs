//! B-spline curves and surfaces as they stand in a file.
//!
//! The kernel has no NURBS geometry yet. The two places to connect it are
//! [`BsplineCurve::to_curve`] and [`BsplineSurface::to_surface`]: everything
//! else already hands over plain control points, weights and knots.

use crate::error::ErrorKind;
use crate::part21::{Cursor, Entity, File, Result};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, Point, Vec3};
use std::f64::consts::TAU;

/// A B-spline curve, rational when it has weights.
#[derive(Clone, Debug, PartialEq)]
pub struct BsplineCurve {
    pub degree: usize,
    pub points: Vec<Point>,
    pub weights: Option<Vec<f64>>,
    /// All knots, repeated ones written out: `points.len() + degree + 1`.
    pub knots: Vec<f64>,
}

/// A B-spline surface. Control points are stored row by row: all `v` for the
/// first `u`, then all `v` for the second.
#[derive(Clone, Debug, PartialEq)]
pub struct BsplineSurface {
    pub u_degree: usize,
    pub v_degree: usize,
    pub u_count: usize,
    pub v_count: usize,
    pub points: Vec<Point>,
    pub weights: Option<Vec<f64>>,
    pub u_knots: Vec<f64>,
    pub v_knots: Vec<f64>,
}

const MAX_DEGREE: usize = 25;

/// How a file gives the knots.
enum Knots {
    Given(Vec<f64>),
    Uniform,
    QuasiUniform,
    Bezier,
}

impl Knots {
    fn expand(self, degree: usize, count: usize) -> Option<Vec<f64>> {
        let n = count + degree + 1;
        match self {
            Knots::Given(k) => (k.len() == n).then_some(k),
            Knots::Uniform => Some((0..n).map(|i| i as f64 - degree as f64).collect()),
            Knots::QuasiUniform => {
                let last = (count - degree) as f64;
                Some(
                    (0..n)
                        .map(|i| (i as f64 - degree as f64).clamp(0.0, last))
                        .collect(),
                )
            }
            Knots::Bezier => {
                let spans = (count - 1) / degree;
                (spans * degree + 1 == count).then(|| {
                    let at = |i: usize| if i == 0 { 0 } else { (i - 1) / degree };
                    (0..n).map(|i| at(i).min(spans) as f64).collect()
                })
            }
        }
    }
}

/// Reads multiplicities and knots and writes repeated knots out.
fn read_knots(mults: &mut Cursor, knots: &mut Cursor, limit: usize) -> Result<Vec<f64>> {
    let mut out: Vec<f64> = Vec::new();
    while mults.more() {
        let m = mults.integer()?;
        let k = knots.real()?;
        if m < 1 || m as usize > limit - out.len().min(limit) {
            return Err(
                mults.error_kind(ErrorKind::Value, "the knots do not fit the control points")
            );
        }
        if out.last().is_some_and(|&l| k <= l) {
            return Err(knots.error_kind(ErrorKind::Value, "the knots do not increase"));
        }
        out.resize(out.len() + m as usize, k);
    }
    if knots.more() {
        return Err(knots.error_kind(ErrorKind::Value, "there are more knots than multiplicities"));
    }
    Ok(out)
}

/// The two lists of a knot vector, one after the other in the file.
fn curve_knots(c: &mut Cursor, limit: usize) -> Result<Vec<f64>> {
    let mut mults = *c;
    mults.open()?;
    c.skip()?;
    let mut knots = *c;
    knots.open()?;
    c.skip()?;
    read_knots(&mut mults, &mut knots, limit)
}

fn weights(c: &mut Cursor, out: &mut Vec<f64>) -> Result<()> {
    c.open()?;
    while c.more() {
        let w = c.real()?;
        if w <= 0.0 {
            return Err(c.error_kind(ErrorKind::Value, "a weight is not positive"));
        }
        out.push(w);
    }
    c.close()
}

fn degree(c: &mut Cursor) -> Result<usize> {
    let d = c.integer()?;
    if d < 1 || d as usize > MAX_DEGREE {
        return Err(c.error_kind(ErrorKind::Value, format!("degree {d} is out of range")));
    }
    Ok(d as usize)
}

impl BsplineCurve {
    /// Reads any form of B-spline curve, or returns `None` when the instance is
    /// something else.
    pub fn read(
        file: &File,
        e: Entity,
        point: &mut dyn FnMut(u64) -> Result<Point>,
    ) -> Result<Option<BsplineCurve>> {
        let (name, mut c) = file.record(e)?;
        let complex = name.is_empty();
        if complex {
            match file.part(e, b"B_SPLINE_CURVE")? {
                Some(part) => c = part,
                None => return Ok(None),
            }
        } else if matches!(
            name,
            b"B_SPLINE_CURVE_WITH_KNOTS"
                | b"BEZIER_CURVE"
                | b"UNIFORM_CURVE"
                | b"QUASI_UNIFORM_CURVE"
        ) {
            c.skip()?;
        } else {
            return Ok(None);
        }
        let deg = degree(&mut c)?;
        let mut points = Vec::new();
        c.open()?;
        while c.more() {
            points.push(point(c.reference()?)?);
        }
        c.close()?;
        let bad = |m: &str| file.error(e, ErrorKind::Value, m);
        if points.len() <= deg {
            return Err(bad("the curve has too few control points for its degree"));
        }
        for _ in 0..3 {
            c.skip()?;
        }
        let limit = points.len() + deg + 1;
        let has = |n: &[u8]| -> Result<bool> {
            Ok(if complex {
                file.part(e, n)?.is_some()
            } else {
                name == n
            })
        };
        let knots = if has(b"B_SPLINE_CURVE_WITH_KNOTS")? {
            if complex && let Some(part) = file.part(e, b"B_SPLINE_CURVE_WITH_KNOTS")? {
                c = part;
            }
            Knots::Given(curve_knots(&mut c, limit)?)
        } else if has(b"UNIFORM_CURVE")? {
            Knots::Uniform
        } else if has(b"QUASI_UNIFORM_CURVE")? {
            Knots::QuasiUniform
        } else if has(b"BEZIER_CURVE")? {
            Knots::Bezier
        } else {
            return Err(bad("the curve has no knots"));
        };
        let mut w = None;
        if complex && let Some(mut part) = file.part(e, b"RATIONAL_B_SPLINE_CURVE")? {
            let mut list = Vec::new();
            weights(&mut part, &mut list)?;
            if list.len() != points.len() {
                return Err(bad(
                    "the curve does not have one weight for each control point",
                ));
            }
            w = Some(list);
        }
        let Some(knots) = knots.expand(deg, points.len()) else {
            return Err(bad("the knots do not fit the control points"));
        };
        if knots[deg] >= knots[points.len()] {
            return Err(bad("the knots leave no room for the curve"));
        }
        Ok(Some(BsplineCurve {
            degree: deg,
            points,
            weights: w,
            knots,
        }))
    }

    /// Parameters over which the curve exists.
    pub fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.points.len()])
    }

    /// The parameters at which one polynomial piece ends and the next starts.
    pub fn breaks(&self) -> Vec<f64> {
        let mut k = self.knots[self.degree..=self.points.len()].to_vec();
        k.dedup();
        k
    }

    pub fn eval(&self, t: f64) -> Point {
        let (p, n) = (self.degree, self.points.len());
        let (lo, hi) = self.domain();
        let t = t.clamp(lo, hi);
        let k = self.knots[p + 1..n].partition_point(|&k| k <= t) + p;
        let mut d = [(Vec3::ZERO, 0.0); MAX_DEGREE + 1];
        for (j, d) in d[..=p].iter_mut().enumerate() {
            let i = k - p + j;
            let w = self.weights.as_ref().map_or(1.0, |w| w[i]);
            *d = (self.points[i] * w, w);
        }
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = k - p + j;
                let (a, b) = (self.knots[i], self.knots[i + p + 1 - r]);
                let s = if b > a { (t - a) / (b - a) } else { 0.0 };
                d[j] = (
                    d[j - 1].0 * (1.0 - s) + d[j].0 * s,
                    d[j - 1].1 * (1.0 - s) + d[j].1 * s,
                );
            }
        }
        d[p].0 / d[p].1
    }

    /// The line or circle that this curve traces exactly, running the same way.
    pub fn as_line_or_circle(&self) -> Option<Curve> {
        let (a, z) = (self.points[0], self.points[self.points.len() - 1]);
        let size = self.points.iter().map(|p| p.dist(a)).fold(0.0, f64::max);
        let tol = 1e-9 * size.max(1e-3);
        if a.dist(z) > tol {
            let d = (z - a).unit();
            let mut last = -tol;
            let straight = self.points.iter().all(|&p| {
                let along = (p - a).dot(d);
                let ok = (p - a).reject(d).norm() <= tol && along >= last;
                last = along - tol;
                ok
            });
            if straight {
                return Some(Curve::Line { o: a, d });
            }
        }
        if self.degree < 2 {
            return None;
        }
        let breaks = self.breaks();
        let (lo, hi) = self.domain();
        let at = |k: f64| self.eval(lo + (hi - lo) * k);
        let (p, q, r) = (at(0.0), at(0.31), at(0.67));
        let (u, v) = (q - p, r - p);
        let n = u.cross(v);
        let n2 = n.norm2();
        if n2 < 1e-12 * size.powi(4) {
            return None;
        }
        let c = p + (v.cross(n) * -u.norm2() + u.cross(n) * v.norm2()) * (-0.5 / n2);
        let radius = c.dist(p);
        if !(radius.is_finite() && radius < 1e6 * size) {
            return None;
        }
        // Three points give the turning direction, unless the curve runs round
        // more than once.
        let f = Frame::from_zx(c, n, p - c);
        let mut turned = 0.0;
        let mut prev = p;
        for w in breaks.windows(2) {
            let m = 2 * self.degree + 1;
            for i in 1..=m {
                let s = self.eval(w[0] + (w[1] - w[0]) * i as f64 / m as f64);
                let l = f.to_local(s);
                if l.z.abs() > tol || (l.norm() - radius).abs() > tol {
                    return None;
                }
                let (e0, e1) = ((prev - c).unit(), (s - c).unit());
                let step = e0.angle(e1);
                if e0.cross(e1).dot(f.z) < -1e-12 {
                    return None;
                }
                turned += step;
                prev = s;
            }
        }
        (turned <= TAU + 1e-6).then_some(Curve::Circle { f, r: radius })
    }

    /// Plug the kernel's NURBS curve in here.
    pub fn to_curve(&self) -> std::result::Result<Curve, String> {
        Err(format!(
            "B-spline curves are not supported yet (degree {})",
            self.degree
        ))
    }
}

impl BsplineSurface {
    /// Reads any form of B-spline surface, or returns `None` when the instance
    /// is something else.
    pub fn read(
        file: &File,
        e: Entity,
        point: &mut dyn FnMut(u64) -> Result<Point>,
    ) -> Result<Option<BsplineSurface>> {
        let (name, mut c) = file.record(e)?;
        let complex = name.is_empty();
        if complex {
            match file.part(e, b"B_SPLINE_SURFACE")? {
                Some(part) => c = part,
                None => return Ok(None),
            }
        } else if matches!(
            name,
            b"B_SPLINE_SURFACE_WITH_KNOTS"
                | b"BEZIER_SURFACE"
                | b"UNIFORM_SURFACE"
                | b"QUASI_UNIFORM_SURFACE"
        ) {
            c.skip()?;
        } else {
            return Ok(None);
        }
        let (du, dv) = (degree(&mut c)?, degree(&mut c)?);
        let bad = |m: &str| file.error(e, ErrorKind::Value, m);
        let mut points = Vec::new();
        let (mut rows, mut cols) = (0, 0);
        c.open()?;
        while c.more() {
            let from = points.len();
            c.open()?;
            while c.more() {
                points.push(point(c.reference()?)?);
            }
            c.close()?;
            if rows > 0 && points.len() - from != cols {
                return Err(bad("the rows of control points differ in length"));
            }
            cols = points.len() - from;
            rows += 1;
        }
        c.close()?;
        if rows <= du || cols <= dv {
            return Err(bad("the surface has too few control points for its degree"));
        }
        for _ in 0..4 {
            c.skip()?;
        }
        let has = |n: &[u8]| -> Result<bool> {
            Ok(if complex {
                file.part(e, n)?.is_some()
            } else {
                name == n
            })
        };
        let (ku, kv) = if has(b"B_SPLINE_SURFACE_WITH_KNOTS")? {
            if complex && let Some(part) = file.part(e, b"B_SPLINE_SURFACE_WITH_KNOTS")? {
                c = part;
            }
            // Both lists of multiplicities come first, then both lists of knots.
            let mut lists = [c; 4];
            for l in &mut lists {
                *l = c;
                l.open()?;
                c.skip()?;
            }
            let [mut mu, mut mv, mut ku, mut kv] = lists;
            (
                Knots::Given(read_knots(&mut mu, &mut ku, rows + du + 1)?),
                Knots::Given(read_knots(&mut mv, &mut kv, cols + dv + 1)?),
            )
        } else if has(b"UNIFORM_SURFACE")? {
            (Knots::Uniform, Knots::Uniform)
        } else if has(b"QUASI_UNIFORM_SURFACE")? {
            (Knots::QuasiUniform, Knots::QuasiUniform)
        } else if has(b"BEZIER_SURFACE")? {
            (Knots::Bezier, Knots::Bezier)
        } else {
            return Err(bad("the surface has no knots"));
        };
        let mut w = None;
        if complex && let Some(mut part) = file.part(e, b"RATIONAL_B_SPLINE_SURFACE")? {
            let mut list = Vec::new();
            part.open()?;
            while part.more() {
                weights(&mut part, &mut list)?;
            }
            if list.len() != points.len() {
                return Err(bad(
                    "the surface does not have one weight for each control point",
                ));
            }
            w = Some(list);
        }
        let (Some(u_knots), Some(v_knots)) = (ku.expand(du, rows), kv.expand(dv, cols)) else {
            return Err(bad("the knots do not fit the control points"));
        };
        Ok(Some(BsplineSurface {
            u_degree: du,
            v_degree: dv,
            u_count: rows,
            v_count: cols,
            points,
            weights: w,
            u_knots,
            v_knots,
        }))
    }

    /// The plane that holds every control point, with the natural normal of
    /// this surface.
    pub fn as_plane(&self) -> Option<Surface> {
        let at = |i: usize, j: usize| self.points[i * self.v_count + j];
        let mut n = Vec3::ZERO;
        for i in 1..self.u_count {
            for j in 1..self.v_count {
                let o = at(i - 1, j - 1);
                n += (at(i, j - 1) - o).cross(at(i - 1, j) - o);
            }
        }
        let o = self.points[0];
        let size = self.points.iter().map(|p| p.dist(o)).fold(0.0, f64::max);
        if n.norm() < 1e-9 * size * size {
            return None;
        }
        let f = Frame::from_z(o, n);
        let tol = 1e-9 * size.max(1e-3);
        self.points
            .iter()
            .all(|p| (*p - o).dot(f.z).abs() <= tol)
            .then_some(Surface::Plane(f))
    }

    /// Plug the kernel's NURBS surface in here. The `bool` of the result tells
    /// whether the kernel's natural normal points against `du x dv`.
    ///
    /// The reader removes seam edges on every surface. A closed NURBS surface
    /// needs the same treatment in the kernel (periodic, without a seam), or
    /// `solid.rs` has to keep the seams of such faces.
    pub fn to_surface(&self) -> std::result::Result<(Surface, bool), String> {
        Err(format!(
            "B-spline surfaces are not supported yet (degree {} by {})",
            self.u_degree, self.v_degree
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::vec::vec3;

    #[test]
    fn a_rational_circle_is_recognised_with_its_direction() {
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let sq = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
            (1, 0),
        ];
        let points: Vec<_> = sq
            .iter()
            .map(|&(x, y)| vec3(3.0 * x as f64 + 1.0, 3.0 * y as f64, 2.0))
            .collect();
        let weights = (0..9).map(|i| if i % 2 == 0 { 1.0 } else { h }).collect();
        let knots = [0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 4]
            .map(|k| k as f64)
            .to_vec();
        let mut c = BsplineCurve {
            degree: 2,
            points,
            weights: Some(weights),
            knots,
        };
        let Some(Curve::Circle { f, r }) = c.as_line_or_circle() else {
            panic!()
        };
        assert!((r - 3.0).abs() < 1e-12 && f.o.dist(vec3(1.0, 0.0, 2.0)) < 1e-12 && f.z.z > 0.0);
        c.points.reverse();
        let Some(Curve::Circle { f, .. }) = c.as_line_or_circle() else {
            panic!()
        };
        assert!(f.z.z < 0.0);
        c.points[3].x += 1e-3;
        assert!(c.as_line_or_circle().is_none());
    }

    #[test]
    fn evaluation_of_a_cubic_with_an_inner_knot() {
        // A polynomial of degree 1 in t written as a cubic: the points are the
        // Greville abscissae.
        let knots = vec![0.0, 0.0, 0.0, 0.0, 0.3, 1.0, 1.0, 1.0, 1.0];
        let points: Vec<_> = (0..5)
            .map(|i| vec3((knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0, 0.0, 0.0))
            .collect();
        let c = BsplineCurve {
            degree: 3,
            points,
            weights: None,
            knots,
        };
        for i in 0..=20 {
            let t = i as f64 / 20.0;
            assert!((c.eval(t).x - t).abs() < 1e-15);
        }
        assert!(matches!(c.as_line_or_circle(), Some(Curve::Line { .. })));
    }
}
