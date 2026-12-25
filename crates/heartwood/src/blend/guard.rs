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

use super::corner::cutter;
use super::splice::{Draft, Job, Part, Skin};
use super::star::{Spoke, Star};
use super::strip::Strip;
use super::{BlendError, IdMap};
use crate::TOL;
use crate::audit::is_bounded;
use crate::bvh::Bvh;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::poly::Zeros;
use crate::math::{Aabb, Point, Vec3};
use crate::topo::{
    Body, Chart, Edge, EdgeGeom, EdgeId, FaceId, Loc, LoopChart, VertId, work_surface,
};
use smallvec::{SmallVec, smallvec};
use std::cell::{OnceCell, RefCell};
use std::sync::Arc;

/// Faces that share a vertex may touch in a point close to it. Where they are
/// tangent, that point can be this far off.
const SLACK: f64 = 1e-3;

/// The space between an edge and its strip, or between a corner and its ball.
struct Zone<'a> {
    kind: Kind<'a>,
    /// The blended edge and a face beside it, to name in an error.
    edge: EdgeId,
    face: FaceId,
    slab: Slab,
    /// Edges around the new face.
    rim: SmallVec<[(EdgeId, Arc<EdgeGeom>); 6]>,
    /// Where the new face touches parts of the body that stay, or a strip that
    /// does not share a corner with it: the vertices around it.
    tips: SmallVec<[(VertId, Point); 6]>,
    /// Vertices at whose corners the strip ends.
    ends: [VertId; 2],
    /// The new face, laid out once a point has to be placed exactly.
    job: &'a Job<'a>,
    draft: &'a Draft,
    chart: OnceCell<Chart>,
}

enum Kind<'a> {
    Strip {
        s: &'a Strip,
        t0: f64,
        t1: f64,
        /// The part of the edge that the strip and everything it changes is
        /// close to. An end on a round face can bulge out past `t0` or `t1`.
        tube: (f64, f64),
    },
    Ball {
        surface: &'a Surface,
        c: Point,
        r: f64,
        convex: bool,
        faces: SmallVec<[FaceId; 6]>,
        sides: SmallVec<[Vec3; 4]>,
    },
}

/// What is worked out about a face that changes. A plate can have thousands of
/// strips on it, so each of these is made once for all of them.
#[derive(Default)]
struct Sheet {
    /// The loops that change, as they were and as they are. `None` when no loop
    /// stays.
    outlines: OnceCell<Option<[Option<Chart>; 2]>>,
    /// The edges that were compared with these outlines, and whether they fell
    /// out. Every strip on a plate can be close to the edges around it.
    fallen: RefCell<IdMap<bool>>,
    /// The edges after the pass, with a tree of their boxes.
    edges: OnceCell<(Rim, Bvh)>,
    is_bounded: OnceCell<bool>,
}

/// The faces that change, one sheet for each draft.
struct Sheets<'a> {
    job: &'a Job<'a>,
    list: Vec<Sheet>,
}

