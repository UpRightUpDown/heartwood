//! Makes sure that the changed faces of a body bound a solid.
//!
//! The solver places every edge and corner from the surfaces next to it, so
//! the result is closed whatever happens. It bounds a solid when, on top of
//! that, the loops of every face bound one region, faces meet along the edges
//! they share and nowhere else, and no separate shell changed sides. Only the
//! changed faces are looked at, against everything near them.

use super::area;
use super::solve::crossing;
use crate::TOL;
use crate::bvh::{Bvh, Ray};
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface};
use crate::math::poly::Zeros;
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, angle_diff, atan2, sin_cos};
use crate::topo::{
    Body, Chart, EdgeGeom, EdgeId, Face, FaceId, Fin, Loc, Loop, LoopChart, VertId, work_surface,
};
use smallvec::{SmallVec, smallvec};
use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f64::consts::TAU;
use std::ops::Range;
use std::sync::Arc;

/// Edges of a face that changed or are gone, by handle, with the box of where
/// each was and is.
pub(super) type Moved = SmallVec<[(EdgeId, Aabb); 4]>;

/// A face that an edit changed.
#[derive(Clone, Debug)]
pub(super) struct Touched {
    pub id: FaceId,
    /// Its loops were checked before.
    pub sound: bool,
    /// The surface itself is new. Otherwise only the boundary moved.
    pub whole: bool,
    /// Edges came or went, or faces were merged. Otherwise the old edges are all
    /// there and some have moved.
    pub remade: bool,
    /// Box of everything that is new or gone.
    pub region: Aabb,
    /// The loops that are new, by index in the face.
    pub loops: Range<u32>,
    pub moved: Moved,
}

impl Touched {
    /// Whether anything about the face can be different within a box.
    fn is_near(&self, b: &Aabb) -> bool {
        // Edges in one plane can have boxes without any thickness.
        let b = &b.grow(TOL);
        self.whole
            || self.region.overlaps(b)
                && (self.remade
                    || self.moved.len() > 8
                    || self.moved.iter().any(|m| m.1.overlaps(b)))
    }

    /// Box of everything between the old place of the face and the new one.
    fn swept(&self, old: &Body, b: &Body) -> Aabb {
        self.region.union(b.face_bbox(self.id)).union(old.face_bbox(self.id))
    }

    fn has_moved(&self, e: EdgeId) -> bool {
        self.whole || self.moved.binary_search_by_key(&e, |m| m.0).is_ok()
    }

    fn is_new(&self, l: usize) -> bool {
        self.loops.contains(&(l as u32))
    }
}

/// What is wrong with a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fault {
    /// The loops of this face do not bound one region.
    Layout(FaceId),
    /// Two faces run into each other.
    Clash(FaceId, FaceId),
    /// The shell with this face went from inside to outside, or back.
    Shell(FaceId),
    /// The body has shrunk to nothing.
    Nothing,
}

/// With more loops or edges than this a face gets trees over them.
const MANY: usize = 16;
/// So many questions about a face cost less than its trees.
const FEW: u32 = 4;

/// How far from the edges of a face a point has to be to count as inside.
const CLEAR: f64 = 6.0 * TOL;

struct Look<'a> {
    id: FaceId,
    face: &'a Face,
    bbox: Aabb,
    touched: Option<&'a Touched>,
    /// For a face that is asked about more than a few times.
    loops: OnceCell<Bvh>,
    fins: OnceCell<(Vec<Fin>, Bvh)>,
    asked: Cell<u32>,
}

impl<'a> Look<'a> {
    fn new(b: &'a Body, id: FaceId, touched: Option<&'a Touched>) -> Look<'a> {
        Look {
            id,
            face: b.face(id),
            bbox: b.face_bbox(id),
            touched,
            loops: OnceCell::new(),
            fins: OnceCell::new(),
            asked: Cell::new(0),
        }
    }

    /// A tree over the edges of a large face that is asked about often. The lid of
    /// a prism is compared with every side, and each time that has to cost as much
    /// as the side has edges, not as much as the lid has.
    fn tree(&self, b: &Body) -> Option<&(Vec<Fin>, Bvh)> {
        if size(self.face) <= MANY {
            return None;
        }
        self.asked.set(self.asked.get() + 1);
        (self.asked.get() > FEW).then(|| {
            self.fins.get_or_init(|| {
                let fins: Vec<Fin> = self.face.fins().collect();
                let bbox = |x: &Fin| b.edge(x.edge).geom.bbox;
                let tree = Bvh::new(fins.iter().zip(0..).map(|(x, i)| (bbox(x), i)).collect());
                (fins, tree)
            })
        })
    }

    /// A point of the face that is clear of its edges. The one that the chart has
    /// can lie on an edge that runs exactly along one of its coordinates, as all
    /// four edges of most rectangles do.
    fn inside(&self, b: &Body) -> Option<Point> {
        let s = &self.face.surface;
        let far = || b.chart(self.id).interior_point();
        if self.face.loops.is_empty() {
            return far();
        }
        let clear = |p: &Point| self.holds(b, *p);
        // Close enough to the middle of an edge there is nothing but the face.
        let beside = || {
            self.face.fins().take(MANY).find_map(|x| {
                let g = &b.edge(x.edge).geom;
                let (p, d) = g.curve.d1(g.mid_param());
                let left = self.face.normal(p).cross(if x.fwd { d } else { -d }).try_unit()?;
                let len = g.length_hint();
                [0.3, 0.1, 0.03, 0.01, 1e-3, 1e-4]
                    .map(|k| s.closest(p + left * (k * len)))
                    .into_iter()
                    .find(clear)
            })
        };
        // A flat face needs no chart for this.
        match s.is_plane() {
            true => beside().or_else(|| far().filter(clear)),
            false => far().filter(clear).or_else(beside),
        }
    }

    /// Whether a point of the surface is inside the face, clear of its edges.
    fn holds(&self, b: &Body, p: Point) -> bool {
        self.side(b, p) == Some(true)
    }

    /// Whether a point of the surface is inside the face or outside, and `None`
    /// when it is too close to an edge to tell.
    fn side(&self, b: &Body, p: Point) -> Option<bool> {
        if !self.bbox.grow(TOL).contains(p) {
            return Some(false);
        }
        // Many of the points asked about lie on the extension of an edge, where
        // a chart can count that edge wrongly. A point right beside it has the
        // same answer and lines up with nothing.
        let n = self.face.surface.normal(p);
        let p = p + n.cross(Vec3::new(0.3713, -0.5417, 0.7541)) * (2.0 * TOL);
        if self.face.surface.is_plane()
            && let Ok(side) = self.side_flat(b, n, p)
        {
            return side;
        }
        match b.chart(self.id).locate(p, CLEAR) {
            Loc::In => Some(true),
            Loc::Out => Some(false),
            Loc::On { .. } => None,
        }
    }

    /// The same for a flat face with edges that are easy to follow, an error for
    /// others.
    fn side_flat(&self, b: &Body, n: Vec3, p: Point) -> Result<Option<bool>, ()> {
        let mut sum = 0.0;
        let mut on = false;
        let mut hard = false;
        let spot = Aabb::from_points([p]).grow(CLEAR);
        self.loops_near(b, &spot, |l| {
            if on || hard {
                return;
            }
            let hit = |g: &EdgeGeom| g.bbox.overlaps(&spot) && g.nearest(p).1 <= CLEAR;
            on = l.iter().any(|x| hit(&b.edge(x.edge).geom));
            match around(b, l, n, p) {
                Some(w) => sum += w,
                None => hard = !on,
            }
        });
        if hard {
            return Err(());
        }
        let sum = if self.face.sense { sum } else { -sum };
        Ok((!on).then_some(sum > 3.0))
    }

    /// Loops whose box meets `region`, and perhaps some more.
    fn loops_near(&self, b: &Body, region: &Aabb, mut f: impl FnMut(&'a Loop)) {
        let loops = &self.face.loops;
        if loops.len() <= MANY {
            loops.iter().for_each(f);
            return;
        }
        self.asked.set(self.asked.get() + 1);
        if self.asked.get() > FEW {
            let tree = self.loops.get_or_init(|| {
                Bvh::new(loops.iter().zip(0..).map(|(l, i)| (loop_box(b, l), i)).collect())
            });
            tree.visit(|x| x.overlaps(region), |i| f(&loops[i as usize]));
            return;
        }
        for l in loops {
            if l.layout().is_none_or(|c| c.bbox.overlaps(region)) {
                f(l);
            }
        }
    }

    /// Edges whose box meets `region`.
    fn near(&self, b: &'a Body, region: &Aabb, mut f: impl FnMut(Fin, &'a EdgeGeom)) {
        if let Some((fins, tree)) = self.tree(b) {
            tree.visit(
                |x| x.overlaps(region),
                |i| f(fins[i as usize], &b.edge(fins[i as usize].edge).geom),
            );
            return;
        }
        self.loops_near(b, region, |l| {
            for fin in l.iter() {
                let g = &*b.edge(fin.edge).geom;
                if g.bbox.overlaps(region) {
                    f(*fin, g);
                }
            }
        });
    }
}

