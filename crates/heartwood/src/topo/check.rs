//! Validity checks.

use super::body::{Body, Edge, EdgeGeom, EdgeId, Face, FaceId, VertId, Vertex};
use crate::geom::{Curve, Surface};
use crate::mass::face_mass;
use crate::math::{Aabb, Frame, Point, angle_diff, atan2};
use crate::{TOL, par};
use smallvec::SmallVec;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum CheckError {
    /// The edge does not have exactly one use in each direction.
    EdgeUses(EdgeId, usize),
    /// The fins of a loop do not follow each other.
    OpenLoop(FaceId, usize),
    /// An edge is off one of its faces, by this much.
    EdgeOffFace(EdgeId, FaceId, f64),
    /// A vertex is off the end of its edge, by this much.
    VertexOffEdge(EdgeId, f64),
    /// The loops of a face do not bound one region.
    Loops(FaceId),
    /// A face that goes on without an end.
    Unbounded(FaceId),
    /// An edge refers to a face that does not use it.
    StrayUse(EdgeId),
    /// No edge ends at this vertex.
    LooseVertex(VertId),
    /// An edge ends at a vertex that is not there.
    NoVertex(EdgeId, VertId),
    /// A number of a vertex is not finite, or its tolerance is below zero or as
    /// large as a part of the body.
    BadVertex(VertId),
    /// A number of a curve is not finite or not allowed.
    BadCurve(EdgeId),
    /// An edge has no length, runs backwards or goes round more than once, or it
    /// has no vertices and does not end where it starts.
    BadRange(EdgeId),
    /// A number of a surface is not finite or not allowed.
    BadSurface(FaceId),
    /// A face covers the outside of its loops.
    Outside(FaceId),
    /// Two faces that share an edge are the two sides of a sheet of no thickness.
    Flat(FaceId, FaceId),
    /// The shell that starts with this face has its outside inside, and is not a
    /// void in another one.
    InsideOut(FaceId),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use CheckError::*;
        match self {
            EdgeUses(e, n) => write!(f, "edge {} is used {n} times instead of once in each direction", e.0),
            OpenLoop(x, l) => write!(f, "loop {l} of face {} is not closed", x.0),
            EdgeOffFace(e, x, d) => write!(f, "edge {} is {d:.1e} off face {}", e.0, x.0),
            VertexOffEdge(e, d) => write!(f, "a vertex is {d:.1e} off the end of edge {}", e.0),
            Loops(x) => write!(f, "the loops of face {} do not bound one region", x.0),
            Unbounded(x) => write!(f, "face {} goes on without an end", x.0),
            StrayUse(e) => write!(f, "edge {} and the faces beside it do not refer to each other", e.0),
            LooseVertex(v) => write!(f, "no edge ends at vertex {}", v.0),
            NoVertex(e, v) => write!(f, "edge {} ends at vertex {}, which does not exist", e.0, v.0),
            BadVertex(v) => write!(f, "the position or the tolerance of vertex {} is not valid", v.0),
            BadCurve(e) => write!(f, "the curve of edge {} is not valid", e.0),
            BadRange(e) => write!(f, "edge {} is not one stretch of its curve that runs forwards", e.0),
            BadSurface(x) => write!(f, "the surface of face {} is not valid", x.0),
            Outside(x) => write!(f, "face {} covers the outside of its loops", x.0),
            Flat(x, y) => {
                write!(f, "faces {} and {} lie on each other with nothing between them", x.0, y.0)
            }
            InsideOut(x) => write!(f, "the shell that starts with face {} is inside out", x.0),
        }
    }
}
impl std::error::Error for CheckError {}

