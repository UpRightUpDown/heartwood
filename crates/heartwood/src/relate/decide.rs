//! Distances and clashes of two solids.

use super::search::search;
use super::{Clash, Distance, RelateError, check};
use crate::TOL;
use crate::boolean::intersect;
use crate::geom::Surface;
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::{Aabb, Point, Vec3, sq};
use crate::query::{Entity, Side, contains, on_edge};
use crate::topo::{Body, FaceId, Spot};
use std::cell::Cell;
use std::cmp::Ordering;

/// The least distance between two solids, a point of each where it is found, and
/// what these points are on.
///
/// Exchanging the solids exchanges the points and changes nothing else.
///
/// ```
/// use heartwood::math::{Frame, vec::vec3};
/// use heartwood::primitives::{block_between, sphere};
/// use heartwood::relate::{Clash, distance};
///
/// let block = block_between(vec3(0.0, 0.0, 0.0), vec3(2.0, 2.0, 1.0));
/// let ball = sphere(&Frame::WORLD.at(vec3(1.0, 1.0, 5.0)), 1.5);
/// let d = distance(&block, &ball)?;
/// assert_eq!((d.dist, d.clash), (2.5, Clash::Apart));
/// assert_eq!(d.p, [vec3(1.0, 1.0, 1.0), vec3(1.0, 1.0, 3.5)]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn distance(a: &Body, b: &Body) -> Result<Distance, RelateError> {
    check(a)?;
    check(b)?;
    let far = Cell::new(f64::INFINITY);
    between(a, b, &far)?.ok_or(RelateError::Unsettled)
}

/// Whether the distance between two solids is less than `clearance`. This stops as
/// soon as it is known, so it is quicker than [`distance`].
pub fn closer_than(a: &Body, b: &Body, clearance: f64) -> Result<bool, RelateError> {
    check(a)?;
    check(b)?;
    if !(clearance >= 0.0 && clearance.is_finite()) {
        return Err(RelateError::BadNumber);
    }
    if clearance == 0.0 {
        return Ok(false);
    }
    // Closer than the tolerance is a distance of zero.
    let clearance = clearance.max(1.0001 * TOL);
    let (a, b, _) = in_order(a, b);
    let gap = a.bbox().gap2(&b.bbox());
    if gap >= sq(clearance) {
        return Ok(false);
    }
    if gap == 0.0 && holds_shell(a, b).is_some() {
        return Ok(true);
    }
    let limit = Cell::new(sq(clearance));
    let s = search(a, b, &limit, clearance);
    match (s.best, s.failed) {
        (Some(_), _) => Ok(true),
        (None, true) => Err(RelateError::Unsettled),
        (None, false) => Ok(false),
    }
}

/// Whether two solids overlap, touch or are apart. No distance is worked out, and
/// the search stops at the first proof of an overlap.
pub fn clash(a: &Body, b: &Body) -> Result<Clash, RelateError> {
    check(a)?;
    check(b)?;
    let (a, b, _) = in_order(a, b);
    if a.bbox().gap2(&b.bbox()) > TOL * TOL {
        return Ok(Clash::Apart);
    }
    if shared(a, b).is_some() || holds_shell(a, b).is_some() {
        return Ok(Clash::Overlap);
    }
    let limit = Cell::new(sq(1.0001 * TOL));
    let s = search(a, b, &limit, TOL);
    match (s.best, s.failed) {
        (Some(_), _) => contact(a, b),
        (None, true) => Err(RelateError::Unsettled),
        (None, false) => Ok(Clash::Apart),
    }
}

/// [`distance`] for bodies that were checked, if it is less than the square root of
/// `limit`.
pub(super) fn between(
    a: &Body,
    b: &Body,
    limit: &Cell<f64>,
) -> Result<Option<Distance>, RelateError> {
    let (a, b, turned) = in_order(a, b);
    let turn = |d: Distance| Some(if turned { d.swapped() } else { d });
    let gap = a.bbox().gap2(&b.bbox());
    if gap > limit.get() {
        return Ok(None);
    }
    if gap == 0.0 {
        let inside = shared(a, b).map(|p| (p, [None; 2]));
        if let Some((p, on)) = inside.or_else(|| holds_shell(a, b)) {
            return Ok(turn(Distance { dist: 0.0, p: [p; 2], on, clash: Clash::Overlap }));
        }
    }
    let s = search(a, b, limit, TOL);
    let Some(best) = s.best else {
        return if s.failed { Err(RelateError::Unsettled) } else { Ok(None) };
    };
    let on = [0, 1].map(|i| Some(s.name(i, best.p[i], best.on[i])));
    if best.dist <= TOL {
        let clash = contact(a, b)?;
        return Ok(turn(Distance { dist: 0.0, p: best.p, on, clash }));
    }
    if s.failed {
        return Err(RelateError::Unsettled);
    }
    Ok(turn(Distance { dist: best.dist, p: best.p, on, clash: Clash::Apart }))
}