impl<'a> Sheets<'a> {
    fn new(job: &'a Job<'a>) -> Sheets<'a> {
        Sheets { job, list: job.drafts.iter().map(|_| Sheet::default()).collect() }
    }

    fn of(&self, f: FaceId) -> Option<(&Sheet, &'a Draft)> {
        let i = self.job.drafts.binary_search_by_key(&f, |d| d.face).ok()?;
        Some((&self.list[i], &self.job.drafts[i]))
    }

    /// Whether an edge that stays lay inside the old outline of a face and lies
    /// outside of the new one.
    fn falls_out(&self, f: FaceId, e: EdgeId) -> bool {
        let Some((sheet, d)) = self.of(f) else { return false };
        if let Some(known) = sheet.fallen.borrow().get(&e.0) {
            return *known;
        }
        let falls = self.is_outside(f, sheet, d, self.job.geom(e).mid());
        sheet.fallen.borrow_mut().insert(e.0, falls);
        falls
    }

    fn is_outside(&self, f: FaceId, sheet: &Sheet, d: &Draft, p: Point) -> bool {
        let outlines = sheet.outlines.get_or_init(|| {
            let is_kept = |l: &&Part| matches!(l, Part::Kept(_));
            let kept: IdMap<()> =
                d.loops.iter().filter(is_kept).map(|l| (l.fins()[0].edge.0, ())).collect();
            if kept.is_empty() {
                return None;
            }
            let face = self.job.body.face(f);
            let old = face.loops.iter().filter(|l| !kept.contains_key(&l[0].edge.0));
            let old: SmallVec<[Part; 1]> = old.map(|l| Part::Kept(l.clone())).collect();
            let old: SmallVec<[&Part; 2]> = old.iter().collect();
            let new: SmallVec<[&Part; 2]> = d.loops.iter().filter(|l| !is_kept(l)).collect();
            let (s, sense) = (&face.surface, face.sense);
            Some([
                (!old.is_empty()).then(|| lay_out(s, sense, &old, |e| self.job.geom(e).clone())),
                (!new.is_empty()).then(|| lay_out(s, sense, &new, |e| self.job.shape(e))),
            ])
        });
        let Some([Some(old), Some(new)]) = outlines else { return false };
        if matches!(new.locate(p, TOL), Loc::On { .. }) {
            return false;
        }
        // The loops that stay are missing here, and one of them can be the loop
        // around all others. So the places are not looked up in the outlines but
        // compared with each other.
        let falls = |p: Point| Some(new.ways_out(p)? < old.ways_out(p)?);
        let votes: Option<SmallVec<[bool; 3]>> =
            three_places(new.surface(), p).into_iter().map(falls).collect();
        match votes {
            Some(v) => v.iter().filter(|x| **x).count() >= 2,
            None => is_within(old, p) && !is_within(new, p),
        }
    }

    /// The edges of a face after the pass that are close to a box.
    fn near(&self, f: FaceId, b: &Aabb) -> SmallVec<[&(EdgeId, Arc<EdgeGeom>); 4]> {
        let Some((sheet, d)) = self.of(f) else { return smallvec![] };
        let (edges, tree) = sheet.edges.get_or_init(|| {
            let fins = d.loops.iter().flat_map(|l| l.fins());
            let edges: Rim = fins.map(|x| (x.edge, self.job.shape(x.edge))).collect();
            let boxes = edges.iter().zip(0..).map(|(x, i)| (x.1.bbox, i)).collect();
            (edges, Bvh::new(boxes))
        });
        let mut out = SmallVec::new();
        tree.visit(|x| x.overlaps(b), |i| out.push(&edges[i as usize]));
        out
    }

    /// Whether a face still ends on all sides.
    fn is_bounded(&self, f: FaceId) -> bool {
        let surface = &self.job.body.face(f).surface;
        if surface.is_plane() {
            return true;
        }
        let Some((sheet, d)) = self.of(f) else { return true };
        *sheet.is_bounded.get_or_init(|| {
            let fins = d.loops.iter().flat_map(|l| l.fins());
            let fins: SmallVec<[_; 16]> = fins.map(|x| (self.job.shape(x.edge), x.fwd)).collect();
            is_bounded(surface, fins.iter().map(|x| (&*x.0, x.1)), 16)
        })
    }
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
    fn has(&self, q: Point) -> bool {
        // The quick test lets the strip end square to its edge. An end that runs
        // through a groove leaves out a part of that.
        self.shows(q) && is_within(self.chart.get_or_init(|| self.lay_out()), q)
    }

    fn lay_out(&self) -> Chart {
        let sense = match &self.kind {
            Kind::Strip { s, .. } => s.sense,
            Kind::Ball { convex, .. } => *convex,
        };
        let loops: SmallVec<[&Part; 2]> = self.draft.loops.iter().collect();
        lay_out(self.surface(), sense, &loops, |e| self.job.shape(e))
    }

    /// Whether a point close to the new face lies on it, or could if the face
    /// ended square to the edge.
    fn shows(&self, q: Point) -> bool {
        match &self.kind {
            Kind::Strip { s, t0, t1, tube } => {
                let t = s.station(q, 0.5 * (t0 + t1));
                t >= tube.0 - TOL && t <= tube.1 + TOL && s.shows(q, TOL)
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
            Kind::Strip { s, t0, t1, tube } => {
                let t = s.station(q, 0.5 * (t0 + t1));
                if t < tube.0 || t > tube.1 || !s.covers(q, TOL) {
                    return false;
                }
                // Beyond the ends of both contact curves only the middle of the
                // strip can go on, when it ends on a round face.
                let sure = t >= *t0 && t <= *t1 && s.surface.dist(q).abs() > TOL;
                sure || self.has(s.surface.closest(q))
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

/// A chart counts boundaries along one line through a point, and can miscount
/// when a straight edge lies in that line. So two more points close by have a say.
fn three_places(s: &Surface, p: Point) -> [Point; 3] {
    let n = s.normal(p);
    let u = n.any_perp();
    let d = (u + n.cross(u) * 0.6180339887).unit() * (0.4 * TOL);
    [p, p + d, p - d]
}

/// Whether a point lies on a face or its boundary.
fn is_within(chart: &Chart, p: Point) -> bool {
    let first = chart.locate(p, TOL);
    if matches!(first, Loc::On { .. }) {
        return true;
    }
    let [_, q, r] = three_places(chart.surface(), p);
    let more = [q, r].map(|q| chart.locate(q, 0.0) != Loc::Out);
    [first != Loc::Out, more[0], more[1]].iter().filter(|x| **x).count() >= 2
}

/// The layout of a part of the boundary of a face, with the edges `shape` gives.
fn lay_out(
    surface: &Surface,
    sense: bool,
    loops: &[&Part],
    shape: impl Fn(EdgeId) -> Arc<EdgeGeom>,
) -> Chart {
    let of = |l: &&Part| l.fins().iter().map(|x| (shape(x.edge), x.fwd)).collect::<Vec<_>>();
    let loops: Vec<_> = loops.iter().map(of).collect();
    let surface = work_surface(surface, loops.iter().flatten().map(|x| &*x.0));
    let lay = |l| Arc::new(LoopChart::new(&surface, sense, l));
    let loops = loops.into_iter().map(|l| lay(l.into_iter())).collect();
    Chart::from_loops(surface, sense, loops)
}

pub fn check(job: &Job) -> Result<(), BlendError> {
    let body = job.body;
    let zones = zones(job);
    let sheets = Sheets::new(job);
    if let Some((edge, face)) = overshoot(&sheets, &zones) {
        return Err(BlendError::Blocked { edge: job.near(edge), face });
    }
    let mut old = job.drafts.iter().filter_map(|d| body.get_face(d.face));
    if old.any(|f| f.surface.free().is_some()) {
        return Err(BlendError::Unsupported(job.strips[0].edge));
    }
    let is_old = |e: EdgeId| job.made(e).is_none();
    let star_at: IdMap<u32> =
        job.stars.iter().enumerate().map(|(i, s)| (s.vert.0, i as u32)).collect();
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
        for star in z.ends.iter().filter_map(|v| star_at.get(&v.0)) {
            job.stars[*star as usize].faces.iter().for_each(|&f| add(f));
        }
        // An edge that stays became a side of the new face.
        for (e, _) in z.rim.iter().filter(|x| is_old(x.0)) {
            for (end, v) in body.edge(*e).v.into_iter().enumerate() {
                match Star::new(&job.walker, Spoke { edge: *e, end }).filter(|_| v.is_some()) {
                    Some(star) => star.faces.iter().for_each(|&f| add(f)),
                    None => body.edge(*e).uses.iter().for_each(|u| add(u.face)),
                }
            }
        }
    }
    // The new edges across the ends of strips, with the faces they lie on.
    let mut across: SmallVec<[(EdgeId, FaceId); 8]> =
        job.inserts.iter().map(|(face, _, fin)| (fin.edge, *face)).collect();
    across.sort_unstable();
    let gone: IdMap<()> = job.drafts.iter().filter(|d| d.gone).map(|d| (d.face.0, ())).collect();
    let boxes = || zones.iter().zip(0..).map(|(z, i)| (z.slab.bb, i)).collect();
    let tree = (zones.len() > 64).then(|| Bvh::new(boxes()));
    let mut others: Vec<u32> = Vec::with_capacity(zones.len().min(64));
    for (k, z) in zones.iter().enumerate() {
        if is_tangled(job, z, &across) {
            return Err(job.narrow(z.edge));
        }
        if let Some(face) = endless_face(&sheets, z, &across) {
            return Err(BlendError::Blocked { edge: z.edge, face });
        }
        let mut found: SmallVec<[FaceId; 16]> = SmallVec::new();
        job.whole.index.overlapping(job.whole, &z.slab.bb, |f| {
            if z.slab.overlaps(&job.whole.face_bbox(f)) {
                found.push(f);
            }
        });
        found.sort_unstable();
        for &f in &found {
            let is_gone = job.gone.faces.contains_key(&f.0) || gone.contains_key(&f.0);
            if is_gone || body.get_face(f).is_none() {
                continue;
            }
            // The tests below are made for the other kinds of surface.
            if body.face(f).surface.free().is_some() {
                return Err(BlendError::Unsupported(z.edge));
            }
            let own = near.get(&f.0).is_some_and(|l| l.binary_search(&(k as u32)).is_ok());
            // An end can run on over faces that do not reach the corner, such as
            // the walls of a groove beside it.
            let crossed = || {
                z.rim.iter().any(|x| {
                    let k = across.partition_point(|a| a.0 < x.0);
                    across.get(k) == Some(&(x.0, f))
                })
            };
            // It can also stop at a vertex on the far side of such a groove.
            let reached = || {
                let old = |v: &VertId| body.verts.get(v.0).is_some();
                let tips: SmallVec<[VertId; 6]> =
                    z.tips.iter().map(|t| t.0).filter(|v| old(v)).collect();
                !tips.is_empty()
                    && any_edge(body, f, &found, |_, e| e.v.iter().any(|v| tips.contains(v)))
            };
            let bad = if own {
                edges_clash(&sheets, z, f, &found)
            } else if crossed() || reached() {
                edges_clash(&sheets, z, f, &found) || meets_again(job.body, z, f)
            } else {
                face_clashes(job.whole, z, f, &found)
            };
            if bad {
                return Err(BlendError::Blocked { edge: z.edge, face: f });
            }
        }
        others.clear();
        match &tree {
            Some(t) => t.visit(|b| z.slab.overlaps(b), |i| others.push(i)),
            None => others.extend(k as u32 + 1..zones.len() as u32),
        }
        others.retain(|i| *i > k as u32);
        others.sort_unstable();
        for y in others.iter().map(|&i| &zones[i as usize]) {
            let apart = z.ends.iter().all(|v| v.is_none() || !y.ends.contains(v));
            if !apart && (sides_cross(job, z, y) || sides_cross(job, y, z)) {
                return Err(job.narrow(z.edge));
            }
            if apart
                && z.slab.overlaps(&y.slab.bb)
                && y.slab.overlaps(&z.slab.bb)
                && zones_clash(body, z, y)
            {
                return Err(BlendError::Blocked { edge: z.edge, face: y.face });
            }
        }
    }
    Ok(())
}

type Rim = SmallVec<[(EdgeId, Arc<EdgeGeom>); 6]>;

fn rim(job: &Job, d: &Draft) -> (Rim, SmallVec<[(VertId, Point); 6]>) {
    let mut tips: SmallVec<[(VertId, Point); 6]> = SmallVec::new();
    let mut rim = Rim::new();
    for x in d.loops.iter().flat_map(|l| l.fins()) {
        let g = job.shape(x.edge);
        let v = job.ends_of(x.edge)[!x.fwd as usize];
        if v.is_some() {
            tips.push((v, if x.fwd { g.start() } else { g.end() }));
        }
        rim.push((x.edge, g));
    }
    (rim, tips)
}

fn zones<'a>(job: &'a Job) -> Vec<Zone<'a>> {
    let mut out = Vec::with_capacity(job.strips.len() + job.patches.len());
    for (i, s) in job.strips.iter().enumerate() {
        let draft = job.strip_face(i);
        if !draft.gone {
            let ((a0, a1), (b0, b1)) = (job.range(i, 0), job.range(i, 1));
            let ends = if s.is_ring() { [VertId::NONE; 2] } else { s.v };
            out.push(strip_zone(job, s, draft, (a0.min(b0), a1.max(b1)), s.sides[0].face, ends));
        }
    }
    for (i, p) in job.patches.iter().enumerate() {
        let draft = job.patch_face(i);
        if draft.gone {
            continue;
        }
        let star = &job.stars[p.star];
        let ends = [star.vert, VertId::NONE];
        let (c, r, surface, convex) = match &p.skin {
            Skin::Ball { c, r, surface, convex } => (*c, *r, surface, *convex),
            Skin::Bend(s) => {
                let range = (s.geom.t0, s.geom.t1);
                out.push(strip_zone(job, s, draft, range, star.faces[0], ends));
                continue;
            }
        };
        // The rim is made of great circles, with the patch to the left.
        let sides = draft
            .loops
            .iter()
            .flat_map(|l| l.fins())
            .map(|x| {
                let Curve::Circle { f, .. } = &job.geom(x.edge).curve else { unreachable!() };
                if x.fwd == convex { f.z } else { -f.z }
            })
            .collect();
        let (rim, tips) = rim(job, draft);
        let mut bb = Aabb::from_points([job.body.vertex(star.vert).p]);
        rim.iter().for_each(|(_, g)| bb = bb.union(g.bbox));
        for a in [Vec3::X, Vec3::Y, Vec3::Z] {
            bb.add(c + a * r);
            bb.add(c - a * r);
        }
        let bb = bb.grow(TOL);
        out.push(Zone {
            kind: Kind::Ball { surface, c, r, convex, faces: star.faces.clone(), sides },
            edge: star.spokes[0].edge,
            face: star.faces[0],
            slab: Slab::new([Vec3::X, Vec3::Y, Vec3::Z], bb.corners().into_iter(), bb),
            rim,
            tips,
            ends,
            job,
            draft,
            chart: OnceCell::new(),
        });
    }
    out
}

fn strip_zone<'a>(
    job: &'a Job,
    s: &'a Strip,
    draft: &'a Draft,
    (t0, t1): (f64, f64),
    face: FaceId,
    ends: [VertId; 2],
) -> Zone<'a> {
    let (rim, tips) = rim(job, draft);
    // From the edge's own ends, so that the corners are covered as well.
    let (mut e0, mut e1) = (t0.min(s.geom.t0), t1.max(s.geom.t1));
    // Not `is_ring`: the strip of a bend has no vertices either, and its ends can
    // reach far beyond those of its edge.
    if ends[0].is_some() {
        for (_, g) in &rim {
            // An end of several straight pieces reaches farthest at a corner.
            let n = if matches!(g.curve, Curve::Line { .. }) { 1 } else { 4 };
            for k in 0..=n {
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / n as f64);
                let t = s.station(p, 0.5 * (t0 + t1));
                (e0, e1) = (e0.min(t), e1.max(t));
            }
        }
    }
    let bb = s.bbox(e0, e1).grow(TOL);
    let slab = match &s.geom.curve {
        Curve::Line { d, .. } => {
            let pts = [e0, e1];
            let pts = pts.iter().flat_map(|&t| {
                let e = s.geom.curve.eval(t);
                [s.contact(0, t), s.contact(1, t), e, s.step(t).unwrap_or(e)]
            });
            let x = (s.contact(0, e0) - s.contact(1, e0)).reject(*d).unit();
            Slab::new([*d, x, d.cross(x)], pts, bb)
        }
        _ => Slab::new([Vec3::X, Vec3::Y, Vec3::Z], bb.corners().into_iter(), bb),
    };
    let kind = Kind::Strip { s, t0, t1, tube: (e0, e1) };
    Zone { kind, edge: s.edge, face, slab, rim, tips, ends, job, draft, chart: OnceCell::new() }
}