/// About how many edges and loops a face has. This only looks at its first loop.
fn size(f: &Face) -> usize {
    f.loops.len() + f.loops.first().map_or(0, |l| l.len())
}

fn loop_box(b: &Body, l: &Loop) -> Aabb {
    match l.layout() {
        Some(c) => c.bbox,
        None => l.iter().fold(Aabb::EMPTY, |bb, x| bb.union(b.edge(x.edge).geom.bbox)),
    }
}

/// A point of a face that is clear of its edges.
pub(super) fn point_inside(b: &Body, f: FaceId) -> Option<Point> {
    Look::new(b, f, None).inside(b)
}

/// Whether each edge of the new loops of a face starts at the corner where the one before
/// it ends.
fn loops_close(b: &Body, t: &Touched) -> bool {
    let loops = &b.face(t.id).loops;
    t.loops.clone().all(|i| {
        let l = &loops[i as usize];
        let end = |x: &Fin, at: bool| b.edge(x.edge).v[(x.fwd == at) as usize];
        (0..l.len()).all(|i| {
            let (v, w) = (end(&l[i], true), end(&l[(i + 1) % l.len()], false));
            v == w && (v.is_some() || l.len() == 1)
        })
    })
}

/// Whether the edges of the new loops of a face lie on its surface. This looks for edges
/// that went somewhere else, so it takes no more than three places of each, and leaves out
/// free-form surfaces, where a distance takes long.
fn edges_lie(b: &Body, t: &Touched) -> bool {
    /// Curves of cones and planes can be off by 2e-5, and that is not a wrong place.
    const FAR: f64 = 1e-3;
    let face = b.face(t.id);
    face.surface.free().is_some()
        || t.loops.clone().all(|i| {
            face.loops[i as usize].iter().all(|x| {
                let g = &b.edge(x.edge).geom;
                [g.start(), g.mid(), g.end()].iter().all(|&p| face.surface.dist(p).abs() < FAR)
            })
        })
}

