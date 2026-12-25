//! Curves that belong to one wall of a loft, made to go together.
//!
//! A wall runs through one segment of every section. Its control points in one
//! direction are those of the segments, so all segments need the same degree and
//! the same knots. There is more to it where a segment is smooth but has pieces
//! that run at different speeds, like the quarters of a circle in rational form.
//! Between two sections the speeds mix, and the wall gets a crease along the
//! joint, unless both sides of the joint run equally fast in every section.

use super::profile::{Segment, Shape};
use super::section::Cut;
use super::spline;
use crate::geom::nurbs::{Hom, NurbsCurve, NurbsError};
use crate::math::{Point, Vec3, powf};

/// The segments on their cuts as curves with one degree and one set of knots.
/// `None` where that cannot be done.
pub(super) fn together(row: &[(&Segment, Cut)]) -> Option<Vec<NurbsCurve>> {
    let even = !alike(row);
    let mut curves: Vec<NurbsCurve> = Vec::with_capacity(row.len());
    for (s, cut) in row {
        let c = spline::lifted(s, cut);
        let c = c.with_domain(0.0, 1.0).ok()?;
        let c = if even { evened(&c, s.is_ring())? } else { c };
        curves.push(with_plain_ends(&c)?);
    }
    NurbsCurve::make_compatible(&curves).ok()
}

/// Whether the joints of all segments are of one kind already. The pieces of arcs
/// that go around by the same angle are.
fn alike(row: &[(&Segment, Cut)]) -> bool {
    let turn = |s: &Segment| match &s.shape {
        Shape::Line => Some(0.0),
        Shape::Arc { sweep, .. } | Shape::Ellipse { sweep, .. } => Some(sweep.abs()),
        Shape::Spline(c) => (c.spans().len() == 1).then_some(0.0),
    };
    // Up to a quarter turn there is one piece only.
    let one = |t: f64| t <= std::f64::consts::FRAC_PI_2;
    let first = turn(row[0].0);
    row.iter().all(|(s, _)| match (turn(s), first) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-12 || one(a) && one(b) && !s.is_ring(),
        _ => false,
    })
}

/// Weight, and how it and the point change, at an end of a piece whose range has
/// length one.
fn slope(net: &[Hom], end: usize) -> Hom {
    let n = net.len();
    let (a, b) = if end == 0 { (net[0], net[1]) } else { (net[n - 2], net[n - 1]) };
    std::array::from_fn(|i| (b[i] - a[i]) * (n - 1) as f64)
}

/// The same curve with both sides of every joint equally fast.
fn evened(c: &NurbsCurve, ring: bool) -> Option<NurbsCurve> {
    let mut nets: Vec<Vec<Hom>> = c.spans().map(|s| s.points.to_vec()).collect();
    let mut long: Vec<f64> = c.spans().map(|s| s.t1 - s.t0).collect();
    let n = nets.len();
    let joints = if ring { n } else { n - 1 };
    let size = c.control_points().iter().flatten().fold(0.0f64, |m, x| m.max(x.abs()));
    let smooth = (0..joints).all(|k| {
        let j = (k + 1) % n;
        let (l, r) = (slope(&nets[k], 1), slope(&nets[j], 0));
        (0..4).all(|i| {
            let (l, r) = (l[i] / long[k], r[i] / long[j]);
            (l - r).abs() <= 1e-11 * (size + l.abs() + r.abs())
        })
    });
    if smooth {
        return Some(c.clone());
    }
    if c.is_rational() {
        // A common factor of points and weights makes the weight one at the
        // joints, with no slope there.
        for net in &mut nets {
            let (a, b) = (net[0][3], net[net.len() - 1][3]);
            let (da, db) = (slope(net, 0)[3], slope(net, 1)[3]);
            let q = [1.0 / a, 1.0 / a - da / (3.0 * a * a), 1.0 / b + db / (3.0 * b * b), 1.0 / b];
            if !q.iter().all(|&x| x > 0.0) {
                return None;
            }
            *net = times(net, &q);
        }
    }
    let speed = |net: &[Hom], end: usize| {
        let s = slope(net, end);
        Vec3::new(s[0], s[1], s[2]).norm()
    };
    for k in 1..n {
        long[k] = long[k - 1] * speed(&nets[k], 0) / speed(&nets[k - 1], 1);
    }
    let seam = long[0] * speed(&nets[n - 1], 1) / (long[n - 1] * speed(&nets[0], 0));
    if ring && (seam - 1.0).abs() > 1e-7 {
        return None;
    }
    let total: f64 = long.iter().sum();
    let p = nets[0].len() - 1;
    let mut points = vec![nets[0][0]];
    let mut knots = vec![0.0; p + 1];
    let mut t = 0.0;
    for (net, l) in nets.iter().zip(&long) {
        points.extend_from_slice(&net[1..]);
        t += l / total;
        knots.extend(std::iter::repeat_n(t, p));
    }
    let m = knots.len();
    knots[m - p..].fill(1.0);
    knots.push(1.0);
    NurbsCurve::from_homogeneous(p, knots, points).ok()
}

