//! B-spline curves and surfaces as they stand in a file, and what makes them
//! fit for the kernel.
//!
//! Files hold numbers with a limited count of digits. Ends that should meet, or
//! pieces that should pass smoothly into each other, are then off by a little,
//! and the kernel would see a gap or a crease there. [`tidy`] and [`tidy_curve`]
//! put that right.

use crate::error::ErrorKind;
use crate::part21::{Cursor, Entity, File, Result};
use heartwood::geom::nurbs::{Hom, MAX_DEGREE, NurbsCurve, NurbsError, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, Point, Vec3, powi};
use std::f64::consts::TAU;

/// Differences up to this, in millimetres, are taken for rounding in the file.
pub const ROUNDING: f64 = 1e-6;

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
        // Some programs name a knot twice instead of giving it a higher multiplicity.
        if out.last().is_some_and(|&l| k < l) {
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
        let kind = if d < 1 {
            ErrorKind::Value
        } else {
            ErrorKind::Unsupported
        };
        let m = format!("degree {d} is not between 1 and {MAX_DEGREE}");
        return Err(c.error_kind(kind, m));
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
        if !points.iter().all(near_enough) {
            return Err(bad(TOO_FAR));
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

    pub fn to_nurbs(&self) -> std::result::Result<NurbsCurve, NurbsError> {
        let (points, weights) = (self.points.clone(), self.weights.clone());
        let c = NurbsCurve::new(self.degree, self.knots.clone(), points, weights)?;
        match without_slivers(c.breaks()) {
            Some((a, b)) => c.trimmed(a, b),
            None => Ok(c),
        }
    }
}

/// Farther out rounding moves the points of a spline by more than the accuracy
/// that edges and faces need to meet.
fn near_enough(p: &Point) -> bool {
    p.abs().max_elem() < 1e8
}
const TOO_FAR: &str = "the control points are too far away for an exact shape";

/// The range between the first and the last knot, if there are others so close
/// to these that nothing but rounding is between them.
fn without_slivers(breaks: &[f64]) -> Option<(f64, f64)> {
    let n = breaks.len();
    if n < 3 {
        return None;
    }
    let tiny = 1e-9 * (breaks[n - 1] - breaks[0]);
    let low = breaks.iter().rposition(|x| x - breaks[0] < tiny)?;
    let high = breaks.iter().position(|x| breaks[n - 1] - x < tiny)?;
    (low < high && (low > 0 || high < n - 1)).then(|| (breaks[low], breaks[high]))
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
        if !points.iter().all(near_enough) {
            return Err(bad(TOO_FAR));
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

    pub fn to_nurbs(&self) -> std::result::Result<NurbsSurface, NurbsError> {
        // The kernel wants the first index to run fastest.
        fn turned<T: Copy>(list: &[T], rows: usize, cols: usize) -> Vec<T> {
            let at = |j: usize| (0..rows).map(move |i| list[i * cols + j]);
            (0..cols).flat_map(at).collect()
        }
        let (n, m) = (self.u_count, self.v_count);
        let s = NurbsSurface::new(
            self.u_degree,
            self.v_degree,
            self.u_knots.clone(),
            self.v_knots.clone(),
            turned(&self.points, n, m),
            self.weights.as_ref().map(|w| turned(w, n, m)),
        )?;
        let (u, v) = s.breaks();
        match (without_slivers(u), without_slivers(v)) {
            (None, None) => Ok(s),
            (a, b) => s.trimmed(a.unwrap_or(s.domain().0), b.unwrap_or(s.domain().1)),
        }
    }
}

fn place(h: &Hom) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}

fn put(h: &mut Hom, p: Point) {
    *h = [p.x * h[3], p.y * h[3], p.z * h[3], h[3]];
}

/// The line or circle that a curve traces exactly, running the same way.
///
/// The control points prove both. Places on the curve would not: one of degree 15 can
/// meet a circle in 34 places and leave it between them.
pub fn line_or_circle(c: &NurbsCurve) -> Option<Curve> {
    let pts = c.control_points();
    let (a, z) = (place(&pts[0]), place(&pts[pts.len() - 1]));
    let size = pts.iter().map(|p| place(p).dist(a)).fold(0.0, f64::max);
    let tol = 1e-9 * size.max(1e-3);
    if a.dist(z) > tol {
        let d = (z - a).unit();
        let mut last = 0.0f64;
        let straight = pts.iter().all(|p| {
            let p = place(p);
            let along = (p - a).dot(d);
            let ok = (p - a).reject(d).norm() <= tol && along >= last - tol;
            last = last.max(along);
            ok
        });
        if straight {
            return Some(Curve::Line { o: a, d });
        }
    }
    if c.degree() < 2 {
        return None;
    }
    let (lo, hi) = c.domain();
    let at = |k: f64| c.eval(lo + (hi - lo) * k);
    let (p, q, r) = (at(0.0), at(0.31), at(0.67));
    let (u, v) = (q - p, r - p);
    let n = u.cross(v);
    let n2 = n.norm2();
    if n2 < 1e-12 * powi(size, 4) {
        return None;
    }
    let o = p + (v.cross(n) * -u.norm2() + u.cross(n) * v.norm2()) * (-0.5 / n2);
    let radius = o.dist(p);
    if !(radius.is_finite() && radius < 1e6 * size) {
        return None;
    }
    // Three points give the turning direction, unless the curve runs round more
    // than once.
    let f = Frame::from_zx(o, n, p - o);
    let turned = turning(c, &f, radius, tol)?;
    (turned <= TAU + 1e-6).then_some(Curve::Circle { f, r: radius })
}

/// The angle by which a curve runs round a circle. `None` when it leaves the circle,
/// turns back, or gives no proof that it does neither.
fn turning(c: &NurbsCurve, f: &Frame, r: f64, tol: f64) -> Option<f64> {
    let mut turned = 0.0;
    // A circle needs a few cuts. Rounding can keep the proof from a curve whose radius
    // is a million times its size, however small the pieces are.
    let mut tries = 64 * c.spans().len();
    for span in c.spans() {
        let seen = |h: &Hom| {
            let v = Vec3::new(h[0], h[1], h[2]) - f.o * h[3];
            [v.dot(f.x), v.dot(f.y), v.dot(f.z), h[3]]
        };
        let mut pieces = vec![span.points.iter().map(seen).collect::<Vec<Hom>>()];
        while let Some(piece) = pieces.pop() {
            tries = tries.checked_sub(1)?;
            let ends = [piece[0], piece[piece.len() - 1]].map(|h| place(&h));
            let off = |p: &Point| p.z.abs() > tol || (p.norm() - r).abs() > tol;
            if ends.iter().any(off) {
                return None;
            }
            if runs_round(&piece, r, tol) {
                turned += ends[0].angle(ends[1]);
            } else {
                let (a, b) = halves(piece);
                pieces.extend([b, a]);
            }
        }
    }
    Some(turned)
}

/// Whether the control points of a Bezier piece prove that it runs forwards round a
/// circle about the origin, by less than half a turn.
///
/// The distance from the plane, the square of the distance from the centre and the
/// speed of the angle are quotients of polynomials. Each lies between the smallest and
/// the largest quotient of their Bernstein coefficients.
fn runs_round(piece: &[Hom], r: f64, tol: f64) -> bool {
    let p = piece.len() - 1;
    let dot = |a: &Hom, b: &Hom| a[0] * b[0] + a[1] * b[1];
    let (a, b) = (&piece[0], &piece[p]);
    let (la, lb) = (dot(a, a).sqrt(), dot(b, b).sqrt());
    let middle = [a[0] / la + b[0] / lb, a[1] / la + b[1] / lb, 0.0, 0.0];
    if !piece
        .iter()
        .all(|h| h[2].abs() <= tol * h[3] && dot(h, &middle) > 0.0)
    {
        return false;
    }
    // The pairs of coefficients that make up one of a product, with their shares.
    let pairs = |q: usize, k: usize| {
        let all = choose(p + q, k);
        (k.saturating_sub(q)..=k.min(p))
            .map(move |i| (i, k - i, choose(p, i) * choose(q, k - i) / all))
    };
    let round = (0..=2 * p).all(|k| {
        let (mut off, mut w) = (0.0, 0.0);
        for (i, j, share) in pairs(p, k) {
            let (a, b) = (&piece[i], &piece[j]);
            off += share * (dot(a, b) - r * r * a[3] * b[3]);
            w += share * a[3] * b[3];
        }
        off.abs() <= tol * r * w
    });
    // It may go back by less than the tolerance, because rounding does that where the
    // speed is zero.
    let least = piece.iter().map(|h| h[3]).fold(f64::INFINITY, f64::min);
    let back = tol * r * least * least / p as f64;
    round
        && (0..2 * p).all(|k| {
            let turn = pairs(p - 1, k).map(|(i, j, share)| {
                let (a, b, c) = (&piece[i], &piece[j], &piece[j + 1]);
                share * (a[0] * (c[1] - b[1]) - a[1] * (c[0] - b[0]))
            });
            turn.sum::<f64>() >= -back
        })
}

/// The number of ways to choose `k` of `n` things, which is exact for the degrees here.
fn choose(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64)
}

