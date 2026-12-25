//! The blend along one edge.
//!
//! In the plane square to the edge, each face shows as a line or a circle, its
//! profile. The blend is a ball that touches both profiles, or a chord between
//! two points on them. The edge carries that picture along: a straight edge
//! turns the ball into a cylinder and a round one turns it into a torus.
//!
//! This is the one place that decides which pairs of faces have an analytic
//! blend. Pairs without one get `Unsupported` here. A surface traced and fitted by
//! [`super::rolling`] would become another kind of [`Strip`].

use super::{BlendError, Chamfer, Size};
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::math::vec::{Vec2, vec2};
use crate::math::{Aabb, Frame, Point, Vec3, atan2, sin_cos, wrap_angle};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, FaceId, VertId};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Faces that turn by less than this along an edge count as smooth there.
pub const FLAT: f64 = 1e-6;

/// The path along which the section is carried.
#[derive(Clone, Copy, Debug)]
enum Path {
    /// Section coordinates are along `a` and `b`, measured from the edge.
    Line { o: Point, d: Vec3, a: Vec3, b: Vec3 },
    /// Section coordinates are the distance from the axis and the height.
    Circle { f: Frame, r: f64 },
}

/// A face in the plane of the section. Both kinds pass through the edge.
#[derive(Clone, Copy, Debug)]
enum Profile {
    /// Outward unit normal.
    Line { n: Vec2 },
    /// `out` is 1 when the outward normal points away from the centre and -1
    /// when it points towards it.
    Circle { c: Vec2, r: f64, out: f64 },
}

fn perp(v: Vec2) -> Vec2 {
    vec2(-v.y, v.x)
}
fn unit(v: Vec2) -> Vec2 {
    v * (1.0 / v.norm())
}

impl Path {
    fn edge(&self) -> Vec2 {
        match self {
            Path::Line { .. } => vec2(0.0, 0.0),
            Path::Circle { r, .. } => vec2(*r, 0.0),
        }
    }

    /// Section coordinates of a point, in the section through it.
    fn flat(&self, q: Point) -> Vec2 {
        match self {
            Path::Line { o, a, b, .. } => vec2((q - *o).dot(*a), (q - *o).dot(*b)),
            Path::Circle { f, .. } => {
                let w = q - f.o;
                let z = w.dot(f.z);
                vec2((w - f.z * z).norm(), z)
            }
        }
    }

    fn point(&self, v: Vec2, t: f64) -> Point {
        match self {
            Path::Line { o, d, a, b } => *o + *d * t + *a * v.x + *b * v.y,
            Path::Circle { f, .. } => {
                let (s, c) = sin_cos(t);
                f.o + (f.x * c + f.y * s) * v.x + f.z * v.y
            }
        }
    }

    /// A direction at a point, as it shows in the section there.
    fn turn(&self, p: Point, v: Vec3) -> Vec2 {
        match self {
            Path::Line { a, b, .. } => vec2(v.dot(*a), v.dot(*b)),
            Path::Circle { f, .. } => vec2(v.dot((p - f.o).reject(f.z).unit()), v.dot(f.z)),
        }
    }

    /// The curve that a point of the section runs along. It has the same
    /// parameters as the edge.
    fn curve(&self, v: Vec2) -> Curve {
        match self {
            Path::Line { d, .. } => Curve::Line { o: self.point(v, 0.0), d: *d },
            Path::Circle { f, .. } => Curve::Circle { f: f.at(f.o + f.z * v.y), r: v.x },
        }
    }

    /// The curve that a contact runs along, or `None` when it stays in one
    /// point on the axis.
    fn contact(&self, v: Vec2) -> Option<Curve> {
        let point = matches!(self, Path::Circle { .. }) && v.x < TOL;
        (!point).then(|| self.curve(v))
    }