/// Checks the touched faces of `b`. `old` is the body before the edit, and `lost`
/// has the boxes of its faces that are gone. Pairs for which `known` is true are
/// fine for another reason.
///
/// Only the end of the edit is looked at. When all faces move to their inner
/// side, that says enough about the way as well: a point that a face passes goes
/// from inside to outside, so how often the surface winds around it can only
/// fall. A surface that crossed itself on the way would leave points it winds
/// around less than no times, and it could not bound a solid at the end. The
/// same holds when all faces move outwards. An edit that moves some faces out
/// and some in can pass through states that are no solids. There the result is
/// right for the faces where they are now, whatever they went through.
pub(super) fn verify(
    old: Option<&Body>,
    b: &Body,
    touched: &[Touched],
    lost: &[Aabb],
    known: impl Fn(FaceId, FaceId) -> bool,
) -> Result<(), Fault> {
    let mut order: Vec<&Touched> = touched.iter().collect();
    order.sort_unstable_by_key(|t| t.id);
    let find = |f: FaceId| order.binary_search_by_key(&f, |t| t.id).ok().map(|i| order[i]);
    for t in &order {
        if !loops_close(b, t) || !edges_lie(b, t) || !t.sound && !loops_fit(b, t) {
            return Err(Fault::Layout(t.id));
        }
    }
    let mut pairs: Vec<(FaceId, FaceId)> = Vec::with_capacity(order.len() * 4);
    for t in &order {
        let mut near = |region: Aabb| {
            b.index.overlapping(b, &region.grow(TOL), |g| {
                if g != t.id {
                    pairs.push((t.id.min(g), t.id.max(g)));
                }
            })
        };
        if t.whole {
            near(b.face_bbox(t.id));
        } else if t.remade || t.moved.len() > 8 {
            near(t.region);
        } else {
            t.moved.iter().for_each(|m| near(m.1));
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    let mut last: Option<Look> = None;
    let mut big: HashMap<FaceId, Look> = HashMap::new();
    for (f, g) in pairs {
        if known(f, g) {
            continue;
        }
        // Large faces are worth keeping, with their trees.
        for f in [f, g] {
            if size(b.face(f)) > MANY {
                big.entry(f).or_insert_with(|| Look::new(b, f, find(f)));
            }
        }
        if !big.contains_key(&f) && last.as_ref().is_none_or(|l| l.id != f) {
            last = Some(Look::new(b, f, find(f)));
        }
        let l = big.get(&f).unwrap_or_else(|| last.as_ref().unwrap());
        let hit = match big.get(&g) {
            Some(k) => clash(b, l, k),
            None => clash(b, l, &Look::new(b, g, find(g))),
        };
        if hit {
            return Err(Fault::Clash(f, g));
        }
    }
    if let Some(old) = old {
        shells_stay(old, b, &order, lost)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The loops of one face

/// Whether a face on a ring stays clear of the axis. When the pipe is thicker
/// than the hole in the middle is wide, the ring runs through itself there. The
/// part of it that faces away from the axis is still fine, as a round has it.
fn ring_fits(b: &Body, id: FaceId) -> bool {
    let face = b.face(id);
    let Surface::Torus { f, major, minor } = &face.surface else { return true };
    if minor + TOL < *major {
        return true;
    }
    let r = 1e-3 * major;
    let core = Surface::Cylinder { f: *f, r };
    let near = |g: &EdgeGeom| {
        core.dist(g.start()) <= 0.0
            || !matches!(curve_surface(&g.curve, g.t0, g.t1, &core, TOL), Zeros::At(z) if z.is_empty())
    };
    if face.loops.is_empty() || face.fins().any(|x| near(&b.edge(x.edge).geom)) {
        return false;
    }
    // No edge comes near the axis, so one point beside it speaks for all.
    let z = (minor * minor - (major - r) * (major - r)).max(0.0).sqrt();
    [z, -z].iter().all(|&z| b.chart(id).locate(f.o + f.x * r + f.z * z, CLEAR) == Loc::Out)
}

fn loops_fit(b: &Body, t: &Touched) -> bool {
    let f = b.face(t.id);
    if f.loops.is_empty() {
        return super::web::Web::closes(&f.surface) && ring_fits(b, t.id);
    }
    if !ring_fits(b, t.id) {
        return false;
    }
    if crosses_itself(b, f, t) {
        return false;
    }
    if f.surface.is_plane() {
        return flat_fit(b, f, t);
    }
    if let [k, l] = &f.loops[..]
        && let ([x], [y]) = (&k[..], &l[..])
        && let [g, h] = [x, y].map(|x| (&*b.edge(x.edge).geom, x.fwd))
        && let Some(gap) = band(&f.surface, f.sense, g, h)
    {
        return gap > 0.0;
    }
    let chart = b.chart(t.id);
    in_one_region(
        chart,
        f.sense,
        |i| t.is_new(i),
        |i, out| {
            out.extend(f.loops[i].iter().map(|x| (&*b.edge(x.edge).geom, x.fwd)));
        },
    )
}

/// Whether a point of a surface is surely not on the part of it that loops bound.
pub(super) fn is_outside(s: &Surface, sense: bool, loops: &[area::Loop], p: Point) -> bool {
    !lay_out(s, sense, loops).may_contain(p)
}

fn lay_out(s: &Surface, sense: bool, loops: &[area::Loop]) -> Chart {
    let s = work_surface(s, loops.iter().flatten().map(|x| &*x.0));
    let charts = loops.iter().map(|l| Arc::new(LoopChart::new(&s, sense, l.iter().cloned())));
    let charts = charts.collect();
    Chart::from_loops(s, sense, charts)
}

/// Whether loops bound one region of a surface that does not reach out to
/// infinity. They must not cross each other.
pub(super) fn one_region(s: &Surface, sense: bool, loops: &[area::Loop]) -> bool {
    let chart = lay_out(s, sense, loops);
    in_one_region(
        &chart,
        sense,
        |_| true,
        |i, out| {
            out.extend(loops[i].iter().map(|x| (&*x.0, x.1)));
        },
    )
}

type Fins<'a> = SmallVec<[(&'a EdgeGeom, bool); 8]>;

fn in_one_region<'a>(
    chart: &Chart,
    sense: bool,
    new: impl Fn(usize) -> bool,
    fins: impl Fn(usize, &mut Fins<'a>),
) -> bool {
    let s = chart.surface();
    let n = chart.loops.len();
    let loops: SmallVec<[Fins; 2]> = (0..n)
        .map(|i| {
            let mut l = Fins::new();
            fins(i, &mut l);
            l
        })
        .collect();
    if matches!(s, Surface::Torus { .. }) && !bound_on_ring(s, &loops) {
        return false;
    }
    let long = matches!(s, Surface::Cylinder { .. } | Surface::Cone { .. });
    let laid: SmallVec<[(i32, f64); 8]> = if long {
        loops.iter().map(|l| unroll(s, l, 16)).collect()
    } else {
        smallvec![(0, 0.0); n]
    };
    let turns: SmallVec<[i32; 8]> = laid.iter().map(|x| x.0).collect();
    if long {
        // One loop goes around the face, or it lies between rings. All other
        // loops are holes.
        let outer = laid.iter().filter(|x| x.0 == 0 && (x.1 > 0.0) == sense).count();
        if outer + turns.iter().any(|&t| t != 0) as usize != 1 {
            return false;
        }
    }
    // Without a loop at each end a cylinder would never stop, and neither would
    // a cone without one at its wide end.
    let open: i32 = turns.iter().sum::<i32>() * if sense { 1 } else { -1 };
    if open != 0 && (open > 0 || matches!(s, Surface::Cylinder { .. })) {
        return false;
    }
    if !chart.regions().is_some_and(|r| r.iter().all(|&g| g == r[0])) {
        return false;
    }
    if n < 2 || matches!(s, Surface::Torus { .. }) {
        return true;
    }
    // Every loop has to lie on that side of every other loop where the face is.
    let some = |i: usize| loops[i][0].0.mid();
    (0..n).all(|i| {
        let one = &chart.loops[i];
        let own = Chart::from_loops(s.clone(), sense, [one.clone()].into_iter().collect());
        let mut other = None;
        (0..n).filter(|&j| i != j && (new(i) || new(j))).all(|j| {
            let p = some(j);
            if own.contains(p) || matches!(s, Surface::Sphere { .. }) {
                return own.contains(p);
            }
            // A chart does not count the far end of an open surface as part of
            // a face. Ask for the other side of the loop as well, and when the
            // point is on neither, it is out there.
            let (rest, far) = other.get_or_insert_with(|| {
                let (g, low) = own.groups();
                let rest =
                    Chart::from_loops(s.clone(), !sense, [one.clone()].into_iter().collect());
                (rest, (g[0] == low) != (turns[i] != 0))
            });
            !rest.contains(p) && *far
        })
    })
}

/// Whether loops can bound a part of a ring. One that goes once around the ring, or once
/// around its tube, has the same face on both sides. The loops around a region undo each
/// other's turns, about the axis and about the tube.
fn bound_on_ring(s: &Surface, loops: &[Fins]) -> bool {
    let mut sum = [0; 2];
    for l in loops {
        let Some(t) = turns_on_ring(s, l) else { return false };
        sum = [sum[0] + t[0], sum[1] + t[1]];
    }
    sum == [0; 2]
}

/// Whether a face on a ring still has all of its loops that go around the ring or around
/// its tube. No such loop can shrink to a point, so where one is gone it met another one
/// on the way, and the edit does not know what came of the two. Circles around the axis
/// are fine: the band between two of them can get narrower until it is gone.
pub(super) fn keeps_turns(old: &Body, b: &Body, id: FaceId) -> bool {
    let count = |b: &Body| -> Option<usize> {
        let Some(face) = b.get_face(id) else { return Some(0) };
        let Surface::Torus { f, .. } = &face.surface else { return Some(0) };
        let level = |g: &EdgeGeom| match &g.curve {
            Curve::Circle { f: c, .. } => {
                c.z.cross(f.z).norm() < 1e-9 && (c.o - f.o).reject(f.z).norm() < TOL
            }
            _ => false,
        };
        let mut n = 0;
        for l in face.loops.iter() {
            let fins: Fins = l.iter().map(|x| (&*b.edge(x.edge).geom, x.fwd)).collect();
            if !fins.iter().all(|x| level(x.0)) && turns_on_ring(&face.surface, &fins)? != [0; 2] {
                n += 1;
            }
        }
        Some(n)
    };
    matches!((count(old), count(b)), (Some(x), Some(y)) if y >= x)
}

/// How often a loop goes around the axis of a torus and around its tube. `None` when the
/// steps between points on the loop stay too large to tell which way they go.
fn turns_on_ring(s: &Surface, l: &Fins) -> Option<[i32; 2]> {
    const STEP: f64 = 1.0;
    'finer: for n in [16, 64, 256, 1024, 4096] {
        let mut sum = [0.0; 2];
        let mut ends: Option<(Vec2, Vec2)> = None;
        for (g, fwd) in l {
            for k in 0..=n {
                let k = if *fwd { k } else { n - k };
                let q = s.invert(g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / n as f64));
                let (first, last) = ends.unwrap_or((q, q));
                let step = [angle_diff(q.x, last.x), angle_diff(q.y, last.y)];
                if step.iter().any(|x| x.abs() > STEP) {
                    continue 'finer;
                }
                sum = [sum[0] + step[0], sum[1] + step[1]];
                ends = Some((first, q));
            }
        }
        let (first, last) = ends?;
        let back = [angle_diff(first.x, last.x), angle_diff(first.y, last.y)];
        return Some([0, 1].map(|i| ((sum[i] + back[i]) / TAU).round() as i32));
    }
    None
}