/// The two halves of a Bezier piece.
fn halves(mut piece: Vec<Hom>) -> (Vec<Hom>, Vec<Hom>) {
    let mut first = Vec::with_capacity(piece.len());
    for left in (0..piece.len()).rev() {
        first.push(piece[0]);
        for i in 0..left {
            piece[i] = std::array::from_fn(|k| 0.5 * (piece[i][k] + piece[i + 1][k]));
        }
    }
    (first, piece)
}

/// The plane that holds every control point, with the natural normal of the
/// surface.
pub fn plane_of(s: &NurbsSurface) -> Option<Surface> {
    let (nu, nv) = s.counts();
    let pts = s.control_points();
    let o = place(&pts[0]);
    // Most surfaces are not flat, and their corners show it.
    let size = s.bbox(s.domain().0, s.domain().1).diagonal();
    let tol = 1e-9 * size.max(1e-3);
    let [a, b, c] = [nu - 1, nu * (nv - 1), nu * nv - 1].map(|i| place(&pts[i]) - o);
    let far = |n: Vec3| (a.dot(n).abs()).max(b.dot(n).abs()).max(c.dot(n).abs());
    if let Some(n) = a
        .cross(b)
        .try_unit()
        .filter(|_| a.cross(b).norm() > 0.01 * size * size)
        && far(n) > 1e-6 * size
    {
        return None;
    }
    let at = |i: usize, j: usize| place(&pts[i + j * nu]);
    let mut n = Vec3::ZERO;
    for i in 1..nu {
        for j in 1..nv {
            let o = at(i - 1, j - 1);
            n += (at(i, j - 1) - o).cross(at(i - 1, j) - o);
        }
    }
    if n.norm() < 1e-9 * size * size {
        return None;
    }
    let f = Frame::from_z(o, n);
    pts.iter()
        .all(|p| (place(p) - o).dot(f.z).abs() <= tol)
        .then_some(Surface::Plane(f))
}

