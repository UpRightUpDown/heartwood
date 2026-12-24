//! Seams for export.
//!
//! A face that runs all the way round a cylinder, a cone, a sphere or a torus,
//! or that contains a pole or a tip, is cut open here until its boundary is one
//! chain of edges plus holes. Cuts follow the parameter lines of the surface.
//! Where a cut meets an edge in the middle, that edge gets a further vertex,
//! which the face on its other side sees as well.

use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::curve_surface;
use heartwood::math::poly::{Zeros, find_root};
use heartwood::math::{Frame, Point, Vec3, angle_diff, atan2, sin_cos};
use heartwood::topo::{EdgeGeom, EdgeId, Face, FaceId, chart::work_surface};
use std::f64::consts::{PI, TAU};

/// Points closer than this count as one vertex.
const SAME: f64 = 1e-6;

/// A vertex of the exported body: an old one or an extra one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corner {
    Old(u32),
    Extra(u32),
}

/// A seam edge from `a` to `b`, used twice by its face.
#[derive(Clone, Debug)]
pub struct Cut {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    pub a: Corner,
    pub b: Corner,
}

/// What export changes about one face.
#[derive(Clone, Debug)]
pub struct FaceCut {
    /// Same surface with its zero angle at the seam.
    pub surface: Surface,
    pub cuts: Vec<Cut>,
}

/// A vertex that only the file has.
#[derive(Clone, Copy, Debug)]
pub struct Extra {
    pub p: Point,
    /// Parameter on its edge.
    t: f64,
    /// The next one on the same edge, in order of the parameter.
    next: u32,
}

const NONE: u32 = u32::MAX;

/// All cuts of a body.
pub struct Plan {
    /// For each edge the first new vertex on it. Every ring has at least one.
    first: Vec<u32>,
    pub extra: Vec<Extra>,
    pub faces: Vec<Option<FaceCut>>,
    /// Faces for which no seam was found.
    pub failed: Vec<FaceId>,
}

/// A place where a cut can start or end.
#[derive(Clone, Copy, Debug)]
struct Stop {
    /// Position along the cut.
    s: f64,
    p: Point,
    /// Loop, or one of the two numbers after the last loop for the poles.
    group: usize,
    at: Place,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Corner(Corner),
    /// The middle of an edge.
    Inside(EdgeId, f64),
    Pole,
}

/// Cost of a cut, the pieces it is made of, and its angle.
type Found = (usize, Vec<(Stop, Stop)>, f64);

/// A line of constant angle on a surface of revolution.
#[derive(Clone, Copy)]
enum Line {
    /// Through the axis at this angle about it.
    Meridian(f64),
    /// Round the axis of a torus at this tube angle.
    Parallel(f64),
}

impl Plan {
    pub fn new(b: &Body) -> Plan {
        let edges = b
            .edges()
            .map(|(id, _)| id.0 as usize + 1)
            .max()
            .unwrap_or(0);
        let faces = b
            .faces()
            .map(|(id, _)| id.0 as usize + 1)
            .max()
            .unwrap_or(0);
        let mut plan = Plan {
            first: vec![NONE; edges],
            extra: Vec::with_capacity(edges),
            faces: vec![None; faces],
            failed: Vec::new(),
        };
        for (id, f) in b.faces() {
            match plan.face(b, id, f) {
                Ok(cut) => plan.faces[id.0 as usize] = cut,
                Err(()) => plan.failed.push(id),
            }
        }
        for (id, e) in b.edges() {
            if e.is_ring() && plan.first[id.0 as usize] == NONE {
                plan.corner(b, Place::Inside(id, e.geom.t0), e.geom.start());
            }
        }
        plan
    }