/// Parameters where an edge meets a surface. For an edge that lies on the
/// surface, a few places along it.
fn touches(g: &EdgeGeom, s: &Surface) -> SmallVec<[f64; 9]> {
    match curve_surface(&g.curve, g.t0, g.t1, s, TOL) {
        Zeros::Everywhere => (0..9).map(|k| g.t0 + (g.t1 - g.t0) * k as f64 / 8.0).collect(),
        z => z.points().iter().map(|z| z.t).collect(),
    }
}

/// Whether an edge touches the new face or runs through the changed part. Points
/// at the `skip` places do not count.
fn edge_clashes(body: &Body, z: &Zone, g: &EdgeGeom, skip: &[Point]) -> bool {
    if !z.slab.overlaps(&g.bbox) {
        return false;
    }
    if let Kind::Strip { s, .. } = &z.kind {
        let far = width(s);
        let room = |p: Point| (s.surface.dist(p).abs() - far).max(z.slab.bb.dist2(p).sqrt() - TOL);
        if keeps_off(&g.curve, g.t0, g.t1, room) {
            return false;
        }
    }
    let far = |p: Point| skip.iter().all(|q| p.dist(*q) > SLACK);
    let bad = |p: Point| far(p) && z.covers(body, p);
    if touches(g, z.surface()).into_iter().map(|t| g.curve.eval(t)).any(|p| far(p) && z.has(p))
        || bad(g.start())
        || bad(g.mid())
    {
        return true;
    }
    // An edge can also come in through one end of the strip and leave through
    // the other one.
    let Kind::Strip { s, t0, t1, .. } = &z.kind else { return false };
    [t0 + 10.0 * TOL, t1 - 10.0 * TOL].into_iter().any(|t| {
        let (o, n) = s.geom.curve.d1(t);
        touches(g, &Surface::plane(o, n.unit())).into_iter().any(|t| bad(g.curve.eval(t)))
    })
}