    /// Profile of a face, if its section is the same all along the path.
    fn profile(&self, face: &Face, extent: f64) -> Option<Profile> {
        let sign = if face.sense { 1.0 } else { -1.0 };
        let small = 0.1 * TOL;
        match (self, &face.surface) {
            (Path::Line { a, b, .. }, Surface::Plane(f)) => {
                Some(Profile::Line { n: unit(vec2(f.z.dot(*a), f.z.dot(*b))) * sign })
            }
            (Path::Line { d, .. }, Surface::Cylinder { f, r }) => (f.z.cross(*d).norm()
                * (extent + r)
                <= small)
                .then(|| Profile::Circle { c: self.flat(f.o), r: *r, out: sign }),
            (Path::Line { .. }, _) => None,
            (Path::Circle { f: e, r: re }, s) => {
                let f = s.frame();
                let h = (f.o - e.o).dot(e.z);
                let off = (f.o - e.o - e.z * h).norm();
                let along = f.z.cross(e.z).norm() * (re + h.abs()) <= small;
                match s {
                    Surface::Plane(_) => {
                        along.then(|| Profile::Line { n: vec2(0.0, f.z.dot(e.z).signum() * sign) })
                    }
                    Surface::Sphere { r, .. } => (off <= small).then_some(Profile::Circle {
                        c: vec2(0.0, h),
                        r: *r,
                        out: sign,
                    }),
                    _ if !along || off > small => None,
                    Surface::Cylinder { .. } => Some(Profile::Line { n: vec2(sign, 0.0) }),
                    Surface::Cone { sin, cos, .. } => {
                        let up = f.z.dot(e.z).signum();
                        Some(Profile::Line { n: vec2(*cos, -sin * up) * sign })
                    }
                    Surface::Torus { major, minor, .. } => {
                        Some(Profile::Circle { c: vec2(*major, h), r: *minor, out: sign })
                    }
                    Surface::Nurbs(_) => None,
                }
            }
        }
    }
}

impl Profile {
    /// Distance of a point from the profile through `p`, positive outside.
    fn height(&self, v: Vec2, p: Vec2) -> f64 {
        match self {
            Profile::Line { n } => n.dot(v - p),
            Profile::Circle { c, r, out } => ((v - *c).norm() - r) * out,
        }
    }

    fn normal(&self, p: Vec2) -> Vec2 {
        match self {
            Profile::Line { n } => *n,
            Profile::Circle { c, out, .. } => unit(p - *c) * *out,
        }
    }

    /// Where the ball around `m` touches the profile.
    fn foot(&self, m: Vec2, lift: f64) -> Vec2 {
        match self {
            Profile::Line { n } => m - *n * lift,
            Profile::Circle { c, r, out } => *c + (m - *c) * (r / (r + out * lift)),
        }
    }

    /// The point at distance `d` from `p` along the profile, on the side of
    /// `way`.
    fn walk(&self, p: Vec2, way: Vec2, d: f64) -> Vec2 {
        match self {
            Profile::Line { .. } => p + way * d,
            Profile::Circle { c, r, .. } => {
                let (s, k) = sin_cos(d / r);
                *c + (p - *c) * k + way * (r * s)
            }
        }
    }
}

/// Centre of the ball that touches both profiles. `lift` is the radius with a
/// sign: positive when the ball sits outside the body.
fn ball(a: &Profile, b: &Profile, p: Vec2, lift: f64) -> Option<Vec2> {
    // As the ball grows from nothing its centre moves away from the edge along
    // one branch, and never past the place where the two branches meet. So the
    // right root lies on the same side as the edge.
    let root = |x: f64| (x > 0.0).then(|| x.sqrt());
    match (a, b) {
        (Profile::Line { n: n1 }, Profile::Line { n: n2 }) => {
            Some(p + (*n1 + *n2) * (lift / (1.0 + n1.dot(*n2))))
        }
        (Profile::Line { n }, Profile::Circle { c, r, out })
        | (Profile::Circle { c, r, out }, Profile::Line { n }) => {
            let big = r + out * lift;
            let h = n.dot(p - *c) + lift;
            let w = root((big - h) * (big + h)).filter(|_| big > 0.0)?;
            let t = perp(*n);
            Some(*c + *n * h + t * w.copysign(t.dot(p - *c)))
        }
        (Profile::Circle { c, r, out }, Profile::Circle { c: c2, r: r2, out: out2 }) => {
            let (ra, rb) = (r + out * lift, r2 + out2 * lift);
            let d = (*c2 - *c).norm();
            if ra <= 0.0 || rb <= 0.0 || d <= TOL {
                return None;
            }
            let e = (*c2 - *c) * (1.0 / d);
            let x = 0.5 * (d + (ra - rb) * (ra + rb) / d);
            let y = root((ra - x) * (ra + x))?;
            Some(*c + e * x + perp(e) * y.copysign(perp(e).dot(p - *c)))
        }
    }
}

