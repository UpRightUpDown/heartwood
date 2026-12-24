//! Cubic B-splines through exact curves.

use heartwood::geom::Curve;
use heartwood::math::Point;

/// A cubic with double inner knots, so it is smooth in its first derivative.
pub struct Cubic {
    pub points: Vec<Point>,
    /// Distinct knots. The first and last count four times, the rest twice.
    pub knots: Vec<f64>,
}

/// Follows `curve` from `t0` to `t1` within `tol`. Each piece agrees with the
/// curve in position and derivative at both ends, and is split until its
/// distance from the curve at three inner points is well below `tol`.
pub fn fit(curve: &Curve, t0: f64, t1: f64, tol: f64) -> Cubic {
    let mut cuts = vec![t0];
    if let Curve::Section(s) = curve {
        // The exact curve is smooth between its nodes only.
        let len = s.domain().1;
        let eps = 1e-9 * len;
        for turn in 0..if s.closed { 2 } else { 1 } {
            for n in &s.nodes {
                let t = n.t + turn as f64 * len;
                if t > cuts[cuts.len() - 1] + eps && t < t1 - eps {
                    cuts.push(t);
                }
            }
        }
    }
    cuts.push(t1);
    let (p, d) = curve.d1(t0);
    let mut out = Cubic {
        points: vec![p, p],
        knots: vec![t0],
    };
    let mut a = (t0, p, d);
    for &t in &cuts[1..] {
        let (p, d) = curve.d1(t);
        let b = (t, p, d);
        span(curve, a, b, tol, 0, &mut out);
        a = b;
    }
    out
}

type End = (f64, Point, Point);

fn span(curve: &Curve, a: End, b: End, tol: f64, depth: u32, out: &mut Cubic) {
    let h = (b.0 - a.0) / 3.0;
    let (q0, q1) = (a.1 + a.2 * h, b.1 - b.2 * h);
    let close = [0.25, 0.5, 0.75].iter().all(|&s| {
        let r = 1.0 - s;
        let p =
            a.1 * (r * r * r) + q0 * (3.0 * r * r * s) + q1 * (3.0 * r * s * s) + b.1 * (s * s * s);
        p.dist(curve.eval(a.0 + (b.0 - a.0) * s)) <= 0.5 * tol
    });
    if close || depth >= 10 {
        // The point at a joint follows from its two neighbours, so the next
        // span overwrites it. The one behind the last span stays as the end.
        let last = out.points.len() - 1;
        out.points[last] = q0;
        out.points.push(q1);
        out.points.push(b.1);
        out.knots.push(b.0);
        return;
    }
    let t = 0.5 * (a.0 + b.0);
    let (p, d) = curve.d1(t);
    span(curve, a, (t, p, d), tol, depth + 1, out);
    span(curve, (t, p, d), b, tol, depth + 1, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nurbs::BsplineCurve;
    use heartwood::math::Frame;

    #[test]
    fn a_fitted_curve_stays_close() {
        let c = Curve::Ellipse {
            f: Frame::WORLD,
            a: 5.0,
            b: 2.0,
        };
        let s = fit(&c, 0.3, 5.0, 1e-6);
        let n = s.knots.len();
        let mut knots = Vec::new();
        for (i, &k) in s.knots.iter().enumerate() {
            knots.resize(knots.len() + if i == 0 || i == n - 1 { 4 } else { 2 }, k);
        }
        assert_eq!(knots.len(), s.points.len() + 4);
        let b = BsplineCurve {
            degree: 3,
            points: s.points,
            weights: None,
            knots,
        };
        let b = b.to_nurbs().unwrap();
        for i in 0..=1000 {
            let t = 0.3 + 4.7 * i as f64 / 1000.0;
            assert!(b.eval(t).dist(c.eval(t)) < 1e-6);
        }
    }
}
