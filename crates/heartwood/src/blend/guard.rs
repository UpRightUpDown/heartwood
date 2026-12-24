//! Looks for other parts of the body that a blend runs into.
//!
//! The corners make sure that a strip fits the faces around its ends. What is
//! left are faces that have nothing to do with the edge, such as a hole close
//! to it. They are found through the box tree of the body, so the cost does not
//! grow with the number of faces far away.
//!
//! A face gets in the way when it cuts the new surface, or when it lies in the
//! part that is cut off or filled in. Two faces cut each other either where an
//! edge of one passes through the other, or along a curve that stays inside
//! both. So it is enough to test the edges, and one point of each curve in
//! which the surfaces meet.

use super::splice::Job;
use super::strip::Strip;
use super::{BlendError, IdMap};
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::{Aabb, Point, Vec3};
use crate::topo::{Body, EdgeGeom, EdgeId, FaceId, Fin, Loc, VertId};
use smallvec::SmallVec;
use std::sync::Arc;

/// The space between an edge and its strip, or between a corner and its ball.
struct Zone<'a> {
    kind: Kind<'a>,
    /// The blended edge, to name in an error.
    edge: EdgeId,
    slab: Slab,
    /// Edges around the new face.
    rim: SmallVec<[(Arc<EdgeGeom>, bool); 6]>,
    /// Vertices at whose corners the strip ends.
    ends: [VertId; 2],
}

enum Kind<'a> {
    Strip { s: &'a Strip, t0: f64, t1: f64 },
    Ball { surface: &'a Surface, c: Point, r: f64, convex: bool, faces: SmallVec<[FaceId; 6]>, sides: SmallVec<[Vec3; 4]> },
}

/// A box with any orientation.
struct Slab {
    axes: [Vec3; 3],
    lo: [f64; 3],
    hi: [f64; 3],
    bb: Aabb,
}

impl Slab {
    fn new(axes: [Vec3; 3], points: impl Iterator<Item = Point> + Clone, bb: Aabb) -> Slab {
        let mut s = Slab { axes, lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3], bb };
        for p in points {
            for i in 0..3 {
                let x = p.dot(axes[i]);
                s.lo[i] = s.lo[i].min(x);
                s.hi[i] = s.hi[i].max(x);
            }
        }
        for i in 0..3 {
            s.lo[i] -= TOL;
            s.hi[i] += TOL;
        }
        s
    }

    fn overlaps(&self, b: &Aabb) -> bool {
        if !self.bb.overlaps(b) {
            return false;
        }
        let (c, h) = (b.center(), b.size() * 0.5);
        (0..3).all(|i| {
            let a = self.axes[i];
            let (m, w) = (c.dot(a), h.dot(a.abs()));
            m - w <= self.hi[i] && m + w >= self.lo[i]
        })
    }

    /// Whether the slab lies clear of a plane, on one side of it.
    fn is_clear_of(&self, o: Point, n: Vec3) -> bool {
        let (mut m, mut w) = (-o.dot(n), 0.0);
        for i in 0..3 {
            let k = n.dot(self.axes[i]);
            m += k * 0.5 * (self.lo[i] + self.hi[i]);
            w += k.abs() * 0.5 * (self.hi[i] - self.lo[i]);
        }
        m.abs() > w
    }
}

impl Zone<'_> {
    fn surface(&self) -> &Surface {
        match &self.kind {
            Kind::Strip { s, .. } => &s.surface,
            Kind::Ball { surface, .. } => surface,
        }
    }

    /// Whether a point of the new surface lies on the new face.
    fn shows(&self, q: Point) -> bool {
        match &self.kind {
            Kind::Strip { s, t0, t1 } => {
                let t = s.station(q, 0.5 * (t0 + t1));
                t >= t0 - TOL && t <= t1 + TOL && s.shows(q, TOL)
            }
            Kind::Ball { c, sides, .. } => sides.iter().all(|n| n.dot(q - *c) >= -TOL),
        }
    }

    /// Whether a point lies in the part that is cut off or filled in.
    fn covers(&self, body: &Body, q: Point) -> bool {
        if !self.slab.bb.contains(q) {
            return false;
        }
        match &self.kind {
            Kind::Strip { s, t0, t1 } => {
                let t = s.station(q, 0.5 * (t0 + t1));
                t >= *t0 && t <= *t1 && s.covers(body, q, TOL)
            }
            Kind::Ball { c, r, convex, faces, .. } => {
                let side = if *convex { -1.0 } else { 1.0 };
                self.shows(q)
                    && q.dist(*c) >= r - TOL
                    && faces.iter().all(|&f| {
                        let f = body.face(f);
                        f.surface.dist(q) * if f.sense { side } else { -side } >= -TOL
                    })
            }
        }
    }
}

