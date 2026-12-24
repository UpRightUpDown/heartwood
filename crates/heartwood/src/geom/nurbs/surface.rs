use super::basis::{bernstein, weigh};
use super::curve::{apply, reach};
use super::knots::{Axis, Lines, transposed};
use super::project::{Foot, Search, rounding};
use super::{
    Hom, MAX_DEGREE, MIN_WEIGHT, NurbsCurve, NurbsError, basis, homogeneous, hull_box, project,
    settle_weights, xyz,
};
use crate::math::{Aabb, Point, Transform, Vec2, Vec3, asin};
use std::f64::consts::{FRAC_PI_2, PI};

/// A surface made of polynomial or rational patches.
///
/// Control points are stored with the `u` index running fastest: point
/// `(i, j)` is at `i + j * count_u`. The knots are always clamped, so the
/// surface reaches its corner control points.
#[derive(Clone, Debug)]
pub struct NurbsSurface {
    u: Axis,
    v: Axis,
    points: Vec<Hom>,
    /// Control points of the Bezier patches, one patch after the other, the
    /// `u` index fastest within a patch and among patches.
    beziers: Vec<Hom>,
    boxes: Vec<Aabb>,
    bounds: Aabb,
    rational: bool,
}

/// A point on a surface with its first and second derivatives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceD2 {
    pub p: Point,
    pub du: Vec3,
    pub dv: Vec3,
    pub duu: Vec3,
    pub duv: Vec3,
    pub dvv: Vec3,
}

/// All unit normals of a patch lie within `half_angle` of `axis`. A half angle
/// of pi means nothing is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalCone {
    pub axis: Vec3,
    pub half_angle: f64,
}

/// One polynomial or rational piece of a surface, between knots.
#[derive(Clone, Copy, Debug)]
pub struct BezierPatch<'a> {
    pub u: (f64, f64),
    pub v: (f64, f64),
    /// Degrees in `u` and `v`.
    pub degree: (usize, usize),
    /// Bernstein control points `(w x, w y, w z, w)`, `u` index fastest.
    pub points: &'a [Hom],
    pub bbox: Aabb,
}