    /// The new vertices on an edge, as parameter and index into `extra`.
    pub fn on_edge(&self, e: EdgeId) -> impl Iterator<Item = (f64, u32)> + '_ {
        let mut i = self.first[e.0 as usize];
        std::iter::from_fn(move || {
            let x = self.extra.get(i as usize)?;
            Some((x.t, std::mem::replace(&mut i, x.next)))
        })
    }
    pub fn edge_slots(&self) -> usize {
        self.first.len()
    }
    /// The new vertex at `p` on an edge.
    fn known(&self, e: EdgeId, p: Point) -> Option<Corner> {
        let at = |s: &(f64, u32)| self.extra[s.1 as usize].p.dist2(p) < SAME * SAME;
        self.on_edge(e).find(at).map(|s| Corner::Extra(s.1))
    }

    /// Makes sure that there is a vertex at a place.
    fn corner(&mut self, b: &Body, at: Place, p: Point) -> Corner {
        match at {
            Place::Corner(c) => c,
            Place::Pole => {
                self.extra.push(Extra {
                    p,
                    t: 0.0,
                    next: NONE,
                });
                Corner::Extra(self.extra.len() as u32 - 1)
            }
            Place::Inside(e, t) => {
                let p = b.edge(e).geom.curve.eval(t);
                if let Some(c) = self.known(e, p) {
                    return c;
                }
                let n = self.extra.len() as u32;
                let before = self.on_edge(e).take_while(|s| s.0 < t).last();
                let link = match before {
                    Some((_, i)) => &mut self.extra[i as usize].next,
                    None => &mut self.first[e.0 as usize],
                };
                let next = std::mem::replace(link, n);
                self.extra.push(Extra { p, t, next });
                Corner::Extra(n)
            }
        }
    }

    fn face(&mut self, b: &Body, id: FaceId, f: &Face) -> Result<Option<FaceCut>, ()> {
        match &f.surface {
            Surface::Plane(_) => Ok(None),
            Surface::Cylinder { .. } if f.loops.len() < 2 => Ok(None),
            Surface::Cylinder { .. } | Surface::Cone { .. } => {
                if let Some(cut) = self.between_rings(b, f) {
                    return Ok(Some(cut));
                }
                let found = self.along_meridian(b, id, f, &f.surface)?;
                Ok(found.map(|m| self.cut_meridian(b, &f.surface, m)))
            }
            Surface::Sphere { f: fr, r } => self.sphere(b, id, f, fr, *r),
            Surface::Torus { .. } => self.torus(b, id, f),
        }
    }

    /// The usual case: a face between two circles about its axis.
    fn between_rings(&mut self, b: &Body, f: &Face) -> Option<FaceCut> {
        let [x, y] = &f.loops[..] else { return None };
        let ([x], [y]) = (&x[..], &y[..]) else {
            return None;
        };
        let frame = f.surface.frame();
        let mut ends = [(Vec3::ZERO, 0.0, EdgeId::NONE); 2];
        for (fin, end) in [x, y].into_iter().zip(&mut ends) {
            let e = b.edge(fin.edge);
            let Curve::Circle { f: g, r } = &e.geom.curve else {
                return None;
            };
            let off = (g.o - frame.o).reject(frame.z).norm();
            if !e.is_ring() || g.z.cross(frame.z).norm() * r > 1e-9 || off > 1e-9 {
                return None;
            }
            *end = (g.o, *r, fin.edge);
        }
        // Start where a neighbour has already put a vertex, if there is one.
        let first = ends
            .iter()
            .find_map(|e| self.on_edge(e.2).next().map(|s| self.extra[s.1 as usize].p));
        let p = first.unwrap_or_else(|| b.edge(ends[0].2).geom.start());
        let u = (p - frame.o).reject(frame.z).try_unit()?;
        let mut stops = [(Vec3::ZERO, Corner::Old(0)); 2];
        for (end, stop) in ends.iter().zip(&mut stops) {
            let g = &b.edge(end.2).geom;
            let q = end.0 + u * end.1;
            let c = self.known(end.2, q).unwrap_or_else(|| {
                let t = g.curve.project(q, g.t0);
                self.corner(b, Place::Inside(end.2, t), q)
            });
            let Corner::Extra(n) = c else { return None };
            *stop = (self.extra[n as usize].p, c);
        }
        let [(p, a), (q, c)] = stops;
        Some(FaceCut {
            surface: turned(&f.surface, u),
            cuts: vec![Cut {
                curve: Curve::line(p, q),
                t0: 0.0,
                t1: p.dist(q),
                a,
                b: c,
            }],
        })
    }

    /// Finds the cheapest cut of a face on a cylinder, a cone or a sphere along
    /// a line through its axis. `Ok(None)` when the face needs no cut.
    fn along_meridian(
        &self,
        b: &Body,
        id: FaceId,
        f: &Face,
        s: &Surface,
    ) -> Result<Option<Found>, ()> {
        let frame = s.frame();
        let around = |p: Point| {
            let l = frame.to_local(p);
            atan2(l.y, l.x)
        };
        let n = f.loops.len();
        let mut ends = Vec::new();
        for (i, l) in f.loops.iter().enumerate() {
            let tip = s.apex().is_some_and(|a| {
                l.iter().any(|x| {
                    let g = &b.edge(x.edge).geom;
                    g.start().dist(a) < SAME || g.end().dist(a) < SAME
                })
            });
            if tip {
                // The boundary itself runs through the tip.
                return Ok(None);
            }
            if winding(b, f, i, &around) != 0 {
                ends.push(i);
            }
        }
        let mut poles = Vec::new();
        for (k, p) in s.singular_points().into_iter().enumerate() {
            if b.chart(id).contains(p) {
                poles.push(Stop {
                    s: latitude(s, p),
                    p,
                    group: n + k,
                    at: Place::Pole,
                });
                ends.push(n + k);
            }
        }
        match ends[..] {
            [] => return Ok(None),
            [_, _] => {}
            _ => return Err(()),
        }
        let first: Vec<usize> = if ends[0] < n {
            ends.clone()
        } else {
            (0..n).collect()
        };
        let angles = self.candidates(b, f, &first, &around);
        self.best(angles, |plan, u| {
            let mut stops = plan.stops(b, f, s, Line::Meridian(u))?;
            stops.extend(poles.iter().copied());
            stops.sort_by(|a, b| a.s.total_cmp(&b.s));
            let mid = |a: &Stop, c: &Stop| point_at(s, u, 0.5 * (a.s + c.s));
            path(&stops, false, ends[0], ends[1], |a, c| {
                b.chart(id).contains(mid(a, c))
            })
        })
        .map(Some)
        .ok_or(())
    }

    fn cut_meridian(&mut self, b: &Body, s: &Surface, found: Found) -> FaceCut {
        let (_, path, u) = found;
        let frame = s.frame();
        let (sn, cs) = sin_cos(u);
        let e = frame.x * cs + frame.y * sn;
        let cuts = path
            .into_iter()
            .map(|(p, q)| {
                let (a, c) = (self.corner(b, p.at, p.p), self.corner(b, q.at, q.p));
                match s {
                    Surface::Sphere { r, .. } => Cut {
                        curve: meridian_circle(frame, frame.o, e, *r),
                        t0: p.s,
                        t1: q.s,
                        a,
                        b: c,
                    },
                    _ => Cut {
                        curve: Curve::line(p.p, q.p),
                        t0: 0.0,
                        t1: p.p.dist(q.p),
                        a,
                        b: c,
                    },
                }
            })
            .collect();
        FaceCut {
            surface: turned(s, e),
            cuts,
        }
    }

    fn sphere(
        &mut self,
        b: &Body,
        id: FaceId,
        f: &Face,
        fr: &Frame,
        r: f64,
    ) -> Result<Option<FaceCut>, ()> {
        let mut axes = vec![(fr.z, fr.x)];
        let geoms = || f.fins().map(|x| &*b.edge(x.edge).geom);
        for g in geoms().take(12) {
            if let Curve::Circle { f: g, .. } = &g.curve {
                let known = axes.iter().any(|a| a.0.cross(g.z).norm() < 1e-9);
                if !known {
                    axes.push((g.z, g.x));
                }
            }
        }
        if let Surface::Sphere { f: w, .. } = work_surface(&f.surface, geoms()) {
            axes.push((w.z, w.x));
        }
        let mut best: Option<(Found, Surface)> = None;
        for (z, x) in axes {
            let g = Frame::from_zx(fr.o, z, x);
            let near_pole = [g.o + g.z * r, g.o - g.z * r].iter().any(|&q| {
                geoms().any(|e| e.bbox.grow(1e-3 * r).contains(q) && e.nearest(q).1 < 1e-3 * r)
            });
            if near_pole {
                continue;
            }
            let s = Surface::Sphere { f: g, r };
            match self.along_meridian(b, id, f, &s) {
                Ok(None) => return Ok(None),
                Ok(Some(m)) if best.as_ref().is_none_or(|b| m.0 < b.0.0) => best = Some((m, s)),
                _ => {}
            }
        }
        let (m, s) = best.ok_or(())?;
        Ok(Some(self.cut_meridian(b, &s, m)))
    }

    fn torus(&mut self, b: &Body, id: FaceId, f: &Face) -> Result<Option<FaceCut>, ()> {
        let Surface::Torus {
            f: frame,
            major,
            minor,
        } = &f.surface
        else {
            return Err(());
        };
        let s = &f.surface;
        let around = |p: Point| {
            let l = frame.to_local(p);
            atan2(l.y, l.x)
        };
        let tube = |p: Point| latitude(s, p);
        let turns: Vec<(i32, i32)> = (0..f.loops.len())
            .map(|i| (winding(b, f, i, &around), winding(b, f, i, &tube)))
            .collect();
        let ends: Vec<usize> = (0..turns.len()).filter(|&i| turns[i] != (0, 0)).collect();
        let radial = |u: f64| {
            let (sn, cs) = sin_cos(u);
            frame.x * cs + frame.y * sn
        };
        let ring_at = |v: f64, x: Vec3| {
            let (sn, cs) = sin_cos(v);
            let g = Frame::from_zx(frame.o + frame.z * (minor * sn), frame.z, x);
            Curve::Circle {
                f: g,
                r: major + minor * cs,
            }
        };
        let tube_at = |e: Vec3| meridian_circle(frame, frame.o + e * *major, e, *minor);
        match ends[..] {
            [i, j] => {
                // A sleeve or a band: cut across it.
                let across = turns[i].0 != 0;
                let angles = if across {
                    self.candidates(b, f, &ends, &around)
                } else {
                    self.candidates(b, f, &ends, &tube)
                };
                let line = |a: f64| {
                    if across {
                        Line::Meridian(a)
                    } else {
                        Line::Parallel(a)
                    }
                };
                let (_, path, a) = self
                    .best(angles, |plan, a| {
                        let mut stops = plan.stops(b, f, s, line(a))?;
                        stops.sort_by(|a, b| a.s.total_cmp(&b.s));
                        let mid = |x: &Stop, y: &Stop| {
                            let gap = (y.s - x.s).rem_euclid(TAU);
                            let gap = if gap < 1e-9 { TAU } else { gap };
                            let m = x.s + 0.5 * gap;
                            let uv = if across { (a, m) } else { (m, a) };
                            s.eval(heartwood::math::Vec2::new(uv.0, uv.1))
                        };
                        path(&stops, true, i, j, |x, y| b.chart(id).contains(mid(x, y)))
                    })
                    .ok_or(())?;
                let mut seam = None;
                let mut cuts = Vec::new();
                for (p, q) in path {
                    let (c, d) = (self.corner(b, p.at, p.p), self.corner(b, q.at, q.p));
                    let gap = (q.s - p.s).rem_euclid(TAU);
                    let gap = if gap < 1e-9 { TAU } else { gap };
                    if across {
                        let e = radial(a);
                        seam = Some(e);
                        cuts.push(Cut {
                            curve: tube_at(e),
                            t0: p.s,
                            t1: p.s + gap,
                            a: c,
                            b: d,
                        });
                    } else {
                        let e = radial(p.s);
                        seam.get_or_insert(e);
                        cuts.push(Cut {
                            curve: ring_at(a, e),
                            t0: 0.0,
                            t1: gap,
                            a: c,
                            b: d,
                        });
                    }
                }
                Ok(Some(FaceCut {
                    surface: turned(s, seam.ok_or(())?),
                    cuts,
                }))
            }
            [] => {
                if (0..f.loops.len()).any(|i| encloses(b, f, i, &around, &tube)) {
                    return Ok(None);
                }
                // The whole torus, perhaps with holes: two closed seams.
                let free = |line: &dyn Fn(f64) -> Line| {
                    (0..48)
                        .map(|k| k as f64 * 2.399963)
                        .find(|&a| self.stops(b, f, s, line(a)).is_some_and(|s| s.is_empty()))
                };
                let u = free(&Line::Meridian).ok_or(())?;
                let v = free(&Line::Parallel).ok_or(())?;
                let e = radial(u);
                let c = self.corner(b, Place::Pole, s.eval(heartwood::math::Vec2::new(u, v)));
                let cuts = vec![
                    Cut {
                        curve: ring_at(v, e),
                        t0: 0.0,
                        t1: TAU,
                        a: c,
                        b: c,
                    },
                    Cut {
                        curve: tube_at(e),
                        t0: v,
                        t1: v + TAU,
                        a: c,
                        b: c,
                    },
                ];
                Ok(Some(FaceCut {
                    surface: turned(s, e),
                    cuts,
                }))
            }
            _ => Err(()),
        }
    }

    /// Angles at which to try a cut, the most promising ones first.
    fn candidates(
        &self,
        b: &Body,
        f: &Face,
        loops: &[usize],
        angle: &dyn Fn(Point) -> f64,
    ) -> Vec<f64> {
        let (mut first, mut second, mut third) = (Vec::new(), Vec::new(), Vec::new());
        for &l in loops.iter().filter(|&&l| l < f.loops.len()) {
            for x in f.loops[l].iter().take(16) {
                let e = b.edge(x.edge);
                for s in self.on_edge(x.edge).take(4) {
                    first.push(angle(self.extra[s.1 as usize].p));
                }
                if e.is_ring() {
                    second.push(angle(e.geom.start()));
                } else {
                    first.push(angle(e.geom.start()));
                }
                third.push(angle(e.geom.mid()));
            }
        }
        first.extend(second);
        first.extend(third);
        // A golden angle spreads the remaining tries evenly.
        first.extend((0..24).map(|k| k as f64 * 2.399963));
        first
    }

    /// The cheapest path over all candidate angles.
    fn best(
        &self,
        angles: Vec<f64>,
        mut path: impl FnMut(&Plan, f64) -> Option<Vec<(Stop, Stop)>>,
    ) -> Option<Found> {
        let mut best: Option<Found> = None;
        for a in angles {
            let Some(p) = path(self, a) else { continue };
            let inner = |s: &Stop| match s.at {
                // The first vertex on a ring is needed anyway.
                Place::Inside(e, _) => (self.first[e.0 as usize] != NONE) as usize * 2 + 1,
                _ => 0,
            };
            let cost =
                4 * (p.len() - 1) + p.iter().map(|(x, y)| inner(x) + inner(y)).sum::<usize>();
            if best.as_ref().is_none_or(|b| cost < b.0) {
                let done = cost == 0;
                best = Some((cost, p, a));
                if done {
                    break;
                }
            }
        }
        best
    }

    /// Every place where a line meets the boundary of a face. `None` when the
    /// line runs along an edge.
    fn stops(&self, b: &Body, f: &Face, s: &Surface, line: Line) -> Option<Vec<Stop>> {
        let frame = s.frame();
        let mut out: Vec<Stop> = Vec::new();
        for (group, l) in f.loops.iter().enumerate() {
            for x in l.iter() {
                let e = b.edge(x.edge);
                let g = &e.geom;
                let mut hits: Vec<f64> = Vec::new();
                match line {
                    Line::Meridian(u) => {
                        let (sn, cs) = sin_cos(u);
                        let (e, side) = (frame.x * cs + frame.y * sn, frame.y * cs - frame.x * sn);
                        // Skip edges whose box lies on one side of the cut.
                        let (c, h) = (g.bbox.center(), g.bbox.size() * 0.5);
                        let reach = h.x * side.x.abs() + h.y * side.y.abs() + h.z * side.z.abs();
                        if (c - frame.o).dot(side).abs() > reach + SAME {
                            continue;
                        }
                        let half = |p: Point| (p - frame.o).dot(e) > 0.0;
                        if let Curve::Section(c) = &g.curve {
                            section_hits(g, c.nodes.len(), frame.o, side, &mut hits);
                        } else {
                            let plane = Surface::Plane(Frame::from_zx(frame.o, side, frame.z));
                            let z = curve_surface(&g.curve, g.t0, g.t1, &plane, 1e-7);
                            if matches!(z, Zeros::Everywhere) {
                                if half(g.mid()) {
                                    return None;
                                }
                                continue;
                            }
                            hits.extend(z.points().iter().map(|z| z.t));
                        }
                        hits.retain(|&t| half(g.curve.eval(t)));
                    }
                    Line::Parallel(v) => {
                        let off = |t: f64| angle_diff(latitude(s, g.curve.eval(t)), v);
                        parallel_hits(g, off, &mut hits)?;
                    }
                }
                for t in hits {
                    let p = g.curve.eval(t);
                    let at = self.place(b, x.edge, t, p);
                    if out.iter().any(|o| o.at == at && at != Place::Pole) {
                        continue;
                    }
                    let pos = match line {
                        Line::Meridian(_) => latitude(s, p),
                        Line::Parallel(_) => {
                            let l = frame.to_local(p);
                            atan2(l.y, l.x)
                        }
                    };
                    // A vertex that the boundary passes twice gives no clear
                    // place to cut.
                    if let Place::Corner(Corner::Old(v)) = at {
                        let start = |x: &heartwood::topo::Fin| b.edge(x.edge).v[!x.fwd as usize].0;
                        if f.fins().filter(|x| start(x) == v).count() != 1 {
                            return None;
                        }
                    }
                    out.push(Stop {
                        s: pos,
                        p,
                        group,
                        at,
                    });
                }
            }
        }
        Some(out)
    }

    /// The vertex at `p` on an edge, or a place for a new one.
    fn place(&self, b: &Body, e: EdgeId, t: f64, p: Point) -> Place {
        let edge = b.edge(e);
        for v in edge.v {
            if v.is_some() && b.vertex(v).p.dist(p) < SAME {
                return Place::Corner(Corner::Old(v.0));
            }
        }
        if let Some(c) = self.known(e, p) {
            return Place::Corner(c);
        }
        // The end of a ring is its start.
        let t = if edge.is_ring() && t >= edge.geom.t1 {
            edge.geom.t0
        } else {
            t
        };
        Place::Inside(e, t)
    }
}

