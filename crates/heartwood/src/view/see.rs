//! Which pieces are visible.
//!
//! A point of a line is hidden when sheets of the front lie between it and the viewer.
//! Their number changes along a line only where the line passes behind the border of the
//! front, which is an edge or an outline ([Appel 1967]). So the sheets are counted
//! once, with a ray at one point, and carried along by adding what each crossing brings.
//!
//! A line often runs exactly below other lines: every view along an axis is full of
//! that. There a ray has no meaning, since it runs along walls. So sheets are counted
//! for the left and for the right side of the line. Sheets that cover the line and both
//! sides come from the ray, and sheets that begin at a line above it come from what is
//! known about that line. The line is visible if one of its sides is free.
//!
//! Where lines meet in space, or begin or end on one another, nothing is carried on, and a
//! new ray counts. At the end of every stretch another ray counts again, and if it finds
//! another number, there is no drawing but an error.

use super::DrawError;
use super::arc::{Arc, Event, Form, Lap, Meet};
use super::look::Turn;
use super::scene::Scene;
use crate::TOL;
use crate::bvh::Bvh;
use crate::geom::{Curve, Surface};
use crate::intersect::{curve_surface, surfaces::line_quadric};
use crate::math::{Aabb, Point, Vec3};
use crate::topo::{FaceId, Spot};
use smallvec::SmallVec;

/// A part of a piece that is visible or hidden as a whole.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stretch {
    pub t0: f64,
    pub t1: f64,
    pub visible: bool,
}

/// The faces with a front, by where they are in the picture.
pub(super) struct Sky {
    tree: Bvh,
}

/// Places on a stretch at which to count, none of them special.
const AT: [f64; 8] = [0.4831, 0.2713, 0.7129, 0.1217, 0.8891, 0.3711, 0.6173, 0.0531];

/// How far beside a line to count when it cannot be done on the line.
const BESIDE: f64 = 4.0 * TOL;

/// Sheets of the front above a line, to its left and right.
type Count = [i32; 2];

impl Sky {
    pub fn new(scene: &Scene) -> Sky {
        // The front of a face lies within its edges and outlines in the picture.
        let mut boxes = vec![Aabb::EMPTY; scene.looks.len()];
        for a in &scene.arcs {
            for f in a.faces.iter().filter(|f| **f != u32::MAX) {
                boxes[*f as usize] = boxes[*f as usize].union(a.bbox);
            }
        }
        let mut items = Vec::new();
        for p in &scene.parts {
            for (id, face) in p.body.faces() {
                let n = (p.first + id.0) as usize;
                if scene.looks[n].is_none_or(|l| l.turn == Turn::Back) || boxes[n].is_empty() {
                    continue;
                }
                // Along the view it can reach farther. On planes, cylinders and cones a line
                // leads from every point to the border or the tip without going down.
                let top = match &face.surface {
                    Surface::Plane(_) | Surface::Cylinder { .. } => f64::NEG_INFINITY,
                    Surface::Cone { .. } => {
                        face.surface.apex().map_or(f64::INFINITY, |a| p.eye.to(a).z)
                    }
                    Surface::Sphere { f, r } => p.eye.to(f.o).z + r * p.eye.scale,
                    Surface::Torus { f, major, minor } => {
                        p.eye.to(f.o).z + (major + minor) * p.eye.scale
                    }
                    Surface::Nurbs(_) => p.eye.box_of(&p.body.face_bbox(id)).max.z,
                };
                boxes[n].max.z = boxes[n].max.z.max(top) + TOL;
                items.push((boxes[n].grow(2.0 * TOL), n as u32));
            }
        }
        Sky { tree: Bvh::new(items) }
    }

