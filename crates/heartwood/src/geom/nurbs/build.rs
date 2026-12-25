//! Curves and surfaces that are exact copies of simpler shapes.

use super::knots::{Lines, transposed, unify};
use super::{Hom, NurbsCurve, NurbsError, NurbsSurface, project};
use crate::math::{Frame, HALF_PI, Point, Vec3, cosh, sin_cos, sinh};
use std::f64::consts::TAU;

/// Knots and control points `(w cos, w sin, w)` of a unit circle arc of degree
/// two, in pieces of at most a quarter turn.
fn unit_arc(a0: f64, a1: f64) -> Result<(Vec<f64>, Vec<[f64; 3]>), NurbsError> {
    let sweep = a1 - a0;
    if !sweep.is_finite() {
        return Err(NurbsError::Geometry);
    }
    if sweep <= 0.0 {
        return Err(NurbsError::EmptyDomain);
    }
    if sweep > TAU * (1.0 + 1e-12) {
        return Err(NurbsError::Geometry);
    }
    let full = sweep >= TAU * (1.0 - 1e-12);
    let n = (sweep / HALF_PI * (1.0 - 1e-12)).ceil().max(1.0);
    let half = 0.5 * sweep / n;
    let (_, w) = sin_cos(half);
    let angle = |k: f64| if k == 2.0 * n { a1 } else { a0 + half * k };
    let mut knots = vec![a0; 3];
    let mut pts = Vec::new();
    for k in 0..=2 * n as usize {
        let (s, c) = sin_cos(angle(k as f64));
        // The middle control point lies at distance 1/w, times its weight w.
        pts.push([c, s, if k % 2 == 1 { w } else { 1.0 }]);
        if k % 2 == 0 && k > 0 {
            knots.extend([angle(k as f64); 2]);
        }
    }
    knots.push(a1);
    if full {
        let last = pts.len() - 1;
        pts[last] = pts[0];
    }
    Ok((knots, pts))
}

fn hom(p: Vec3, w: f64) -> Hom {
    [p.x, p.y, p.z, w]
}

impl NurbsCurve {
    /// The straight line from `a` to `b` over the domain `[t0, t1]`.
    pub fn line(a: Point, b: Point, t0: f64, t1: f64) -> Result<Self, NurbsError> {
        Self::new(1, vec![t0, t0, t1, t1], vec![a, b], None)
    }

    /// The circle arc `o + radius (cos a x + sin a y)` for `a` from `a0` to
    /// `a1`, at most one turn.
    ///
    /// The parameter is the angle at the ends and in the middle of each piece,
    /// and within 0.017 rad of it elsewhere. Pieces are at most a quarter turn.
    pub fn arc(frame: &Frame, radius: f64, a0: f64, a1: f64) -> Result<Self, NurbsError> {
        Self::ellipse_arc(frame, radius, radius, a0, a1)
    }

    /// The ellipse arc `o + rx cos a x + ry sin a y` for `a` from `a0` to `a1`,
    /// at most one turn. The parameter is as in [`arc`](Self::arc).
    pub fn ellipse_arc(
        frame: &Frame,
        rx: f64,
        ry: f64,
        a0: f64,
        a1: f64,
    ) -> Result<Self, NurbsError> {
        if !(rx > 0.0 && ry > 0.0) {
            return Err(NurbsError::Geometry);
        }
        let (knots, pts) = unit_arc(a0, a1)?;
        let pts = pts
            .iter()
            .map(|&[c, s, w]| hom(frame.o * w + frame.x * (rx * c) + frame.y * (ry * s), w))
            .collect();
        Self::from_homogeneous(2, knots, pts)
    }

    /// The parabola `o + focal (t^2 x + 2 t y)` for `t` from `t0` to `t1`, with
    /// the same parameter.
    pub fn parabola_arc(frame: &Frame, focal: f64, t0: f64, t1: f64) -> Result<Self, NurbsError> {
        if focal <= 0.0 {
            return Err(NurbsError::Geometry);
        }
        // Polar form of (t^2, 2 t) at (a, b): (a b, a + b).
        let at = |a: f64, b: f64| frame.o + (frame.x * (a * b) + frame.y * (a + b)) * focal;
        let pts = vec![at(t0, t0), at(t0, t1), at(t1, t1)];
        Self::new(2, vec![t0, t0, t0, t1, t1, t1], pts, None)
    }

