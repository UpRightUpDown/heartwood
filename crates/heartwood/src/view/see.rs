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

/// Sheets of the front above a line, to its left and right.
type Count = [i32; 2];

impl Sky {
    pub fn new(scene: &Scene) -> Sky {
        let mut items = Vec::new();
        for p in &scene.parts {
            for (id, _) in p.body.faces() {
                let n = p.first + id.0;
                if scene.looks[n as usize].is_some_and(|l| l.turn != super::look::Turn::Back) {
                    items.push((p.eye.box_of(&p.body.face_bbox(id)).grow(2.0 * TOL), n));
                }
            }
        }
        Sky { tree: Bvh::new(items) }
    }

    /// Counts the sheets above the point of a piece at `t`. `None` when the point is so
    /// close to a line that does not run along that nothing can be said.
    fn count(&self, scene: &Scene, me: u32, laps: &[Lap], t: f64) -> Option<Count> {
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
                // The sheet is in the place of the line itself.
                if (z - q.z) * sine <= 2.0 * TOL {
                    return;
                }
                // It begins at one of the lines that run here, and is counted there.
                let known = |(a, h): &(&Arc, f64)| {
                    a.faces.contains(&n) && (z - h).abs() * sine <= 4.0 * TOL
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
        clear.then_some([out[0] + both, out[1] + both])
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
    ) -> Option<Count> {
        const AT: [f64; 8] = [0.4831, 0.2713, 0.7129, 0.1217, 0.8891, 0.3711, 0.6173, 0.0531];
        (0..AT.len()).find_map(|k| {
            let x = AT[(k + from) % AT.len()];
            self.count(scene, me, laps, t0 + (t1 - t0) * x)
        })
    }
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
    let bb = body.face_bbox(id);
    let near = bb.grow(tol);
    let mut at = |t: f64| {
        let p = o + w * t;
        if near.contains(p) {
            hit(t, p, s.normal(p).dot(w).abs());
        }
    };
    match s {
        Surface::Plane(f) => {
            let k = w.dot(f.z);
            if k != 0.0 {
                at((f.o - o).dot(f.z) / k);
            }
        }
        Surface::Torus { .. } | Surface::Nurbs(_) => {
            let Some((t0, t1)) = near.clip_line(o, w, f64::NEG_INFINITY, f64::INFINITY) else {
                return;
            };
            let (mid, h) = (0.5 * (t0 + t1), 0.5 * (t1 - t0) + 1e-3 * bb.diagonal());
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

/// Cuts all pieces of one curve into visible and hidden stretches. `events` and `laps`
/// give what happens on each piece, in order.
pub(super) fn stretches<'a>(
    scene: &Scene,
    sky: &Sky,
    arcs: std::ops::Range<u32>,
    events: impl Fn(u32) -> &'a [Event],
    laps: impl Fn(u32) -> &'a [Lap],
) -> Result<Vec<Vec<Stretch>>, DrawError> {
    let mut out: Vec<Vec<Stretch>> = Vec::with_capacity(arcs.len());
    // The number of sheets, as long as it can be carried on.
    let mut known: Option<Count> = None;
    for i in arcs {
        let arc = &scene.arcs[i as usize];
        let laps = laps(i);
        let nodes = nodes(arc, events(i), laps);
        let mut mine = Vec::with_capacity(nodes.len() - 1);
        let lost = |t: f64| {
            let source = &scene.sources[arc.source as usize];
            let part = &scene.parts[source.part as usize];
            DrawError::Unclear { body: source.part as usize, at: part.eye.back(arc.at(t)) }
        };
        for (k, w) in nodes.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let mid = 0.5 * (a.t + b.t);
            known = match (known, a.stop) {
                (Some([l, r]), false) => Some([l + a.step, r + a.step]),
                _ => None,
            };
            let last = k + 2 == nodes.len();
            let ends = b.stop || last && (!arc.goes_on || b.step != 0);
            let count = match known {
                None => sky.count_in(scene, i, laps, a.t, b.t, 0).ok_or_else(|| lost(mid))?,
                Some(c) if ends => {
                    // The stretch that was carried along ends here. Count again.
                    if sky.count_in(scene, i, laps, a.t, b.t, 1) != Some(c) {
                        if std::env::var("DBG").is_ok() {
                            eprintln!(
                                "arc {i} src {:?} front {:?} t {}..{} carried {c:?} counted {:?}\n nodes {nodes:?}\n events {:?}\n laps {laps:?}",
                                scene.sources[arc.source as usize].from,
                                arc.front,
                                a.t,
                                b.t,
                                sky.count_in(scene, i, laps, a.t, b.t, 1),
                                events(i)
                            );
                        }
                        return Err(lost(mid));
                    }
                    c
                }
                Some(c) => c,
            };
            if count[0] < 0 || count[1] < 0 {
                return Err(lost(mid));
            }
            known = (!ends).then_some(count);
            mine.push(Stretch { t0: a.t, t1: b.t, visible: count[0] == 0 || count[1] == 0 });
        }
        out.push(mine);
    }
    Ok(out)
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