/// Whether some edge of a face passes a test that fails for every edge away
/// from the zone. `found` has all faces close to it.
fn any_edge(
    body: &Body,
    f: FaceId,
    found: &[FaceId],
    mut test: impl FnMut(EdgeId, &Edge) -> bool,
) -> bool {
    let face = body.face(f);
    if face.loops.len() <= 16 && face.loops.iter().map(|l| l.len()).sum::<usize>() <= 64 {
        return face.fins().any(|x| test(x.edge, body.edge(x.edge)));
    }
    // A plate can have thousands of holes. The box of a face holds its edges,
    // so an edge close to the zone also belongs to another face that is close.
    found.iter().filter(|&&g| g != f).filter_map(|&g| body.get_face(g)).any(|g| {
        g.fins().any(|x| {
            let e = body.edge(x.edge);
            e.mate(x.fwd).face == f && test(x.edge, e)
        })
    })
}

/// Whether an edge of a face at a corner of the strip runs into the zone. An
/// edge may start at a vertex of the new face.
fn edges_clash(sheets: &Sheets, z: &Zone, f: FaceId, found: &[FaceId]) -> bool {
    let job = sheets.job;
    let is_rim = |e: EdgeId| z.rim.iter().any(|x| x.0 == e);
    any_edge(job.body, f, found, |id, e| {
        if is_rim(id) || job.loses(id) {
            return false;
        }
        if let Some(g) = job.trimmed(id) {
            return comes_back(job, z, f, &g);
        }
        if !z.slab.overlaps(&e.geom.bbox) {
            return false;
        }
        let mut skip: SmallVec<[Point; 2]> = SmallVec::new();
        for (end, v) in e.v.into_iter().enumerate() {
            if v.is_some() && z.tips.iter().any(|t| t.0 == v) {
                skip.push(if end == 0 { e.geom.start() } else { e.geom.end() });
            }
        }
        // A hole that was close to the old outline of the face has to be inside of
        // the new one. An outline can also be a hole itself, with everything around
        // it, so the place is compared with the one before.
        edge_clashes(job.body, z, &e.geom, &skip) || sheets.falls_out(f, id)
    })
}