    /// The hyperbola branch `o + a cosh t x + b sinh t y` for `t` from `t0` to
    /// `t1`. The parameters agree at the ends and in the middle of the pieces,
    /// which are at most one unit long.
    pub fn hyperbola_arc(
        frame: &Frame,
        a: f64,
        b: f64,
        t0: f64,
        t1: f64,
    ) -> Result<Self, NurbsError> {
        if !(a > 0.0 && b > 0.0) || !(t0.abs() < 100.0 && t1.abs() < 100.0) {
            return Err(NurbsError::Geometry);
        }
        if t1 <= t0 {
            return Err(NurbsError::EmptyDomain);
        }
        let n = (t1 - t0).ceil().max(1.0);
        let half = 0.5 * (t1 - t0) / n;
        let at = |k: f64| if k == 2.0 * n { t1 } else { t0 + half * k };
        let mut knots = vec![t0; 3];
        let mut pts = Vec::new();
        for k in 0..=2 * n as usize {
            let t = at(k as f64);
            let w = if k % 2 == 1 { cosh(half) } else { 1.0 };
            pts.push(hom(
                frame.o * w + frame.x * (a * cosh(t)) + frame.y * (b * sinh(t)),
                w,
            ));
            if k % 2 == 0 && k > 0 {
                knots.extend([t; 2]);
            }
        }
        knots.push(t1);
        Self::from_homogeneous(2, knots, pts)
    }

    /// Changes several curves so that they have the same degree, knots and
    /// domain (that of the first), without changing their shapes.
    pub fn make_compatible(curves: &[NurbsCurve]) -> Result<Vec<NurbsCurve>, NurbsError> {
        let mut lines: Vec<Lines> = curves.iter().map(|c| c.lines()).collect();
        unify(&mut lines)?;
        Ok(lines
            .into_iter()
            .zip(curves)
            .map(|(l, c)| Self::build(l, c.is_rational()))
            .collect())
    }
}

impl NurbsSurface {
    /// The plane `o + u x + v y`.
    pub fn plane_patch(frame: &Frame, u: (f64, f64), v: (f64, f64)) -> Result<Self, NurbsError> {
        let at = |u: f64, v: f64| frame.o + frame.x * u + frame.y * v;
        Self::new(
            1,
            1,
            vec![u.0, u.0, u.1, u.1],
            vec![v.0, v.0, v.1, v.1],
            vec![at(u.0, v.0), at(u.1, v.0), at(u.0, v.1), at(u.1, v.1)],
            None,
        )
    }

    /// The cylinder `o + radius (cos u x + sin u y) + v z`. In all the surfaces
    /// of revolution here `u` is the angle in the sense of
    /// [`NurbsCurve::arc`], and the normal points away from the axis.
    pub fn cylinder_patch(
        frame: &Frame,
        radius: f64,
        u: (f64, f64),
        v: (f64, f64),
    ) -> Result<Self, NurbsError> {
        Self::cone_patch(frame, radius, 0.0, u, v)
    }

    /// The cone `o + (radius + v tan a)(cos u x + sin u y) + v z`, with `a` the
    /// half angle and `v` measured along the axis.
    pub fn cone_patch(
        frame: &Frame,
        radius: f64,
        half_angle: f64,
        u: (f64, f64),
        v: (f64, f64),
    ) -> Result<Self, NurbsError> {
        if !(radius >= 0.0 && half_angle.abs() < HALF_PI) || (radius == 0.0 && half_angle == 0.0) {
            return Err(NurbsError::Geometry);
        }
        let (s, c) = sin_cos(half_angle);
        let at = |v: f64| frame.o + frame.x * (radius + v * (s / c)) + frame.z * v;
        let profile = NurbsCurve::line(at(v.0), at(v.1), v.0, v.1)?;
        Self::revolve(&profile, frame.o, frame.z, u.0, u.1)
    }