/// Control points as lines across one direction: line `k` holds the points
/// `k * step + j * other` for `j` below `count`.
struct Net<'a> {
    points: &'a mut [Hom],
    step: usize,
    other: usize,
    count: usize,
    lines: usize,
}

impl Net<'_> {
    fn at(&self, line: usize, j: usize) -> Point {
        place(&self.points[line * self.step + j * self.other])
    }
    fn set(&mut self, line: usize, j: usize, p: Point) {
        put(&mut self.points[line * self.step + j * self.other], p);
    }

    /// Puts right what rounding has done to joints and ends. `seam` is the gap
    /// that may be between ends that should meet. Returns whether anything had
    /// to move.
    fn tidy(&mut self, knots: &[f64], degree: usize, size: f64, seam: f64) -> bool {
        let (tiny, last) = (1e-14 * size, self.lines - 1);
        let mut moved = false;
        // Ends that are drawn together to one point.
        for line in [0, last] {
            let far = (1..self.count).map(|j| self.at(line, j).dist(self.at(line, 0)));
            let far = far.fold(0.0, f64::max);
            if self.count > 1 && far > 0.0 && far <= ROUNDING.min(1e-3 * size) {
                let sum = (0..self.count).fold(Vec3::ZERO, |s, j| s + self.at(line, j));
                let p = sum / self.count as f64;
                (0..self.count).for_each(|j| self.set(line, j, p));
                moved = true;
            }
        }
        // Joints where nothing but the control points makes the pieces fit.
        let mut i = degree + 1;
        while i < knots.len() - degree - 1 {
            let run = knots[i..].iter().take_while(|&&k| k == knots[i]).count();
            if run >= degree && degree > 1 {
                moved |= self.straighten(i - 1, i - 2, i, tiny);
            }
            i += run;
        }
        // Ends that meet.
        let gap = |s: &Self, j: usize| s.at(0, j).dist(s.at(last, j));
        let wide = (0..self.count).map(|j| gap(self, j)).fold(0.0, f64::max);
        let point = (1..self.count).all(|j| self.at(0, j) == self.at(0, 0));
        if last > 2 && wide <= seam.min(1e-3 * size) && (self.count == 1 || !point) {
            if wide > 0.0 {
                for j in 0..self.count {
                    let p = (self.at(0, j) + self.at(last, j)) * 0.5;
                    self.set(0, j, p);
                    self.set(last, j, p);
                }
                moved = true;
            }
            if degree > 1 && self.straighten(0, last - 1, 1, tiny) {
                for j in 0..self.count {
                    let p = self.at(0, j);
                    self.set(last, j, p);
                }
                moved = true;
            }
        }
        moved
    }

    /// Moves the points of a line onto the straight way between their
    /// neighbours, if no more than rounding keeps them from it.
    fn straighten(&mut self, line: usize, a: usize, b: usize, tiny: f64) -> bool {
        let on = |s: &Self, j: usize| {
            let (p, q) = (s.at(a, j), s.at(b, j));
            let d = q - p;
            let k = ((s.at(line, j) - p).dot(d) / d.norm2().max(1e-300)).clamp(0.0, 1.0);
            p + d * k
        };
        let off = (0..self.count).map(|j| on(self, j).dist(self.at(line, j)));
        let off = off.fold(0.0, f64::max);
        if off <= tiny || off > ROUNDING {
            return false;
        }
        for j in 0..self.count {
            let p = on(self, j);
            self.set(line, j, p);
        }
        true
    }
}