/// Whether an edge that ends at an end of a contact curve meets that curve a
/// second time, as a round edge can. It may leave the new surface along a common
/// tangent, so the two curves are compared within the face.
fn comes_back(job: &Job, z: &Zone, f: FaceId, g: &EdgeGeom) -> bool {
    let Kind::Strip { s, .. } = &z.kind else { return false };
    let face = job.body.face(f);
    s.sides.iter().filter(|x| x.face == f).filter_map(|x| x.curve.as_ref()).any(|c| {
        let Some((_, c)) = z.rim.iter().find(|x| x.1.curve == *c) else { return false };
        c.bbox.grow(TOL).overlaps(&g.bbox)
            && touches(g, &cutter(face, &c.curve)).into_iter().any(|t| {
                let p = g.curve.eval(t);
                let far = |q: Point| p.dist(q) > SLACK;
                far(c.start()) && far(c.end()) && c.nearest(p).1 <= TOL
            })
    })
}

/// Whether the sides of two strips that share a corner meet once more on a face
/// between them, away from the ends of the first one. The corner only looks at
/// the place where they should meet.
fn sides_cross(job: &Job, a: &Zone, b: &Zone) -> bool {
    let Kind::Strip { s, .. } = &b.kind else { return false };
    s.sides.iter().filter(|x| job.body.get_face(x.face).is_some()).any(|x| {
        let side = b.rim.iter().find(|r| x.curve.as_ref() == Some(&r.1.curve));
        side.is_some_and(|(_, g)| comes_back(job, a, x.face, g))
    })
}