/// How often a loop goes round the axis of a cylinder or a cone, and the area
/// it runs around on the unrolled surface, positive when counter-clockwise.
fn unroll(s: &Surface, l: &Fins, n: usize) -> (i32, f64) {
    let tip = s.apex();
    // Angle and height, without an angle at the tip of a cone.
    let at = |g: &EdgeGeom, fwd: bool, k: usize| {
        let k = if fwd { k } else { n - k };
        let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / n as f64);
        let q = s.invert(p);
        ((!tip.is_some_and(|t| t.dist2(p) < 1e-14)).then_some(q.x), q.y)
    };
    let (mut area, mut turn) = (0.0, 0.0);
    let (mut u, mut last) = (0.0, None);
    let mut through_tip = false;
    let mut size = (Aabb::EMPTY, 0.0);
    for (g, fwd) in l {
        let mut v = at(g, *fwd, 0).1;
        for k in 0..=n {
            let (a, h) = at(g, *fwd, k);
            let from = u;
            match (a, last) {
                (Some(a), Some(l)) => {
                    let d = angle_diff(a, l);
                    turn += d;
                    u += d;
                    area += 0.5 * (from + u) * (h - v);
                }
                (Some(a), None) => {
                    // The first point, or the first one after the tip. A ruling
                    // leads there, so the angle was the same before.
                    u = if through_tip { u + angle_diff(a, u) } else { a };
                    area += u * (h - v);
                }
                (None, _) => {
                    through_tip = true;
                    area += u * (h - v);
                }
            }
            last = a;
            v = h;
            size.0.add(Vec3::new(u, h, 0.0));
        }
    }
    size.1 = size.0.size().x * size.0.size().y;
    if area.abs() < 0.02 * size.1 && n < 256 {
        // Too thin to be sure with so few points.
        return unroll(s, l, 512);
    }
    (if through_tip { 0 } else { (turn / TAU).round() as i32 }, area)
}

/// The width of a band between two rings that go straight around its surface,
/// or between two circles on a plane. It is negative when the band is inside
/// out, and `None` when the rings are not of this kind.
pub(super) fn band(
    s: &Surface,
    sense: bool,
    g: (&EdgeGeom, bool),
    h: (&EdgeGeom, bool),
) -> Option<f64> {
    let (Curve::Circle { f: a, r }, Curve::Circle { f: b, r: q }) = (&g.0.curve, &h.0.curve) else {
        return None;
    };
    let fr = s.frame();
    // Whether the face is above the ring, or inside it on a plane.
    let up = |c: &Frame, fwd: bool| ((c.z.dot(fr.z) > 0.0) == fwd) == sense;
    let (x, y) = (up(a, g.1), up(b, h.1));
    match s {
        Surface::Cylinder { .. } | Surface::Cone { .. } => {
            let level = |c: &Frame, r: f64| {
                let d = c.o - fr.o;
                let ok = c.z.cross(fr.z).norm2() < 1e-20
                    && d.reject(fr.z).norm2() < 1e-14
                    && match s {
                        // The other half of the cone is not part of it.
                        Surface::Cone { r: w, sin, cos, .. } => {
                            (w * cos + d.dot(fr.z) * sin - r * cos).abs() < 1e-6
                        }
                        _ => true,
                    };
                ok.then(|| d.dot(fr.z))
            };
            let (u, v) = (level(a, *r)?, level(b, *q)?);
            let gap = if x { v - u } else { u - v };
            Some(if x == y { -gap.abs() } else { gap })
        }
        Surface::Plane(_) => {
            let gap = if x { r - q } else { q - r } - a.o.dist(b.o);
            Some(if x == y { -gap.abs() } else { gap })
        }
        _ => None,
    }
}

/// Whether the edges of a face that moved meet other edges of it away from
/// common corners.
///
/// This goes when the check of whole bodies in `topo` has the same test. It is
/// being added there on another branch, and can be used here once both are merged.
fn crosses_itself(b: &Body, f: &Face, t: &Touched) -> bool {
    let mut list: SmallVec<[(&EdgeGeom, EdgeId, bool); 8]> = SmallVec::new();
    for (i, l) in f.loops.iter().enumerate() {
        let new = t.is_new(i);
        if !new && l.layout().is_some_and(|c| !t.is_near(&c.bbox)) {
            continue;
        }
        for x in l.iter() {
            let g = &*b.edge(x.edge).geom;
            let moved = new && t.remade || t.has_moved(x.edge);
            if moved || t.is_near(&g.bbox) {
                list.push((g, x.edge, moved));
            }
        }
    }
    if list.len() < 2 {
        return false;
    }
    let key = |g: &EdgeGeom| g.bbox.min.x;
    list.sort_unstable_by(|a, b| key(a.0).total_cmp(&key(b.0)).then(a.1.cmp(&b.1)));
    for i in 0..list.len() {
        let (g, e, moved) = list[i];
        let bb = g.bbox.grow(TOL);
        for &(h, k, other) in list[i + 1..].iter().take_while(|x| key(x.0) <= bb.max.x) {
            if (moved || other) && e != k && bb.overlaps(&h.bbox) && edges_cross(b, f, e, k) {
                return true;
            }
        }
    }
    false
}