/// One side of a strip.
#[derive(Clone, Debug)]
pub struct Side {
    pub face: FaceId,
    /// Where the strip meets the face, with the parameters of the edge.
    /// `None` when it is a single point, on the axis of a round edge.
    pub curve: Option<Curve>,
    /// The same in the section.
    at: Vec2,
    /// The face in the section.
    profile: Profile,
}

/// The blend along one edge.
#[derive(Clone, Debug)]
pub struct Strip {
    pub edge: EdgeId,
    pub size: Size,
    pub geom: Arc<EdgeGeom>,
    pub v: [VertId; 2],
    /// The faces on both sides, in the order of [`super::edge_faces`].
    pub sides: [Side; 2],
    pub surface: Surface,
    pub sense: bool,
    pub convex: bool,
    path: Path,
    /// Centre of the ball in the section.
    ball: Option<(Vec2, f64)>,
    step: Option<Step>,
}

/// A wall that was too low for the strip; see [`super::overrun`].
#[derive(Clone, Copy, Debug)]
struct Step {
    side: usize,
    /// The far edge of the wall.
    corner: Vec2,
    /// When the face beyond cuts the strip off: where the contact would be on
    /// the wall, and that face.
    cut: Option<(Vec2, Profile)>,
}

impl Strip {
    pub fn new(body: &Body, edge: EdgeId, size: Size) -> Result<Strip, BlendError> {
        let e = body.edge(edge);
        let Some([fa, fb]) = super::edge_faces(body, edge) else {
            return Err(BlendError::Unsupported(edge));
        };
        if fa == fb {
            return Err(BlendError::Smooth(edge));
        }
        Strip::between(edge, &e.geom, e.v, [(fa, body.face(fa)), (fb, body.face(fb))], size)
    }