pub fn check(job: &Job) -> Result<(), BlendError> {
    let body = job.body;
    let zones = zones(job);
    // Faces whose edges at the corners change. They are only looked at away
    // from those edges.
    let mut near: IdMap<SmallVec<[u32; 4]>> = IdMap::default();
    for (k, z) in zones.iter().enumerate() {
        let mut add = |f: FaceId| {
            let l = near.entry(f.0).or_default();
            if l.last() != Some(&(k as u32)) {
                l.push(k as u32);
            }
        };
        if let Kind::Strip { s, .. } = &z.kind {
            s.sides.iter().for_each(|x| add(x.face));
        }
        for star in job.stars.iter().filter(|s| z.ends.contains(&s.vert)) {
            star.faces.iter().for_each(|&f| add(f));
        }
    }
    let changes = |e: EdgeId| {
        job.strip_of.contains_key(&e.0)
            || job.trims.contains_key(&e.0)
            || job.gone.edges.contains_key(&e.0)
    };
    for (k, z) in zones.iter().enumerate() {
        let mut found: SmallVec<[FaceId; 16]> = SmallVec::new();
        body.index.visit(body, |b| z.slab.overlaps(b), |f| found.push(f));
        found.sort_unstable();
        for f in found {
            if job.gone.faces.contains_key(&f.0) {
                continue;
            }
            let own = near.get(&f.0).is_some_and(|l| l.contains(&(k as u32)));
            if (own && edges_clash(body, z, f, changes)) || (!own && face_clashes(body, z, f)) {
                return Err(BlendError::Blocked { edge: z.edge, face: f });
            }
        }
        for y in &zones[k + 1..] {
            let apart = z.ends.iter().all(|v| v.is_none() || !y.ends.contains(v));
            if apart && z.slab.overlaps(&y.slab.bb) && y.slab.overlaps(&z.slab.bb) && zones_clash(z, y)
            {
                let face = match &y.kind {
                    Kind::Strip { s, .. } => s.sides[0].face,
                    Kind::Ball { faces, .. } => faces[0],
                };
                return Err(BlendError::Blocked { edge: z.edge, face });
            }
        }
    }
    Ok(())
}

fn zones<'a>(job: &'a Job) -> Vec<Zone<'a>> {
    let mut out = Vec::with_capacity(job.strips.len() + job.patches.len());
    let at_vertex = |f: Fin| (Arc::new(job.made(f.edge).clone()), f.fwd);
    for (i, s) in job.strips.iter().enumerate() {
        let ((a0, a1), (b0, b1)) = (job.range(i, 0), job.range(i, 1));
        let (t0, t1) = (a0.min(b0), a1.max(b1));
        // From the edge's own ends, so that the corners are covered as well.
        let (e0, e1) = (t0.min(s.geom.t0), t1.max(s.geom.t1));
        let bb = s.bbox(e0, e1).grow(TOL);
        let slab = match &s.geom.curve {
            Curve::Line { d, .. } => {
                let ends = [e0, e1];
                let pts = ends
                    .iter()
                    .flat_map(|&t| [s.contact(0, t), s.contact(1, t), s.geom.curve.eval(t)]);
                let x = (s.contact(0, e0) - s.contact(1, e0)).reject(*d).unit();
                Slab::new([*d, x, d.cross(x)], pts, bb)
            }
            _ => Slab::new([Vec3::X, Vec3::Y, Vec3::Z], bb.corners().into_iter(), bb),
        };
        let mut rim: SmallVec<[(Arc<EdgeGeom>, bool); 6]> = SmallVec::new();
        for side in 0..2 {
            if let Some(c) = &s.sides[side].curve {
                let (t0, t1) = job.range(i, side);
                rim.push((Arc::new(EdgeGeom::new(c.clone(), t0, t1)), side == 1));
            }
        }
        for end in 0..2 {
            rim.extend(job.chain(i, end).iter().map(|&f| at_vertex(f)));
        }
        let ends = if s.is_ring() { [VertId::NONE; 2] } else { s.v };
        out.push(Zone { kind: Kind::Strip { s, t0, t1 }, edge: s.edge, slab, rim, ends });
    }
    for p in &job.patches {
        let Surface::Sphere { f, r } = &p.surface else { continue };
        let rim: SmallVec<[(Arc<EdgeGeom>, bool); 6]> = p.rim.iter().map(|&f| at_vertex(f)).collect();
        // The rim is made of great circles, with the patch to the left.
        let sides = rim
            .iter()
            .map(|(g, fwd)| {
                let Curve::Circle { f, .. } = &g.curve else { unreachable!() };
                if *fwd == p.sense { f.z } else { -f.z }
            })
            .collect();
        let star = &job.stars[p.star];
        let v = job.body.vertex(star.vert).p;
        let mut bb = Aabb::from_points([v]);
        rim.iter().for_each(|(g, _)| bb = bb.union(g.bbox));
        for a in [Vec3::X, Vec3::Y, Vec3::Z] {
            for q in [f.o + a * *r, f.o - a * *r] {
                bb.add(q);
            }
        }
        let bb = bb.grow(TOL);
        out.push(Zone {
            kind: Kind::Ball {
                surface: &p.surface,
                c: f.o,
                r: *r,
                convex: p.sense,
                faces: star.faces.clone(),
                sides,
            },
            edge: star.spokes[0].edge,
            slab: Slab::new([Vec3::X, Vec3::Y, Vec3::Z], bb.corners().into_iter(), bb),
            rim,
            ends: [star.vert, VertId::NONE],
        });
    }
    out
}