/// Whether two edges of a face meet away from their common ends.
fn edges_cross(b: &Body, f: &Face, e: EdgeId, k: EdgeId) -> bool {
    let (x, y) = (b.edge(e), b.edge(k));
    let (g, h) = (&*x.geom, &*y.geom);
    let corner = |p: Point| {
        x.v.iter().any(|v| v.is_some() && y.v.contains(v) && b.vertex(*v).p.dist(p) < 20.0 * TOL)
    };
    if let (Curve::Line { o, d }, Curve::Line { o: q, d: w }) = (&g.curve, &h.curve) {
        let n = d.cross(*w);
        let n2 = n.norm2();
        if n2 < 1e-16 {
            // Parallel. They overlap when an end of one lies inside the other.
            let on = |p: Point, g: &EdgeGeom| g.nearest(p).1 < TOL && !corner(p);
            return on(h.start(), g) || on(h.end(), g) || on(g.start(), h) || on(g.end(), h);
        }
        let r = *q - *o;
        let (s, t) = (r.cross(*w).dot(n) / n2, r.cross(*d).dot(n) / n2);
        let p = *o + *d * s;
        return s > g.t0 - TOL
            && s < g.t1 + TOL
            && t > h.t0 - TOL
            && t < h.t1 + TOL
            && p.dist(*q + *w * t) < 10.0 * TOL
            && !corner(p);
    }
    // Where one edge meets the surface on the far side of the other.
    let own = |u: &crate::topo::EdgeUse| std::ptr::eq(b.face(u.face), f);
    for (x, g, h) in [(x, g, h), (y, h, g)] {
        let Some(u) = x.uses.iter().find(|u| !own(u)) else { continue };
        let s = &b.face(u.face).surface;
        let m = g.mid();
        if s.normal(m).cross(f.surface.normal(m)).norm() < 1e-3 {
            continue;
        }
        return match curve_surface(&h.curve, h.t0, h.t1, s, TOL) {
            Zeros::Everywhere => {
                let on = |p: Point, g: &EdgeGeom| g.nearest(p).1 < TOL && !corner(p);
                on(h.start(), g) || on(h.mid(), g) || on(h.end(), g) || on(g.mid(), h)
            }
            Zeros::At(z) => z.iter().any(|z| {
                let p = h.curve.eval(z.t);
                g.nearest(p).1 < 10.0 * TOL && !corner(p)
            }),
        };
    }
    false
}

/// The area that a flat loop runs around, positive when it goes round `n`
/// counter-clockwise.
fn area(b: &Body, l: &Loop, n: Vec3) -> f64 {
    let o = b.edge(l[0].edge).geom.start();
    let mut sum = 0.0;
    for x in l.iter() {
        let g = &*b.edge(x.edge).geom;
        let half = |p: Point, q: Point| 0.5 * n.dot((p - o).cross(q - o));
        let a = match &g.curve {
            Curve::Line { .. } => half(g.start(), g.end()),
            Curve::Circle { f, r } => {
                let w = g.t1 - g.t0;
                let bulge = 0.5 * r * r * (w - sin_cos(w).0);
                half(g.start(), g.end()) + if f.z.dot(n) > 0.0 { bulge } else { -bulge }
            }
            c => {
                const N: usize = 32;
                let at = |k: usize| c.eval(g.t0 + (g.t1 - g.t0) * k as f64 / N as f64);
                (0..N).map(|k| half(at(k), at(k + 1))).sum()
            }
        };
        sum += if x.fwd { a } else { -a };
    }
    sum
}

/// The angle by which a flat loop runs around a point that is not on it, seen
/// from the side of `n`. `None` when it has sides other than lines and circles.
fn around(b: &Body, l: &Loop, n: Vec3, p: Point) -> Option<f64> {
    let mut sum = 0.0;
    for x in l.iter() {
        let g = &*b.edge(x.edge).geom;
        let (u, v) = (g.start() - p, g.end() - p);
        // Adding zero makes a negative zero positive.
        let cross = n.dot(u.cross(v)) + 0.0;
        let mut w = atan2(cross, u.dot(v));
        match &g.curve {
            Curve::Line { .. } => {}
            Curve::Circle { f, r } => {
                // An arc goes round a point the other way than its chord when
                // the point lies between the two.
                let ccw = f.z.dot(n) > 0.0;
                let between = if ccw { cross < 0.0 } else { cross >= 0.0 };
                let ring = g.t1 - g.t0 > TAU - 1e-9;
                if (between || ring) && f.o.dist2(p) < r * r {
                    // The ends of a ring are one point, and its chord is nothing.
                    w = if ring { 0.0 } else { w } + if ccw { TAU } else { -TAU };
                }
            }
            _ => return None,
        }
        sum += if x.fwd { w } else { -w };
    }
    Some(sum)
}

/// Whether a point is on the inner side of a flat loop, or on the loop. `outline` says
/// whether the loop goes around the face or around a hole in it.
fn within(b: &Body, f: &Face, l: &Loop, outline: bool, n: Vec3, p: Point) -> bool {
    match around(b, l, n, p) {
        Some(w) => w.abs() > 3.0,
        None => {
            let fins = l.iter().map(|x| (b.edge(x.edge).geom.clone(), x.fwd));
            let c = Arc::new(LoopChart::new(&f.surface, f.sense, fins));
            let sense = f.sense == outline;
            Chart::from_loops(f.surface.clone(), sense, [c].into_iter().collect()).contains(p)
        }
    }
}

/// Some places on a loop. A loop beyond another one can touch it, but not in all of them.
fn some_places(b: &Body, l: &Loop) -> [Point; 3] {
    let g = &b.edge(l[0].edge).geom;
    [0.21, 0.5, 0.83].map(|k| g.curve.eval(g.t0 + (g.t1 - g.t0) * k))
}

/// Whether the parts of an outline fit together that share no more than a corner. A hole
/// that touches the outline in a corner of both is part of the same loop. It has to lie
/// within a part that runs the other way.
fn lobes_fit(b: &Body, f: &Face, l: &Loop, n: Vec3) -> bool {
    let from = |x: &Fin| b.edge(x.edge).v[!x.fwd as usize];
    let mut seen: HashMap<VertId, usize> = HashMap::with_capacity(l.len());
    if l.len() < 3 || l.iter().all(|x| seen.insert(from(x), 0).is_none()) {
        return true;
    }
    seen.clear();
    let mut lobes: Vec<Loop> = Vec::new();
    let mut way: Vec<Fin> = Vec::new();
    for x in l.iter().chain([&l[0]]) {
        if let Some(&k) = seen.get(&from(x)) {
            let lobe = way.split_off(k);
            lobe.iter().for_each(|x| {
                seen.remove(&from(x));
            });
            lobes.push(lobe.into());
        }
        seen.insert(from(x), way.len());
        way.push(*x);
    }
    let (outer, holes): (Vec<&Loop>, Vec<&Loop>) = lobes.iter().partition(|l| area(b, l, n) > 0.0);
    holes.iter().all(|h| {
        let places = some_places(b, h);
        outer.iter().any(|l| places.iter().all(|&p| within(b, f, l, true, n, p)))
    })
}

