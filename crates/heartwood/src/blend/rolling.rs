//! A ball rolling along two surfaces of any kind.
//!
//! This is the maths for blends that have no analytic surface. The body
//! editing in [`super::fillet`] does not use it yet: such edges are refused
//! until faces can carry a surface made here.
//!
//! The ball touches both surfaces, and its centre lies in the plane square to
//! a leader curve, normally the edge. One value of the leader's parameter gives
//! one position of the ball, a [`Station`]. The surface swept by the ball
//! between its two contacts is the blend.
//!
//! - [`Rolling::trace`] starts in the middle of the leader, grows the ball from
//!   radius zero and rolls it to both ends. Growing it picks the solution that
//!   belongs to the edge when a larger ball would fit in several places. No step
//!   leads from one patch of a NURBS face to the next, so a bump with patches of
//!   its own is always seen.
//! - [`Rolling::fit`] turns the trace into a NURBS surface. Across the blend
//!   every section at a knot is an exact arc. Along it the surface is a cubic
//!   through exact positions and derivatives, split until a bound for the error
//!   is within the tolerance. The bound holds on whole pieces, and so does the
//!   proof that no face folds under the ball and that the blend does not run
//!   into itself.
//!
//! Where the ball cannot go on, the trace ends with a [`Stop`] that says why.

use super::bound::periods;
use crate::geom::nurbs::{NurbsCurve, NurbsSurface};
use crate::geom::{Curve, Surface};
use crate::math::{Point, Vec2, Vec3};

/// Margins below this count as zero: the room left before a surface folds, the
/// sine of the angle between the two tangent planes, and so on.
const LEAST: f64 = 1e-6;
/// Shortest step, as a part of the whole way.
const SHORTEST: f64 = 1e-6;
const MOST_STEPS: usize = 10_000;
const MOST_SPANS: usize = 4096;

/// One of the two surfaces.
#[derive(Clone, Copy, Debug)]
pub enum Carrier<'a> {
    Analytic(&'a Surface),
    Nurbs(&'a NurbsSurface),
}

/// The curve whose square planes hold the sections.
#[derive(Clone, Copy, Debug)]
pub enum Leader<'a> {
    Curve(&'a Curve),
    Nurbs(&'a NurbsCurve),
}

impl Leader<'_> {
    fn d2(&self, t: f64) -> (Point, Vec3, Vec3) {
        match self {
            Leader::Curve(c) => {
                let (p, d) = c.d1(t);
                (p, d, c.d2(t))
            }
            Leader::Nurbs(c) => c.d2(t),
        }
    }
}

/// A surface and the side of it on which the ball rolls.
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    pub carrier: Carrier<'a>,
    /// True when the natural normal `du x dv` points away from the ball.
    pub behind: bool,
}

/// Why the ball cannot roll any further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The surface with this index curves as tightly as the ball does.
    Fold(usize),
    /// The tangent planes at the two contacts are parallel. Either the contacts
    /// have met, or they lie opposite each other.
    Tangent,
    /// The planes square to the leader no longer cut the path of the centre
    /// cleanly. Another leader could still work.
    Leader,
    /// The path of the centre bends so tightly that the blend would run into
    /// itself.
    Overlap,
    /// The contact has left the surface with this index.
    Left(usize),
    /// No position was found close to the last one, for none of the reasons above.
    /// The surface can bend so suddenly that the last good position does not show
    /// it.
    Lost,
    /// The trace needs too many steps, or the fit too many pieces for the
    /// tolerance.
    Limit,
}

/// One position of the ball, with derivatives by the parameter of the leader.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub t: f64,
    pub centre: Point,
    /// The points where the ball touches the two surfaces.
    pub contacts: [Point; 2],
    /// Parameters of the contacts on their surfaces.
    pub uv: [Vec2; 2],
    /// Unit normals at the contacts, pointing to the centre.
    pub normals: [Vec3; 2],
    pub d_centre: Vec3,
    pub d_contacts: [Vec3; 2],
    pub d_normals: [Vec3; 2],
}

/// The positions of a ball that has rolled along the leader. The ball fits at each
/// of them. Whether it fits in between is for [`Rolling::fit`] to find out.
#[derive(Clone, Debug)]
pub struct Trace {
    /// In the order of the leader's parameter.
    pub stations: Vec<Station>,
    /// Why the trace does not reach the start of the range, if it does not.
    pub start: Option<Stop>,
    /// The same for the end of the range.
    pub end: Option<Stop>,
    /// True when the last position is the first one again.
    pub closed: bool,
}