/// The two bodies in an order that depends on nothing but the bodies, and whether
/// they changed places. All else follows from it, so exchanging them makes no
/// difference, down to the last bit.
fn in_order<'a>(a: &'a Body, b: &'a Body) -> (&'a Body, &'a Body, bool) {
    let corners = |b: Aabb| [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z];
    let of_face = |x: &'a Body, id: FaceId| {
        let f = x.face(id).surface.frame();
        [corners(x.face_bbox(id)), [f.o.x, f.o.y, f.o.z, f.z.x, f.z.y, f.z.z]].concat()
    };
    let faces = |x: &'a Body| x.faces().flat_map(move |f| of_face(x, f.0));
    let order = a.face_count().cmp(&b.face_count());
    let order = order.then_with(|| {
        let all = |x: &'a Body| corners(x.bbox()).into_iter().chain(faces(x));
        let mut pairs = all(a).zip(all(b)).map(|(x, y)| x.total_cmp(&y));
        pairs.find(|o| *o != Ordering::Equal).unwrap_or(Ordering::Equal)
    });
    if order == Ordering::Greater { (b, a, true) } else { (a, b, false) }
}

/// Whether a point is inside a body, by more than the tolerance.
fn inside(b: &Body, p: Point) -> bool {
    contains(b, p, TOL) == Side::In
}

/// The middle of the box that two bodies share, when it is inside both. A quick
/// proof for most solids that overlap.
fn shared(a: &Body, b: &Body) -> Option<Point> {
    let both = a.bbox().intersection(b.bbox());
    let p = both.center();
    (!both.is_empty() && inside(a, p) && inside(b, p)).then_some(p)
}

/// A point of a shell of one body that is inside the other one, and what it is on.
fn holds_shell(a: &Body, b: &Body) -> Option<(Point, [Option<Entity>; 2])> {
    let find = |x: &Body, y: &Body| {
        let bb = y.bbox();
        let mut points = shells_in(x, &bb).into_iter().filter_map(|f| point_of(x, f));
        points.find(|p| bb.contains(p.0) && inside(y, p.0))
    };
    let first = find(a, b).map(|(p, on)| (p, [Some(on), None]));
    first.or_else(|| find(b, a).map(|(p, on)| (p, [None, Some(on)])))
}

/// A point of a face or of its border, and what it is on.
fn point_of(b: &Body, f: FaceId) -> Option<(Point, Entity)> {
    match b.face(f).fins().next() {
        Some(fin) => {
            let p = b.edge(fin.edge).geom.start();
            Some((p, on_edge(b, fin.edge, p)))
        }
        None => b.chart(f).interior_point().map(|p| (p, Entity::Face(f))),
    }
}

/// One face of each shell that may be inside a body with this box. A shell with a face
/// that does not get to the box, or sticks out of it, is not. Where the box of a face can
/// be larger than the face, only a vertex shows that the face sticks out.
fn shells_in(b: &Body, bb: &Aabb) -> Vec<FaceId> {
    let sticks_out = |f: FaceId| {
        let ends = b.face(f).fins().flat_map(|x| b.edge(x.edge).v).filter(|v| v.is_some());
        ends.map(|v| b.vertex(v)).any(|v| !bb.grow(v.tol).contains(v.p))
    };
    let mut faces: Vec<FaceId> = Vec::new();
    b.index.overlapping(b, bb, |f| {
        if bb.contains_box(&b.face_bbox(f)) || (b.has_roomy_box(f) && !sticks_out(f)) {
            faces.push(f);
        }
    });
    faces.sort_unstable();
    let mut seen = vec![false; faces.len()];
    let mut out = Vec::new();
    for i in 0..faces.len() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let (mut todo, mut whole) = (vec![i], true);
        while let Some(k) = todo.pop() {
            for u in b.face(faces[k]).fins().flat_map(|x| &b.edge(x.edge).uses) {
                match faces.binary_search(&u.face) {
                    Ok(j) if !std::mem::replace(&mut seen[j], true) => todo.push(j),
                    Ok(_) => {}
                    Err(_) => whole = false,
                }
            }
        }
        if whole {
            out.push(faces[i]);
        }
    }
    out
}