    /// The blend along a curve in which two faces meet. The first face has the
    /// curve as a forward edge. `edge` is the one to name in errors.
    pub fn between(
        edge: EdgeId,
        g: &Arc<EdgeGeom>,
        v: [VertId; 2],
        [(fa, a), (fb, b)]: [(FaceId, &Face); 2],
        size: Size,
    ) -> Result<Strip, BlendError> {
        let (p, d) = g.curve.d1(g.t0);
        let (na, nb) = (a.normal(p), b.normal(p));
        let into = na.cross(d.unit());
        // Both the sine and the side of the turn.
        let turn = into.dot(nb);
        if turn.abs() < FLAT {
            return Err(BlendError::Smooth(edge));
        }
        let convex = turn < 0.0;
        let path = match &g.curve {
            Curve::Line { o, d } => {
                let x = na.reject(*d).unit();
                Path::Line { o: *o, d: *d, a: x, b: d.cross(x) }
            }
            Curve::Circle { f, r } => Path::Circle { f: *f, r: *r },
            _ => return Err(BlendError::Unsupported(edge)),
        };
        let extent = g.bbox.diagonal();
        let (Some(pa), Some(pb)) = (path.profile(a, extent), path.profile(b, extent)) else {
            return Err(BlendError::Unsupported(edge));
        };
        let q = path.edge();
        let too_large = |limit| BlendError::TooLarge { edge, limit };
        let fit = |r: f64| fit_ball(&path, &pa, &pb, if convex { -r } else { r });
        let (at, ball) = match size {
            Size::Round(r) => match fit(r) {
                Some((m, at)) => (at, Some((m, r))),
                None => return Err(too_large(largest(r, |r| fit(r).is_some()))),
            },
            Size::Flat(c) => {
                let (n1, n2) = (pa.normal(q), pb.normal(q));
                let side = if convex { -1.0 } else { 1.0 };
                // Along each profile, away from the edge and into the face.
                let w1 = perp(n1) * perp(n1).dot(n2).signum() * side;
                let w2 = perp(n2) * perp(n2).dot(n1).signum() * side;
                let cut = |c: Chamfer| {
                    // Once around a hole a setback would come back to the edge
                    // and start again.
                    let (d, e) = match c {
                        Chamfer::Equal(d) => (d, d),
                        Chamfer::Setbacks(d, e) => (d, e),
                        Chamfer::Angle(d, _) => (d, 0.0),
                    };
                    if d >= pa.length() || e >= pb.length() {
                        return None;
                    }
                    let at = match c {
                        Chamfer::Equal(d) => [pa.walk(q, w1, d), pb.walk(q, w2, d)],
                        Chamfer::Setbacks(d, e) => [pa.walk(q, w1, d), pb.walk(q, w2, e)],
                        Chamfer::Angle(d, angle) => {
                            let c1 = pa.walk(q, w1, d);
                            let (s, k) = sin_cos(angle);
                            // From the contact back towards the edge, turned
                            // towards the other face.
                            let n = pa.normal(c1) * side;
                            let back = perp(n) * perp(n).dot(q - c1).signum();
                            [c1, pb.crossing(c1, back * k + n * s, q, !convex)?]
                        }
                    };
                    // The far side of a round face would come before the
                    // contact if the way to it led through the face.
                    let way = at[1] - at[0];
                    let clear = pa.normal(at[0]).dot(way) * side > 0.0
                        && pb.normal(at[1]).dot(way) * side < 0.0;
                    let round = matches!(path, Path::Circle { .. });
                    (clear && !(round && at.iter().any(|c| c.x < -TOL))).then_some(at)
                };
                let limit = || match c {
                    Chamfer::Equal(d) => largest(d, |d| cut(Chamfer::Equal(d)).is_some()),
                    _ => None,
                };
                let at = cut(c).ok_or_else(|| too_large(limit()))?;
                (at, None)
            }
        };
        if at.iter().any(|c| (*c - q).norm() < 10.0 * TOL) || (at[0] - at[1]).norm() < 10.0 * TOL {
            // Narrower than anything the kernel can tell apart.
            return Err(BlendError::BadSize(edge));
        }
        let (surface, sense) = match ball {
            Some((m, r)) => (round_surface(&path, m, r, g.t0), convex),
            None => flat_surface(&path, at, g.t0, convex),
        };
        let side = |face, at: Vec2, profile| Side { face, curve: path.contact(at), at, profile };
        let sides = [side(fa, at[0], pa), side(fb, at[1], pb)];
        // An angle says the same as two setbacks, which are easier to compare
        // with those of the next edge.
        let straight = sides.iter().all(|s| matches!(s.profile, Profile::Line { .. }));
        let size = if ball.is_none() && straight {
            Size::Flat(Chamfer::Setbacks((at[0] - q).norm(), (at[1] - q).norm()))
        } else {
            size
        };
        let geom = g.clone();
        Ok(Strip { edge, size, geom, v, sides, surface, sense, convex, path, ball, step: None })
    }

    /// The place of an edge in the section, if it runs along the strip and the
    /// contact on that side lies past it.
    pub fn passes(&self, side: usize, g: &EdgeGeom) -> Option<Vec2> {
        let small = 0.1 * TOL;
        let along = match (&self.path, &g.curve) {
            (Path::Line { d, .. }, Curve::Line { d: e, .. }) => {
                e.cross(*d).norm() * g.bbox.diagonal() <= small
            }
            (Path::Circle { f, .. }, Curve::Circle { f: h, r }) => {
                let w = h.o - f.o;
                h.z.cross(f.z).norm() * r <= small && w.reject(f.z).norm() <= small
            }
            _ => false,
        };
        let (e, at) = (self.path.edge(), self.sides[side].at);
        let q = along.then(|| self.path.flat(g.start()))?;
        self.sides[side].profile.is_between(q, e, at).then_some(q)
    }