    /// The sphere `o + radius (cos v (cos u x + sin u y) + sin v z)`, with the
    /// latitude `v` between -pi/2 and pi/2. `v` is an angle in the same sense
    /// as `u`.
    pub fn sphere_patch(
        frame: &Frame,
        radius: f64,
        u: (f64, f64),
        v: (f64, f64),
    ) -> Result<Self, NurbsError> {
        let limit = HALF_PI * (1.0 + 1e-12);
        if !(v.0 >= -limit && v.1 <= limit) {
            return Err(NurbsError::Geometry);
        }
        let v = (v.0.max(-HALF_PI), v.1.min(HALF_PI));
        let profile = NurbsCurve::arc(&upright(frame, frame.o), radius, v.0, v.1)?;
        Self::revolve(&profile, frame.o, frame.z, u.0, u.1)
    }

    /// The torus `o + (major + minor cos v)(cos u x + sin u y) + minor sin v z`.
    pub fn torus_patch(
        frame: &Frame,
        major: f64,
        minor: f64,
        u: (f64, f64),
        v: (f64, f64),
    ) -> Result<Self, NurbsError> {
        if !(major >= 0.0 && major.is_finite()) {
            return Err(NurbsError::Geometry);
        }
        let middle = upright(frame, frame.o + frame.x * major);
        let profile = NurbsCurve::arc(&middle, minor, v.0, v.1)?;
        Self::revolve(&profile, frame.o, frame.z, u.0, u.1)
    }

    /// Turns `curve` about the axis through `o`, from the angle `a0` to `a1`.
    /// `u` is the angle and `v` the parameter of the curve.
    pub fn revolve(
        curve: &NurbsCurve,
        o: Point,
        axis: Vec3,
        a0: f64,
        a1: f64,
    ) -> Result<Self, NurbsError> {
        let axis = axis.try_unit().ok_or(NurbsError::Geometry)?;
        let (knots, arc) = unit_arc(a0, a1)?;
        let mut pts = Vec::with_capacity(arc.len() * curve.control_points().len());
        for h in curve.control_points() {
            let w = h[3];
            let from = Vec3::new(h[0], h[1], h[2]) - o * w;
            let along = axis * axis.dot(from);
            let mut out = from - along;
            // A point meant to lie on the axis must stay exactly there, or the
            // pole would become a tiny hole.
            if out.norm() <= 8.0 * f64::EPSILON * (from.norm() + o.norm() * w) {
                out = Vec3::ZERO;
            }
            let side = axis.cross(out);
            let middle = o * w + along;
            for &[c, s, wa] in &arc {
                pts.push(hom(middle * wa + out * c + side * s, w * wa));
            }
        }
        Self::from_homogeneous(2, curve.degree(), knots, curve.knots().to_vec(), pts)
    }

    /// The surface `curve(u) + v direction` for `v` from `v0` to `v1`.
    pub fn extrude(
        curve: &NurbsCurve,
        direction: Vec3,
        v0: f64,
        v1: f64,
    ) -> Result<Self, NurbsError> {
        if direction.try_unit().is_none() {
            return Err(NurbsError::Geometry);
        }
        let pts = [v0, v1]
            .iter()
            .flat_map(|&v| {
                curve.control_points().iter().map(move |h| {
                    let d = direction * (v * h[3]);
                    [h[0] + d.x, h[1] + d.y, h[2] + d.z, h[3]]
                })
            })
            .collect();
        Self::from_homogeneous(
            curve.degree(),
            1,
            curve.knots().to_vec(),
            vec![v0, v0, v1, v1],
            pts,
        )
    }

    /// Whether two surfaces are proved to be within `tol` of each other, border and
    /// all, when the parameters of one run evenly along those of the other, in
    /// either direction or exchanged. False can also mean that the shapes are the
    /// same and the parameters are not.
    pub fn proved_same(&self, o: &Self, tol: f64) -> bool {
        let corners = |s: &Self| {
            let (nu, nv) = s.counts();
            [0, nu - 1, nu * (nv - 1), nu * nv - 1].map(|k| project(&s.control_points()[k]))
        };
        let own = corners(self);
        let same = |s: &Self| {
            own.iter().zip(corners(s)).all(|(a, b)| a.dist(b) <= tol) && self.nets_agree(s, tol)
        };
        let turned = |s: &Self| {
            same(s) || same(&s.reversed_u()) || {
                let s = s.reversed_v();
                same(&s) || same(&s.reversed_u())
            }
        };
        turned(o) || turned(&o.swapped())
    }