/// A blend surface. `u` runs from 0 at the first contact to 1 at the second,
/// and `v` is the length of the path of the centre, up to the error of the fit.
///
/// The parameter of the leader would be no good for `v`: where the leader is
/// only smooth to first order, as intersection curves are at their nodes, the
/// surface would have to follow the jumps.
#[derive(Clone, Debug)]
pub struct Canal {
    pub surface: NurbsSurface,
    /// No point of the surface is farther than this from the pipe that the ball
    /// sweeps, and no point of the two rims is farther than this from its face.
    ///
    /// This is a bound for every point and not only for some samples. It comes
    /// from the coefficients of polynomials, with their rounding. Only terms of
    /// the size `error² / r` are left out.
    pub error: f64,
    /// The exact positions at the knots.
    pub stations: Vec<Station>,
    /// The value of `v` at each of the stations.
    pub params: Vec<f64>,
}

/// Where the ball touches one surface.
#[derive(Clone, Copy, Debug)]
struct Foot {
    uv: Vec2,
    q: Point,
    /// Unit normal towards the ball.
    n: Vec3,
    /// Two unit directions square to each other in the tangent plane.
    e: [Vec3; 2],
    /// Curvature in those directions as a symmetric matrix `[11, 12, 22]`,
    /// positive where the surface bends towards the ball.
    k: [f64; 3],
}

impl Foot {
    /// How much of the way to a fold is left for a ball of radius `r`: 1 on a
    /// plane, 0 where the surface is as round as the ball.
    fn room(&self, r: f64) -> f64 {
        let [a, b, c] = self.k;
        let half = 0.5 * (a - c);
        1.0 - r * (0.5 * (a + c) + (half * half + b * b).sqrt())
    }

    /// Speed of the contact and of the normal when the centre moves by `dm`.
    /// The centre is `q + r n`, and the normal turns by the curvature, so
    /// `dm = (1 - r k) dq` within the tangent plane.
    fn rates(&self, r: f64, dm: Vec3) -> (Vec3, Vec3) {
        let [k11, k12, k22] = self.k;
        let (x, y) = (dm.dot(self.e[0]), dm.dot(self.e[1]));
        let (a, b, c) = (1.0 - r * k11, -r * k12, 1.0 - r * k22);
        let det = a * c - b * b;
        let (qx, qy) = ((c * x - b * y) / det, (a * y - b * x) / det);
        let dq = self.e[0] * qx + self.e[1] * qy;
        let dn = self.e[0] * -(k11 * qx + k12 * qy) - self.e[1] * (k12 * qx + k22 * qy);
        (dq, dn)
    }
}

/// The lines between the patches of the two faces. An analytic face has none.
struct Seams {
    /// The parameters of the lines, for each face in both directions.
    at: [[Vec<f64>; 2]; 2],
    periods: [Vec2; 2],
}

impl Seams {
    /// The first line that contacts cross on the way from `a` to `b`. Lines right
    /// at one of the two do not count.
    fn first(&self, a: [Vec2; 2], b: [Vec2; 2]) -> Option<Seam> {
        let mut first: Option<(f64, Seam)> = None;
        for (side, dir) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let lines = &self.at[side][dir];
            let [Some(lo), Some(hi)] = [lines.first(), lines.last()] else { continue };
            let slack = 1e-9 * (hi - lo);
            let period = part(self.periods[side], dir);
            let from = part(a[side], dir);
            let to = unwrap(part(b[side], dir), from, period);
            let (low, high) = (from.min(to) + slack, from.max(to) - slack);
            for shift in [-period, 0.0, period] {
                for at in lines.iter().map(|x| x + shift).filter(|x| *x > low && *x < high) {
                    let way = (at - from) / (to - from);
                    if first.is_none_or(|f| way < f.0) {
                        first = Some((way, Seam { side, dir, at, from, period, slack }));
                    }
                }
            }
        }
        first.map(|f| f.1)
    }
}

/// One of the lines, for a contact that starts at `from` and crosses it.
#[derive(Clone, Copy, Debug)]
struct Seam {
    side: usize,
    dir: usize,
    at: f64,
    from: f64,
    period: f64,
    slack: f64,
}

impl Seam {
    /// How far a contact is past the line, negative before it.
    fn past(&self, uv: [Vec2; 2]) -> f64 {
        let x = unwrap(part(uv[self.side], self.dir), self.from, self.period);
        if self.at > self.from { x - self.at } else { self.at - x }
    }