    /// The strip that takes the face `next` in the place of the wall on one
    /// side, when that wall ends at `corner`. `p` is a point of the far edge.
    pub fn step_over(
        &self,
        side: usize,
        corner: Vec2,
        opposite: bool,
        next: FaceId,
        face: &Face,
        p: Point,
    ) -> Option<Strip> {
        let lift = |r: f64| if self.convex { -r } else { r };
        let (top, wall) = (&self.sides[1 - side], &self.sides[side]);
        let mut s = self.clone();
        s.sides[side].face = next;
        // The ball rests on the far edge while the way from it to the edge
        // points between the directions of the two faces there.
        let rests = |m: Vec2| {
            let d = unit(corner - m) * if self.convex { 1.0 } else { -1.0 };
            let (a, b) = (wall.profile.normal(corner), self.path.turn(p, face.normal(p)));
            let k = a.cross(b).signum();
            a.cross(d) * k >= -FLAT && d.cross(b) * k >= -FLAT
        };
        if let (true, Some((_, r))) = (opposite, self.ball) {
            let point = Profile::Circle { c: corner, r: 0.0, out: lift(1.0) };
            let m = ball(&top.profile, &point, top.at, lift(r)).filter(|m| rests(*m));
            if let Some(m) = m {
                let mut at = [corner; 2];
                at[1 - side] = top.profile.foot(m, lift(r));
                if !fits(&self.path, m, at, lift(r)) {
                    return None;
                }
                for k in 0..2 {
                    s.sides[k].at = at[k];
                    s.sides[k].curve = self.path.contact(at[k]);
                }
                s.surface = round_surface(&self.path, m, r, self.geom.t0);
                s.ball = Some((m, r));
                s.step = Some(Step { side, corner, cut: None });
                return Some(s);
            }
        }
        let cut = self.path.profile(face, self.geom.bbox.diagonal())?;
        let at = match self.ball {
            Some((m, r)) => {
                // The first place on the way from the other contact.
                let (from, to) = (top.at - m, wall.at - m);
                let k = from.cross(to).signum();
                let angle = |v: Vec2| atan2(from.cross(v) * k, from.dot(v));
                cut.on_circle(corner, m, r)
                    .into_iter()
                    .flatten()
                    .filter(|v| (0.0..angle(to)).contains(&angle(*v - m)))
                    .min_by(|a, b| angle(*a - m).total_cmp(&angle(*b - m)))?
            }
            None => {
                // The chamfer of an outer edge leaves a thin plate through its
                // underside, but it enters the floor beside a low step. For an
                // inner edge it is the other way round.
                let way = wall.at - top.at;
                let enters = self.convex == opposite;
                // A strip that just covers the wall ends close to the far edge.
                // Where the face beyond curls away from the line there, as in a
                // groove, the line would only meet the far side of its circle.
                let side = if enters { -1.0 } else { 1.0 };
                if opposite && cut.normal(corner).dot(way) * side <= 0.0 {
                    return None;
                }
                let v = cut.crossing(top.at, unit(way), corner, enters)?;
                Some(v).filter(|v| (*v - top.at).norm() < way.norm())?
            }
        };
        if (at - top.at).norm() < 10.0 * TOL {
            return None;
        }
        // The face beyond grows back to the strip. Where a round side dips below
        // that face on the way, the blend would fill the dip.
        let edge = self.path.edge();
        if cut.crosses([corner, at], &top.profile, [edge, top.at])
            || cut.crosses([corner, at], &wall.profile, [edge, corner])
        {
            return None;
        }
        s.sides[side].at = at;
        s.sides[side].curve = self.path.contact(at);
        s.step = Some(Step { side, corner, cut: Some((wall.at, cut)) });
        Some(s)
    }

    /// Whether a low wall was taken out for this strip.
    pub fn has_step(&self) -> bool {
        self.step.is_some()
    }

    pub fn has_step_at(&self, side: usize) -> bool {
        self.step.is_some_and(|s| s.side == side)
    }

    pub fn is_ring(&self) -> bool {
        self.v[0].is_none()
    }

    /// Radius of a round strip.
    pub fn radius(&self) -> Option<f64> {
        self.ball.map(|b| b.1)
    }

    /// The path of the ball's centre, unless the ball turns on the spot.
    pub fn spine(&self) -> Option<Curve> {
        let (m, _) = self.ball?;
        let fixed = matches!(self.path, Path::Circle { .. }) && m.x < TOL;
        (!fixed).then(|| self.path.curve(m))
    }

    /// Centre of the ball at a parameter of the edge.
    pub fn centre(&self, t: f64) -> Option<Point> {
        self.ball.map(|(m, _)| self.path.point(m, t))
    }