/// Pieces of a line that join `from` to `to` through the inside of the face,
/// possibly by way of holes.
fn path(
    stops: &[Stop],
    cyclic: bool,
    from: usize,
    to: usize,
    inside: impl Fn(&Stop, &Stop) -> bool,
) -> Option<Vec<(Stop, Stop)>> {
    let n = stops.len();
    if n < 2 {
        return None;
    }
    // Breadth first over the loops, along pieces that lie inside.
    let mut links: Vec<(Stop, Stop)> = Vec::new();
    for i in 0..if cyclic { n } else { n - 1 } {
        let (a, b) = (stops[i], stops[(i + 1) % n]);
        if a.group != b.group && inside(&a, &b) {
            links.push((a, b));
        }
    }
    let mut came: Vec<(usize, usize)> = vec![(from, usize::MAX)];
    let mut i = 0;
    while i < came.len() {
        let g = came[i].0;
        if g == to {
            let mut out = Vec::new();
            let mut g = g;
            while g != from {
                let k = came.iter().find(|c| c.0 == g)?.1;
                out.push(links[k]);
                g = if links[k].0.group == g {
                    links[k].1.group
                } else {
                    links[k].0.group
                };
            }
            return Some(out);
        }
        for (k, l) in links.iter().enumerate() {
            for (x, y) in [(l.0.group, l.1.group), (l.1.group, l.0.group)] {
                if x == g && !came.iter().any(|c| c.0 == y) {
                    came.push((y, k));
                }
            }
        }
        i += 1;
    }
    None
}