    /// Counts the sheets above the point of a piece at `t`. `None` when the point is so
    /// close to a line that does not run along that nothing can be said.
    fn count(&self, scene: &Scene, me: u32, laps: &[Lap], t: f64, strict: bool) -> Option<Count> {
        let arc = &scene.arcs[me as usize];
        let q = arc.at(t);
        // The lines that run here, with their heights.
        let mut here: SmallVec<[(&Arc, f64); 8]> = SmallVec::new();
        here.push((arc, q.z));
        let mut out = [0; 2];
        for l in laps.iter().filter(|l| l.t0 <= t && t <= l.t1) {
            let o = &scene.arcs[l.other as usize];
            let s = o.near(super::flat(q)).1.clamp(o.t0, o.t1);
            here.push((o, o.at(s).z));
            if l.above > 0 {
                let k = l.turned as usize;
                out[0] += o.front[k] as i32;
                out[1] += o.front[1 - k] as i32;
            }
        }
        let both = self.count_at(scene, q, &here, 0.0, strict)?;
        Some([out[0] + both, out[1] + both])
    }

    /// Counts the sheets of the front above a point, without those that begin at one of the
    /// lines `here`. A sheet belongs to a line if it comes within `reach` and a few
    /// tolerances of it. `None` when the point is under the border of another sheet.
    fn count_at(&self, scene: &Scene, q: Vec3, here: &[(&Arc, f64)], reach: f64, strict: bool) -> Option<i32> {
        let mut both = 0;
        let mut clear = true;
        let over = |b: &Aabb| {
            q.x >= b.min.x && q.x <= b.max.x && q.y >= b.min.y && q.y <= b.max.y && q.z <= b.max.z
        };
        let mut part = 0;
        self.tree.visit(over, |n| {
            if !clear {
                return;
            }
            while scene.parts[part].first > n {
                part -= 1;
            }
            while part + 1 < scene.parts.len() && scene.parts[part + 1].first <= n {
                part += 1;
            }
            let p = &scene.parts[part];
            let id = FaceId(n - p.first);
            let Some(look) = &scene.looks[n as usize] else { return };
            let o = p.eye.back(q);
            let tol = TOL / p.eye.scale;
            sheets(p.body, id, o, p.eye.w, tol, |rise, at, sine| {
                let z = q.z + rise * p.eye.scale;
                if !look.faces(p.body.face(id).normal(at)) || z < q.z {
                    return;
                }
                // The sheet is in the place of the line itself, up to rounding or up to the
                // tolerance. In between nothing is certain. Beside a cusp other sheets
                // come that close, too.
                let off = (z - q.z) * sine;
                if off <= if strict { 0.01 * TOL } else { 2.0 * TOL } {
                    return;
                }
                if strict && off <= 10.0 * TOL {
                    let far = here.iter().all(|(a, _)| !a.faces.contains(&n)) || z - q.z > 100.0 * TOL;
                    clear &= !far;
                }
                // It begins at one of the lines that run here, and is counted there.
                let known = |(a, h): &(&Arc, f64)| {
                    a.faces.contains(&n) && (z - h).abs() * sine <= 4.0 * TOL + reach
                };
                if here.iter().any(known) {
                    return;
                }
                match p.body.locate(id, at, tol) {
                    Spot::Out => {}
                    Spot::In => both += 1,
                    Spot::On => clear = false,
                }
            });
        });
        clear.then_some(both)
    }

    /// Counts at some place of a stretch where that is possible.
    fn count_in(
        &self,
        scene: &Scene,
        me: u32,
        laps: &[Lap],
        t0: f64,
        t1: f64,
        from: usize,
        strict: bool,
    ) -> Option<Count> {
        (0..AT.len()).find_map(|k| {
            let x = AT[(k + from) % AT.len()];
            self.count(scene, me, laps, t0 + (t1 - t0) * x, strict)
        })
    }

    /// Counts the sheets above both sides of a stretch, a few tolerances away from it. This
    /// is for a short stretch that passes another line at a small angle, so that all of it
    /// is next to that line and the two still do not run together.
    fn count_beside(&self, scene: &Scene, me: u32, t0: f64, t1: f64) -> Option<Count> {
        AT.iter().find_map(|x| {
            let t = t0 + (t1 - t0) * x;
            let arc = &scene.arcs[me as usize];
            let (q, d) = (arc.at(t), arc.form.along(t));
            let l = (d.x * d.x + d.y * d.y).sqrt();
            let left = Vec3::new(-d.y, d.x, 0.0) / l;
            if !left.is_finite() {
                return None;
            }
            let side =
                |s: f64| self.count_at(scene, q + left * (s * BESIDE), &[(arc, q.z)], 3.0 * BESIDE, false);
            Some([side(1.0)?, side(-1.0)?])
        })
    }
}