/// Whether the loops of a flat face, which do not cross, bound one region: one
/// of them goes around it and the others are holes in it, side by side.
///
/// The old face was fine, so a loop that nothing came near is still on the same
/// side of all others.
fn flat_fit(b: &Body, f: &Face, t: &Touched) -> bool {
    let n = f.surface.frame().z * if f.sense { 1.0 } else { -1.0 };
    let loops = &f.loops;
    if loops.len() == 1 {
        return area(b, &loops[0], n) > 0.0 && lobes_fit(b, f, &loops[0], n);
    }
    let boxes: SmallVec<[Aabb; 4]> = loops.iter().map(|l| loop_box(b, l)).collect();
    // The outer loop has the largest box.
    let size = |i: usize| boxes[i].size().norm2();
    let out = (0..loops.len()).max_by(|&i, &j| size(i).total_cmp(&size(j))).unwrap();
    let near: SmallVec<[usize; 8]> =
        (0..loops.len()).filter(|&i| i != out && (t.is_new(i) || t.is_near(&boxes[i]))).collect();
    // When the loop around the face is gone, the largest one left is a hole that nothing
    // came near.
    if (t.is_new(out) || t.remade)
        && (area(b, &loops[out], n) <= 0.0 || !lobes_fit(b, f, &loops[out], n))
        || near.iter().any(|&i| t.is_new(i) && area(b, &loops[i], n) >= 0.0)
    {
        return false;
    }
    let inside = |i: usize, p: Point| {
        boxes[i].grow(TOL).contains(p) && within(b, f, &loops[i], i == out, n, p)
    };
    let some = |i: usize| b.edge(loops[i][0].edge).geom.mid();
    let whole = |i: usize| some_places(b, &loops[i]).into_iter().all(|p| inside(out, p));
    if near.iter().any(|&i| (t.is_new(i) || t.is_new(out)) && !whole(i)) {
        return false;
    }
    let apart = |i: usize, j: usize| i == j || !(t.is_new(i) || t.is_new(j)) || !inside(j, some(i));
    if near.len() <= MANY {
        return near.iter().all(|&i| near.iter().all(|&j| apart(i, j)));
    }
    let tree = Bvh::new(near.iter().map(|&i| (boxes[i].grow(TOL), i as u32)).collect());
    near.iter().all(|&i| {
        let ok = Cell::new(true);
        let p = some(i);
        tree.visit(|x| ok.get() && x.contains(p), |j| ok.set(ok.get() && apart(i, j as usize)));
        ok.get()
    })
}

// ---------------------------------------------------------------------------
// Two faces

/// Whether two faces meet anywhere but along the edges they share.
fn clash(b: &Body, f: &Look, g: &Look) -> bool {
    let mut region = f.bbox.grow(TOL).intersection(g.bbox.grow(TOL));
    let whole = |l: &Look| l.touched.is_some_and(|t| t.whole);
    if !whole(f) && !whole(g) {
        let part = |l: &Look| l.touched.map_or(Aabb::EMPTY, |t| t.region);
        region = region.intersection(part(f).union(part(g)).grow(TOL));
    }
    if region.is_empty() {
        return false;
    }
    let (small, big) = if size(f.face) <= size(g.face) { (f, g) } else { (g, f) };
    if one_side(b, small, &big.face.surface) || one_side(b, big, &small.face.surface) {
        return false;
    }
    let shared: SmallVec<[EdgeId; 4]> = small
        .face
        .fins()
        .filter(|x| b.edge(x.edge).uses.iter().any(|u| u.face == big.id))
        .map(|x| x.edge)
        .collect();
    let (sf, sg) = (&f.face.surface, &g.face.surface);
    let round = |s: &Surface| {
        matches!(s, Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. })
    };
    if let [e] = shared[..]
        && b.edge(e).is_ring()
        && matches!(b.edge(e).geom.curve, Curve::Circle { .. })
        && (sf.is_plane() && round(sg) || sg.is_plane() && round(sf))
    {
        // A plane meets a round surface in one circle at most, and this is it.
        return false;
    }
    let smooth = shared.iter().any(|&e| {
        let m = b.edge(e).geom.mid();
        sf.normal(m).cross(sg.normal(m)).norm() < 1e-4
    });
    if smooth && sf.coincides(sg, &region, TOL).is_none() {
        // The surfaces touch along the edge. Look for edges that go through.
        return pierces(b, f, g, &shared, &region) || pierces(b, g, f, &shared, &region);
    }
    let curves = match crossing(sf, sg, &region.grow(0.01 * region.diagonal())) {
        Some(SurfacePair::Coincident(_)) => return overlap(b, f, g) || overlap(b, g, f),
        Some(SurfacePair::Meets { curves, .. }) => curves,
        // What cannot be checked must not pass.
        _ => return true,
    };
    for c in &curves {
        let (curve, w) = (&c.curve, c.closed.then_some(c.t1 - c.t0));
        let at = |p: Point| {
            let t = curve.project(p, c.t0);
            (curve.eval(t).dist(p) < 20.0 * TOL).then_some(t)
        };
        // Parts of the curve that are shared edges, and places where it can
        // enter or leave a face.
        let mut covered: SmallVec<[(f64, f64); 4]> = SmallVec::new();
        let mut stops: SmallVec<[f64; 16]> = SmallVec::new();
        for &e in &shared {
            let edge = b.edge(e);
            let g = &edge.geom;
            if at(g.mid()).is_none() {
                continue;
            }
            if edge.is_ring() || edge.v[0] == edge.v[1] {
                covered.push((c.t0, c.t1));
                continue;
            }
            let (Some(p), Some(q), Some(m)) = (at(g.start()), at(g.end()), at(g.mid())) else {
                continue;
            };
            stops.extend([p, q]);
            let (lo, hi) = (p.min(q), p.max(q));
            if w.is_none() || (m > lo && m < hi) {
                covered.push((lo, hi));
            } else {
                covered.extend([(c.t0, lo), (hi, c.t1)]);
            }
        }
        if covered.iter().any(|x| x.0 <= c.t0 && x.1 >= c.t1) {
            continue;
        }
        for (a, s) in [(f, sg), (g, sf)] {
            a.near(b, &region, |fin, g| {
                if !shared.contains(&fin.edge) {
                    meets(g, s, |p| stops.extend(at(p)));
                }
            });
        }
        stops.extend([c.t0, c.t1]);
        stops.sort_unstable_by(f64::total_cmp);
        for x in stops.windows(2) {
            let m = 0.5 * (x[0] + x[1]);
            if covered.iter().any(|c| m > c.0 && m < c.1) {
                continue;
            }
            let p = curve.eval(m);
            if p.dist(curve.eval(x[0])) < 5.0 * TOL && x[1] - x[0] < 0.5 * (c.t1 - c.t0) {
                continue;
            }
            if f.holds(b, p) && g.holds(b, p) {
                return true;
            }
        }
    }
    false
}