/// Whether the strip meets a face around its end in one more place, away from
/// the edges of the face.
fn meets_again(body: &Body, z: &Zone, f: FaceId) -> bool {
    let surface = &body.face(f).surface;
    let region = z.slab.bb.intersection(body.face_bbox(f)).grow(TOL);
    let lies_on = |g: &EdgeGeom| {
        [g.start(), g.mid(), g.end()].into_iter().all(|p| surface.dist(p).abs() <= TOL)
    };
    let (along, others): (Rim, Rim) = z.rim.iter().cloned().partition(|x| lies_on(&x.1));
    let pierced = |g: &EdgeGeom| {
        let inner = |p: Point| p.dist(g.start()) > SLACK && p.dist(g.end()) > SLACK;
        touches(g, surface).into_iter().any(|t| {
            let p = g.curve.eval(t);
            inner(p) && is_on(body, f, p)
        })
    };
    let is_rim = |p: Point| along.iter().any(|(_, g)| g.nearest(p).1 <= TOL);
    others.iter().any(|(_, g)| pierced(g))
        || crosses(z.surface(), surface, &region, |p| z.has(p) && is_on(body, f, p) && !is_rim(p))
}

/// Whether the outline of a strip crosses itself. An end that runs over several
/// faces can lead back over the strip.
fn is_tangled(job: &Job, z: &Zone, across: &[(EdgeId, FaceId)]) -> bool {
    let Kind::Strip { s, .. } = &z.kind else { return false };
    let n = z.rim.len();
    if n < 4 {
        return false;
    }
    // With four edges each end is a single curve. The corners see to where that
    // meets the sides, so only the two ends are left to compare.
    let is_next = |i: usize, j: usize| n == 4 && (i + j) % 2 == 1;
    // A surface that cuts the strip along each piece.
    let cuts = |(e, g): &(EdgeId, Arc<EdgeGeom>)| -> Option<Surface> {
        if let Some(x) = s.sides.iter().find(|x| x.curve.as_ref() == Some(&g.curve)) {
            // The side of a bend can lie on another strip.
            return job.body.get_face(x.face).map(|f| cutter(f, &g.curve));
        }
        let k = across.partition_point(|a| a.0 < *e);
        across.get(k).filter(|a| a.0 == *e).map(|a| job.body.face(a.1).surface.clone())
    };
    let cuts: SmallVec<[Option<Surface>; 8]> = z.rim.iter().map(cuts).collect();
    (0..n).any(|i| {
        let a = &z.rim[i].1;
        let ends = [a.start(), a.end()];
        (0..n).filter(|&j| j != i && !is_next(i, j)).any(|j| {
            let b = &z.rim[j].1;
            if !a.bbox.grow(TOL).overlaps(&b.bbox) {
                return false;
            }
            let on_b = |p: Point| b.nearest(p).1 <= TOL;
            let inner = |p: Point, g: &EdgeGeom| {
                p.dist(g.start()) > 10.0 * TOL && p.dist(g.end()) > 10.0 * TOL
            };
            ends.iter().any(|&p| inner(p, b) && on_b(p))
                || cuts[j].as_ref().is_some_and(|c| {
                    let hits = touches(a, c).into_iter().map(|t| a.curve.eval(t));
                    hits.into_iter().any(|p| inner(p, a) && inner(p, b) && on_b(p))
                })
        })
    })
}