/// Whether nothing covers one of the sides.
fn free(c: Count) -> bool {
    c[0] == 0 || c[1] == 0
}

/// Every place where the line from `o` along `w` meets the surface of a face near its
/// box: how far along, the point, and the sine between the line and the surface.
fn sheets(
    body: &crate::Body,
    id: FaceId,
    o: Point,
    w: Vec3,
    tol: f64,
    mut hit: impl FnMut(f64, Point, f64),
) {
    let s = &body.face(id).surface;
    let mut at = |t: f64| {
        let p = o + w * t;
        hit(t, p, s.normal(p).dot(w).abs());
    };
    match s {
        Surface::Plane(f) => {
            let k = w.dot(f.z);
            if k != 0.0 {
                at((f.o - o).dot(f.z) / k);
            }
        }
        Surface::Torus { .. } | Surface::Nurbs(_) => {
            let bb = match s {
                Surface::Torus { f, major, minor } => {
                    // A ball around the ring.
                    let r = major + minor;
                    let mid = (f.o - o).dot(w);
                    let h2 = r * r - (o + w * mid - f.o).norm2();
                    (h2 > 0.0).then(|| (mid - h2.sqrt(), mid + h2.sqrt(), r))
                }
                _ => {
                    let b = body.face_bbox(id).grow(tol);
                    let r = b.clip_line(o, w, f64::NEG_INFINITY, f64::INFINITY);
                    r.map(|r| (r.0, r.1, b.diagonal()))
                }
            };
            let Some((t0, t1, size)) = bb else { return };
            let (mid, h) = (0.5 * (t0 + t1), 0.5 * (t1 - t0) + 1e-3 * size);
            if !(h > 0.0) {
                return;
            }
            let line = Curve::Line { o: o + w * mid, d: w };
            for z in curve_surface(&line, -h, h, s, 1e-3 * tol).points() {
                at(mid + z.t);
            }
        }
        _ => line_quadric(o, w, s).into_iter().for_each(at),
    }
}

/// A part of a line between two places where something changes.
struct Run {
    arc: u32,
    t0: f64,
    t1: f64,
    /// Sheets more than in the first run of the chain.
    more: i32,
}