/// Checks that the faces of a body bound a solid. Gaps up to `tol` plus the
/// recorded vertex tolerance are accepted.
///
/// They do when all of this holds:
///
/// 1. All numbers are finite. Axes have the length 1 and are square to each other,
///    radii are above zero, and a whole torus does not run through itself.
/// 2. Every edge joins two faces that use it in opposite directions, and the faces
///    and the edges refer to each other.
/// 3. Every edge is one stretch of its curve. It is longer than nothing, runs
///    forwards from its first vertex to its second, and goes round once at most.
///    Without vertices it ends where it starts.
/// 4. Every edge lies on both of its faces, all along.
/// 5. The edges of a loop follow each other. The loops of a face bound one region
///    of its surface that has an end, and the face covers that region.
/// 6. The normals of a shell point away from the solid: a shell encloses a
///    positive volume, or a negative one when it is a void in another shell.
/// 7. Faces and edges meet only where they share an edge or a vertex. So no loop
///    crosses itself or another one, no face runs through another or lies on it,
///    and no two shells overlap.
///
/// A solid can lie anywhere, so distance is no fault here. What needs exact numbers
/// refuses a body beyond [`REACH`](crate::REACH) itself.
///
/// This looks at 1 to 6. It looks at an edge in a few places on each smooth piece,
/// and takes a shell for a void when its box is within that of another one. The
/// last point needs a comparison of the faces with each other. That is left to
/// [`audit_body`](crate::audit::audit_body), which measures how often the body
/// winds around many points on both sides of its faces. Only the two sides of a sheet
/// of no thickness are looked for here, since no point can see such a sheet.
pub fn check(b: &Body, tol: f64) -> Result<(), CheckError> {
    check_tables(b, tol)?;
    let faces: Vec<(FaceId, &Face)> = b.faces().collect();
    par::map(&faces, 4_000, |&(id, f)| check_face(b, id, f, tol))
        .into_iter()
        .collect::<Result<(), _>>()?;
    for (_, e) in b.edges() {
        let [x, y] = [e.uses[0].face, e.uses[1].face];
        let (f, g, p) = (b.face(x), b.face(y), e.geom.mid());
        // The faces lie on the same side of the edge when they look opposite ways.
        if x != y && f.normal(p).dot(g.normal(p)) < -0.9 {
            let same = f.surface.coincides(&g.surface, &b.face_bbox(x), tol);
            if same.is_some_and(|along| along == (f.sense != g.sense)) {
                return Err(CheckError::Flat(x, y));
            }
        }
    }
    let parts = par::map(&faces, 2_000, |&(id, f)| {
        // A face thinner than the tolerance can have any area next to zero.
        let rim: f64 = f.fins().map(|x| b.edge(x.edge).geom.length_hint()).sum();
        let m = face_mass(b, id);
        if m.area > -tol * rim { Ok((id, m)) } else { Err(CheckError::Outside(id)) }
    });
    let parts: HashMap<_, _> = parts.into_iter().collect::<Result<_, _>>()?;
    let shells = b.shells().into_iter().map(|s| {
        let sum = |f: &dyn Fn(&FaceId) -> f64| s.iter().map(f).sum::<f64>();
        let (volume, error) = (sum(&|f| parts[f].volume), sum(&|f| parts[f].error));
        let bbox = s.iter().fold(Aabb::EMPTY, |x, &f| x.union(b.face_bbox(f)));
        (s[0], volume > error, bbox)
    });
    let shells: Vec<(FaceId, bool, Aabb)> = shells.collect();
    let (solid, other): (Vec<_>, Vec<_>) = shells.into_iter().partition(|s| s.1);
    match other.iter().find(|v| !solid.iter().any(|s| s.2.grow(tol).contains_box(&v.2))) {
        Some(v) => Err(CheckError::InsideOut(v.0)),
        None => Ok(()),
    }
}