/// An edge that runs on past its old end, and a face beside it where it passes
/// another edge. The corner only looks at the loop that the edge is in, on one
/// of its faces, and the zones at what is close to a strip.
fn overshoot(sheets: &Sheets, zones: &[Zone]) -> Option<(EdgeId, FaceId)> {
    let job = sheets.job;
    let mut trims: SmallVec<[_; 16]> = job.trims.iter().collect();
    trims.sort_unstable_by_key(|t| t.0);
    for (&e, t) in trims {
        let old = job.body.edge(EdgeId(e));
        let g = &old.geom;
        let far = TOL / g.curve.d1(g.t0).1.norm();
        let added = [
            t[0].filter(|x| x.0 < g.t0 - far).map(|x| (x.0, x.0, g.t0)),
            t[1].filter(|x| x.0 > g.t1 + far).map(|x| (x.0, g.t1, x.0)),
        ];
        for (end, t0, t1) in added.into_iter().flatten() {
            let piece = EdgeGeom::new(g.curve.clone(), t0, t1);
            let end = g.curve.eval(end);
            let around = piece.bbox.grow(TOL);
            // The other edge can run on as well.
            let passes = |f: FaceId, &(x, ref h): &(EdgeId, Arc<EdgeGeom>)| {
                if x.0 == e {
                    return false;
                }
                let face = job.body.face(f);
                let cut = match &h.curve {
                    c @ (Curve::Line { .. } | Curve::Circle { .. }) => cutter(face, c),
                    _ => match zones.iter().find(|z| z.rim.iter().any(|r| r.0 == x)) {
                        Some(z) => z.surface().clone(),
                        None => {
                            let mut uses = job.body.get_edge(x).into_iter().flat_map(|x| &x.uses);
                            let Some(u) = uses.find(|u| u.face != f) else { return false };
                            job.body.face(u.face).surface.clone()
                        }
                    },
                };
                touches(&piece, &cut).into_iter().any(|t| {
                    let p = g.curve.eval(t);
                    p.dist(end) > 10.0 * TOL && h.nearest(p).1 <= TOL
                })
            };
            let hit = old
                .uses
                .iter()
                .find(|u| sheets.near(u.face, &around).into_iter().any(|x| passes(u.face, x)));
            if let Some(u) = hit {
                return Some((EdgeId(e), u.face));
            }
        }
    }
    None
}

/// A round face at the end of a strip that no longer ends on all sides. A strip
/// can touch a tunnel on its far side. Then the part of the end curve that is
/// missing leads around the tunnel the wrong way.
fn endless_face(sheets: &Sheets, z: &Zone, across: &[(EdgeId, FaceId)]) -> Option<FaceId> {
    z.rim.iter().find_map(|(e, _)| {
        let k = across.partition_point(|a| a.0 < *e);
        let f = across.get(k).filter(|a| a.0 == *e)?.1;
        (!sheets.is_bounded(f)).then_some(f)
    })
}

/// Whether a point close to the surface of a face lies on the face.
pub fn is_on(body: &Body, f: FaceId, p: Point) -> bool {
    body.face_bbox(f).grow(TOL).contains(p) && is_within(body.chart(f), p)
}

fn face_clashes(body: &Body, z: &Zone, f: FaceId, found: &[FaceId]) -> bool {
    let face = body.face(f);
    let region = z.slab.bb.intersection(body.face_bbox(f)).grow(TOL);
    if is_clear(z, &face.surface, &region) {
        return false;
    }
    if any_edge(body, f, found, |_, e| edge_clashes(body, z, &e.geom, &[])) {
        return true;
    }
    let pierced = |g: &EdgeGeom| {
        touches(g, &face.surface).into_iter().any(|t| is_on(body, f, g.curve.eval(t)))
    };
    if z.rim.iter().any(|(_, g)| pierced(g)) {
        return true;
    }
    if face.loops.is_empty() && body.chart(f).interior_point().is_some_and(|p| z.covers(body, p)) {
        return true;
    }
    crosses(z.surface(), &face.surface, &region, |p| z.has(p) && is_on(body, f, p))
}