/// A piece times a cubic.
fn times(net: &[Hom], q: &[f64; 4]) -> Vec<Hom> {
    let p = net.len() - 1;
    let choose = |n: usize, k: usize| (0..k).fold(1.0, |b, i| b * (n - i) as f64 / (i + 1) as f64);
    (0..=p + 3)
        .map(|k| {
            let mut sum = [0.0; 4];
            for i in k.saturating_sub(3)..=k.min(p) {
                let f = choose(p, i) * choose(3, k - i) * q[k - i];
                (0..4).for_each(|c| sum[c] += f * net[i][c]);
            }
            sum.map(|x| x / choose(p + 3, k))
        })
        .collect()
}

/// The same curve with weight one at both ends, so that neighbours share the
/// curve between them. The parameter `t` becomes `(1 + c) s / (1 + c s)`.
fn with_plain_ends(c: &NurbsCurve) -> Option<NurbsCurve> {
    let points = c.control_points();
    let (a, b) = (points[0][3], points[points.len() - 1][3]);
    if (a, b) == (1.0, 1.0) {
        return Some(c.clone());
    }
    let p = c.degree();
    let k = powf(a / b, 1.0 / p as f64) - 1.0;
    let knots: Vec<f64> = c.knots().iter().map(|&t| t / (1.0 + k - k * t)).collect();
    let mut out: Vec<Hom> = Vec::with_capacity(points.len());
    for (i, h) in points.iter().enumerate() {
        let f: f64 = knots[i + 1..=i + p].iter().map(|s| 1.0 + k * s).product();
        out.push(h.map(|x| x * f / a));
    }
    out[0][3] = 1.0;
    out[points.len() - 1][3] = 1.0;
    NurbsCurve::from_homogeneous(p, knots, out).ok()
}

/// All control points in one point, with the weights of a row.
pub(super) fn gathered(row: &[Hom], p: Point) -> Vec<Hom> {
    row.iter().map(|h| [p.x * h[3], p.y * h[3], p.z * h[3], h[3]]).collect()
}

/// Where a smooth wall is at each section, and which way it goes there.
///
/// The rows are points on one cubic spline for each column of control points. It
/// has no jump in the second derivative, and its end pieces are parabolas where
/// no slope is given.
pub(super) struct Along {
    /// Parameter of each section.
    pub at: Vec<f64>,
    pub closed: bool,
    /// Slopes asked for at the ends.
    pub ends: [Option<Vec3>; 2],
}

impl Along {
    /// The cubic pieces between the sections, each with four rows of points.
    pub fn pieces(&self, rows: &[Vec<Hom>]) -> Vec<[Vec<Hom>; 4]> {
        let n = self.at.len();
        let width = rows[0].len();
        let row = |i: usize| &rows[i % rows.len()];
        let steps = if self.closed { rows.len() } else { n - 1 };
        let h: Vec<f64> = (0..steps).map(|i| self.at[i + 1] - self.at[i]).collect();
        let mut out: Vec<[Vec<Hom>; 4]> = (0..steps)
            .map(|i| {
                let (a, b) = (row(i).clone(), row(i + 1).clone());
                [a.clone(), a, b.clone(), b]
            })
            .collect();
        for x in 0..width {
            for c in 0..4 {
                let y: Vec<f64> = (0..=steps).map(|i| row(i)[x][c]).collect();
                let m = if self.closed {
                    spline::ring_slopes(&h, &y[..steps])
                } else {
                    let end = |e: usize| {
                        let w = row(e * steps)[x][3];
                        self.ends[e].map(|d| if c < 3 { [d.x, d.y, d.z][c] * w } else { 0.0 })
                    };
                    slopes(&h, &y, [end(0), end(1)])
                };
                for i in 0..steps {
                    out[i][1][x][c] = y[i] + m[i] * h[i] / 3.0;
                    out[i][2][x][c] = y[i + 1] - m[(i + 1) % m.len()] * h[i] / 3.0;
                }
            }
        }
        out
    }
}