/// The part of [`check`] that does not measure any face. Without it the other
/// functions on bodies may not find what they look up.
pub(crate) fn check_tables(b: &Body, tol: f64) -> Result<(), CheckError> {
    let size = b.edges().fold(Aabb::EMPTY, |x, (_, e)| x.union(e.geom.bbox)).diagonal();
    if let Some((v, _)) = b.vertices().find(|(_, v)| {
        // Written so that not a number is refused too.
        let most = (1e-3 * size).max(1e3 * TOL);
        !(v.p.is_finite() && v.tol >= 0.0 && v.tol <= most)
    }) {
        return Err(CheckError::BadVertex(v));
    }
    // Every use of an edge has to be found in its face. When every fin is one
    // of the uses, and none comes twice, it is enough to count them.
    let mut uses = 0;
    for (id, e) in b.edges() {
        if e.uses.is_empty() || !e.is_whole() {
            return Err(CheckError::EdgeUses(id, e.uses.len()));
        }
        uses += 2;
        check_edge(id, e, tol)?;
        for (v, p) in [(e.v[0], e.geom.start()), (e.v[1], e.geom.end())] {
            if v.is_some() {
                let v = b.get_vertex(v).ok_or(CheckError::NoVertex(id, v))?;
                let d = v.p.dist(p);
                if d.is_nan() || d > tol + v.tol {
                    return Err(CheckError::VertexOffEdge(id, d));
                }
            }
        }
    }
    let mut seen = HashSet::new();
    for (id, f) in b.faces() {
        if !is_surface(&f.surface, f.loops.is_empty()) {
            return Err(CheckError::BadSurface(id));
        }
        for x in f.fins() {
            let owns = |e: &Edge| e.uses.iter().any(|u| u.face == id && u.fwd == x.fwd);
            if !b.get_edge(x.edge).is_some_and(owns) || !seen.insert((x.edge, x.fwd)) {
                return Err(CheckError::StrayUse(x.edge));
            }
        }
        for (li, l) in f.loops.iter().enumerate() {
            let n = l.len();
            let follows = |i: usize| {
                let (x, y) = (l[i], l[(i + 1) % n]);
                let end = b.edge(x.edge).v[x.fwd as usize];
                end == b.edge(y.edge).v[!y.fwd as usize] && (end.is_some() || n == 1)
            };
            if n == 0 || !(0..n).all(follows) {
                return Err(CheckError::OpenLoop(id, li));
            }
        }
    }
    if seen.len() != uses {
        let lost = |id: &EdgeId| !seen.contains(&(*id, true)) || !seen.contains(&(*id, false));
        let id = b.edges().map(|e| e.0).find(lost).expect("an edge without a fin");
        return Err(CheckError::StrayUse(id));
    }
    let mut ends: HashMap<VertId, u32> = HashMap::new();
    for v in b.edges().flat_map(|(_, e)| e.v) {
        *ends.entry(v).or_default() += 1;
    }
    let loose = |(id, v): &(VertId, &Vertex)| v.ends == 0 || ends.get(id) != Some(&v.ends);
    if let Some((v, _)) = b.vertices().find(loose) {
        return Err(CheckError::LooseVertex(v));
    }
    Ok(())
}

/// Whether the axes have the length 1 and are square to each other, with y to the
/// left of x seen from the end of z.
fn is_square(f: &Frame) -> bool {
    let unit = |x: f64| (x - 1.0).abs() < 1e-9;
    let square = unit(f.x.norm2()) && unit(f.z.norm2()) && f.x.dot(f.z).abs() < 1e-9;
    f.o.is_finite() && square && f.z.cross(f.x).dist(f.y) < 1e-9
}

fn is_length(x: f64) -> bool {
    x > 0.0 && x.is_finite()
}

fn is_surface(s: &Surface, whole: bool) -> bool {
    match s {
        Surface::Plane(f) => is_square(f),
        Surface::Cylinder { f, r } | Surface::Sphere { f, r } => is_square(f) && is_length(*r),
        // A cone may have its tip in the origin of its frame.
        Surface::Cone { f, r, sin, cos } => {
            let unit = (sin * sin + cos * cos - 1.0).abs() < 1e-9;
            is_square(f) && r.is_finite() && unit && *sin > 0.0 && *cos > 0.0
        }
        // A part of a torus can keep away from the place where the tube crosses the
        // axis.
        Surface::Torus { f, major, minor } => {
            let clear = major > minor || !whole && major.is_finite();
            is_square(f) && is_length(*minor) && clear
        }
        // Looked at when it was made.
        Surface::Nurbs(_) => true,
    }
}

