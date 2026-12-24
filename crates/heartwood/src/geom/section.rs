//! The exact intersection curve of two surfaces.
//!
//! The curve is stored as a short list of nodes that lie on both surfaces. A
//! cubic through the nodes gives a first guess; evaluation then slides the
//! guess onto both surfaces inside the plane normal to the cubic. The result is
//! a smooth, deterministic parametrisation of the true intersection, so there
//! is no approximation error for later operations to build on.

use super::Surface;
use crate::math::{Aabb, Point, Transform, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// Parameter: distance along the chords from the first node.
    pub t: f64,
    pub p: Point,
    /// Unit tangent.
    pub d: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionCurve {
    pub a: Surface,
    pub b: Surface,
    pub nodes: Vec<Node>,
    /// The last node repeats the first.
    pub closed: bool,
    /// The surfaces touch at the first and at the last node. The normals say
    /// little about the curve there, so the cubic next to such a node is kept
    /// so short that it is exact by itself.
    touch: [bool; 2],
}

impl SectionCurve {
    /// Builds the curve through `points`, which must lie on both surfaces and
    /// be close enough together that the tangent turns by well under a right
    /// angle between neighbours. A closed curve repeats its first point.
    pub fn new(a: Surface, b: Surface, points: &[Point], closed: bool) -> SectionCurve {
        let n = points.len();
        assert!(n >= 2, "an intersection curve needs two points");
        let mut nodes = Vec::with_capacity(n);
        let mut t = 0.0;
        for i in 0..n {
            if i > 0 {
                t += points[i].dist(points[i - 1]);
            }
            let prev = if i > 0 {
                points[i - 1]
            } else if closed {
                points[n - 2]
            } else {
                points[0]
            };
            let next = if i + 1 < n {
                points[i + 1]
            } else if closed {
                points[1]
            } else {
                points[n - 1]
            };
            let chord = next - prev;
            let x = a.normal(points[i]).cross(b.normal(points[i]));
            let d = if x.norm() > 1e-6 {
                if x.dot(chord) < 0.0 { -x.unit() } else { x.unit() }
            } else {
                chord.unit()
            };
            nodes.push(Node { t, p: points[i], d });
        }
        let mut c = SectionCurve { a, b, nodes, closed, touch: [false; 2] };
        if !closed {
            c.touch = [c.refine_end(false), c.refine_end(true)];
        }
        c
    }

    /// Where the surfaces touch in an end node, takes the direction of the
    /// curve from their curvatures and adds a node close by. Returns whether it
    /// did.
    fn refine_end(&mut self, last: bool) -> bool {
        let n = self.nodes.len();
        let i = if last { n - 1 } else { 0 };
        let p = self.nodes[i].p;
        let (na, nb) = (self.a.normal(p), self.b.normal(p));
        if na.cross(nb).norm() > 1e-6 {
            return false;
        }
        // The height of one surface over the other is a quadratic form in the
        // tangent plane, and the curve leaves along one of its zero directions.
        // `form` gives it in the directions `e`, `f` and between them.
        let side = if na.dot(nb) < 0.0 { -1.0 } else { 1.0 };
        let gap = |t: Vec3| self.a.normal_curvature(p, t) - side * self.b.normal_curvature(p, t);
        let form = |e: Vec3, f: Vec3| {
            let (qe, qf) = (gap(e), gap(f));
            let qm = gap((e + f).unit()) - 0.5 * (qe + qf);
            (qe, qm, (qm * qm - qe * qf).max(0.0).sqrt())
        };
        // How fast the surfaces bend at this place. The bound for a whole torus
        // is of no use where its inside is narrow.
        let near = |s: &Surface| match s {
            Surface::Torus { f, minor, .. } => {
                (1.0 / minor).max(1.0 / (p - f.o).reject(f.z).norm().max(1e-12))
            }
            _ => s.max_curvature(p),
        };
        let bend = near(&self.a).max(near(&self.b));
        let e = na.any_perp();
        let root = form(e, na.cross(e)).2;
        if root <= 0.004 * bend {
            return false;
        }
        let reach = 2e-3 / bend * (root / bend).min(1.0);
        // Tracing towards such a point can leave many nodes in a small space,
        // in odd places. The first one farther away shows which way it is.
        let away = |m: &&Node| (m.t - self.nodes[i].t).abs() > reach;
        let far =
            if last { self.nodes.iter().rev().find(away) } else { self.nodes.iter().find(away) };
        let far = far.unwrap_or(&self.nodes[n - 1 - i]);
        let way = (far.p - p).reject(na);
        let e = if last { -way.unit() } else { way.unit() };
        let f = na.cross(e);
        let (qe, qm, root) = form(e, f);
        let turn = -qe / if qm < 0.0 { qm - root } else { qm + root };
        if way.norm() < 0.5 * far.p.dist(p) || turn.abs() > 0.5 {
            return false;
        }
        self.nodes[i].d = (e + f * turn).unit();
        let end = self.nodes[i];
        let mut left = n;
        self.nodes.retain(|m| {
            let keep = m.t == end.t || (m.t - end.t).abs() > reach || left <= 2;
            left -= !keep as usize;
            keep
        });
        let n = self.nodes.len();
        let j = if last { n - 2 } else { 1 };
        if (self.nodes[j].t - end.t).abs() > 2.0 * reach {
            let t = if last { end.t - reach } else { reach };
            let (h, dh, _) = self.guess(t);
            let (q, na, nb) = slide(&self.a, &self.b, h, dh);
            let x = na.cross(nb).unit();
            let d = if x.dot(dh) < 0.0 { -x } else { x };
            self.nodes.insert(if last { n - 1 } else { 1 }, Node { t, p: q, d });
        }
        true
    }

    /// Whether the curve ends at `t` in a point where its surfaces touch and
    /// open so slowly that the direction there is lost in rounding.
    pub fn is_loose_at(&self, t: f64) -> bool {
        let last = 2.0 * t > self.domain().1;
        let end = &self.nodes[if last { self.nodes.len() - 1 } else { 0 }];
        !self.closed
            && !self.touch[last as usize]
            && (t - end.t).abs() < 1e-6
            && self.a.normal(end.p).cross(self.b.normal(end.p)).norm() <= 1e-6
    }

    pub fn domain(&self) -> (f64, f64) {
        (0.0, self.nodes[self.nodes.len() - 1].t)
    }

    fn locate(&self, t: f64) -> usize {
        let i = self.nodes.partition_point(|n| n.t <= t);
        i.clamp(1, self.nodes.len() - 1) - 1
    }

    fn wrap(&self, t: f64) -> f64 {
        let len = self.domain().1;
        if self.closed && !(0.0..=len).contains(&t) { t - (t / len).floor() * len } else { t }
    }

    /// The guess and its first two derivatives.
    fn guess(&self, t: f64) -> (Point, Vec3, Vec3) {
        let i = self.locate(t);
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let h = (b.t - a.t).max(1e-300);
        let s = (t - a.t) / h;
        let (d0, d1) = (a.d * h, b.d * h);
        let c2 = (b.p - a.p) * 3.0 - d0 * 2.0 - d1;
        let c3 = (a.p - b.p) * 2.0 + d0 + d1;
        (
            a.p + (d0 + (c2 + c3 * s) * s) * s,
            (d0 + (c2 * 2.0 + c3 * (3.0 * s)) * s) / h,
            (c2 * 2.0 + c3 * (6.0 * s)) / (h * h),
        )
    }

    pub fn eval(&self, t: f64) -> Point {
        self.d1(t).0
    }

    pub fn d1(&self, t: f64) -> (Point, Vec3) {
        let t = self.wrap(t);
        let (h, dh, ddh) = self.guess(t);
        let n = self.nodes.len();
        if self.touch[0] && t < self.nodes[1].t || self.touch[1] && t > self.nodes[n - 2].t {
            return (h, dh);
        }
        let (p, na, nb) = slide(&self.a, &self.b, h, dh);
        // Differentiate (p(t) - h(t)) . h'(t) = 0 along the known direction.
        let x = na.cross(nb);
        let along = x.dot(dh);
        if along.abs() < 1e-9 * dh.norm() {
            return (p, dh);
        }
        let speed = (dh.norm2() - (p - h).dot(ddh)) / along;
        (p, x * speed)
    }

    pub fn transformed(&self, tr: &Transform) -> SectionCurve {
        SectionCurve {
            a: self.a.transformed(tr).0,
            b: self.b.transformed(tr).0,
            nodes: self
                .nodes
                .iter()
                .map(|n| Node { t: n.t * tr.scale, p: tr.point(n.p), d: tr.dir(n.d) })
                .collect(),
            closed: self.closed,
            touch: self.touch,
        }
    }

    pub fn bbox(&self, t0: f64, t1: f64) -> Aabb {
        let mut bb = Aabb::EMPTY;
        let len = self.domain().1;
        let mut cover = |a: f64, b: f64| {
            let (i, j) = (self.locate(a), self.locate(b));
            for k in i..=j {
                let (p, q) = (&self.nodes[k], &self.nodes[k + 1]);
                let h = (q.t - p.t) / 3.0;
                // Hull of the cubic, padded for its distance from the curve.
                let s = Aabb::from_points([p.p, q.p, p.p + p.d * h, q.p - q.d * h]);
                bb = bb.union(s.grow(0.02 * h));
            }
        };
        if self.closed && t1 > len {
            cover(self.wrap(t0), len);
            cover(0.0, self.wrap(t1));
        } else {
            cover(t0, t1);
        }
        bb
    }
}

/// Moves `h` onto both surfaces inside the plane through `h` normal to `dir`.
/// Returns the point and the two surface normals there.
pub fn slide(a: &Surface, b: &Surface, h: Point, dir: Vec3) -> (Point, Vec3, Vec3) {
    let mut p = h;
    let dir = dir.unit();
    let (mut da, mut na) = a.near(p);
    let (mut db, mut nb) = b.near(p);
    for _ in 0..8 {
        let err = da.abs().max(db.abs());
        if err < 1e-14 {
            break;
        }
        let x = na.cross(nb);
        let det = x.dot(dir);
        let step = if det.abs() > 1e-7 {
            (nb.cross(dir) * da + dir.cross(na) * db + x * (p - h).dot(dir)) / det
        } else {
            // Surfaces touch here: settle for the middle between them.
            (na * da + nb * db) * 0.5
        };
        let q = p - step;
        let (da2, na2) = a.near(q);
        let (db2, nb2) = b.near(q);
        if da2.abs().max(db2.abs()) >= err {
            break;
        }
        (p, da, na, db, nb) = (q, da2, na2, db2, nb2);
    }
    (p, na, nb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Curve;
    use crate::intersect::{SurfacePair, intersect_surfaces};
    use crate::math::{Frame, sin_cos, vec::vec3};
    use std::f64::consts::TAU;

    /// The curve of Viviani: a sphere, and a cylinder of half its radius that
    /// touches it from inside at (2, 0, 0). The half above the equator begins
    /// and ends there.
    fn viviani(n: usize) -> SectionCurve {
        let a = Surface::Sphere { f: Frame::WORLD, r: 2.0 };
        let b = Surface::Cylinder { f: Frame::WORLD.at(vec3(1.0, 0.0, 0.0)), r: 1.0 };
        let at = |k: usize| {
            let u = TAU * k as f64 / n as f64;
            let ((s, c), h) = (sin_cos(u), sin_cos(0.5 * u).0);
            vec3(1.0 + c, s, 2.0 * h)
        };
        let points: Vec<_> = (0..=n).map(at).collect();
        SectionCurve::new(a, b, &points, false)
    }

    #[test]
    fn a_curve_that_ends_where_its_surfaces_touch() {
        let diagonal = 0.5f64.sqrt();
        for n in [12, 40, 4000] {
            let c = viviani(n);
            let len = c.domain().1;
            // The directions follow from the derivative of the curve.
            for (t, want) in
                [(0.0, vec3(0.0, diagonal, diagonal)), (len, vec3(0.0, diagonal, -diagonal))]
            {
                let (p, d) = c.d1(t);
                assert!(p.dist(vec3(2.0, 0.0, 0.0)) < 1e-12, "{n}: {p:?}");
                assert!((d.unit() - want).norm() < 1e-9, "{n}: {d:?}");
            }
            // Close to the ends, where the surfaces are almost parallel, and in
            // between.
            let near = (0..60).map(|k| len * 0.5f64.powi(k));
            for t in near.clone().chain(near.map(|t| len - t)) {
                let (p, d) = c.d1(t);
                let off = c.a.dist(p).abs().max(c.b.dist(p).abs());
                assert!(off < 1e-9, "{n}: {off:e} off at {t:e}");
                // On the curve itself, not only close to both surfaces.
                let half = (0.5 * p.z).clamp(0.0, 1.0);
                assert!((p.x - 2.0 * (1.0 - half * half)).abs() < 1e-8, "{n}: {p:?} at {t:e}");
                let h = 1e-5;
                if t > h && t < len - h {
                    let slope = (c.eval(t + h) - c.eval(t - h)) / (2.0 * h);
                    assert!((slope - d).norm() < 1e-4, "{n}: {slope:?} {d:?} at {t:e}");
                }
            }
        }
    }

    /// Two tubes of one radius that lie on the same plane. Their lines of
    /// contact with it cross at a small angle, and the tubes touch there.
    #[test]
    fn tubes_that_touch_at_a_small_angle() {
        let (r, ra, rb) = (1.25, 2.0, 4.5);
        for angle in [0.5, 0.1, 0.03, 0.01] {
            // The distance between the centres, from the law of cosines.
            let (s, c) = sin_cos(angle);
            let far = (ra * ra + rb * rb - 2.0 * ra * rb * c).sqrt();
            let torus = |x: f64, major: f64| {
                let f = Frame::WORLD.at(vec3(x, 0.0, r));
                Surface::Torus { f, major, minor: r }
            };
            let (a, b) = (torus(0.0, ra), torus(far, rb));
            // Where the lines of contact cross, and the way between them.
            let y = ra * rb * s / far;
            let x = (far * far + ra * ra - rb * rb) / (2.0 * far);
            let p = vec3(x, y, 0.0);
            let way = (vec3(-y, x, 0.0) / ra + vec3(-y, x - far, 0.0) / rb).unit();
            let region = Aabb::from_points([p]).grow(2.0);
            let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &region, 1e-7)
            else {
                panic!("they are different surfaces");
            };
            let mut seen = 0;
            for c in &curves {
                let Curve::Section(s) = &c.curve else { continue };
                let len = s.domain().1;
                for (t, h) in [(0.0, 1.0), (len, -1.0)] {
                    let (q, d) = s.d1(t);
                    if q.dist(p) > 1e-6 {
                        continue;
                    }
                    seen += 1;
                    assert!(!s.is_loose_at(t));
                    // One curve leaves between the lines, the other one across.
                    let along = d.unit().dot(way).abs();
                    assert!(along.min((along - 1.0).abs()) < 1e-6, "{angle}: {d:?} {way:?}");
                    for k in 2..9 {
                        let step = 10f64.powi(-k);
                        let turn = (s.d1(t + h * step).1 - d).norm();
                        assert!(turn < 2.0 * step / angle + 1e-9, "{angle}: {turn:e} in {step:e}");
                    }
                }
            }
            assert!(seen >= 2, "{angle}: {seen}");
        }
    }

    #[test]
    fn a_touching_end_moves_with_the_curve() {
        let c = viviani(24);
        let m = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.3, -0.2, 0.4), 0.7);
        let moved = c.transformed(&m);
        for k in 0..=50 {
            let t = c.domain().1 * k as f64 / 50.0;
            assert!(moved.eval(t).dist(m.point(c.eval(t))) < 1e-11);
        }
    }
}