/// Cuts all pieces of one curve into visible and hidden stretches. `events` and `laps`
/// give what happens on each piece.
pub(super) fn stretches<'a>(
    scene: &Scene,
    sky: &Sky,
    arcs: std::ops::Range<u32>,
    events: impl Fn(u32) -> &'a [Event],
    laps: impl Fn(u32) -> &'a [Lap],
) -> Result<Vec<Vec<Stretch>>, DrawError> {
    let first = arcs.start;
    let mut out: Vec<Vec<Stretch>> = arcs.clone().map(|_| Vec::new()).collect();
    // Runs along which the number of sheets can be carried.
    let mut chain: SmallVec<[Run; 8]> = SmallVec::new();
    let mut more = 0;
    for i in arcs {
        let arc = &scene.arcs[i as usize];
        let nodes = nodes(arc, events(i), laps(i));
        if std::env::var("TRACE").is_ok() {
            let mut before: Option<Count> = None;
            for w in nodes.windows(2) {
                let now = sky.count_in(scene, i, laps(i), w[0].t, w[1].t, 0, true);
                if let (Some(x), Some(y)) = (before, now)
                    && !w[0].stop
                    && [x[0] + w[0].step, x[1] + w[0].step] != y
                {
                    let name = |a: u32| { let a = &scene.arcs[a as usize]; format!("{:?} front {:?} faces {:?} {}..{} {}", scene.sources[a.source as usize].from, a.front, a.faces, a.t0, a.t1, format!("{:?}", a.form).chars().take(5).collect::<String>()) };
                    eprintln!("arc {i} {} at t {} {:?}: {x:?} step {} but {y:?} at {:?}", name(i), w[0].t, arc.at(w[0].t), w[0].step, arc.at(0.5 * (w[0].t + w[1].t)));
                    for e in events(i).iter().filter(|e| (e.t - w[0].t).abs() < 1e-2) { eprintln!("     {e:?} by {} {:?}", name(e.by), scene.arcs[e.by as usize].at(scene.arcs[e.by as usize].near(super::flat(arc.at(e.t))).1)); }
                }
                before = now;
                let all: Vec<(f64, Count)> = AT.iter().filter_map(|x| { let t = w[0].t + (w[1].t - w[0].t) * x; Some((t, sky.count(scene, i, laps(i), t, true)?)) }).collect();
                if all.iter().any(|x| x.1 != all[0].1) {
                    eprintln!("INSIDE arc {i} {:?} front {:?} {}..{} of {}..{}", scene.sources[arc.source as usize].from, arc.front, w[0].t, w[1].t, arc.t0, arc.t1);
                    all.iter().for_each(|x| eprintln!("     {x:?} {:?}", arc.at(x.0)));
                    let poly = |a: &Arc| -> Vec<Vec3> { (0..=1000).map(|k| a.at(a.t0 + (a.t1 - a.t0) * k as f64 / 1000.0)).collect() };
                    let mine = poly(arc);
                    for (j, b) in scene.arcs.iter().enumerate() {
                        if j as u32 == i || b.bbox.min.x > arc.bbox.max.x || b.bbox.max.x < arc.bbox.min.x || b.bbox.min.y > arc.bbox.max.y || b.bbox.max.y < arc.bbox.min.y { continue; }
                        let theirs = poly(b);
                        for u in mine.windows(2) { for v in theirs.windows(2) {
                            let c = |a: Vec3, b: Vec3, c: Vec3| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                            if c(u[0], u[1], v[0]) * c(u[0], u[1], v[1]) < 0.0 && c(v[0], v[1], u[0]) * c(v[0], v[1], u[1]) < 0.0 {
                                let mut f = super::arc::Found::default();
                                super::arc::meet(&scene.arcs, i.min(j as u32), i.max(j as u32), &mut f);
                                eprintln!("   CROSS {j} {:?} front {:?} {}..{} {} at {:?} them {:?} meet {:?} laps {:?}", scene.sources[b.source as usize].from, b.front, b.t0, b.t1, format!("{:?}", b.form).chars().take(5).collect::<String>(), u[0], v[0], f.events, f.laps);
                            }
                        } }
                    }
                }
            }
        }
        for (k, w) in nodes.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if a.stop {
                settle(scene, sky, &mut chain, &laps, first, &mut out)?;
                more = 0;
            }
            more += a.step;
            chain.push(Run { arc: i, t0: a.t, t1: b.t, more });
            let last = k + 2 == nodes.len();
            if b.stop || last && (!arc.goes_on || b.step != 0) {
                settle(scene, sky, &mut chain, &laps, first, &mut out)?;
                more = 0;
            }
        }
    }
    settle(scene, sky, &mut chain, &laps, first, &mut out)?;
    Ok(out)
}