    /// Finds the position on the line between one before it and one after it.
    fn reach<T>(
        &self,
        before: (f64, [Vec2; 2]),
        after: (f64, [Vec2; 2]),
        uv: impl Fn(&T) -> [Vec2; 2],
        at: impl Fn(f64) -> Result<T, Stop>,
    ) -> Result<(f64, T), Stop> {
        let (mut a, mut b) = ((before.0, self.past(before.1)), (after.0, self.past(after.1)));
        // Regula falsi. An end that stays twice loses half of its weight, or the
        // other one would only creep.
        for _ in 0..60 {
            let x = (a.0 * b.1 - b.0 * a.1) / (b.1 - a.1);
            let found = at(x)?;
            let past = self.past(uv(&found));
            if past.abs() <= 0.5 * self.slack {
                return Ok((x, found));
            }
            if past < 0.0 {
                b.1 *= if a.0 == before.0 { 1.0 } else { 0.5 };
                a = (x, past);
            } else {
                a.1 *= if b.0 == after.0 { 1.0 } else { 0.5 };
                b = (x, past);
            }
        }
        Err(Stop::Lost)
    }
}

fn part(uv: Vec2, dir: usize) -> f64 {
    if dir == 0 { uv.x } else { uv.y }
}

/// The value closest to `near` that differs from `x` by whole periods.
fn unwrap(x: f64, near: f64, period: f64) -> f64 {
    if period > 0.0 { x - period * ((x - near) / period).round() } else { x }
}

impl Side<'_> {
    fn sign(&self) -> f64 {
        if self.behind { -1.0 } else { 1.0 }
    }

    /// The closest point downhill from `hint` and the normal towards the ball.
    /// `None` where the surface has ended or has no normal.
    fn near(&self, p: Point, hint: Option<Vec2>) -> Option<(Vec2, Point, Vec3)> {
        match self.carrier {
            Carrier::Analytic(s) => {
                let (d, n) = s.near(p);
                let q = p - n * d;
                if let Surface::Cone { f, .. } | Surface::Torus { f, .. } = s {
                    // The distance goes on through the apex to the other half.
                    let out = (p - f.o).reject(f.z).try_unit()?;
                    if (q - f.o).dot(out) <= 0.0 {
                        return None;
                    }
                }
                Some((hint.unwrap_or_default(), q, n * self.sign()))
            }
            Carrier::Nurbs(s) => {
                let uv = s.project(p, hint);
                let (q, du, dv) = s.d1(uv.x, uv.y);
                let n = du.cross(dv).try_unit()?;
                Some((uv, q, n * self.sign()))
            }
        }
    }

    fn foot(&self, p: Point, hint: Option<Vec2>) -> Option<Foot> {
        let (uv, q, n) = self.near(p, hint)?;
        let sign = self.sign();
        Some(match self.carrier {
            Carrier::Analytic(s) => {
                let e1 = n.any_perp().unit();
                let e2 = n.cross(e1);
                let bend = |t: Vec3| s.normal_curvature(q, t) * sign;
                let (a, c) = (bend(e1), bend(e2));
                let b = bend((e1 + e2).unit()) - 0.5 * (a + c);
                Foot { uv: s.invert(q), q, n, e: [e1, e2], k: [a, b, c] }
            }
            Carrier::Nurbs(s) => {
                let d = s.d2(uv.x, uv.y);
                let e1 = d.du.try_unit()?;
                let e2 = n.cross(e1);
                // `du` is `a e1` and `dv` is `b e1 + c e2`.
                let (a, b, c) = (d.du.norm(), d.dv.dot(e1), d.dv.dot(e2));
                if c == 0.0 {
                    return None;
                }
                let k11 = d.duu.dot(n) / (a * a);
                let k12 = (d.duv.dot(n) / a - b * k11) / c;
                let k22 = (d.dvv.dot(n) - b * b * k11 - 2.0 * b * c * k12) / (c * c);
                Foot { uv, q, n, e: [e1, e2], k: [k11, k12, k22] }
            }
        })
    }
}

/// The ball at rest between the surfaces, for any radius up to the final one.
#[derive(Clone, Copy, Debug)]
struct Ball {
    t: f64,
    r: f64,
    m: Point,
    feet: [Foot; 2],
    /// Point and derivatives of the leader.
    lead: (Point, Vec3, Vec3),
}