/// The surface without the small gaps and creases that the limited digits of a
/// file leave. Ends that are at most `seam` apart are joined.
pub fn tidy(s: NurbsSurface, seam: f64) -> NurbsSurface {
    let (nu, nv) = s.counts();
    let mut points = s.control_points().to_vec();
    let size = s.bbox(s.domain().0, s.domain().1).diagonal();
    let mut moved = false;
    for along_v in [false, true] {
        let knots = if along_v { s.knots().1 } else { s.knots().0 };
        let degree = if along_v {
            s.degrees().1
        } else {
            s.degrees().0
        };
        let mut net = Net {
            points: &mut points,
            step: if along_v { nu } else { 1 },
            other: if along_v { 1 } else { nu },
            count: if along_v { nu } else { nv },
            lines: if along_v { nv } else { nu },
        };
        moved |= net.tidy(knots, degree, size, seam);
    }
    if !moved {
        return s;
    }
    let (p, q) = s.degrees();
    let (ku, kv) = (s.knots().0.to_vec(), s.knots().1.to_vec());
    NurbsSurface::from_homogeneous(p, q, ku, kv, points).unwrap_or(s)
}

/// The same for a curve.
pub fn tidy_curve(c: NurbsCurve) -> NurbsCurve {
    let mut points = c.control_points().to_vec();
    let (a, b) = c.domain();
    let size = c.bbox(a, b).diagonal();
    let mut net = Net {
        step: 1,
        other: 1,
        count: 1,
        lines: points.len(),
        points: &mut points,
    };
    if !net.tidy(c.knots(), c.degree(), size, ROUNDING) {
        return c;
    }
    NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), points).unwrap_or(c)
}