/// Where an intersection curve meets the plane through `o` with normal `n`. The
/// search goes from node to node, where the curve bends only a little, and
/// looks for a turning point wherever the curve might dip across and back.
fn section_hits(g: &EdgeGeom, nodes: usize, o: Point, n: Vec3, out: &mut Vec<f64>) {
    let m = (2 * nodes).max(8);
    let at = |t: f64| {
        let (p, d) = g.curve.d1(t);
        ((p - o).dot(n), d.dot(n))
    };
    let f = |t: f64| at(t).0;
    let mut root = |a: f64, fa: f64, b: f64, fb: f64| {
        if fa == 0.0 {
            out.push(a);
        } else if fb != 0.0 && (fa > 0.0) != (fb > 0.0) {
            out.push(find_root(f, a, fa, b, fb));
        }
    };
    let mut a = (g.t0, at(g.t0));
    for i in 1..=m {
        let t = g.t0 + (g.t1 - g.t0) * i as f64 / m as f64;
        let b = (t, at(t));
        let ((fa, da), (fb, db)) = (a.1, b.1);
        // Falling towards the plane at `a` and moving away from it at `b`.
        if fa * fb > 0.0 && fa * da < 0.0 && fb * db > 0.0 {
            let t = find_root(|t| at(t).1, a.0, da, b.0, db);
            let ft = f(t);
            root(a.0, fa, t, ft);
            root(t, ft, b.0, fb);
        } else {
            root(a.0, fa, b.0, fb);
        }
        a = b;
    }
    if a.1.0 == 0.0 {
        out.push(a.0);
    }
}