/// Calls `f` where an edge meets a surface.
fn meets(g: &EdgeGeom, s: &Surface, mut f: impl FnMut(Point)) {
    if let (Curve::Line { o, d }, Surface::Plane(fr)) = (&g.curve, s) {
        let k = d.dot(fr.z);
        if k.abs() > 1e-12 {
            let t = (fr.o - *o).dot(fr.z) / k;
            if t >= g.t0 - TOL && t <= g.t1 + TOL {
                f(*o + *d * t);
            }
            return;
        }
        if (*o - fr.o).dot(fr.z).abs() > TOL {
            return;
        }
    }
    match curve_surface(&g.curve, g.t0, g.t1, s, TOL) {
        Zeros::Everywhere => {
            f(g.start());
            f(g.end());
        }
        Zeros::At(z) => z.iter().for_each(|z| f(g.curve.eval(z.t))),
    }
}

/// Whether an edge of `f` goes through the inside of `g`.
fn pierces(b: &Body, f: &Look, g: &Look, shared: &[EdgeId], region: &Aabb) -> bool {
    let mut hit = false;
    let ends: SmallVec<[_; 8]> = shared.iter().flat_map(|&e| b.edge(e).v).collect();
    f.near(b, region, |fin, e| {
        let v = b.edge(fin.edge).v;
        if hit || shared.contains(&fin.edge) || v.iter().any(|v| v.is_some() && ends.contains(v)) {
            return;
        }
        if let Zeros::At(z) = curve_surface(&e.curve, e.t0, e.t1, &g.face.surface, TOL) {
            hit |= z.iter().any(|z| z.crosses() && g.holds(b, e.curve.eval(z.t)));
        }
    });
    hit
}

/// Whether faces on one surface cover each other, seen from points of `f`.
fn overlap(b: &Body, f: &Look, g: &Look) -> bool {
    let room = g.bbox.grow(TOL);
    let mut hit = false;
    let mut out = room.union(f.bbox) != room;
    f.near(b, &room, |_, e| {
        for p in [e.start(), e.mid()] {
            if !hit {
                let side = g.side(b, p);
                hit = side == Some(true);
                out |= side == Some(false);
            }
        }
    });
    if hit {
        return true;
    }
    // With all of its edges on those of the other, it is either the same face
    // or beside it.
    !out && f.inside(b).is_none_or(|p| g.holds(b, p))
}

/// Whether a flat face lies on one side of a plane, and not within it.
fn one_side(b: &Body, f: &Look, s: &Surface) -> bool {
    let (Surface::Plane(p), Surface::Plane(_)) = (s, &f.face.surface) else { return false };
    // Whether something is clearly below the plane, and above it.
    let (below, above) = (Cell::new(false), Cell::new(false));
    let look = |fin: Fin| {
        let g = &b.edge(fin.edge).geom;
        let (x, y) = match &g.curve {
            Curve::Line { o, d } => {
                ((*o + *d * g.t0 - p.o).dot(p.z), (*o + *d * g.t1 - p.o).dot(p.z))
            }
            Curve::Circle { f, r } => {
                let (h, w) = ((f.o - p.o).dot(p.z), r * p.z.reject(f.z).norm());
                (h - w, h + w)
            }
            _ => heights(&g.bbox, p),
        };
        below.set(below.get() || x.min(y) < -TOL);
        above.set(above.get() || x.max(y) > TOL);
        below.get() && above.get()
    };
    if let Some((fins, tree)) = f.tree(b) {
        // Only what can be on a side where nothing was found yet is of interest.
        let hit = |x: &Aabb| {
            let (lo, hi) = heights(x, p);
            !below.get() && lo < -TOL || !above.get() && hi > TOL
        };
        tree.visit(hit, |i| {
            look(fins[i as usize]);
        });
    } else {
        f.face.fins().any(look);
    }
    below.get() != above.get()
}

/// The lowest and the highest place of a box over a plane.
fn heights(x: &Aabb, p: &Frame) -> (f64, f64) {
    let (h, w) = ((x.center() - p.o).dot(p.z), x.size().dot(p.z.abs()) * 0.5);
    (h - w, h + w)
}

// ---------------------------------------------------------------------------
// Shells

/// Makes sure that every shell that came, went or moved is where it should be.
///
/// The faces near the edit were compared with each other, so no two shells run
/// into each other at the end. Then one can only have gone through another, or be
/// inside out, as a whole, and one place says it for all of its faces: the skin of
/// the body goes around a point just outside of a face no times.
///
/// Only these shells are looked at:
/// - those with touched faces. One of them can be inside out although some of its
///   faces were left alone. When a ball with a pocket loses its own face, the walls
///   of the pocket grow until they close behind it.
/// - those without touched faces that the skin went past. The parts of the skin
///   that are new or gone close up around everything they went past, so it lies in
///   the box around those of them that hang together.
fn shells_stay(old: &Body, b: &Body, touched: &[&Touched], lost: &[Aabb]) -> Result<(), Fault> {
    let is_touched = |f: FaceId| touched.binary_search_by_key(&f, |t| t.id).is_ok();
    let mut shells = parts(b, touched);
    let mut known: HashSet<FaceId> = shells.iter().flatten().copied().collect();
    let mut skin = lost.to_vec();
    for t in touched {
        if t.whole {
            skin.push(t.swept(old, b));
        } else if t.remade {
            skin.push(t.region);
        } else {
            skin.extend(t.moved.iter().map(|m| m.1));
        }
    }
    for region in groups(&skin) {
        let inside = |f: FaceId| !is_touched(f) && region.contains_box(&b.face_bbox(f));
        let mut near = Vec::new();
        b.index.overlapping(b, &region, |f| {
            if inside(f) {
                near.push(f);
            }
        });
        let mut seen = HashSet::new();
        for f in near {
            if seen.contains(&f) || known.contains(&f) {
                continue;
            }
            if let Some(faces) = shell_within(b, f, inside, &mut seen) {
                known.extend(&faces);
                shells.push(faces);
            }
        }
    }
    match shells.iter().find(|x| !is_right(b, x)) {
        None => Ok(()),
        // Only hollows are left when what was around them is gone.
        Some(_) if b.shells().iter().all(|x| !is_right(b, x)) => Err(Fault::Nothing),
        Some(x) => Err(Fault::Shell(x[0])),
    }
}

/// The boxes around those boxes that hang together.
fn groups(boxes: &[Aabb]) -> Vec<Aabb> {
    let boxes: Vec<Aabb> = boxes.iter().map(|x| x.grow(TOL)).collect();
    let tree = Bvh::new(boxes.iter().copied().zip(0..).collect());
    let mut seen = vec![false; boxes.len()];
    let mut out = Vec::new();
    for i in 0..boxes.len() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let mut open = vec![i];
        let mut all = Aabb::EMPTY;
        while let Some(i) = open.pop() {
            all = all.union(boxes[i]);
            tree.visit(
                |x| x.overlaps(&boxes[i]),
                |j| {
                    if !std::mem::replace(&mut seen[j as usize], true) {
                        open.push(j as usize);
                    }
                },
            );
        }
        out.push(all);
    }
    out
}