/// Whether some curve in which two surfaces meet is `on` both faces, given that
/// no edge of one touches the other.
pub fn crosses(a: &Surface, b: &Surface, region: &Aabb, on: impl Fn(Point) -> bool) -> bool {
    // Tubes of one radius can continue each other. They then touch along a
    // whole circle, where no curve can be traced. A tube that is a touch wider
    // crosses the other one close by instead.
    let tube = |s: &Surface| match s {
        Surface::Torus { minor: r, .. }
        | Surface::Cylinder { r, .. }
        | Surface::Sphere { r, .. } => Some(*r),
        _ => None,
    };
    let bent = [a, b].iter().any(|s| matches!(s, Surface::Torus { .. }));
    let mut wide = a.clone();
    if let (true, Some(x), Some(y)) = (bent, tube(a), tube(b))
        && (x - y).abs() <= 1e-5 * x
        && let Surface::Torus { minor: r, .. }
        | Surface::Cylinder { r, .. }
        | Surface::Sphere { r, .. } = &mut wide
    {
        *r += 1e-4 * x;
    }
    let pair = intersect_surfaces(&wide, b, region, TOL);
    // A curve that leaves one of the faces does so through an edge, which would
    // have been found. So only a curve that stays inside counts.
    if let SurfacePair::Meets { curves, .. } = &pair {
        return curves
            .iter()
            .any(|c| (0..=6).all(|k| on(c.curve.eval(c.t0 + (c.t1 - c.t0) * k as f64 / 6.0))));
    }
    // Pieces of one surface that overlap have an edge inside each other. Any
    // other answer leaves it open whether they cross.
    !matches!(pair, SurfacePair::Coincident(_))
}

/// A quick test that a surface stays away from the zone inside a region.
fn is_clear(z: &Zone, s: &Surface, region: &Aabb) -> bool {
    if let Surface::Plane(f) = s
        && z.slab.is_clear_of(f.o, f.z)
    {
        return true;
    }
    let Kind::Strip { s: strip, tube, .. } = &z.kind else {
        let (c, h) = (z.slab.bb.center(), 0.5 * z.slab.bb.diagonal());
        return s.dist(c).abs() > h;
    };
    // The zone is a tube around the edge.
    let far = width(strip);
    keeps_off(&strip.geom.curve, tube.0, tube.1, |p| {
        s.dist(p).abs().max(region.dist2(p).sqrt()) - far
    })
}

/// How far the points of a strip and the part it changes are from the edge at
/// most, and also from the surface of the strip.
fn width(s: &Strip) -> f64 {
    1.01 * s.reach() + TOL
}

/// Whether a curve stays away from something, as far as a few places on it can
/// tell. `room` is how far a point can move in any direction without getting
/// there, so each place clears a whole piece of the curve.
fn keeps_off(c: &Curve, t0: f64, t1: f64, room: impl Fn(Point) -> f64) -> bool {
    let mut parts: SmallVec<[(f64, f64); 16]> = smallvec![(t0, t1)];
    for _ in 0..64 {
        let Some((a, b)) = parts.pop() else { return true };
        let m = 0.5 * (a + b);
        let (p, d) = c.d1(m);
        let speed = match c {
            Curve::Line { .. } | Curve::Circle { .. } => d.norm(),
            _ => 1.5 * d.norm().max(c.d1(a).1.norm()).max(c.d1(b).1.norm()),
        };
        let room = room(p);
        if room <= 0.0 {
            return false;
        }
        if room <= 0.5 * (b - a) * speed {
            parts.extend([(a, m), (m, b)]);
        }
    }
    false
}

/// Whether two strips that share no corner touch, other than in an edge or a
/// vertex that they share, or one reaches into the part that the other changes.
fn zones_clash(body: &Body, a: &Zone, b: &Zone) -> bool {
    if a.rim.iter().any(|x| b.rim.iter().any(|y| x.0 == y.0)) {
        return false;
    }
    let shared: SmallVec<[Point; 2]> =
        a.tips.iter().filter(|x| b.tips.iter().any(|y| x.0 == y.0)).map(|x| x.1).collect();
    let far = |p: Point| shared.iter().all(|q| p.dist(*q) > SLACK);
    let region = a.slab.bb.intersection(b.slab.bb).grow(TOL);
    let clear = OnceCell::new();
    let is_clear = || {
        *clear
            .get_or_init(|| is_clear(a, b.surface(), &region) || is_clear(b, a.surface(), &region))
    };
    for (x, y) in [(a, b), (b, a)] {
        for (_, g) in x.rim.iter().filter(|x| y.slab.overlaps(&x.1.bbox)) {
            let inside = |p: Point| far(p) && y.covers(body, p);
            if inside(g.start()) || inside(g.mid()) {
                return true;
            }
            let shows = |p: Point| far(p) && y.has(p);
            if !is_clear() && touches(g, y.surface()).into_iter().any(|t| shows(g.curve.eval(t))) {
                return true;
            }
        }
    }
    if is_clear() {
        return false;
    }
    crosses(a.surface(), b.surface(), &region, |p| !far(p) || a.has(p) && b.has(p))
}