impl NurbsSurface {
    /// Makes a surface from its full knot vectors (`count + degree + 1` knots
    /// in each direction). The `u` index of `points` and `weights` runs
    /// fastest.
    ///
    /// Knots that are not clamped, as in periodic surfaces, are accepted; the
    /// surface is then the part between the knots `degree` and `count`.
    pub fn new(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        points: Vec<Point>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, NurbsError> {
        let (pts, rational) = homogeneous(&points, weights.as_deref())?;
        Self::checked(degree_u, degree_v, knots_u, knots_v, pts, rational)
    }

    /// Makes a surface from control points `(w x, w y, w z, w)`, `u` index
    /// fastest.
    pub fn from_homogeneous(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        mut points: Vec<Hom>,
    ) -> Result<Self, NurbsError> {
        let rational = settle_weights(&mut points)?;
        Self::checked(degree_u, degree_v, knots_u, knots_v, points, rational)
    }

    fn checked(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        pts: Vec<Hom>,
        rational: bool,
    ) -> Result<Self, NurbsError> {
        let count = |knots: &[f64], degree: usize| {
            if degree == 0 || degree > MAX_DEGREE {
                return Err(NurbsError::Degree(degree));
            }
            let needed = 2 * degree + 2;
            if knots.len() < needed {
                return Err(NurbsError::KnotCount {
                    needed,
                    got: knots.len(),
                });
            }
            Ok(knots.len() - degree - 1)
        };
        let (nu, nv) = (count(&knots_u, degree_u)?, count(&knots_v, degree_v)?);
        if nu.checked_mul(nv) != Some(pts.len()) {
            let needed = nu.saturating_mul(nv);
            return Err(NurbsError::PointCount {
                needed,
                got: pts.len(),
            });
        }
        let along_u = Lines::new(degree_u, knots_u, nu, pts)?;
        let turned = transposed(&along_u.pts, along_u.n);
        let along_v = Lines::new(degree_v, knots_v, nv, turned)?;
        let pts = transposed(&along_v.pts, along_v.n);
        Ok(Self::build(
            Lines { pts, ..along_u },
            along_v.degree,
            along_v.knots,
            rational,
        ))
    }

    /// `rows` holds the whole net, one row per `v` index.
    pub(super) fn build(
        mut rows: Lines,
        degree_v: usize,
        knots_v: Vec<f64>,
        rational: bool,
    ) -> Self {
        let (p, q) = (rows.degree, degree_v);
        let (breaks_u, split_u) = rows.beziers();
        let nv = rows.pts.len() / rows.n;
        let mu = breaks_u.len() - 1;
        let columns = Lines {
            degree: q,
            knots: knots_v,
            n: nv,
            pts: transposed(&split_u, mu * (p + 1)),
        };
        let (breaks_v, split) = columns.beziers();
        let mv = breaks_v.len() - 1;
        let mut beziers = Vec::with_capacity(split.len());
        for b in 0..mv {
            for a in 0..mu {
                for j in 0..=q {
                    for i in 0..=p {
                        beziers.push(split[(a * (p + 1) + i) * mv * (q + 1) + b * (q + 1) + j]);
                    }
                }
            }
        }
        if !rational {
            rows.pts
                .iter_mut()
                .chain(&mut beziers)
                .for_each(|p| p[3] = 1.0);
        }
        let u = Axis::new(p, rows.knots, breaks_u);
        let v = Axis::new(q, columns.knots, breaks_v);
        Self::assemble(u, v, rows.pts, beziers, rational)
    }

    fn assemble(u: Axis, v: Axis, points: Vec<Hom>, beziers: Vec<Hom>, rational: bool) -> Self {
        let size = (u.degree + 1) * (v.degree + 1);
        let boxes: Vec<Aabb> = beziers.chunks_exact(size).map(hull_box).collect();
        let bounds = boxes.iter().fold(Aabb::EMPTY, |a, b| a.union(*b));
        let mut s = NurbsSurface {
            u,
            v,
            points,
            beziers,
            boxes,
            bounds,
            rational,
        };
        s.u.closed = s.ends_meet(false);
        s.v.closed = s.ends_meet(true);
        s
    }

    /// The control points of all Bezier patches.
    pub(crate) fn beziers(&self) -> &[Hom] {
        &self.beziers
    }
    /// The same surface with other control points for its Bezier patches, as
    /// many as before.
    pub(crate) fn with_beziers(self, beziers: Vec<Hom>) -> Self {
        Self::assemble(self.u, self.v, self.points, beziers, self.rational)
    }

    /// Whether the two edges across `u` (or `v`) coincide and the surface
    /// passes smoothly from one to the other.
    fn ends_meet(&self, along_v: bool) -> bool {
        let (nu, nv) = self.counts();
        let tol = 1e-9 * self.bounds.diagonal() + 8.0 * f64::EPSILON * reach(&self.bounds);
        let (n, last, stride) = if along_v {
            (nu, (nv - 1) * nu, 1)
        } else {
            (nv, nu - 1, nu)
        };
        let ratio = self.points[last][3] / self.points[0][3];
        let same = (0..n).all(|k| {
            let (a, b) = (&self.points[k * stride], &self.points[k * stride + last]);
            project(a).dist(project(b)) <= tol && (b[3] / a[3] / ratio - 1.0).abs() <= 1e-9
        });
        if !same {
            return false;
        }
        // Compare the tangents across the seam. An edge without any length is
        // a pole on both sides, not a seam.
        let other = if along_v { &self.u } else { &self.v };
        let (a, b) = if along_v {
            self.v.domain()
        } else {
            self.u.domain()
        };
        let mut seen = false;
        for w in other.breaks.windows(2) {
            for x in [0.0, 0.23, 0.61, 1.0] {
                let t = w[0] * (1.0 - x) + w[1] * x;
                let across = |s: f64| {
                    if along_v {
                        self.d1(t, s).2
                    } else {
                        self.d1(s, t).1
                    }
                    .try_unit()
                };
                match (across(a), across(b)) {
                    (Some(x), Some(y)) if x.dist(y) <= 1e-6 => seen = true,
                    (None, None) => {}
                    // Directions at a pole are noise.
                    _ if self.near_pole(t, a, along_v) => {}
                    _ => return false,
                }
            }
        }
        seen
    }

    fn near_pole(&self, t: f64, s: f64, along_v: bool) -> bool {
        let d = if along_v {
            self.d1(t, s).2
        } else {
            self.d1(s, t).1
        };
        let axis = if along_v { &self.v } else { &self.u };
        d.norm() * axis.length() <= 1e-9 * self.bounds.diagonal()
    }

    /// The whole net as rows along `u`.
    fn rows(&self) -> Lines {
        Lines {
            degree: self.u.degree,
            knots: self.u.knots.clone(),
            n: self.counts().0,
            pts: self.points.clone(),
        }
    }

    /// The whole net as rows along `v`.
    fn columns(&self) -> Lines {
        let (nu, nv) = self.counts();
        Lines {
            degree: self.v.degree,
            knots: self.v.knots.clone(),
            n: nv,
            pts: transposed(&self.points, nu),
        }
    }

    /// Degrees in `u` and `v`.
    pub fn degrees(&self) -> (usize, usize) {
        (self.u.degree, self.v.degree)
    }
    /// The clamped knot vectors in `u` and `v`.
    pub fn knots(&self) -> (&[f64], &[f64]) {
        (&self.u.knots, &self.v.knots)
    }
    /// Number of control points in `u` and `v`.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.u.knots.len() - self.u.degree - 1,
            self.v.knots.len() - self.v.degree - 1,
        )
    }
    /// The control points as `(w x, w y, w z, w)`, `u` index fastest.
    pub fn control_points(&self) -> &[Hom] {
        &self.points
    }
    /// False when all weights are the same, so that the surface is polynomial.
    pub fn is_rational(&self) -> bool {
        self.rational
    }
    /// The parameter ranges in `u` and `v`.
    pub fn domain(&self) -> ((f64, f64), (f64, f64)) {
        (self.u.domain(), self.v.domain())
    }
    /// True when the edges at the two ends of `u` coincide and the surface is
    /// smooth across them. `u` then wraps round.
    pub fn closed_u(&self) -> bool {
        self.u.closed
    }
    /// The same place with parameters inside the domain.
    pub(crate) fn confine(&self, uv: Vec2) -> Vec2 {
        Vec2::new(self.u.confine(uv.x), self.v.confine(uv.y))
    }
    /// The same as [`closed_u`](Self::closed_u) for `v`.
    pub fn closed_v(&self) -> bool {
        self.v.closed
    }

    #[inline(always)]
    fn jet<const O: usize, const K: usize>(&self, u: f64, v: f64) -> ([Hom; K], f64, f64) {
        let (i, x, su) = self.u.locate(u);
        let (j, y, sv) = self.v.locate(v);
        let (p, q) = self.degrees();
        let size = (p + 1) * (q + 1);
        let net = &self.beziers[(j * self.u.spans() + i) * size..][..size];
        (basis::surface::<O, K>(p, q, net, x, y), su, sv)
    }

    /// The point at `(u, v)`.
    #[inline]
    pub fn eval(&self, u: f64, v: f64) -> Point {
        let ([h], _, _) = self.jet::<1, 1>(u, v);
        if self.rational { project(&h) } else { xyz(&h) }
    }

    /// The point and the first derivatives by `u` and `v`. On a crease, the
    /// derivatives of the patch after it.
    #[inline]
    pub fn d1(&self, u: f64, v: f64) -> (Point, Vec3, Vec3) {
        let ([h, hu, hv], su, sv) = self.jet::<2, 3>(u, v);
        self.first(&h, &hu, &hv, su, sv)
    }

    #[inline(always)]
    fn first(&self, h: &Hom, hu: &Hom, hv: &Hom, su: f64, sv: f64) -> (Point, Vec3, Vec3) {
        if !self.rational {
            return (xyz(h), xyz(hu) * su, xyz(hv) * sv);
        }
        let iw = 1.0 / h[3];
        let p = xyz(h) * iw;
        (
            p,
            (xyz(hu) - p * hu[3]) * (iw * su),
            (xyz(hv) - p * hv[3]) * (iw * sv),
        )
    }

    /// The point and all first and second derivatives.
    #[inline]
    pub fn d2(&self, u: f64, v: f64) -> SurfaceD2 {
        let (h, su, sv) = self.jet::<3, 6>(u, v);
        self.second(&h, su, sv)
    }

    #[inline(always)]
    fn second(&self, [h, hu, hv, huu, huv, hvv]: &[Hom; 6], su: f64, sv: f64) -> SurfaceD2 {
        let (p, du, dv) = self.first(h, hu, hv, su, sv);
        let (suu, suv, svv) = (su * su, su * sv, sv * sv);
        let (mut duu, mut duv, mut dvv) = (xyz(huu) * suu, xyz(huv) * suv, xyz(hvv) * svv);
        if self.rational {
            let iw = 1.0 / h[3];
            let (wu, wv) = (hu[3] * su, hv[3] * sv);
            duu = (duu - du * (2.0 * wu) - p * (huu[3] * suu)) * iw;
            duv = (duv - du * wv - dv * wu - p * (huv[3] * suv)) * iw;
            dvv = (dvv - dv * (2.0 * wv) - p * (hvv[3] * svv)) * iw;
        }
        SurfaceD2 {
            p,
            du,
            dv,
            duu,
            duv,
            dvv,
        }
    }

    /// The points at every pair of the parameters `us` and `vs`, much faster
    /// than one at a time. `out[i + j * us.len()]` is the point at
    /// `(us[i], vs[j])`, the same bits as from [`eval`](Self::eval).
    ///
    /// # Panics
    /// When `out` is not `us.len() * vs.len()` long.
    pub fn eval_grid(&self, us: &[f64], vs: &[f64], out: &mut [Point]) {
        assert_eq!(
            out.len(),
            us.len() * vs.len(),
            "one output per pair of parameters"
        );
        basis::wide(
            #[inline(always)]
            || {
                self.grid::<1>(us, vs, |k, h, _, _| {
                    out[k] = if self.rational {
                        project(&h[0])
                    } else {
                        xyz(&h[0])
                    };
                })
            },
        );
    }

    /// Points and first derivatives on a grid, in the order of
    /// [`eval_grid`](Self::eval_grid).
    ///
    /// # Panics
    /// When `out` is not `us.len() * vs.len()` long.
    pub fn d1_grid(&self, us: &[f64], vs: &[f64], out: &mut [(Point, Vec3, Vec3)]) {
        assert_eq!(
            out.len(),
            us.len() * vs.len(),
            "one output per pair of parameters"
        );
        basis::wide(
            #[inline(always)]
            || {
                self.grid::<2>(us, vs, |k, h, su, sv| {
                    out[k] = self.first(&h[0], &h[1], &h[2], su, sv);
                })
            },
        );
    }

    /// Points and first and second derivatives on a grid, in the order of
    /// [`eval_grid`](Self::eval_grid).
    ///
    /// # Panics
    /// When `out` is not `us.len() * vs.len()` long.
    pub fn d2_grid(&self, us: &[f64], vs: &[f64], out: &mut [SurfaceD2]) {
        assert_eq!(
            out.len(),
            us.len() * vs.len(),
            "one output per pair of parameters"
        );
        basis::wide(
            #[inline(always)]
            || {
                self.grid::<3>(us, vs, |k, h, su, sv| {
                    out[k] = self.second(h, su, sv);
                })
            },
        );
    }

    /// Calls `emit(index, [S, Su, Sv, Suu, Suv, Svv], su, sv)` for every point
    /// of a grid. `O` is 1 for points only, 2 for first derivatives and 3 for
    /// all of them. The others are zero.
    #[inline(always)]
    fn grid<const O: usize>(
        &self,
        us: &[f64],
        vs: &[f64],
        emit: impl FnMut(usize, &[Hom; 6], f64, f64),
    ) {
        let (p, q) = self.degrees();
        // Most surfaces have a low degree and need little room.
        if p.max(q) < 4 {
            self.grid_body::<4, O>(us, vs, emit);
        } else {
            self.grid_body::<{ MAX_DEGREE + 1 }, O>(us, vs, emit);
        }
    }

    /// The same for degrees below `C`.
    #[inline(always)]
    fn grid_body<const C: usize, const O: usize>(
        &self,
        us: &[f64],
        vs: &[f64],
        mut emit: impl FnMut(usize, &[Hom; 6], f64, f64),
    ) {
        let (p, q) = self.degrees();
        let size = (p + 1) * (q + 1);
        let columns: Vec<(usize, f64, [[f64; C]; O])> = us
            .iter()
            .map(|&u| {
                let (i, x, su) = self.u.locate(u);
                (i, su, bernstein::<C, O>(p, x))
            })
            .collect();
        let mut k = 0;
        for &v in vs {
            let (j, y, sv) = self.v.locate(v);
            let bv = bernstein::<C, O>(q, y);
            // The net of one patch reduced to a curve in u, and its v slope.
            let mut line = [[[0.0; 4]; C]; O];
            let mut have = usize::MAX;
            for (i, su, bu) in &columns {
                if *i != have {
                    have = *i;
                    let net = &self.beziers[(j * self.u.spans() + i) * size..][..size];
                    for o in 0..O {
                        for a in 0..=p {
                            line[o][a] = weigh(&net[a..], p + 1, &bv[o][..=q]);
                        }
                    }
                }
                let mut h = [[0.0; 4]; 6];
                h[0] = weigh(&line[0], 1, &bu[0][..=p]);
                if O > 1 {
                    h[1] = weigh(&line[0], 1, &bu[1][..=p]);
                    h[2] = weigh(&line[1], 1, &bu[0][..=p]);
                }
                if O > 2 {
                    h[3] = weigh(&line[0], 1, &bu[2][..=p]);
                    h[4] = weigh(&line[1], 1, &bu[1][..=p]);
                    h[5] = weigh(&line[2], 1, &bu[0][..=p]);
                }
                emit(k, &h, *su, sv);
                k += 1;
            }
        }
    }

    /// The unit normal, along `du x dv`.
    ///
    /// Where that vanishes, as at the pole of a sphere or on an edge drawn
    /// together to a point, this is the limit of the normals reached by moving
    /// into the patch.
    pub fn normal(&self, u: f64, v: f64) -> Vec3 {
        let (_, du, dv) = self.d1(u, v);
        let n = du.cross(dv);
        let (i, x, su) = self.u.locate(u);
        let (j, y, sv) = self.v.locate(v);
        let size = self.boxes[j * self.u.spans() + i].diagonal();
        // Lengths of the derivatives over the whole patch, compared to it.
        let clear = du.norm2() > sq6(size * su) && dv.norm2() > sq6(size * sv);
        if clear && n.norm2() > 1e-12 * du.norm2() * dv.norm2() {
            return n.unit();
        }
        // First order change of du x dv on the way to the middle of the patch.
        let s = self.d2(u, v);
        let (hu, hv) = (
            if x > 0.5 { -1.0 } else { 1.0 } / su,
            if y > 0.5 { -1.0 } else { 1.0 } / sv,
        );
        let change = (s.duu.cross(s.dv) + s.du.cross(s.duv)) * hu
            + (s.duv.cross(s.dv) + s.du.cross(s.dvv)) * hv;
        let scale = size * size * su * sv;
        if n.norm() > 1e-7 * change.norm().max(1e-7 * scale) {
            return n.unit();
        }
        if change.norm() > 1e-7 * scale {
            return change.unit();
        }
        // Flatter still: follow the normal inwards and extrapolate back.
        let (u, v) = (self.u.confine(u), self.v.confine(v));
        let at = |h: f64| {
            let (_, du, dv) = self.d1(u + hu * h, v + hv * h);
            du.cross(dv).unit()
        };
        const H: f64 = 1.0 / 4096.0;
        (at(H) * 2.0 - at(2.0 * H)).unit()
    }

    /// Parameters of the closest point to `p`.
    ///
    /// Without a hint the search is global. Every patch is either searched or
    /// proved to be no closer than the answer, up to a relative rounding error
    /// of about 1e-14 in the distance. With a hint only the nearest minimum
    /// downhill from the hint is found.
    pub fn project(&self, p: Point, hint: Option<Vec2>) -> Vec2 {
        if let Some(h) = hint {
            let foot = self.descend(p, h.x, h.y, 40);
            return Vec2::new(foot.u, foot.v);
        }
        let mut near = (f64::INFINITY, 0);
        for (k, b) in self.boxes.iter().enumerate() {
            let d2 = b.dist2(p);
            if d2 < near.0 {
                near = (d2, k);
            }
        }
        let mu = self.u.spans();
        let range = |k: usize| {
            let (i, j) = (k % mu, k / mu);
            let (u, v) = (&self.u.breaks, &self.v.breaks);
            ((u[i], u[i + 1]), (v[j], v[j + 1]))
        };
        let refine = |u: f64, v: f64| self.descend(p, u, v, 40);
        let (u, v) = range(near.1);
        let best = refine(0.5 * (u.0 + u.1), 0.5 * (v.0 + v.1));
        if !best.d2.is_finite() {
            return Vec2::new(best.u, best.v);
        }
        let mut order: Vec<(f64, usize)> = self
            .boxes
            .iter()
            .enumerate()
            .map(|(k, b)| (b.dist2(p), k))
            .filter(|x| x.0 < best.d2)
            .collect();
        if !order.is_empty() {
            order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let noise = self.noise(p);
            let period = (self.u.period(), self.v.period());
            let mut search = Search::new(self.degrees(), p, noise, period, best, &refine);
            let size = (self.u.degree + 1) * (self.v.degree + 1);
            for (d2, k) in order {
                if d2 >= search.best.d2 {
                    break;
                }
                let (u, v) = range(k);
                search.visit(u, v, &self.beziers[k * size..][..size]);
            }
            return Vec2::new(search.best.u, search.best.v);
        }
        Vec2::new(best.u, best.v)
    }

    /// Closest point downhill from `hint` with at most four Newton steps. Meant
    /// for a hint that is already close, such as the answer for a neighbouring
    /// point.
    pub fn project_local(&self, p: Point, hint: Vec2) -> Vec2 {
        let foot = self.descend(p, hint.x, hint.y, 4);
        Vec2::new(foot.u, foot.v)
    }

    /// Newton's method for the closest point. Only accepts steps that come
    /// closer, or that make no difference beyond rounding.
    fn descend(&self, p: Point, u: f64, v: f64, steps: usize) -> Foot {
        let finite = |t: f64, axis: &Axis| if t.is_finite() { t } else { axis.breaks[0] };
        let mut u = self.u.confine(finite(u, &self.u));
        let mut v = self.v.confine(finite(v, &self.v));
        let ((u0, u1), (v0, v1)) = self.domain();
        let (tu, tv) = (u1 - u0, v1 - v0);
        let mut s = self.d2(u, v);
        let mut dist = s.p.dist2(p);
        let noise = self.noise(p);
        let mut turned = false;
        for _ in 0..steps {
            let r = s.p - p;
            let (gu, gv) = (r.dot(s.du), r.dot(s.dv));
            let (e, f, g) = (s.du.norm2(), s.du.dot(s.dv), s.dv.norm2());
            let (a, b, c) = (e + r.dot(s.duu), f + r.dot(s.duv), g + r.dot(s.dvv));
            // Directions in which the edge of the domain is in the way.
            let stuck = |closed: bool, t: f64, (lo, hi): (f64, f64), g: f64| {
                !closed && ((t <= lo && g >= 0.0) || (t >= hi && g <= 0.0))
            };
            let fix_u = stuck(self.u.closed, u, (u0, u1), gu);
            let fix_v = stuck(self.v.closed, v, (v0, v1), gv);
            // Where one derivative vanishes the other parameter alone decides
            // which way to leave, so look round once for a way down.
            if !turned {
                let pole_u = e * tu * tu <= 1e-20 * (g * tv * tv);
                let pole_v = g * tv * tv <= 1e-20 * (e * tu * tu);
                turned = pole_u || pole_v;
                if let Some((u1, v1)) = turned.then(|| self.way_down(p, u, v, pole_u)).flatten() {
                    (u, v) = (u1, v1);
                    s = self.d2(u, v);
                    dist = s.p.dist2(p);
                    continue;
                }
            }
            let alone = |g: f64, bend: f64, speed: f64| {
                let h = if bend > 1e-3 * speed { bend } else { speed };
                if h > 0.0 { -g / h } else { 0.0 }
            };
            let mut exact = true;
            let (mut du, mut dv) = match (fix_u, fix_v) {
                (true, true) => break,
                (true, false) => (0.0, alone(gv, c, g)),
                (false, true) => (alone(gu, a, e), 0.0),
                _ => {
                    let solve = |a: f64, b: f64, c: f64| {
                        let det = a * c - b * b;
                        (a > 0.0 && det > 1e-10 * a * c)
                            .then_some(((b * gv - c * gu) / det, (b * gu - a * gv) / det))
                    };
                    solve(a, b, c).unwrap_or_else(|| {
                        exact = false;
                        // Where the two derivatives point almost the same way,
                        // products of them have lost what tells them apart. The
                        // part of one across the other has not.
                        let across = s.dv - s.du * (f / e);
                        let size = across.norm2();
                        if e > 0.0 && size > 1e-24 * g {
                            let dv = -r.dot(across) / size;
                            (-(gu + f * dv) / e, dv)
                        } else {
                            (alone(gu, a, e), alone(gv, c, g))
                        }
                    })
                }
            };
            if !(du.is_finite() && dv.is_finite()) {
                break;
            }
            let shrink = (du.abs() / tu).max(dv.abs() / tv).max(1.0);
            (du, dv) = (du / shrink, dv / shrink);
            let mut moved = false;
            for _ in 0..12 {
                let (nu, nv) = (self.u.confine(u + du), self.v.confine(v + dv));
                if (nu, nv) == (u, v) {
                    break;
                }
                let next = self.d2(nu, nv);
                let nd = next.p.dist2(p);
                if nd <= dist + rounding(dist, noise) {
                    (u, v, s, dist) = (nu, nv, next, nd);
                    moved = true;
                    break;
                }
                if du.abs() <= 1e-9 * tu && dv.abs() <= 1e-9 * tv {
                    break;
                }
                (du, dv) = (du * 0.25, dv * 0.25);
            }
            // Newton doubles the number of correct digits, so after a step
            // this small the next one would be below rounding error.
            let small = du.abs() <= 1e-9 * tu && dv.abs() <= 1e-9 * tv;
            if !moved || (small && exact) {
                break;
            }
        }
        Foot { u, v, d2: dist }
    }

    /// Rounding error in the distance to `p`.
    fn noise(&self, p: Point) -> f64 {
        4.0 * f64::EPSILON * (reach(&self.bounds) + p.abs().max_elem())
    }

    /// From a pole, the best of a few points a little way into the surface, if
    /// one of them is closer to `p`.
    fn way_down(&self, p: Point, u: f64, v: f64, pole_u: bool) -> Option<(f64, f64)> {
        let (here, round) = if pole_u {
            (&self.v, &self.u)
        } else {
            (&self.u, &self.v)
        };
        let t = if pole_u { v } else { u };
        let (a, b) = here.domain();
        let inset = if t > 0.5 * (a + b) {
            t - 1e-3 * (b - a)
        } else {
            t + 1e-3 * (b - a)
        };
        let start = self.eval(u, v).dist2(p);
        let (r0, r1) = round.domain();
        (0..16)
            .map(|k| {
                let w = r0 + (r1 - r0) * (k as f64 / 15.0);
                let (u, v) = if pole_u { (w, inset) } else { (inset, w) };
                (self.eval(u, v).dist2(p), (u, v))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .filter(|x| x.0 < start)
            .map(|x| x.1)
    }

    /// A box around the part of the surface with parameters in the given
    /// ranges, from the control points of that part.
    pub fn bbox(&self, u: (f64, f64), v: (f64, f64)) -> Aabb {
        let ranges = |axis: &Axis, (a, b): (f64, f64)| -> [Option<(f64, f64)>; 2] {
            let (a, b) = (a.min(b), a.max(b));
            let (lo, hi) = axis.domain();
            if b - a >= hi - lo {
                return [Some((lo, hi)), None];
            }
            let (s, e) = (axis.confine(a), axis.confine(b));
            if axis.closed && (e < s || (e == s && b > a)) {
                [Some((s, hi)), Some((lo, e))]
            } else {
                [Some((s, e)), None]
            }
        };
        let mut out = Aabb::EMPTY;
        for u in ranges(&self.u, u).into_iter().flatten() {
            for v in ranges(&self.v, v).into_iter().flatten() {
                out = out.union(self.part_box(u, v));
            }
        }
        out
    }

    fn part_box(&self, u: (f64, f64), v: (f64, f64)) -> Aabb {
        let (p, q) = self.degrees();
        let size = (p + 1) * (q + 1);
        let mu = self.u.spans();
        let mut out = Aabb::EMPTY;
        for j in self.v.locate(v.0).0..self.v.spans() {
            let Some((y0, y1)) = self.v.overlap(j, v.0, v.1) else {
                break;
            };
            for i in self.u.locate(u.0).0..mu {
                let Some((x0, x1)) = self.u.overlap(i, u.0, u.1) else {
                    break;
                };
                let k = j * mu + i;
                if (x0, x1, y0, y1) == (0.0, 1.0, 0.0, 1.0) {
                    out = out.union(self.boxes[k]);
                    continue;
                }
                let mut net = [[0.0; 4]; (MAX_DEGREE + 1) * (MAX_DEGREE + 1)];
                let net = &mut net[..size];
                net.copy_from_slice(&self.beziers[k * size..][..size]);
                for b in 0..=q {
                    basis::clip(net, b * (p + 1), 1, p, x0, x1);
                }
                for a in 0..=p {
                    basis::clip(net, a, p + 1, q, y0, y1);
                }
                out = out.union(hull_box(net));
            }
        }
        out
    }

    /// The curve in `v` at a constant `u`.
    pub fn iso_u(&self, u: f64) -> NurbsCurve {
        iso(&self.rows(), &self.v, self.u.confine(u), self.rational)
    }

    /// The curve in `u` at a constant `v`.
    pub fn iso_v(&self, v: f64) -> NurbsCurve {
        iso(&self.columns(), &self.u, self.v.confine(v), self.rational)
    }

    pub fn transformed(&self, t: &Transform) -> Self {
        let map = |pts: &[Hom]| pts.iter().map(|h| apply(t, h)).collect::<Vec<_>>();
        let (points, beziers) = (map(&self.points), map(&self.beziers));
        Self::assemble(
            self.u.clone(),
            self.v.clone(),
            points,
            beziers,
            self.rational,
        )
    }

    /// The same shape with `u` running backwards over the same domain. This
    /// turns the normals round.
    pub fn reversed_u(&self) -> Self {
        let mut rows = self.rows();
        rows.reverse();
        Self::build(rows, self.v.degree, self.v.knots.clone(), self.rational)
    }

    /// The same shape with `v` running backwards over the same domain. This
    /// turns the normals round.
    pub fn reversed_v(&self) -> Self {
        let mut columns = self.columns();
        columns.reverse();
        self.with_columns(columns)
    }

    /// The same shape with `u` and `v` exchanged. This turns the normals round.
    pub fn swapped(&self) -> Self {
        Self::build(
            self.columns(),
            self.u.degree,
            self.u.knots.clone(),
            self.rational,
        )
    }

    /// Rebuilds the surface after an operation along `v`.
    fn with_columns(&self, columns: Lines) -> Self {
        let rows = Lines {
            pts: transposed(&columns.pts, columns.n),
            ..self.rows()
        };
        Self::build(rows, columns.degree, columns.knots, self.rational)
    }

    /// The part inside the given ranges, which keeps its parameters. In a
    /// closed direction the range may run over the seam.
    pub fn trimmed(&self, u: (f64, f64), v: (f64, f64)) -> Result<Self, NurbsError> {
        let mut rows = self.rows();
        rows.trim(u.0, u.1, self.u.closed)?;
        let nv = self.counts().1;
        let mut columns = self.columns();
        columns.pts = transposed(&rows.pts, rows.n);
        columns.n = nv;
        columns.trim(v.0, v.1, self.v.closed)?;
        rows.pts = transposed(&columns.pts, columns.n);
        Ok(Self::build(
            rows,
            columns.degree,
            columns.knots,
            self.rational,
        ))
    }

    /// A larger surface: the domain grows by the given lengths before its start
    /// and after its end, and the outer patches go on as the polynomials they
    /// are. `None` when a weight would not stay positive.
    pub fn extended(&self, u: (f64, f64), v: (f64, f64)) -> Option<Self> {
        let mut rows = self.rows();
        rows.extend(u.0, u.1);
        let mut columns = self.columns();
        columns.pts = transposed(&rows.pts, rows.n);
        columns.extend(v.0, v.1);
        rows.pts = transposed(&columns.pts, columns.n);
        let fine = |h: &Hom| h.iter().all(|x| x.is_finite()) && h[3] >= MIN_WEIGHT;
        rows.pts
            .iter()
            .all(fine)
            .then(|| Self::build(rows, columns.degree, columns.knots, self.rational))
    }

    /// The same surface with more knots, such that the weights of a patch are
    /// within a factor of three along each row and each column. `None` when they
    /// are already.
    ///
    /// Bounds on a rational patch come from its control points, and they are too
    /// large by powers of that factor. No arc below 140 degrees has a larger one.
    pub(crate) fn evened(&self) -> Option<Self> {
        const FACTOR: f64 = 3.0;
        // This is enough for weights that differ by a factor of 10^9.
        const LEAST: f64 = 1.0 / 1024.0;
        let within = |w: &mut dyn Iterator<Item = f64>| {
            let (lo, hi) = w.fold((f64::INFINITY, 0.0f64), |(a, b), w| (a.min(w), b.max(w)));
            hi <= FACTOR * lo
        };
        let (p, q) = self.degrees();
        let size = (p + 1) * (q + 1);
        let even = |net: &[Hom]| within(&mut net.iter().map(|h| h[3]));
        if !self.rational || self.beziers.chunks_exact(size).all(even) {
            return None;
        }
        let even = |net: &[Hom], along_v: bool| {
            if along_v {
                (0..=p).all(|i| within(&mut net[i..].iter().step_by(p + 1).map(|h| h[3])))
            } else {
                net.chunks_exact(p + 1).all(|row| within(&mut row.iter().map(|h| h[3])))
            }
        };
        let new = [(&self.u, &self.v, false), (&self.v, &self.u, true)].map(|(own, other, along_v)| {
            let mut out = Vec::new();
            for i in 0..own.spans() {
                let mut stack = vec![(0.0, 1.0)];
                while let Some((a, b)) = stack.pop() {
                    let whole = (0.0, 1.0);
                    let fine = (0..other.spans()).all(|j| match along_v {
                        true => even(&self.part(j, i, whole, (a, b)), true),
                        false => even(&self.part(i, j, (a, b), whole), false),
                    });
                    if !fine && b - a > LEAST {
                        let m = 0.5 * (a + b);
                        out.push(own.breaks[i] * (1.0 - m) + own.breaks[i + 1] * m);
                        stack.extend([(a, m), (m, b)]);
                    }
                }
            }
            out
        });
        if new.iter().all(Vec::is_empty) {
            return None;
        }
        let mut rows = self.rows();
        new[0].iter().for_each(|&t| _ = rows.insert(t));
        let mut columns = self.columns();
        columns.pts = transposed(&rows.pts, rows.n);
        new[1].iter().for_each(|&t| _ = columns.insert(t));
        rows.pts = transposed(&columns.pts, columns.n);
        let mut out = Self::build(rows, columns.degree, columns.knots, true);
        (out.u.closed, out.v.closed) = (self.u.closed, self.v.closed);
        Some(out)
    }

    /// The same shape over another domain.
    pub fn with_domain(&self, u: (f64, f64), v: (f64, f64)) -> Self {
        let mut rows = self.rows();
        rows.set_domain(u.0, u.1);
        let mut columns = self.columns();
        columns.set_domain(v.0, v.1);
        Self::build(rows, columns.degree, columns.knots, self.rational)
    }

    /// The parameters where patches meet, with the ends of the domain.
    pub fn breaks(&self) -> (&[f64], &[f64]) {
        (&self.u.breaks, &self.v.breaks)
    }

    /// Control points of patch `(i, j)` between the positions `x` and `y`,
    /// which run from 0 to 1 over the patch, `u` index fastest.
    pub(crate) fn part(&self, i: usize, j: usize, x: (f64, f64), y: (f64, f64)) -> Vec<Hom> {
        let (p, q) = self.degrees();
        let size = (p + 1) * (q + 1);
        let mut net = self.beziers[(j * self.u.spans() + i) * size..][..size].to_vec();
        for b in 0..=q {
            basis::clip(&mut net, b * (p + 1), 1, p, x.0, x.1);
        }
        for a in 0..=p {
            basis::clip(&mut net, a, p + 1, q, y.0, y.1);
        }
        net
    }

    /// The polynomial or rational patches between knots, `u` running fastest.
    pub fn patches(&self) -> impl ExactSizeIterator<Item = BezierPatch<'_>> {
        let mu = self.u.spans();
        (0..self.boxes.len()).map(move |k| self.patch(k % mu, k / mu))
    }

    /// The patch with index `i` in `u` and `j` in `v`.
    pub fn patch(&self, i: usize, j: usize) -> BezierPatch<'_> {
        let degree = self.degrees();
        let size = (degree.0 + 1) * (degree.1 + 1);
        let k = i + j * self.u.spans();
        BezierPatch {
            u: (self.u.breaks[i], self.u.breaks[i + 1]),
            v: (self.v.breaks[j], self.v.breaks[j + 1]),
            degree,
            points: &self.beziers[k * size..][..size],
            bbox: self.boxes[k],
        }
    }

    /// A box around the whole surface.
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    /// The boxes of the patches, in the order of [`patches`](Self::patches).
    pub(crate) fn boxes(&self) -> &[Aabb] {
        &self.boxes
    }
}