/// Zeros of an angle along an edge, by sampling. `None` when the edge lies on
/// the line.
fn parallel_hits(g: &EdgeGeom, off: impl Fn(f64) -> f64, out: &mut Vec<f64>) -> Option<()> {
    let n = 48;
    let at = |i: usize| g.t0 + (g.t1 - g.t0) * i as f64 / n as f64;
    let vals: Vec<f64> = (0..=n).map(|i| off(at(i))).collect();
    if vals.iter().all(|v| v.abs() < 1e-9) {
        return None;
    }
    for i in 0..n {
        let (a, b) = (vals[i], vals[i + 1]);
        if a.abs() < 1e-12 {
            out.push(at(i));
        } else if b.abs() >= 1e-12 && (a > 0.0) != (b > 0.0) && (a - b).abs() < PI {
            out.push(find_root(&off, at(i), a, at(i + 1), b));
        }
    }
    if vals[n].abs() < 1e-12 {
        out.push(at(n));
    }
    Some(())
}

/// Position along a line through the axis: length along a cylinder or cone,
/// latitude on a sphere, tube angle on a torus.
fn latitude(s: &Surface, p: Point) -> f64 {
    let l = s.frame().to_local(p);
    let rho = (l.x * l.x + l.y * l.y).sqrt();
    match s {
        Surface::Cone { r, sin, cos, .. } => (rho - r) * sin + l.z * cos,
        Surface::Sphere { .. } => atan2(l.z, rho),
        Surface::Torus { major, .. } => atan2(l.z, rho - major),
        _ => l.z,
    }
}