/// Counts the sheets above a chain of runs once, and once more to check.
fn settle<'a>(
    scene: &Scene,
    sky: &Sky,
    chain: &mut SmallVec<[Run; 8]>,
    laps: &impl Fn(u32) -> &'a [Lap],
    first: u32,
    out: &mut [Vec<Stretch>],
) -> Result<(), DrawError> {
    let n = chain.len();
    if n == 0 {
        return Ok(());
    }
    let long = |k: usize| chain[k].t1 - chain[k].t0;
    let count = |k: usize, from: usize, strict: bool| {
        let r = &chain[k];
        sky.count_in(scene, r.arc, laps(r.arc), r.t0, r.t1, from, strict)
    };
    // Begin on the longest run, which is the farthest from anything special, and go on to
    // others while nothing certain can be said.
    let best = (0..n).max_by(|&a, &b| long(a).total_cmp(&long(b)).then(b.cmp(&a))).unwrap_or(0);
    let known = std::iter::once(best)
        .chain((0..n).filter(|k| *k != best))
        .find_map(|k| Some((k, count(k, 0, true)?)));
    let (at, base) = match known {
        Some(x) => x,
        None => {
            let r = &chain[best];
            let c = count(best, 0, false)
                .or_else(|| sky.count_beside(scene, r.arc, r.t0, r.t1))
                .ok_or_else(|| lost(scene, r))?;
            (best, c)
        }
    };
    let there = |k: usize| base.map(|x| x + chain[k].more - chain[at].more);
    // The other end of the chain has to say the same.
    if n > 1 {
        let far = |k: usize| k.abs_diff(at);
        let ends: [usize; 2] = if far(0) > far(n - 1) { [0, n - 1] } else { [n - 1, 0] };
        let step = |k: usize| if k == 0 { 1isize } else { -1 };
        let from = ends[0];
        let check = (0..n as isize)
            .map(|x| (from as isize + step(from) * x) as usize)
            .take_while(|k| *k != at)
            .find_map(|k| Some((k, count(k, 1, true)?)));
        if let Some((k, c)) = check
            && c != there(k)
        {
            if std::env::var("DBG").is_ok() {
                let r = &chain[k];
                eprintln!("arc {} {:?} at {at} {base:?} but at {k} of {n} {c:?} not {:?} {:?}", r.arc, scene.sources[scene.arcs[r.arc as usize].source as usize].from, there(k), scene.arcs[r.arc as usize].at(0.5 * (r.t0 + r.t1)));
            }
            return Err(lost(scene, &chain[k]));
        }
    }
    for (k, r) in chain.iter().enumerate() {
        let c = there(k);
        if c[0] < 0 || c[1] < 0 {
            return Err(lost(scene, r));
        }
        out[(r.arc - first) as usize].push(Stretch { t0: r.t0, t1: r.t1, visible: free(c) });
    }
    chain.clear();
    Ok(())
}

fn lost(scene: &Scene, r: &Run) -> DrawError {
    let arc = &scene.arcs[r.arc as usize];
    let part = scene.sources[arc.source as usize].part as usize;
    let at = scene.parts[part].eye.back(arc.at(0.5 * (r.t0 + r.t1)));
    DrawError::Unclear { body: part, at }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    t: f64,
    step: i32,
    stop: bool,
}

/// The places on a piece where something changes. Those closer together than the
/// tolerance are one.
fn nodes(arc: &Arc, events: &[Event], laps: &[Lap]) -> SmallVec<[Node; 8]> {
    let mut all: SmallVec<[Node; 16]> = SmallVec::new();
    all.extend(events.iter().map(|e| match e.what {
        Meet::Step(s) => Node { t: e.t, step: s as i32, stop: false },
        Meet::Stop => Node { t: e.t, step: 0, stop: true },
    }));
    for l in laps {
        // Only what is above can hide.
        if l.above > 0 {
            all.push(Node { t: l.t0, step: 0, stop: true });
            all.push(Node { t: l.t1, step: 0, stop: true });
        }
    }
    all.sort_unstable_by(|a, b| a.t.total_cmp(&b.t));
    let whole = arc.t1 - arc.t0;
    let close = |a: f64, b: f64| {
        if b - a > 0.01 * whole && !matches!(arc.form, Form::Flat { .. }) {
            return false;
        }
        let d = arc.at(a) - arc.at(b);
        d.x * d.x + d.y * d.y <= 4.0 * TOL * TOL
    };
    let mut out: SmallVec<[Node; 8]> = SmallVec::new();
    out.push(Node { t: arc.t0, step: 0, stop: false });
    for n in all {
        let last = &mut out.last_mut().expect("the start");
        if n.t <= last.t || close(last.t, n.t) {
            last.step += n.step;
            last.stop |= n.stop;
        } else {
            out.push(n);
        }
    }
    let n = out.len();
    if n > 1 && close(out[n - 1].t, arc.t1) {
        out[n - 1].t = arc.t1;
    } else {
        out.push(Node { t: arc.t1, step: 0, stop: false });
    }
    out
}