/// Makes sure of the same for all shells of a new body that has several.
pub(super) fn shells_fit(b: &Body) -> Result<(), Fault> {
    let shells = b.shells();
    match shells.iter().find(|x| shells.len() > 1 && !is_right(b, x)) {
        Some(x) => Err(Fault::Shell(x[0])),
        None => Ok(()),
    }
}

/// The faces of the shell with `start`, `None` when one of them is not `inside`.
/// Faces that were gone through are added to `seen`, and a shell with one of them
/// is not gone through again.
fn shell_within(
    b: &Body,
    start: FaceId,
    inside: impl Fn(FaceId) -> bool,
    seen: &mut HashSet<FaceId>,
) -> Option<Vec<FaceId>> {
    if !seen.insert(start) || !inside(start) {
        return None;
    }
    let mut shell = vec![start];
    let mut own: HashSet<FaceId> = [start].into();
    let mut i = 0;
    while i < shell.len() {
        for fin in b.face(shell[i]).fins() {
            let f = b.edge(fin.edge).mate(fin.fwd).face;
            if own.insert(f) {
                if !seen.insert(f) || !inside(f) {
                    return None;
                }
                shell.push(f);
            }
        }
        i += 1;
    }
    Some(shell)
}

/// Whether the body goes around the points just outside of a shell no times.
///
/// A ray from a point of the shell to its outer side leaves the body as often as
/// it enters it. It has to cross all faces clear of their edges. When it does not,
/// another direction is tried, and then another point. A shell for which none of
/// them helps does not count as right.
fn is_right(b: &Body, shell: &[FaceId]) -> bool {
    // A point inside of a face with few edges is found sooner.
    let mut faces: SmallVec<[FaceId; 16]> = shell.iter().take(16).copied().collect();
    faces.sort_by_key(|&f| b.face(f).loops.iter().map(|l| l.len()).sum::<usize>());
    let points = faces.iter().take(6).filter_map(|&f| Some((f, point_inside(b, f)?)));
    let sum = points.flat_map(|x| (0..8).map(move |i| (x, i))).find_map(|((own, p), i)| {
        // Directions spread evenly over the sphere, away from the axes.
        let z = 1.0 - 2.0 * (0.1931 + i as f64 * 0.754_877_666_246_69).fract();
        let (s, c) = sin_cos(TAU * (0.0717 + i as f64 * 0.569_840_290_998_05).fract());
        let q = (1.0 - z * z).sqrt();
        let d = Vec3::new(q * c, q * s, z);
        let out = d.dot(b.face(own).normal(p));
        if out.abs() < 0.2 {
            return None;
        }
        let ray = Ray::new(p, if out > 0.0 { d } else { -d }, TOL);
        let line = Curve::Line { o: p, d: ray.d };
        let mut sum = 0;
        let mut clear = true;
        b.index.along(b, &ray, |id| {
            if !clear {
                return;
            }
            let f = Look::new(b, id, None);
            let (t0, t1) = ray.span(&f.bbox);
            if t0 > t1 {
                return;
            }
            // The box of a flat face can be no thicker than the tolerance, and then
            // the ends would say nothing about the sides that the ray comes from.
            let (t0, t1) = (t0 - 4.0 * CLEAR, t1 + 4.0 * CLEAR);
            let Zeros::At(z) = curve_surface(&line, t0, t1, &f.face.surface, TOL) else {
                clear = false;
                return;
            };
            for z in z.iter().filter(|z| z.t > if id == own { CLEAR } else { -CLEAR }) {
                let q = line.eval(z.t);
                match f.side(b, q) {
                    Some(false) => {}
                    Some(true) if z.crosses() && z.t > CLEAR => {
                        sum += if ray.d.dot(f.face.normal(q)) > 0.0 { 1 } else { -1 };
                    }
                    _ => clear = false,
                }
            }
        });
        clear.then_some(sum)
    });
    sum == Some(0)
}

/// The shells with touched faces.
///
/// The search goes out from all touched faces at the same time, one edge after
/// the other, and stops when they are all connected. That is soon, because they
/// are close to each other. The last of several shells is not gone through to its
/// end either, so not all of its faces are returned.
fn parts(b: &Body, touched: &[&Touched]) -> Vec<Vec<FaceId>> {
    struct Open {
        faces: Vec<FaceId>,
        /// Faces with neighbours to look at, and how far that has come.
        open: VecDeque<(FaceId, usize, usize)>,
    }
    let mut parts: Vec<Open> = Vec::with_capacity(touched.len());
    let mut of: HashMap<FaceId, usize> = HashMap::with_capacity(4 * touched.len());
    for t in touched {
        of.insert(t.id, parts.len());
        parts.push(Open { faces: vec![t.id], open: [(t.id, 0, 0)].into() });
    }
    // The part that each part became a part of.
    let mut into: Vec<usize> = (0..parts.len()).collect();
    let root = |into: &[usize], mut i: usize| {
        while into[i] != i {
            i = into[i];
        }
        i
    };
    let mut out: Vec<Vec<FaceId>> = Vec::new();
    let mut active: Vec<usize> = (0..parts.len()).collect();
    while active.len() > 1 {
        for &i in &active {
            if into[i] != i {
                continue;
            }
            let Some(&(f, l, k)) = parts[i].open.front() else { continue };
            let loops = &b.face(f).loops;
            let Some(x) = loops.get(l).and_then(|l| l.get(k)) else {
                parts[i].open.pop_front();
                if l + 1 < loops.len() {
                    parts[i].open.push_front((f, l + 1, 0));
                }
                continue;
            };
            parts[i].open[0].2 += 1;
            let g = b.edge(x.edge).mate(x.fwd).face;
            match of.get(&g).map(|&j| root(&into, j)) {
                None => {
                    of.insert(g, i);
                    parts[i].faces.push(g);
                    parts[i].open.push_back((g, 0, 0));
                }
                Some(j) if j != i => {
                    let (to, from) =
                        if parts[i].faces.len() < parts[j].faces.len() { (j, i) } else { (i, j) };
                    into[from] = to;
                    let Open { faces, open } = std::mem::replace(
                        &mut parts[from],
                        Open { faces: vec![], open: [].into() },
                    );
                    parts[to].faces.extend(faces);
                    parts[to].open.extend(open);
                }
                _ => {}
            }
        }
        active.retain(|&i| {
            let done = into[i] == i && parts[i].open.is_empty();
            if done {
                out.push(std::mem::take(&mut parts[i].faces));
            }
            into[i] == i && !done
        });
    }
    out.extend(active.into_iter().map(|i| std::mem::take(&mut parts[i].faces)));
    out
}