    /// Brings both to the same degrees and knots and compares the control points.
    fn nets_agree(&self, o: &Self, tol: f64) -> bool {
        let mut rows = [self.rows(), o.rows()];
        if unify(&mut rows).is_err() {
            return false;
        }
        let turned = |r: &Lines, own: Lines| {
            Lines { n: r.pts.len() / r.n, pts: transposed(&r.pts, r.n), ..own }
        };
        let mut columns = [turned(&rows[0], self.columns()), turned(&rows[1], o.columns())];
        if unify(&mut columns).is_err() {
            return false;
        }
        // Points with the same factors are as far apart as their control points at
        // most. Weights that differ by a factor of 1 + x, apart from a common
        // factor, change the factors by 2 x in all.
        let [a, b] = &columns;
        let (first, size) = (b.pts[0][3] / a.pts[0][3], self.bounds().diagonal());
        let (mut apart, mut uneven) = (0.0f64, 0.0f64);
        for (a, b) in a.pts.iter().zip(&b.pts) {
            apart = apart.max(project(a).dist(project(b)));
            uneven = uneven.max((b[3] / a[3] / first - 1.0).abs());
        }
        uneven < 0.5 && apart + 4.0 * uneven * size <= tol
    }

    /// Straight lines between points of `a` (at `v` = 0) and `b` (at `v` = 1)
    /// with the same parameter. The domain in `u` is that of `a`.
    pub fn ruled(a: &NurbsCurve, b: &NurbsCurve) -> Result<Self, NurbsError> {
        let mut lines = [a.lines(), b.lines()];
        lines.iter_mut().for_each(plain);
        unify(&mut lines)?;
        let [a, b] = lines;
        let pts = [a.pts, b.pts].concat();
        Self::from_homogeneous(a.degree, 1, a.knots, vec![0.0, 0.0, 1.0, 1.0], pts)
    }

    /// A smooth surface through the given section curves, which become curves
    /// of constant `v`, the first at `v` = 0 and the last at `v` = 1.
    ///
    /// The degree in `v` is lowered when there are too few sections for it.
    /// Fails with [`NurbsError::Weight`] when sections with very different
    /// weights would need a negative weight in between.
    pub fn loft(sections: &[NurbsCurve], degree_v: usize) -> Result<Self, NurbsError> {
        if sections.len() < 2 {
            return Err(NurbsError::PointCount {
                needed: 2,
                got: sections.len(),
            });
        }
        let mut lines: Vec<Lines> = sections.iter().map(|c| c.lines()).collect();
        lines.iter_mut().for_each(plain);
        unify(&mut lines)?;
        let nu = lines[0].n;
        // Space the sections by the mean distance that the control points
        // travel, each relative to its whole path.
        let gap =
            |k: usize, i: usize| project(&lines[k].pts[i]).dist(project(&lines[k + 1].pts[i]));
        let steps = lines.len() - 1;
        let mut gaps = vec![0.0; steps];
        for i in 0..nu {
            let total: f64 = (0..steps).map(|k| gap(k, i)).sum();
            if total > 0.0 {
                (0..steps).for_each(|k| gaps[k] += gap(k, i) / total);
            }
        }
        let vs = super::fit::parameters(&gaps, 1.0)?;
        let mut pts: Vec<Hom> = Vec::with_capacity(nu * lines.len());
        lines.iter().for_each(|l| pts.extend_from_slice(&l.pts));
        let (degree, knots) = super::fit::interpolate_rows(&vs, degree_v, &mut pts, nu)?;
        let first = lines.swap_remove(0);
        Self::from_homogeneous(first.degree, degree, first.knots, knots, pts)
    }
}

/// Takes the common factor out of the weights. It changes no point of the curve,
/// but between two curves it would shift the points towards the heavier one.
fn plain(l: &mut Lines) {
    let k = 1.0 / l.pts[0][3];
    if k != 1.0 {
        l.pts.iter_mut().for_each(|h| *h = [h[0] * k, h[1] * k, h[2] * k, h[3] * k]);
    }
}

/// The plane that holds the axis and the x direction, for profiles.
fn upright(frame: &Frame, o: Point) -> Frame {
    Frame {
        o,
        x: frame.x,
        y: frame.z,
        z: -frame.y,
    }
}