/// Tells for two bodies that meet, and of which none has a shell inside the other,
/// whether they overlap.
fn contact(a: &Body, b: &Body) -> Result<Clash, RelateError> {
    let both = a.bbox().intersection(b.bbox());
    if both.size().x.min(both.size().y).min(both.size().z) <= TOL {
        return Ok(Clash::Touch);
    }
    if crossing(a, b, &both) || crossing(b, a, &both) {
        return Ok(Clash::Overlap);
    }
    // Edges and faces run along each other. The boolean knows all such cases.
    match intersect(a, b) {
        Ok(c) if c.is_empty() => Ok(Clash::Touch),
        Ok(_) => Ok(Clash::Overlap),
        Err(e) => Err(RelateError::Unclear(e)),
    }
}

/// Looks for a place where the boundary of `a` passes through a face of `b`, with a
/// point of it on the far side that is inside `b`.
fn crossing(a: &Body, b: &Body, both: &Aabb) -> bool {
    let near = both.grow(TOL);
    let mut found = false;
    let mut faces: Vec<FaceId> = Vec::new();
    a.index.overlapping(a, &near, |f| faces.push(f));
    faces.sort_unstable();
    for f in faces {
        let face = a.face(f);
        for fin in face.fins() {
            let e = a.edge(fin.edge);
            if e.uses.first().is_some_and(|u| u.face != f) || !e.geom.bbox.overlaps(&near) {
                continue;
            }
            b.index.overlapping(b, &e.geom.bbox.grow(TOL), |g| {
                if !found {
                    found = edge_enters(&e.geom, b, g);
                }
            });
            if found {
                return true;
            }
        }
        b.index.overlapping(b, &a.face_bbox(f).grow(TOL), |g| {
            if !found {
                found = face_enters(a, f, b, g);
            }
        });
        if found {
            return true;
        }
    }
    false
}

/// Whether an edge passes through the inside of a face to a point inside the body.
fn edge_enters(e: &crate::topo::EdgeGeom, b: &Body, g: FaceId) -> bool {
    let s = &b.face(g).surface;
    if s.free().is_none() && s.dist(e.bbox.center()).abs() > 0.5 * e.bbox.diagonal() + TOL {
        return false;
    }
    let zeros = curve_surface(&e.curve, e.t0, e.t1, s, TOL);
    let z = zeros.points();
    for (i, x) in z.iter().enumerate().filter(|x| x.1.crosses()) {
        if b.locate(g, e.curve.eval(x.t), TOL) != Spot::In {
            continue;
        }
        let before = if i > 0 { z[i - 1].t } else { e.t0 };
        let after = z.get(i + 1).map_or(e.t1, |z| z.t);
        for k in [0.5, 0.01] {
            let at = |t: f64| e.curve.eval(x.t + (t - x.t) * k);
            if inside(b, at(before)) || inside(b, at(after)) {
                return true;
            }
        }
    }
    false
}

/// Whether the insides of two faces cross in a closed curve, next to which the first
/// one runs inside the other body.
fn face_enters(a: &Body, f: FaceId, b: &Body, g: FaceId) -> bool {
    let (x, y) = (a.face(f), b.face(g));
    if x.surface.is_plane() && y.surface.is_plane() {
        return false;
    }
    let boxes = [a.face_bbox(f), b.face_bbox(g)];
    let region = boxes[0].grow(TOL).intersection(boxes[1].grow(TOL));
    let reach = 0.5 * region.diagonal() + TOL;
    if [x, y].iter().any(|s| s.surface.dist(region.center()).abs() > reach) {
        return false;
    }
    let SurfacePair::Meets { curves, .. } =
        intersect_surfaces(&x.surface, &y.surface, &region, TOL)
    else {
        return false;
    };
    curves.iter().filter(|c| c.closed).any(|c| {
        let p = c.curve.eval(c.t0);
        if a.locate(f, p, TOL) != Spot::In || b.locate(g, p, TOL) != Spot::In {
            return false;
        }
        // Along the first face, away from the outside of the second.
        let way = (-y.normal(p)).reject(x.normal(p));
        let size = c.curve.bbox(c.t0, c.t1).diagonal();
        way.try_unit().is_some_and(|w| {
            // Where the faces cross at a small angle the first one may soon come out
            // again, like a ring pressed into a plate. By their curvatures it is
            // deepest here.
            let side = 1f64.copysign(x.surface.normal(p).dot(y.surface.normal(p)));
            let bend = x.surface.normal_curvature(p, w) - side * y.surface.normal_curvature(p, w);
            let deepest = way.norm() / bend.abs().max(1e-300);
            [0.1 * size, 1e-3 * size, deepest.min(size)].iter().any(|&far| {
                let q = step(&x.surface, p, w * far);
                a.locate(f, q, TOL) == Spot::In && inside(b, q)
            })
        })
    })
}

/// A point of a surface at about `way` from another one.
fn step(s: &Surface, p: Point, way: Vec3) -> Point {
    super::critical::foot(s, p + way)
}