fn sq6(x: f64) -> f64 {
    1e-12 * x * x
}

/// The curve along `other` at the parameter `t` of `lines`.
fn iso(lines: &Lines, other: &Axis, t: f64, rational: bool) -> NurbsCurve {
    let mut pts = lines.at(t);
    // Weights that are all the same leave a polynomial curve, such as the
    // straight lines of a cylinder.
    let rational = rational && settle_weights(&mut pts).unwrap_or(true);
    let row = Lines {
        degree: other.degree,
        knots: other.knots.clone(),
        n: pts.len(),
        pts,
    };
    NurbsCurve::build(row, rational)
}

impl BezierPatch<'_> {
    /// A cone that holds the normals of the whole patch, including the limits
    /// at poles.
    ///
    /// The derivatives in each direction are positive combinations of the
    /// steps between control points, which gives a cone for each direction. A
    /// normal is perpendicular to one vector of each cone.
    pub fn normal_cone(&self) -> NormalCone {
        let (p, q) = self.degree;
        let at = |i: usize, j: usize| project(&self.points[i + j * (p + 1)]);
        let w = |i: usize, j: usize| self.points[i + j * (p + 1)][3];
        // When the weights are a product of one factor per row and one per
        // column, steps within a row or column are enough.
        let product = (0..=q).all(|j| {
            (0..=p)
                .all(|i| (w(i, j) * w(0, 0) - w(i, 0) * w(0, j)).abs() <= 1e-12 * w(i, j) * w(0, 0))
        });
        let tiny = 1e-14 * (self.bbox.diagonal() + reach(&self.bbox));
        let mut du = Spread::default();
        let mut dv = Spread::default();
        for pass in 0..2 {
            for j in 0..=q {
                for k in if product { j..=j } else { 0..=q } {
                    for i in 0..p {
                        du.add(at(i + 1, k) - at(i, j), tiny, pass);
                    }
                }
            }
            for i in 0..=p {
                for k in if product { i..=i } else { 0..=p } {
                    for j in 0..q {
                        dv.add(at(k, j + 1) - at(i, j), tiny, pass);
                    }
                }
            }
        }
        const UNKNOWN: NormalCone = NormalCone {
            axis: Vec3::Z,
            half_angle: PI,
        };
        let (Some((a, sa)), Some((b, sb))) = (du.cone(), dv.cone()) else {
            return UNKNOWN;
        };
        // A unit normal n has |n.a| <= sin(alpha) and |n.b| <= sin(beta). Its
        // part in the plane of a and b is longest in a corner of that region.
        let cross = a.cross(b);
        let sin = cross.norm();
        let longest = (sa * sa + sb * sb + 2.0 * sa * sb * a.dot(b).abs()).sqrt();
        if longest >= sin * (1.0 - 1e-12) {
            return UNKNOWN;
        }
        let half_angle = (asin(longest / sin) + 1e-12).min(FRAC_PI_2);
        NormalCone {
            axis: cross / sin,
            half_angle,
        }
    }
}

/// A cone around a set of directions, found in two passes: the mean first,
/// then the largest angle from it.
#[derive(Default)]
struct Spread {
    sum: Vec3,
    axis: Vec3,
    /// Smallest cosine with the axis, less one.
    fall: f64,
}

impl Spread {
    fn add(&mut self, d: Vec3, tiny: f64, pass: usize) {
        let len = d.norm();
        if len <= tiny {
            return;
        }
        let d = d / len;
        if pass == 0 {
            self.sum += d;
            self.axis = self.sum.unit();
        } else {
            self.fall = self.fall.min(d.dot(self.axis) - 1.0);
        }
    }
    /// The axis and the sine of the half angle, when that is below 90 degrees.
    fn cone(&self) -> Option<(Vec3, f64)> {
        let cos = 1.0 + self.fall;
        (self.axis != Vec3::ZERO && cos > 1e-6)
            .then(|| (self.axis, (1.0 - cos * cos).max(0.0).sqrt()))
    }
}