/// Slopes of the smooth cubic spline through `y`, with steps `h` between them.
fn slopes(h: &[f64], y: &[f64], ends: [Option<f64>; 2]) -> Vec<f64> {
    let n = h.len();
    let rise = |i: usize| (y[i + 1] - y[i]) / h[i];
    if let (1, [None, None]) = (n, ends) {
        return vec![rise(0); 2];
    }
    // One equation for each point: `low m[i-1] + mid m[i] + up m[i+1] = r`.
    let equation = |i: usize| -> [f64; 4] {
        match i {
            0 => ends[0].map_or([0.0, 1.0, 1.0, 2.0 * rise(0)], |s| [0.0, 1.0, 0.0, s]),
            i if i == n => {
                ends[1].map_or([1.0, 1.0, 0.0, 2.0 * rise(n - 1)], |s| [0.0, 1.0, 0.0, s])
            }
            i => {
                let (a, b) = (1.0 / h[i - 1], 1.0 / h[i]);
                [a, 2.0 * (a + b), b, 3.0 * (rise(i - 1) * a + rise(i) * b)]
            }
        }
    };
    let (mut up, mut m) = (vec![0.0; n + 1], vec![0.0; n + 1]);
    for i in 0..=n {
        let [low, mid, high, r] = equation(i);
        let (u, v) = if i > 0 { (up[i - 1], m[i - 1]) } else { (0.0, 0.0) };
        let d = mid - low * u;
        (up[i], m[i]) = (high / d, (r - low * v) / d);
    }
    for i in (0..n).rev() {
        m[i] -= up[i] * m[i + 1];
    }
    m
}

/// One curve or surface direction from cubic pieces that follow each other.
pub(super) fn joined<T: Clone>(pieces: &[[T; 4]], at: &[f64]) -> (Vec<f64>, Vec<T>) {
    let mut knots = vec![at[0]; 4];
    let mut rows = vec![pieces[0][0].clone()];
    for (p, &t) in pieces.iter().zip(&at[1..]) {
        rows.extend([p[1].clone(), p[2].clone()]);
        knots.extend([t; 2]);
    }
    rows.push(pieces[pieces.len() - 1][3].clone());
    let last = knots[knots.len() - 1];
    knots.extend([last; 2]);
    (knots, rows)
}

/// The control points of each piece in `u` of a row on the knots of `like`.
pub(super) fn split(like: &NurbsCurve, row: &[Hom]) -> Result<Vec<Vec<Hom>>, NurbsError> {
    let c = NurbsCurve::from_homogeneous(like.degree(), like.knots().to_vec(), row.to_vec())?;
    Ok(c.spans().map(|s| s.points.to_vec()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec::vec3;

    /// Around a closed curve, the speeds have to come back to what they were. With one
    /// piece there is nothing to change about that.
    #[test]
    fn a_ring_with_an_uneven_seam_has_no_even_form() {
        let ring = |first: f64, last: f64| {
            let points = [
                vec3(0.0, 0.0, 0.0),
                vec3(first, 0.0, 0.0),
                vec3(3.0, 4.0, 0.0),
                vec3(-3.0, 4.0, 0.0),
                vec3(-last, 0.0, 0.0),
                vec3(0.0, 0.0, 0.0),
            ];
            let knots = [vec![0.0; 6], vec![1.0; 6]].concat();
            NurbsCurve::new(5, knots, points.to_vec(), None).unwrap()
        };
        assert!(evened(&ring(1.0, 1.0), true).is_some());
        assert!(evened(&ring(1.0, 1.5), false).is_some());
        assert!(evened(&ring(1.0, 1.5), true).is_none());
        assert!(evened(&ring(1.0, 1.0 + 1e-6), true).is_none());
    }
}