    /// Where the strip touches a side, at a parameter of the edge.
    pub fn contact(&self, side: usize, t: f64) -> Point {
        self.path.point(self.sides[side].at, t)
    }

    /// Parameter of the section through a point, close to `near`.
    pub fn station(&self, q: Point, near: f64) -> f64 {
        match &self.path {
            Path::Line { o, d, .. } => (q - *o).dot(*d),
            Path::Circle { f, .. } => {
                let w = q - f.o;
                wrap_angle(atan2(w.dot(f.y), w.dot(f.x)), near - 0.5 * TAU)
            }
        }
    }

    /// The curve through a point that runs along with the edge. Its parameter is
    /// the station.
    pub fn along(&self, q: Point) -> Curve {
        match &self.path {
            Path::Line { o, d, .. } => Curve::Line { o: q - *d * (q - *o).dot(*d), d: *d },
            Path::Circle { f, .. } => {
                let v = self.path.flat(q);
                Curve::Circle { f: f.at(f.o + f.z * v.y), r: v.x }
            }
        }
    }

    /// Length of the edge per unit of its parameter.
    pub fn speed(&self) -> f64 {
        match &self.path {
            Path::Line { .. } => 1.0,
            Path::Circle { r, .. } => *r,
        }
    }

    /// How far the strip reaches from the edge.
    pub fn reach(&self) -> f64 {
        let q = self.path.edge();
        let far = self.step.map_or(0.0, |s| (s.corner - q).norm());
        (self.sides[0].at - q).norm().max((self.sides[1].at - q).norm()).max(far)
    }

    /// The far edge of a wall that was taken out, at a parameter of the edge.
    pub fn step(&self, t: f64) -> Option<Point> {
        self.step.map(|s| self.path.point(s.corner, t))
    }

    /// How far the contact on the face beyond that wall is from its far edge.
    pub fn past_step(&self) -> f64 {
        self.step.map_or(0.0, |s| (self.sides[s.side].at - s.corner).norm())
    }

    /// Whether a point of the blend surface lies on the strip, between the two
    /// faces, as far as the section can tell.
    pub fn shows(&self, q: Point, slack: f64) -> bool {
        self.is_between([self.sides[0].at, self.sides[1].at], self.path.flat(q), slack)
    }

    fn is_between(&self, [c0, c1]: [Vec2; 2], v: Vec2, slack: f64) -> bool {
        match self.ball {
            Some((m, r)) => {
                let (u0, u1, d) = (c0 - m, c1 - m, v - m);
                let s = u0.cross(u1).signum();
                let eps = slack * r;
                u0.cross(d) * s >= -eps && d.cross(u1) * s >= -eps
            }
            None => {
                let e = c1 - c0;
                let l = e.norm();
                let k = (v - c0).dot(e) / l;
                k >= -slack && k <= l + slack
            }
        }
    }

    /// The section of the strip at a parameter of the edge, from side `from` to
    /// the other one.
    pub fn section(&self, t: f64, from: usize) -> EdgeGeom {
        let (p, q) = (self.contact(from, t), self.contact(1 - from, t));
        match self.ball {
            None => EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q)),
            Some((m, r)) => {
                let o = self.path.point(m, t);
                let x = (p - o).unit();
                let z = x.cross(q - o).unit();
                let f = Frame { o, x, y: z.cross(x), z };
                let turn = f.to_local(q);
                EdgeGeom::new(Curve::Circle { f, r }, 0.0, atan2(turn.y, turn.x))
            }
        }
    }

    /// Box around the edge and both contact curves over a range of the edge.
    /// The strip and everything it replaces lie inside.
    pub fn bbox(&self, t0: f64, t1: f64) -> Aabb {
        let mut b = self.geom.curve.bbox(t0, t1);
        for s in 0..2 {
            b = b.union(match &self.sides[s].curve {
                Some(c) => c.bbox(t0, t1),
                None => Aabb::from_points([self.contact(s, t0)]),
            });
        }
        if let Some(s) = self.step {
            b = b.union(self.path.curve(s.corner).bbox(t0, t1));
        }
        b
    }

    /// Whether a point lies between the edge and the strip: in the part that
    /// the blend cuts off or fills in. Says nothing about the ends.
    pub fn covers(&self, q: Point, tol: f64) -> bool {
        let side = if self.convex { -1.0 } else { 1.0 };
        let (v, e) = (self.path.flat(q), self.path.edge());
        let mut inner = self.sides.iter().all(|s| s.profile.height(v, e) * side >= -tol);
        let mut at = [self.sides[0].at, self.sides[1].at];
        if let Some(Step { side: k, corner, cut: Some((wall, cut)) }) = self.step {
            // At the foot of a step this part is above the face beyond, and at
            // the rim of a plate it is below. The edge belongs to it either way.
            inner &= cut.height(v, corner) * cut.height(e, corner).signum() >= -tol;
            at[k] = wall;
        }
        inner
            && match self.ball {
                Some((m, r)) => self.is_between(at, v, tol) && (v - m).norm() >= r - tol,
                None => {
                    let c = self.sides[0].at;
                    let n = perp(self.sides[1].at - c);
                    let n = unit(n) * n.dot(self.path.edge() - c).signum();
                    n.dot(v - c) >= -tol
                }
            }
    }
}