fn point_at(s: &Surface, u: f64, v: f64) -> Point {
    s.eval(heartwood::math::Vec2::new(u, v))
}

/// The circle in the plane of `f.z` and `e`, with its angle counted from `e`
/// towards `f.z`.
fn meridian_circle(f: &Frame, o: Point, e: Vec3, r: f64) -> Curve {
    Curve::Circle {
        f: Frame {
            o,
            x: e,
            y: f.z,
            z: e.cross(f.z),
        },
        r,
    }
}

/// The same surface with its x axis along `x`.
fn turned(s: &Surface, x: Vec3) -> Surface {
    let mut s = s.clone();
    match &mut s {
        Surface::Plane(f)
        | Surface::Cylinder { f, .. }
        | Surface::Cone { f, .. }
        | Surface::Sphere { f, .. }
        | Surface::Torus { f, .. } => *f = Frame::from_zx(f.o, f.z, x),
    }
    s
}

/// Walks along an edge in steps short enough that `angle` cannot turn unseen,
/// and hands each step to `f`.
fn walk(g: &EdgeGeom, fwd: bool, mut f: impl FnMut(Point, Point)) {
    let n = match &g.curve {
        Curve::Line { .. } => 2,
        Curve::Circle { .. } | Curve::Ellipse { .. } => {
            ((g.t1 - g.t0) / 0.3).ceil().clamp(2.0, 24.0) as usize
        }
        Curve::Section(s) => (2 * s.nodes.len()).max(16),
        _ => 32,
    };
    let at = |i: usize| {
        let k = i as f64 / n as f64;
        g.curve
            .eval(g.t0 + (g.t1 - g.t0) * if fwd { k } else { 1.0 - k })
    };
    let mut p = at(0);
    for i in 1..=n {
        let q = at(i);
        f(p, q);
        p = q;
    }
}

/// How many times a loop runs round, measured by `angle`.
fn winding(b: &Body, f: &Face, l: usize, angle: &dyn Fn(Point) -> f64) -> i32 {
    let mut sum = 0.0;
    for x in f.loops[l].iter() {
        walk(&b.edge(x.edge).geom, x.fwd, |p, q| {
            sum += angle_diff(angle(q), angle(p))
        });
    }
    (sum / TAU).round() as i32
}

/// Whether a loop that does not run round the torus bounds the face from
/// outside. Otherwise it is a hole.
fn encloses(
    b: &Body,
    f: &Face,
    l: usize,
    around: &dyn Fn(Point) -> f64,
    tube: &dyn Fn(Point) -> f64,
) -> bool {
    let (mut area, mut u, mut v) = (0.0, 0.0, 0.0);
    for x in f.loops[l].iter() {
        walk(&b.edge(x.edge).geom, x.fwd, |p, q| {
            let (du, dv) = (
                angle_diff(around(q), around(p)),
                angle_diff(tube(q), tube(p)),
            );
            area += u * dv - v * du;
            u += du;
            v += dv;
        });
    }
    (area > 0.0) == f.sense
}