fn check_edge(id: EdgeId, e: &Edge, tol: f64) -> Result<(), CheckError> {
    let g = &*e.geom;
    let turns = match &g.curve {
        Curve::Line { o, d } => (o.is_finite() && (d.norm2() - 1.0).abs() < 1e-9).then_some(None),
        Curve::Circle { f, r } => (is_square(f) && is_length(*r)).then_some(Some(TAU)),
        Curve::Ellipse { f, a, b } => {
            (is_square(f) && is_length(*a) && is_length(*b)).then_some(Some(TAU))
        }
        Curve::Hyperbola { f, a, b } => {
            (is_square(f) && is_length(*a) && is_length(*b)).then_some(None)
        }
        Curve::Parabola { f, focal } => (is_square(f) && is_length(*focal)).then_some(None),
        Curve::Section(s) => Some(s.closed.then_some(s.domain().1)),
        // Looked at when it was made.
        Curve::Nurbs(_) => Some(None),
    };
    let once = turns.ok_or(CheckError::BadCurve(id))?;
    let long = g.t1 - g.t0;
    let round = match once {
        Some(turn) if e.is_ring() => (long - turn).abs() <= 1e-9 * turn,
        Some(turn) => long <= turn * (1.0 + 1e-9),
        None => !e.is_ring() || g.start().dist(g.end()) <= tol,
    };
    // Written so that not a number is refused too.
    if !(long > 0.0 && long.is_finite() && round && g.length_hint() > TOL.min(tol)) {
        return Err(CheckError::BadRange(id));
    }
    let room = g.bbox.grow(tol);
    if places(g).iter().all(|&t| room.contains(g.curve.eval(t))) {
        Ok(())
    } else {
        Err(CheckError::BadCurve(id))
    }
}

/// Where to look at an edge: evenly spread places from end to end, and one on each
/// smooth piece of a curve that can have many.
fn places(g: &EdgeGeom) -> SmallVec<[f64; 8]> {
    let mut out: SmallVec<_> = (0..=6).map(|k| g.t0 + (g.t1 - g.t0) * k as f64 / 6.0).collect();
    if let Curve::Section(_) | Curve::Nurbs(_) = g.curve {
        let mut cuts = SmallVec::new();
        g.curve.smooth_cuts(g.t0, g.t1, &mut cuts);
        out.extend(cuts.windows(2).map(|w| 0.5 * (w[0] + w[1])));
        out.sort_unstable_by(f64::total_cmp);
    }
    out
}