/// The point where three planes meet, given by their normals and heights.
fn meet(n: [Vec3; 3], h: [f64; 3]) -> Option<Vec3> {
    let across = n[0].cross(n[1]);
    let det = across.dot(n[2]);
    let sum = n[1].cross(n[2]) * h[0] + n[2].cross(n[0]) * h[1] + across * h[2];
    (det.abs() > 1e-9 * n[2].norm()).then(|| sum / det)
}

impl Ball {
    /// Speed of the centre when the leader's parameter changes at the rate `dt`
    /// and the radius at the rate `dr`.
    fn drift(&self, dt: f64, dr: f64) -> Option<Vec3> {
        let (p, d, dd) = self.lead;
        let along = (d.norm2() - dd.dot(self.m - p)) * dt;
        meet([self.feet[0].n, self.feet[1].n, d], [dr, dr, along])
    }

    /// How far the position is from each way to fail. All of them fall to zero
    /// where the ball cannot go on.
    fn margins(&self) -> [(f64, Stop); 5] {
        let [f, g] = &self.feet;
        let (p, d, dd) = self.lead;
        let across = f.n.cross(g.n);
        let sine = across.norm();
        let cut = (across.dot(d) / (sine * d.norm())).abs();
        let ahead = 1.0 - dd.dot(self.m - p) / d.norm2();
        [
            (f.room(self.r), Stop::Fold(0)),
            (g.room(self.r), Stop::Fold(1)),
            (sine, Stop::Tangent),
            (if sine > 0.0 { cut.min(ahead) } else { 1.0 }, Stop::Leader),
            (self.clearance(), Stop::Overlap),
        ]
    }

    /// Speed of the blend surface along the path, compared to the centre, where
    /// it is slowest. It is `1 - r (k . e)` for the curvature vector `k` of the
    /// path and a direction `e` from the centre to the arc.
    fn clearance(&self) -> f64 {
        let Some(dm) = self.drift(1.0, 0.0) else { return 1.0 };
        let [f, g] = &self.feet;
        let ((_, df), (_, dg)) = (f.rates(self.r, dm), g.rates(self.r, dm));
        // The path runs along the cross product of the normals. Where they are
        // almost parallel its curvature is noise, and that is a stop by itself.
        let way = f.n.cross(g.n);
        if way.norm() < 1e-4 {
            return 1.0;
        }
        let turn = df.cross(g.n) + f.n.cross(dg);
        let size = way.dot(dm);
        if size == 0.0 {
            return 1.0;
        }
        let k = turn.reject(dm.unit()) / size;
        // `k` is square to the path, as both contacts are. The arc is shorter
        // than half a turn, so `k` points into it when it is a sum of the two
        // directions with positive parts.
        let (a, b) = (-f.n, -g.n);
        let c = a.dot(b);
        let (x, y) = (k.dot(a), k.dot(b));
        let worst = if x > c * y && y > c * x { k.norm() } else { x.max(y) };
        1.0 - self.r * worst
    }

    fn check(&self) -> Result<(), Stop> {
        match self.margins().iter().find(|m| m.0.is_nan() || m.0 <= LEAST) {
            Some(m) => Err(m.1),
            None => Ok(()),
        }
    }

    fn station(&self) -> Result<Station, Stop> {
        self.check()?;
        let dm = self.drift(1.0, 0.0).ok_or(Stop::Leader)?;
        let [f, g] = &self.feet;
        let ((dq0, dn0), (dq1, dn1)) = (f.rates(self.r, dm), g.rates(self.r, dm));
        Ok(Station {
            t: self.t,
            centre: self.m,
            contacts: [f.q, g.q],
            uv: [f.uv, g.uv],
            normals: [f.n, g.n],
            d_centre: dm,
            d_contacts: [dq0, dq1],
            d_normals: [dn0, dn1],
        })
    }
}

impl Station {
    /// True when `du x dv` of a surface made from stations like this one points
    /// away from the centre of the ball.
    pub fn is_outward(&self) -> bool {
        self.normals[0].cross(self.normals[1]).dot(self.d_centre) > 0.0
    }