impl Profile {
    /// Where the profile through `p` meets a circle.
    fn on_circle(&self, p: Vec2, m: Vec2, r: f64) -> [Option<Vec2>; 2] {
        // Along the direction `n`, the crossing lies at `x` from the centre.
        let (n, x) = match self {
            Profile::Line { n } => (*n, n.dot(p - m)),
            Profile::Circle { c, r: rc, .. } => {
                let d = (*c - m).norm();
                if d <= TOL {
                    return [None; 2];
                }
                ((*c - m) * (1.0 / d), 0.5 * (d + (r - rc) * (r + rc) / d))
            }
        };
        let h = (r - x) * (r + x);
        if h <= 0.0 {
            return [None; 2];
        }
        let w = perp(n) * h.sqrt();
        [Some(m + n * x + w), Some(m + n * x - w)]
    }

    /// Whether a point of the profile lies between two others, for arcs of less
    /// than half a turn.
    fn is_between(&self, q: Vec2, from: Vec2, to: Vec2) -> bool {
        match self {
            Profile::Line { .. } => (to - q).dot(unit(q - from)) > TOL,
            Profile::Circle { c, .. } => {
                let (a, b, v) = (from - *c, to - *c, q - *c);
                let s = a.cross(b).signum();
                a.cross(v) * s > 0.0 && v.cross(b) * s > TOL * v.norm()
            }
        }
    }

    /// Whether the piece between two points of this profile meets a piece of
    /// another one. They may start in the same point. Two straight ones are not
    /// looked at, because a straight cut through the corner that a blend takes
    /// away leaves it through the blend.
    fn crosses(&self, [a, b]: [Vec2; 2], other: &Profile, [c, d]: [Vec2; 2]) -> bool {
        let hits = match (self, other) {
            (_, Profile::Circle { c: m, r, .. }) => self.on_circle(a, *m, *r),
            (Profile::Circle { c: m, r, .. }, _) => other.on_circle(c, *m, *r),
            _ => return false,
        };
        let is_inner =
            |q: Vec2| (q - a).norm() > TOL && self.is_between(q, a, b) && other.is_between(q, c, d);
        hits.into_iter().flatten().any(is_inner)
    }

    fn length(&self) -> f64 {
        match self {
            Profile::Line { .. } => f64::INFINITY,
            Profile::Circle { r, .. } => TAU * r,
        }
    }

    /// Where the line from `o` along the unit vector `d` leaves the body through
    /// the profile, or enters it, when `enters`. It does each at most once. A
    /// nearest crossing could be the one behind a hole. `p` is any point of the
    /// profile.
    fn crossing(&self, o: Vec2, d: Vec2, p: Vec2, enters: bool) -> Option<Vec2> {
        let side = if enters { -1.0 } else { 1.0 };
        let t = match self {
            Profile::Line { n } => {
                let k = n.dot(d);
                (k * side > 1e-12).then(|| n.dot(p - o) / k)?
            }
            Profile::Circle { c, r, out } => {
                let w = o - *c;
                let b = w.dot(d);
                // The square of half the chord.
                let h = r * r - (w - d * b).dot(w);
                (h > 0.0).then(|| side * out * h.sqrt() - b)?
            }
        };
        (t > TOL && t < 1e12).then(|| o + d * t)
    }
}