/// Whether the two ends of a direction lie on each other, smoothly or not, and
/// are more than a point.
pub fn ends_meet(s: &NurbsSurface, along_v: bool) -> bool {
    let (nu, nv) = s.counts();
    let pts = s.control_points();
    let (n, step, last) = if along_v {
        (nu, 1, nu * (nv - 1))
    } else {
        (nv, nu, nu - 1)
    };
    let tol = 1e-9 * s.bbox(s.domain().0, s.domain().1).diagonal();
    let at = |i: usize| place(&pts[i]);
    (0..n).all(|k| at(k * step).dist(at(k * step + last)) <= tol)
        && (1..n).any(|k| at(k * step).dist(at(0)) > tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::vec::vec3;

    fn found(c: &BsplineCurve) -> Option<Curve> {
        line_or_circle(&c.to_nurbs().unwrap())
    }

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
        let Some(Curve::Circle { f, r }) = found(&c) else {
            panic!()
        };
        assert!((r - 3.0).abs() < 1e-12 && f.o.dist(vec3(1.0, 0.0, 2.0)) < 1e-12 && f.z.z > 0.0);
        c.points.reverse();
        let Some(Curve::Circle { f, .. }) = found(&c) else {
            panic!()
        };
        assert!(f.z.z < 0.0);
        c.points[3].x += 1e-3;
        assert!(found(&c).is_none());
    }

    /// A curve that meets the circle of radius 1 within 4e-10 in the places `k / 31`,
    /// 0.31 and 0.67 and is up to 2e-4 away from it between them.
    #[test]
    fn a_curve_that_meets_a_circle_in_many_places_is_no_circle() {
        let half = [
            (0.0977207130051, -0.995213877641),
            (0.385002088695, -0.962405039314),
            (1.85448482875, -0.802738435435),
            (-0.393710176216, 1.18380100749),
            (2.60657914691, -3.66971485828),
            (-0.575284542848, 5.81062481301),
            (2.15703223734, -8.48529651247),
            (0.580605605093, 9.90877640606),
        ];
        let points: Vec<_> = (0..16)
            .map(|i: usize| {
                let (x, y) = half[i.min(15 - i)];
                vec3(x, if i < 8 { y } else { -y }, 0.0)
            })
            .collect();
        let knots = [[0.0; 16], [1.0; 16]].concat();
        let c = NurbsCurve::new(15, knots, points, None).unwrap();
        let off = |t: f64| (c.eval(t).norm() - 1.0).abs();
        assert!((0..=31).all(|i| off(i as f64 / 31.0) < 5e-10));
        assert!((0..=400).any(|i| off(i as f64 / 400.0) > 1.9e-4));
        assert!(line_or_circle(&c).is_none());
    }

    #[test]
    fn a_circle_of_any_degree_is_recognised() {
        let mut tried = 0;
        for (o, r) in [(Vec3::ZERO, 2.0), (vec3(-700.0, 300.0, 900.0), 40.0)] {
            let f = Frame::from_zx(o, vec3(1.0, -2.0, 0.5), vec3(0.3, 0.7, 1.0));
            for angle in [0.01, 1.0, 3.0, 5.0, TAU] {
                let arc = NurbsCurve::arc(&f, r, 0.4, 0.4 + angle).unwrap();
                for more in [0, 1, 3, 8, 13] {
                    let c = arc.elevate_degree(more).unwrap();
                    let (a, b) = c.domain();
                    let c = c.insert_knot(0.7 * a + 0.3 * b, 1).unwrap();
                    for (c, z) in [(c.reversed(), -f.z), (c, f.z)] {
                        let Some(Curve::Circle { f: g, r: s }) = line_or_circle(&c) else {
                            panic!("{angle} {more}")
                        };
                        // The centre of a short arc is known less well.
                        let near = 1e-12 * o.norm().max(r) / (angle * angle).min(1.0);
                        assert!(g.o.dist(o) < near && (s - r).abs() < near, "{angle} {more}");
                        assert!(g.z.dot(z) > 1.0 - 1e-9);
                        tried += 1;
                    }
                }
            }
        }
        assert_eq!(tried, 100);
        // A whole turn in one piece, from "The NURBS Book".
        let points = [(0, -1), (4, -1), (2, 3), (-2, 3), (-4, -1), (0, -1)];
        let points = points.map(|(x, y)| vec3(x as f64, y as f64, 0.0)).to_vec();
        let weights = vec![1.0, 0.2, 0.2, 0.2, 0.2, 1.0];
        let knots = [[0.0; 6], [1.0; 6]].concat();
        let c = NurbsCurve::new(5, knots, points, Some(weights)).unwrap();
        assert!(
            matches!(line_or_circle(&c), Some(Curve::Circle { r, .. }) if (r - 1.0).abs() < 1e-12)
        );
    }

    /// The circle `(1 - s s, 2 s) / (1 + s s)`, where `s` runs forwards but for a stretch
    /// of 0.02, or turns round twice.
    #[test]
    fn a_curve_that_turns_back_on_a_circle_is_no_circle() {
        // `s` has the derivative (t - 0.5)^2 - e.
        let curve = |e: f64| {
            let s = [0.0, 0.25 - e, -0.5, 1.0 / 3.0];
            let mut w = [0.0; 7];
            for i in 0..4 {
                (0..4).for_each(|j| w[i + j] += s[i] * s[j]);
            }
            // From powers of t to the polynomials of Bernstein.
            let bernstein = |a: &dyn Fn(usize) -> f64, k: usize| -> f64 {
                (0..=k).map(|i| a(i) * choose(k, i) / choose(6, i)).sum()
            };
            let one = |i: usize| f64::from(i == 0);
            let points = (0..7).map(|k| {
                let y = bernstein(&|i| 2.0 * s.get(i).unwrap_or(&0.0), k);
                [
                    bernstein(&|i| one(i) - w[i], k),
                    y,
                    0.0,
                    bernstein(&|i| one(i) + w[i], k),
                ]
            });
            let knots = [[0.0; 7], [1.0; 7]].concat();
            NurbsCurve::from_homogeneous(6, knots, points.collect()).unwrap()
        };
        assert!(line_or_circle(&curve(1e-4)).is_none());
        // It stands still in the middle, and it slows down there.
        for e in [0.0, -1e-4] {
            assert!(
                matches!(line_or_circle(&curve(e)), Some(Curve::Circle { .. })),
                "{e}"
            );
        }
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
        let n = c.to_nurbs().unwrap();
        for i in 0..=20 {
            let t = i as f64 / 20.0;
            assert!((n.eval(t).x - t).abs() < 1e-15);
        }
        assert!(matches!(found(&c), Some(Curve::Line { .. })));
    }

    #[test]
    fn tight_bends_are_not_cut() {
        // Straight, a quarter turn of radius 0.5, straight, over the length.
        let (long, r) = (1000.0, 0.5);
        let (a, b) = (long, long + r * std::f64::consts::FRAC_PI_2);
        let row = [
            (0.0, 0.0),
            (0.5 * long, 0.0),
            (long, 0.0),
            (long + r, 0.0),
            (long + r, r),
            (long + r, r + 0.5 * long),
            (long + r, r + long),
        ];
        let mut c = BsplineCurve {
            degree: 2,
            points: row.iter().map(|&(x, z)| vec3(x, 0.0, z)).collect(),
            weights: Some([1.0, 1.0, 1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0, 1.0, 1.0].to_vec()),
            knots: vec![0.0, 0.0, 0.0, a, a, b, b, b + long, b + long, b + long],
        };
        let cuts = |c: &BsplineCurve| {
            let c = c.to_nurbs().unwrap();
            let s = NurbsSurface::extrude(&c, Vec3::Y, 0.0, 100.0).unwrap();
            assert_eq!(s.creases(true).next(), None);
            assert_eq!(s.creases(false).collect::<Vec<_>>(), c.corners());
            c.corners()
        };
        assert_eq!(cuts(&c), []);
        // A real corner is found, however small the bend next to it.
        c.points[5].x += 0.01;
        assert_eq!(cuts(&c), [b]);
    }
}