    /// The control points of the exact arc from the first contact to the second,
    /// in homogeneous coordinates measured from `o`, with their derivatives by
    /// the length of the path.
    pub(super) fn arc(&self, r: f64, halves: bool, o: Point) -> Vec<Row> {
        let speed = self.d_centre.norm();
        let way = self.d_centre / speed;
        let end = |k: usize| (-self.normals[k], self.d_normals[k] / -speed);
        let (a, b) = (end(0), end(1));
        let at = |(e, de): (Vec3, Vec3)| Row {
            p: self.centre + e * r - o,
            w: 1.0,
            dp: way + de * r,
            dw: 0.0,
        };
        // The middle control point lies where the tangents at the ends meet.
        let between = |(a, da): (Vec3, Vec3), (b, db): (Vec3, Vec3)| {
            let c = 1.0 + a.dot(b);
            let dc = da.dot(b) + a.dot(db);
            let w = (0.5 * c).sqrt();
            let dw = dc / (4.0 * w);
            let p = self.centre + (a + b) * (r / c) - o;
            let dp = way + (da + db) * (r / c) - (a + b) * (r * dc / (c * c));
            Row { p: p * w, w, dp: dp * w + p * dw, dw }
        };
        if halves {
            let sum = a.0 + b.0;
            let size = sum.norm();
            let e = sum / size;
            let m = (e, (a.1 + b.1).reject(e) / size);
            vec![at(a), between(a, m), at(m), between(m, b), at(b)]
        } else {
            vec![at(a), between(a, b), at(b)]
        }
    }
}

/// A homogeneous control point of a section and its derivative.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub p: Vec3,
    pub w: f64,
    pub dp: Vec3,
    pub dw: f64,
}

/// The cubic with the given ends and derivatives, at the part `x` of a span of
/// length `h`.
fn hermite(a: &Row, b: &Row, h: f64, x: f64) -> (Vec3, f64) {
    let y = 1.0 - x;
    let (p0, p1) = (y * y * (1.0 + 2.0 * x), x * x * (3.0 - 2.0 * x));
    let (d0, d1) = (x * y * y * h, -x * x * y * h);
    (a.p * p0 + b.p * p1 + a.dp * d0 + b.dp * d1, a.w * p0 + b.w * p1 + a.dw * d0 + b.dw * d1)
}

/// A ball of constant radius between two surfaces.
#[derive(Clone, Copy, Debug)]
pub struct Rolling<'a> {
    pub leader: Leader<'a>,
    pub sides: [Side<'a>; 2],
    pub r: f64,
}