/// Centre and contacts of the ball, if it fits.
fn fit_ball(path: &Path, a: &Profile, b: &Profile, lift: f64) -> Option<(Vec2, [Vec2; 2])> {
    let m = ball(a, b, path.edge(), lift)?;
    let at = [a.foot(m, lift), b.foot(m, lift)];
    fits(path, m, at, lift).then_some((m, at))
}

/// Whether the ball around `m` with these contacts can turn around the axis of
/// a round edge.
fn fits(path: &Path, m: Vec2, at: [Vec2; 2], lift: f64) -> bool {
    if matches!(path, Path::Line { .. }) {
        return true;
    }
    // The ball may not reach the axis from the wrong side, and the used arc of a
    // torus that crosses its own axis has to face away from it.
    let (u, w) = (at[0] - m, at[1] - m);
    let s = u.cross(w).signum();
    let axis = vec2(-1.0, 0.0);
    let inward = u.cross(axis) * s > 0.0 && axis.cross(w) * s > 0.0;
    m.x >= -TOL && at.iter().all(|c| c.x >= -TOL) && !(inward && m.x < lift.abs() + TOL)
}

/// Largest size below `from` that still fits.
fn largest(from: f64, fits: impl Fn(f64) -> bool) -> Option<f64> {
    let (mut lo, mut hi) = (0.0, from);
    for _ in 0..60 {
        let m = 0.5 * (lo + hi);
        if fits(m) { lo = m } else { hi = m }
    }
    (lo > 0.0).then_some(lo)
}

fn round_surface(path: &Path, m: Vec2, r: f64, t0: f64) -> Surface {
    match path {
        Path::Line { d, .. } => {
            let o = path.point(m, t0);
            let x = (path.point(path.edge(), t0) - o).unit();
            Surface::Cylinder { f: Frame { o, x, y: d.cross(x), z: *d }, r }
        }
        Path::Circle { f, .. } => {
            let f = f.at(f.o + f.z * m.y);
            if m.x < TOL {
                Surface::Sphere { f, r }
            } else {
                Surface::Torus { f, major: m.x, minor: r }
            }
        }
    }
}

/// The surface through both contacts, and whether its natural normal points out
/// of the body.
fn flat_surface(path: &Path, at: [Vec2; 2], t0: f64, convex: bool) -> (Surface, bool) {
    let e = at[1] - at[0];
    let n = unit(perp(e));
    let out = n * n.dot(path.edge() - at[0]).signum() * if convex { 1.0 } else { -1.0 };
    match path {
        Path::Line { d, a, b, .. } => {
            let z = *a * out.x + *b * out.y;
            (Surface::Plane(Frame::from_zx(path.point(at[0], t0), z, *d)), true)
        }
        Path::Circle { f, .. } => {
            let base = f.at(f.o + f.z * at[0].y);
            if e.y.abs() < TOL {
                let up = out.y > 0.0;
                (Surface::Plane(if up { base } else { base.flipped() }), true)
            } else if e.x.abs() < TOL {
                (Surface::Cylinder { f: base, r: at[0].x }, out.x > 0.0)
            } else {
                let base = if e.y > 0.0 { base } else { base.flipped() };
                (Surface::cone(base, at[0].x.max(0.0), atan2(e.x, e.y.abs())), out.x > 0.0)
            }
        }
    }
}

/// The surface at distance `d` along the outward normal of a face.
pub fn offset(face: &Face, d: f64) -> Surface {
    let k = if face.sense { d } else { -d };
    let mut s = face.surface.clone();
    match &mut s {
        Surface::Plane(f) => f.o += f.z * k,
        Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r += k,
        Surface::Torus { minor, .. } => *minor += k,
        // Moving the frame along the axis keeps the radius positive.
        Surface::Cone { f, r, sin, cos } => {
            if k >= 0.0 {
                *r += k / *cos
            } else {
                f.o += f.z * (-k / *sin)
            }
        }
        Surface::Nurbs(_) => unreachable!("only for faces that have a profile"),
    }
    s
}