fn check_face(b: &Body, id: FaceId, f: &Face, tol: f64) -> Result<(), CheckError> {
    // The angle that the loops go around a cylinder.
    let mut around = 0.0;
    for x in f.fins() {
        let g = &b.edge(x.edge).geom;
        // Points that follow each other are close to each other on the
        // surface, too.
        let mut at = None;
        let mut dist = |t: f64, p: Point| match &f.surface {
            Surface::Nurbs(s) => {
                let known = if let Curve::Section(c) = &g.curve { c.foot_near(s, t) } else { None };
                let near = known.or(at).map(|h| s.foot(p, Some(h)));
                let near = near.filter(|uv| s.eval(*uv).dist(p) <= 4.0 * tol);
                let uv = near.unwrap_or_else(|| s.foot(p, None));
                at = Some(uv);
                s.near_at(p, uv).0
            }
            s => s.dist(p),
        };
        let mut last = None;
        for t in places(g) {
            let p = g.curve.eval(t);
            let d = dist(t, p).abs();
            if d.is_nan() || d > 4.0 * tol {
                return Err(CheckError::EdgeOffFace(x.edge, id, d));
            }
            if let Surface::Cylinder { f, .. } = &f.surface {
                let a = atan2((p - f.o).dot(f.y), (p - f.o).dot(f.x));
                let step = last.replace(a).map_or(0.0, |last| angle_diff(a, last));
                around += if x.fwd { step } else { -step };
            }
        }
    }
    if around.abs() > 1.0 || f.loops.is_empty() && !f.surface.is_closed() {
        return Err(CheckError::Unbounded(id));
    }
    if f.loops.len() > 1 {
        match b.chart(id).regions() {
            Some(r) if r.iter().all(|&g| g == r[0]) => {}
            _ => return Err(CheckError::Loops(id)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::nurbs::NurbsCurve;
    use crate::math::vec::vec3;
    use crate::math::{Aabb, Frame, Transform, Vec3};
    use crate::primitives::{block, cone, cylinder, sphere, torus};
    use crate::topo::{EdgeGeom, Fin, Loop};
    use std::f64::consts::TAU;
    use std::sync::Arc;

    const W: Frame = Frame::WORLD;

    fn cube() -> Body {
        block(&W, Vec3::splat(2.0))
    }
    /// A body whose first face is changed.
    fn face(mut b: Body, change: impl Fn(&mut Face)) -> Body {
        change(Arc::make_mut(b.faces.get_mut(0).unwrap()));
        b
    }
    fn on(b: Body, s: Surface) -> Body {
        face(b, |f| f.surface = s.clone())
    }
    /// A body whose first edge gets another range.
    fn range(mut b: Body, change: impl Fn(&EdgeGeom) -> (f64, f64)) -> Body {
        for i in 0..2 {
            let e = b.edges.get_mut(i).unwrap();
            let (t0, t1) = change(&e.geom);
            e.geom = Arc::new(EdgeGeom::new(e.geom.curve.clone(), t0, t1));
        }
        b
    }
    fn vertex(mut b: Body, change: impl Fn(&mut Point, &mut f64)) -> Body {
        let v = b.verts.get_mut(0).unwrap();
        change(&mut v.p, &mut v.tol);
        b
    }
    fn both(mut a: Body, b: &Body) -> Body {
        a.append(b);
        a
    }
    /// A cube with a peak in one edge, away from the middle and the quarters.
    fn peak(h: f64) -> Body {
        let mut b = cube();
        let e = b.edges.get_mut(0).unwrap();
        let (p, q, n) = (e.geom.start(), e.geom.end(), 60);
        let up = |i| if i == 5 { vec3(0.5, 0.6, 0.7) * h } else { Vec3::ZERO };
        let points = (0..n).map(|i| p.lerp(q, i as f64 / (n - 1) as f64) + up(i)).collect();
        let end = (n - 2) as f64;
        let mut knots = vec![0.0; 3];
        knots.extend((1..n - 2).map(|i| i as f64));
        knots.extend([end; 3]);
        let c = Curve::Nurbs(Arc::new(NurbsCurve::new(2, knots, points, None).unwrap()));
        e.geom = Arc::new(EdgeGeom::new(c, 0.0, end));
        b
    }
    /// A ball or a rod with all its faces turned over.
    fn turned(b: &Body) -> Body {
        let mut out = b.clone();
        for (id, f) in b.faces() {
            out.remove_face(id);
            let back = |l: &Loop| l.iter().rev().map(|x| Fin { fwd: !x.fwd, ..*x }).collect();
            let loops: Vec<Vec<Fin>> = f.loops.iter().map(back).collect();
            out.add_face(Face::new(f.surface.clone(), !f.sense, loops));
        }
        out
    }

    #[test]
    fn broken_bodies_are_refused() {
        let ball = |r: f64| Surface::Sphere { f: W, r };
        let ring = |major: f64, minor: f64| Surface::Torus { f: W, major, minor };
        let rod = || cylinder(&W, 1.0, 2.0);
        let nan = f64::NAN;
        let mut gone = cube();
        gone.verts.remove(0);
        let mut boxes = cube();
        for i in 0..12 {
            let e = &mut boxes.edges.get_mut(i).unwrap().geom;
            Arc::make_mut(e).bbox = Aabb { min: Vec3::ZERO, max: Vec3::ZERO };
        }
        // The rim of a rod closed by a wall without an end.
        let mut endless = rod();
        endless.remove_face(FaceId(2));
        endless.remove_edge(EdgeId(1));
        let wall = endless.remove_face(FaceId(0)).unwrap();
        endless.add_face(Face::new(wall.surface.clone(), true, [wall.loops[0].to_vec()]));
        let lost = W.at(Vec3::X * nan);
        let long = Frame { x: Vec3::X * 2.0, y: Vec3::Y * 2.0, z: Vec3::Z * 2.0, ..W };
        for (name, b) in [
            ("a vertex is gone", gone),
            ("a face lies outside its loop", face(cube(), |f| f.sense = !f.sense)),
            ("a ball inside out", turned(&sphere(&W, 1.0))),
            ("a cube inside out", turned(&cube())),
            ("a wall without an end", endless),
            ("rings of 3 radians", range(rod(), |_| (0.0, 3.0))),
            ("rings of two turns", range(rod(), |_| (0.0, 2.0 * TAU))),
            ("edges that run backwards", range(cube(), |g| (g.t1, g.t0))),
            ("edges without length", range(cube(), |g| (g.t0, g.t0))),
            ("a peak in an edge", peak(1.0)),
            ("a low peak in an edge", peak(1e-3)),
            ("edges with a wrong box", boxes),
            ("radius not a number", on(sphere(&W, 1.0), ball(nan))),
            ("radius below zero", on(sphere(&W, 1.0), ball(-1.0))),
            ("radius of zero", on(sphere(&W, 1.0), ball(0.0))),
            ("radius without an end", on(sphere(&W, 1.0), ball(f64::INFINITY))),
            ("centre not a number", on(sphere(&W, 1.0), Surface::Sphere { f: lost, r: 1.0 })),
            ("axes of length 2", on(sphere(&W, 1.0), Surface::Sphere { f: long, r: 1.0 })),
            ("tube below zero", on(torus(&W, 3.0, 1.0), ring(3.0, -1.0))),
            ("a ring through itself", on(torus(&W, 3.0, 1.0), ring(1.0, 2.0))),
            ("a vertex as large as the body", vertex(cube(), |_, tol| *tol = 10.0)),
            ("a vertex whose size is not a number", vertex(cube(), |_, tol| *tol = nan)),
            ("a vertex that is not a number", vertex(cube(), |p, _| p.x = nan)),
            ("next to nothing", cube().transformed(&Transform::scale(Vec3::ZERO, 1e-9))),
        ] {
            assert!(check(&b, 1e-6).is_err(), "{name}");
        }
    }

    #[test]
    fn good_bodies_are_accepted_far_out_small_and_large() {
        let hollow = |k: f64| {
            let mut b = block(&W, Vec3::splat(4.0 * k));
            b.append(&turned(&sphere(&W.at(Vec3::splat(2.0 * k)), k)));
            b
        };
        for k in [1e-4, 1.0, 1e5] {
            for o in [Vec3::ZERO, Vec3::splat(5e6), Vec3::splat(1e9)] {
                let f = W.at(o);
                for b in [
                    block(&f, Vec3::splat(k)),
                    cylinder(&f, k, 1e-3 * k.max(0.1)),
                    cone(&f, k, 0.0, k),
                    torus(&f, 2.0 * k, k),
                    hollow(k),
                    both(sphere(&f, k), &sphere(&f.at(o + Vec3::X * 3.0 * k), k)),
                ] {
                    check(&b, 1e-6).unwrap_or_else(|e| panic!("size {k} at {o:?}: {e}"));
                }
            }
        }
    }
}