impl Rolling<'_> {
    /// Rolls the ball over `range` of the leader. An error means that the ball
    /// does not even fit in the middle.
    pub fn trace(&self, range: (f64, f64)) -> Result<Trace, Stop> {
        let (a, b) = range;
        let seed = self.seed(0.5 * (a + b))?;
        let roll = |to: f64| {
            let mut found = Vec::new();
            let stop = self.walk(seed, (to, self.r), |s| found.push(s)).err();
            (found, stop)
        };
        let (mut stations, start) = roll(a);
        let (ahead, end) = roll(b);
        stations.reverse();
        stations.push(seed.station()?);
        stations.extend(ahead);
        let mut closed = false;
        if start.is_none() && end.is_none() {
            let near = 1e-9 * (self.r + stations[0].centre.abs().max_elem());
            let (first, last) = (stations[0], stations[stations.len() - 1]);
            let same = |k: usize| first.contacts[k].dist(last.contacts[k]) <= near;
            let onward = first.d_centre.unit().dist(last.d_centre.unit()) <= 1e-6;
            closed = same(0) && same(1) && onward;
            if closed {
                // Without the last digits the surface meets itself exactly.
                *stations.last_mut().unwrap() = Station { t: last.t, ..first };
            }
        }
        Ok(Trace { stations, start, end, closed })
    }

    /// The ball in the plane at `t`, grown from a point on both surfaces.
    fn seed(&self, t: f64) -> Result<Ball, Stop> {
        let p = self.leader.d2(t).0;
        let small = self.settle(t, 0.0, p, [None, None])?;
        let mut last = small;
        self.steps(small, (t, self.r), 1.0, |b| {
            last = *b;
            Ok(())
        })?;
        Ok(last)
    }

    fn walk(&self, from: Ball, to: (f64, f64), mut keep: impl FnMut(Station)) -> Result<(), Stop> {
        self.steps(from, to, 0.125, |b| {
            keep(b.station()?);
            Ok(())
        })
    }

    /// Follows the ball while the parameter and the radius change evenly to the
    /// values in `to`. Each step starts from the tangent and is only kept when
    /// the solution is close to it, so that the ball cannot jump to another
    /// solution. `longest` limits a step, as a part of the whole way.
    fn steps(
        &self,
        from: Ball,
        to: (f64, f64),
        longest: f64,
        mut keep: impl FnMut(&Ball) -> Result<(), Stop>,
    ) -> Result<(), Stop> {
        let (dt, dr) = (to.0 - from.t, to.1 - from.r);
        let seams = self.seams();
        let feet = |b: &Ball| b.feet.map(|f| f.uv);
        let mut ball = from;
        let mut s = 0.0;
        let mut h = longest;
        let mut count = 0;
        while s < 1.0 {
            count += 1;
            if count > MOST_STEPS {
                return Err(Stop::Limit);
            }
            ball.check()?;
            let dm = ball.drift(dt, dr).ok_or(Stop::Leader)?;
            let dq = [0, 1].map(|k| ball.feet[k].rates(ball.r, dm).0);
            let ahead = ball.feet[0].n.cross(ball.feet[1].n).dot(ball.lead.1);
            let at = |next: f64| {
                let (t, r) =
                    if next == 1.0 { to } else { (from.t + dt * next, from.r + dr * next) };
                self.settle(t, r, ball.m + dm * (next - s), feet(&ball).map(Some))
            };
            loop {
                let mut next = if s + h > 1.0 - 1e-9 { 1.0 } else { s + h };
                // A step ends where a contact comes to the next patch.
                let tried = at(next).and_then(|mut b| {
                    while let Some(seam) = seams.first(feet(&ball), feet(&b)) {
                        (next, b) = seam.reach((s, feet(&ball)), (next, feet(&b)), feet, at)?;
                    }
                    Ok(b)
                });
                let step = next - s;
                let guess = ball.m + dm * step;
                let tried = tried.and_then(|b| b.check().map(|_| b)).and_then(|b| {
                    let slack = 1e-12 * (self.r + b.m.abs().max_elem());
                    let near = b.m.dist(guess) <= 0.1 * dm.norm() * step + slack;
                    let feet = [0, 1].iter().all(|&k| {
                        let way = dq[k].norm().max(dm.norm()) * step;
                        let guess = ball.feet[k].q + dq[k] * step;
                        b.feet[k].q.dist(guess) <= 0.2 * way + slack
                    });
                    let onward = b.feet[0].n.cross(b.feet[1].n).dot(b.lead.1) * ahead > 0.0;
                    if near && feet && onward { Ok(b) } else { Err(Stop::Lost) }
                });
                match tried {
                    Ok(b) => {
                        keep(&b)?;
                        (ball, s) = (b, next);
                        h = (2.0 * h).min(longest);
                        break;
                    }
                    Err(why) if h <= SHORTEST => {
                        // The last good position shows best what went wrong.
                        let close = ball.margins();
                        let worst = close.iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                        let known = why != Stop::Lost;
                        return Err(if known || worst.0 > 0.05 { why } else { worst.1 });
                    }
                    Err(_) => h = (0.5 * h).max(SHORTEST),
                }
            }
        }
        Ok(())
    }

    /// Newton's method for the ball of radius `r` in the plane at `t`.
    ///
    /// The distance to a surface changes along its normal at the closest point,
    /// so each step puts the centre where the two tangent planes, moved by the
    /// radius, meet the plane square to the leader.
    fn settle(&self, t: f64, r: f64, m: Point, uv: [Option<Vec2>; 2]) -> Result<Ball, Stop> {
        let lead = self.leader.d2(t);
        let (p, d, _) = lead;
        let along = d.try_unit().ok_or(Stop::Leader)?;
        let (mut m, mut uv) = (m, uv);
        let mut before = f64::INFINITY;
        for _ in 0..12 {
            let mut n = [along; 3];
            let mut h = [0.0, 0.0, along.dot(p - m)];
            for k in 0..2 {
                let (at, q, normal) = self.sides[k].near(m, uv[k]).ok_or(Stop::Left(k))?;
                uv[k] = Some(at);
                n[k] = normal;
                h[k] = r - normal.dot(m - q);
            }
            let step = meet(n, h).ok_or_else(|| {
                if n[0].cross(n[1]).norm() <= LEAST { Stop::Tangent } else { Stop::Leader }
            })?;
            m += step;
            let size = step.norm();
            let scale = self.r + m.abs().max_elem();
            // The number of correct digits doubles with each step, so after a
            // step this small nothing is left to gain.
            if size <= 1e-9 * scale {
                let mut feet = [None; 2];
                for k in 0..2 {
                    let foot = self.sides[k].foot(m, uv[k]).ok_or(Stop::Left(k))?;
                    // At the border of a surface the closest point is not the
                    // foot of a normal.
                    if (m - foot.q).dist(foot.n * r) > 1e-8 * scale {
                        return Err(Stop::Left(k));
                    }
                    feet[k] = Some(foot);
                }
                let feet = feet.map(|f| f.unwrap());
                return Ok(Ball { t, r, m, feet, lead });
            }
            if size.is_nan() || size > 0.5 * before {
                break;
            }
            before = size;
        }
        Err(Stop::Lost)
    }

    /// The exact position at `t`, which must lie within the trace.
    pub fn station(&self, trace: &Trace, t: f64) -> Result<Station, Stop> {
        let all = &trace.stations;
        let k = all.partition_point(|s| s.t < t).clamp(1, all.len().max(2) - 1);
        let [a, b] = [all.get(k - 1), all.get(k)].map(|s| s.ok_or(Stop::Lost));
        let (a, b) = (a?, b?);
        let h = b.t - a.t;
        let x = (t - a.t) / h;
        // A parameter worked out from the range may miss its end by rounding.
        if !(-1e-9..=1.0 + 1e-9).contains(&x) {
            return Err(Stop::Lost);
        }
        let row = |s: &Station| Row { p: s.centre, w: 1.0, dp: s.d_centre, dw: 0.0 };
        let guess = hermite(&row(a), &row(b), h, x).0;
        let close = if x < 0.5 { a } else { b };
        let ball = self.settle(t, self.r, guess, close.uv.map(Some))?;
        if ball.m.dist(guess) > 0.1 * a.centre.dist(b.centre) {
            return Err(Stop::Lost);
        }
        ball.station()
    }

    fn seams(&self) -> Seams {
        let nurbs = self.sides.map(|s| match s.carrier {
            Carrier::Analytic(_) => None,
            Carrier::Nurbs(s) => Some(s),
        });
        let at = nurbs.map(|s| {
            let Some(s) = s else { return Default::default() };
            let ((u, v), (ku, kv)) = (s.domain(), s.knots());
            [(u, ku), (v, kv)].map(|((lo, hi), knots)| {
                let mut lines: Vec<f64> =
                    knots.iter().copied().filter(|k| (lo..=hi).contains(k)).collect();
                lines.dedup();
                lines
            })
        });
        Seams { at, periods: nurbs.map(|s| s.map_or(Vec2::new(0.0, 0.0), periods)) }
    }

    /// Fits a surface to the part of the trace over `range`, within `tol`.
    ///
    /// An error says why the ball does not fit somewhere in the range, also when
    /// that is between two positions of the trace.
    pub fn fit(&self, trace: &Trace, range: (f64, f64), tol: f64) -> Result<Canal, Stop> {
        let at = |t: f64| self.station(trace, t);
        let whole = trace.closed
            && trace.stations.first().map(|s| s.t) == Some(range.0)
            && trace.stations.last().map(|s| s.t) == Some(range.1);
        let (first, last) = match (trace.stations.first(), trace.stations.last()) {
            (Some(a), Some(b)) if whole => (*a, *b),
            _ => (at(range.0)?, at(range.1)?),
        };
        let between: Vec<&Station> =
            trace.stations.iter().filter(|s| s.t > range.0 && s.t < range.1).collect();
        // Past 120 degrees the middle weight of a single arc becomes small and
        // the surface uneven.
        let wide = |s: &Station| s.normals[0].dot(s.normals[1]) < -0.5;
        let halves = wide(&first) || wide(&last) || between.iter().any(|s| wide(s));

        // The ends of the pieces still to do, the next one last. The first ones
        // are a few steps of the trace long, but none goes over a line between
        // two patches. The trace has a position on every such line.
        let seams = self.seams();
        let mut todo = Vec::new();
        let mut steps = 0;
        for (i, s) in between.iter().enumerate() {
            let before = i.checked_sub(1).map_or(&first, |i| between[i]);
            let after = between.get(i + 1).map_or(&last, |s| s);
            steps += 1;
            if steps == 4 || seams.first(before.uv, after.uv).is_some() {
                todo.push(**s);
                steps = 0;
            }
        }
        todo.push(last);
        todo.reverse();
        let (mut done, mut params) = (vec![first], vec![0.0]);
        let mut error = 0.0f64;
        let least = 1e-6 * (range.1 - range.0);
        while let Some(b) = todo.pop() {
            let a = done[done.len() - 1];
            if let Some(seam) = seams.first(a.uv, b.uv) {
                let on = seam.reach((a.t, a.uv), (b.t, b.uv), |s: &Station| s.uv, at)?.1;
                todo.extend([b, on]);
                continue;
            }
            // An arc is longer than its chord by a part that depends on the turn.
            let turn = a.d_centre.unit().dist2(b.d_centre.unit());
            let length = a.centre.dist(b.centre) * (1.0 + turn / 24.0);
            let off = self.bound([&a, &b], length, halves);
            match off {
                Ok(off) if off <= tol => {
                    error = error.max(off);
                    params.push(params[params.len() - 1] + length);
                    done.push(b);
                }
                _ if b.t - a.t < least || done.len() + todo.len() > MOST_SPANS => {
                    return Err(off.err().unwrap_or(Stop::Limit));
                }
                _ => todo.extend([b, at(0.5 * (a.t + b.t))?]),
            }
        }
        let surface = self.surface(&done, &params, halves).ok_or(Stop::Lost)?;
        Ok(Canal { surface, error, stations: done, params })
    }

    /// The surface of cubic pieces between the stations. Every inner knot is
    /// double, so that position and tangent carry over.
    fn surface(&self, stations: &[Station], v: &[f64], halves: bool) -> Option<NurbsSurface> {
        let mut knots = vec![v[0]; 4];
        let mut points = Vec::new();
        for (i, s) in stations.iter().enumerate() {
            let rows = s.arc(self.r, halves, Point::ZERO);
            let mut add = |h: f64| {
                points.extend(rows.iter().map(|c| {
                    let p = c.p + c.dp * (h / 3.0);
                    [p.x, p.y, p.z, c.w + c.dw * (h / 3.0)]
                }));
            };
            let before = i.checked_sub(1).map(|j| v[j] - v[i]);
            let after = v.get(i + 1).map(|next| next - v[i]);
            add(before.unwrap_or(0.0));
            add(after.unwrap_or(0.0));
            if before.is_some() && after.is_some() {
                knots.extend([v[i]; 2]);
            }
        }
        knots.extend([v[v.len() - 1]; 4]);
        let across = if halves {
            vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0]
        } else {
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
        };
        NurbsSurface::from_homogeneous(2, 3, across, knots, points).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use crate::math::vec::vec3;
    use std::f64::consts::TAU;

    /// The margins have no exact value to compare with on general surfaces, so
    /// they are compared with differences of nearby positions.
    #[test]
    fn margins_agree_with_differences() {
        let around = |z: Vec3, r: f64| Surface::Cylinder { f: Frame::from_z(Point::ZERO, z), r };
        let (a, b) = (around(vec3(0.3, 0.1, 1.0).unit(), 3.0), around(Vec3::X, 2.0));
        let edge = Curve::circle(
            Frame { o: vec3(3.0, 0.0, 0.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X },
            2.0,
        );
        let mut seen = [0; 2];
        for (behind, r) in [([false; 2], 0.7), ([true; 2], 0.9), ([true, false], 0.45)] {
            let on = |k: usize, s| Side { carrier: Carrier::Analytic(s), behind: behind[k] };
            let ball = Rolling { leader: Leader::Curve(&edge), sides: [on(0, &a), on(1, &b)], r };
            let trace = ball.trace((0.0, TAU)).unwrap();
            assert!(trace.closed);
            for k in 1..60 {
                let t = 0.1 * k as f64;
                let h = 1e-4;
                let [p, s, q] = [t - h, t, t + h].map(|t| ball.station(&trace, t).unwrap());
                let speed = s.d_centre.norm();
                let turn = (q.d_centre.unit() - p.d_centre.unit()) / (2.0 * h * speed);
                let most = (0..=2000)
                    .map(|i| -s.normals[0].lerp(s.normals[1], i as f64 / 2000.0).unit())
                    .map(|e| e.dot(turn))
                    .fold(f64::MIN, f64::max);
                let rest = ball.settle(t, r, s.centre, s.uv.map(Some)).unwrap();
                assert!((rest.clearance() - (1.0 - r * most)).abs() < 1e-5);
                // Count the cases: the most is inside the arc, or at an end.
                let ends = s.normals.map(|n| -n.dot(turn));
                seen[(most > ends[0].max(ends[1]) + 1e-9) as usize] += 1;
                // A contact moves at the speed of the centre times what the
                // face leaves over in that direction, never less than the room.
                for (foot, d) in rest.feet.iter().zip(s.d_contacts) {
                    assert!(d.norm() * foot.room(r) <= speed * (1.0 + 1e-12));
                }
            }
        }
        assert!(seen[0] > 20 && seen[1] > 20, "{seen:?}");
    }
}