/// Whether an edge touches the new face or runs through the changed part.
fn edge_clashes(body: &Body, z: &Zone, g: &EdgeGeom) -> bool {
    if !z.slab.overlaps(&g.bbox) {
        return false;
    }
    let hits = curve_surface(&g.curve, g.t0, g.t1, z.surface(), TOL);
    hits.points().iter().any(|x| z.shows(g.curve.eval(x.t)))
        || z.covers(body, g.start())
        || z.covers(body, g.mid())
}

/// The edges of a face at a corner of the strip that do not belong to that
/// corner.
fn edges_clash(body: &Body, z: &Zone, f: FaceId, changes: impl Fn(EdgeId) -> bool) -> bool {
    let face = body.face(f);
    face.fins().any(|x| !changes(x.edge) && edge_clashes(body, z, &body.edge(x.edge).geom))
}

fn face_clashes(body: &Body, z: &Zone, f: FaceId) -> bool {
    let face = body.face(f);
    if is_clear(z, &face.surface) {
        return false;
    }
    if face.fins().any(|x| edge_clashes(body, z, &body.edge(x.edge).geom)) {
        return true;
    }
    let inside = |p: Point| {
        body.face_bbox(f).grow(TOL).contains(p) && body.chart(f).locate(p, TOL) != Loc::Out
    };
    let pierced = z.rim.iter().any(|(g, _)| {
        let hits = curve_surface(&g.curve, g.t0, g.t1, &face.surface, TOL);
        hits.points().iter().any(|x| inside(g.curve.eval(x.t)))
    });
    if pierced {
        return true;
    }
    if face.loops.is_empty() && body.chart(f).interior_point().is_some_and(|p| z.covers(body, p)) {
        return true;
    }
    crosses(z.surface(), &face.surface, &z.slab.bb, |p| z.shows(p) && inside(p))
}

/// Whether some curve in which two surfaces meet has a point that is `on` both
/// faces, given that no edge of one touches the other.
fn crosses(a: &Surface, b: &Surface, region: &Aabb, on: impl Fn(Point) -> bool) -> bool {
    match intersect_surfaces(a, b, region, TOL) {
        SurfacePair::Coincident(_) => true,
        SurfacePair::Meets { curves, .. } => {
            curves.iter().any(|c| (0..5).any(|k| on(c.curve.eval(c.t0 + (c.t1 - c.t0) * (0.1 + 0.19 * k as f64)))))
        }
    }
}

/// A quick test that a surface stays away from the zone.
fn is_clear(z: &Zone, s: &Surface) -> bool {
    let Surface::Plane(f) = s else { return false };
    if z.slab.is_clear_of(f.o, f.z) {
        return true;
    }
    // For a round strip, the full circles of the edge and the contacts.
    let Kind::Strip { s, .. } = &z.kind else { return false };
    let Curve::Circle { f: c, r } = &s.geom.curve else { return false };
    let tilt = c.z.cross(f.z).norm();
    let mut side = 0.0;
    [Some(&s.geom.curve), s.sides[0].curve.as_ref(), s.sides[1].curve.as_ref()]
        .into_iter()
        .flatten()
        .all(|x| {
            let Curve::Circle { f: g, r } = x else { return false };
            let d = (g.o - f.o).dot(f.z);
            let same = side * d >= 0.0;
            side = d;
            same && d.abs() > r * tilt + TOL
        })
        && *r > 0.0
}

/// Whether two strips that share no corner touch.
fn zones_clash(a: &Zone, b: &Zone) -> bool {
    for (x, y) in [(a, b), (b, a)] {
        for (g, _) in &x.rim {
            if y.slab.overlaps(&g.bbox) {
                let hits = curve_surface(&g.curve, g.t0, g.t1, y.surface(), TOL);
                if hits.points().iter().any(|h| y.shows(g.curve.eval(h.t))) {
                    return true;
                }
            }
        }
    }
    let region = a.slab.bb.intersection(b.slab.bb).grow(TOL);
    crosses(a.surface(), b.surface(), &region, |p| a.shows(p) && b.shows(p))
}
