//! Seams for export.
//!
//! A face that runs all the way round a cylinder, a cone, a sphere or a torus,
//! or that contains a pole or a tip, is cut open here until its boundary is one
//! chain of edges plus holes. Cuts follow the parameter lines of the surface.
//! Where a cut meets an edge in the middle, that edge gets a further vertex,
//! which the face on its other side sees as well.
//!
//! A free-form surface also has a seam of its own, where its parameters start
//! again. It is moved to the cut, or out of the way where there is none.

use crate::trail::{Outline, Sheet, Track, get, set};
use heartwood::Body;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Free, Surface};
use heartwood::math::poly::{Params, Zeros, find_root, zeros};
use heartwood::math::{Frame, Point, Vec2, Vec3, angle_diff, atan2, sin_cos, unwrap_near};
use heartwood::topo::{Edge, EdgeGeom, EdgeId, Face, FaceId, chart::work_surface};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Points closer than this count as one vertex.
const SAME: f64 = 1e-6;

/// What is closer to a line than this lies on it.
const ON: f64 = 1e-7;

/// How far a seam stays away from a boundary that it does not cross, if it can. Other
/// systems compare the two with a tolerance of 1e-7, and an edge without a formula is off
/// by the tolerance of the file.
const CLEAR: f64 = 1e-5;

/// Parameters of a closed free-form surface that are closer than this are the same.
const ZERO: f64 = 1e-9;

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

/// The surface of a face as the file gets it.
#[derive(Clone, Debug)]
pub enum Shown {
    /// The same surface with its zero angle at the seam.
    Turned(Surface),
    /// The part of a free-form surface that the face needs, from seam to seam.
    Patch(Arc<NurbsSurface>),
}

/// What export changes about one face.
#[derive(Clone, Debug)]
pub struct FaceCut {
    pub surface: Shown,
    pub cuts: Vec<Cut>,
    /// How many of the cuts, counted from the first, go round the axis of a whole torus.
    /// The others go round its tube. Zero for all other faces.
    pub round: usize,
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
    /// How far seams stay away from boundaries that they do not cross.
    clear: f64,
    /// Parts of free-form surfaces, by the address of the whole and the bits of
    /// the ranges. Many faces can lie on one of them.
    patches: HashMap<(*const Free, [u64; 4]), Arc<NurbsSurface>>,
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
    /// `tolerance` is how far edges in the file may be from those of the body.
    pub fn new(b: &Body, tolerance: f64) -> Plan {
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
            clear: 0.0,
            patches: HashMap::new(),
        };
        for (id, f) in b.faces() {
            // Where there is no room for a seam like that, any seam is better than none.
            let found = [CLEAR.max(2.0 * tolerance), 0.0].into_iter().find_map(|clear| {
                plan.clear = clear;
                plan.face(b, id, f).ok()
            });
            match found {
                Some(cut) => plan.faces[id.0 as usize] = cut,
                None => plan.failed.push(id),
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
            Surface::Nurbs(s) => self.free(b, f, s).map(Some),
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
            surface: Shown::Turned(turned(&f.surface, u)),
            cuts: vec![Cut {
                curve: Curve::line(p, q),
                t0: 0.0,
                t1: p.dist(q),
                a,
                b: c,
            }],
            round: 0,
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
        self.best(angles, self.least(b, f, &ends), |plan, u| {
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
            surface: Shown::Turned(turned(s, e)),
            cuts,
            round: 0,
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
                    .best(angles, self.least(b, f, &ends), |plan, a| {
                        let mut stops = plan.stops(b, f, s, line(a))?;
                        stops.sort_by(|a, b| a.s.total_cmp(&b.s));
                        let mid = |x: &Stop, y: &Stop| {
                            let m = x.s + 0.5 * (y.s - x.s).rem_euclid(TAU);
                            let uv = if across { (a, m) } else { (m, a) };
                            s.eval(heartwood::math::Vec2::new(uv.0, uv.1))
                        };
                        // A tube that is wider than its ring ends on the axis.
                        let round = !across || major >= minor;
                        path(&stops, round, i, j, |x, y| b.chart(id).contains(mid(x, y)))
                    })
                    .ok_or(())?;
                let mut seam = None;
                let mut cuts = Vec::new();
                for (p, q) in path {
                    let (c, d) = (self.corner(b, p.at, p.p), self.corner(b, q.at, q.p));
                    let gap = (q.s - p.s).rem_euclid(TAU);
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
                    surface: Shown::Turned(turned(s, seam.ok_or(())?)),
                    cuts,
                    round: 0,
                }))
            }
            [] => {
                if (0..f.loops.len()).any(|i| encloses(b, f, i, &around, &tube)) {
                    return Ok(None);
                }
                // The whole torus, perhaps with holes.
                let trace = |l: &heartwood::topo::Loop| {
                    let mut all: Vec<Vec2> = Vec::new();
                    for x in l.iter() {
                        walk(&b.edge(x.edge).geom, x.fwd, |p, q| {
                            let from = *all.last().unwrap_or(&Vec2::new(around(p), tube(p)));
                            let du = angle_diff(around(q), around(p));
                            all.push(from + Vec2::new(du, angle_diff(tube(q), tube(p))));
                        });
                    }
                    all
                };
                let traces: Vec<Vec<Vec2>> = f.loops.iter().map(trace).collect();
                let stops = |d: usize, a: f64| {
                    self.stops(b, f, s, if d == 0 { Line::Meridian(a) } else { Line::Parallel(a) })
                };
                let place = |p: Vec2| s.eval(p);
                let open = Open::new(&traces, &stops, &place, &|p| b.chart(id).contains(s.eval(p)));
                let Open { at: [u, v], pieces: [tubes, rings] } = open.ok_or(())?;
                let e = radial(u);
                let cross = &mut None;
                let rings = self.cuts(b, rings, cross, |from, gap| {
                    let from = (from - u).rem_euclid(TAU);
                    Ok((ring_at(v, e), from, from + gap))
                })?;
                let tube = |from, gap| Ok((tube_at(e), from, from + gap));
                let tubes = self.cuts(b, tubes, cross, tube)?;
                Ok(Some(FaceCut {
                    surface: Shown::Turned(turned(s, e)),
                    round: rings.len(),
                    cuts: [rings, tubes].concat(),
                }))
            }
            _ => Err(()),
        }
    }

    /// Makes cuts of the pieces of a line round a torus. `curve` gives the curve with its
    /// range for a start and a length, and `cross` is the vertex where two lines cross.
    fn cuts(
        &mut self,
        b: &Body,
        pieces: Vec<(Stop, Stop)>,
        cross: &mut Option<Corner>,
        curve: impl Fn(f64, f64) -> Result<(Curve, f64, f64), ()>,
    ) -> Result<Vec<Cut>, ()> {
        let mut corner = |s: &Stop| match s.at {
            Place::Pole => *cross.get_or_insert_with(|| self.corner(b, Place::Pole, s.p)),
            at => self.corner(b, at, s.p),
        };
        let cut = |(p, q): (Stop, Stop)| {
            let gap = if p.at == q.at { TAU } else { (q.s - p.s).rem_euclid(TAU) };
            let (curve, t0, t1) = curve(p.s, gap)?;
            Ok(Cut { curve, t0, t1, a: corner(&p), b: corner(&q) })
        };
        pieces.into_iter().map(cut).collect()
    }

    /// A face on a free-form surface.
    fn free(&mut self, b: &Body, f: &Face, free: &Free) -> Result<FaceCut, ()> {
        let s = free.surface();
        let sheet = Sheet::new(s, [s.closed_u(), s.closed_v()]);
        let laps: Vec<Vec<Track>> = f
            .loops
            .iter()
            .map(|l| {
                let runs = l.iter().map(|x| {
                    let g = &b.edge(x.edge).geom;
                    (&g.curve, g.t0, g.t1, x.fwd)
                });
                sheet.lap(runs, f.sense)
            })
            .collect();
        let face = OnFree {
            b,
            f,
            outline: Outline::new(&sheet, &laps, f.sense),
            sheet,
            laps,
        };
        // The margin beyond the border goes, unless the face reaches there.
        let border = [free.border().0, free.border().1];
        let range = [0, 1].map(|d| {
            let (r, all) = (border[d], face.sheet.domain[d]);
            if face.sheet.period[d] > 0.0 {
                return all;
            }
            let tiny = 1e-7 * (all.1 - all.0);
            let places = || face.laps.iter().flatten().flat_map(|t| &t.at);
            let (lo, hi) = places().fold((r.0, r.1), |x, p| {
                let y = get(p.1, d);
                (x.0.min(y), x.1.max(y))
            });
            (
                if lo < r.0 - tiny { all.0 } else { r.0 },
                if hi > r.1 + tiny { all.1 } else { r.1 },
            )
        });
        let (cuts, round, seam) = if s.closed_u() {
            self.free_cuts(&face)?
        } else {
            (Vec::new(), 0, [0.0; 2])
        };
        let range = [0, 1].map(|d| {
            let t = face.sheet.period[d];
            if t > 0.0 {
                (seam[d], seam[d] + t)
            } else {
                range[d]
            }
        });
        let bits = [range[0].0, range[0].1, range[1].0, range[1].1].map(f64::to_bits);
        let key = (free as *const Free, bits);
        let patch = match self.patches.get(&key) {
            Some(p) => p.clone(),
            None => {
                let whole = range == face.sheet.domain;
                let p = Arc::new(if whole {
                    s.clone()
                } else {
                    s.trimmed(range[0], range[1]).map_err(|_| ())?
                });
                self.patches.insert(key, p.clone());
                p
            }
        };
        Ok(FaceCut {
            surface: Shown::Patch(patch),
            cuts,
            round,
        })
    }

    /// The cuts of a face on a closed free-form surface, how many of them go round the
    /// axis of a whole torus, and where its parameters are to start.
    fn free_cuts(&mut self, x: &OnFree) -> Result<(Vec<Cut>, usize, [f64; 2]), ()> {
        let sheet = &x.sheet;
        let n = x.laps.len();
        let turns: Vec<[i32; 2]> = x.laps.iter().map(|l| sheet.turns(l)).collect();
        let mut ends: Vec<usize> = (0..n).filter(|&i| turns[i] != [0, 0]).collect();
        // Poles inside the face are ends too.
        let mut poles = Vec::new();
        for (k, t) in sheet.tips.iter().enumerate() {
            let touched = x.laps.iter().flatten().any(|t| t.tips.contains(&Some(k)));
            let mut place = Vec2::new(0.0, 0.0);
            set(&mut place, t.d, t.at);
            if !touched && x.outline.contains(sheet, place) {
                poles.push(Stop {
                    s: t.at,
                    p: t.p,
                    group: n + k,
                    at: Place::Pole,
                });
                ends.push(n + k);
            }
        }
        let place = |d: usize, a: f64, s: f64| {
            if d == 0 {
                Vec2::new(a, s)
            } else {
                Vec2::new(s, a)
            }
        };
        let round = sheet.period[1] > 0.0;
        match ends[..] {
            [i, j] => {
                // Loops that run round `u` are joined along a line of constant
                // `u`, others along a line of constant `v`.
                let d = if i < n && turns[i][0] == 0 { 1 } else { 0 };
                let cyclic = sheet.period[1 - d] > 0.0;
                let tries = self.free_candidates(x, &ends, d);
                let (_, path, a) = self
                    .best(tries, self.least(x.b, x.f, &ends), |plan, a| {
                        let mut stops = plan.free_stops(x, d, a)?;
                        stops.extend(poles.iter().copied());
                        stops.sort_by(|a, b| a.s.total_cmp(&b.s));
                        path(&stops, cyclic, i, j, |p, q| {
                            let gap = x.gap(d, p.s, q.s);
                            x.outline.contains(sheet, place(d, a, p.s + 0.5 * gap))
                        })
                    })
                    .ok_or(())?;
                let line = if d == 0 {
                    sheet.s.iso_u(a)
                } else {
                    sheet.s.iso_v(a)
                };
                let mut cuts = Vec::new();
                let mut covered = Vec::new();
                for (p, q) in path {
                    let (c, e) = (self.corner(x.b, p.at, p.p), self.corner(x.b, q.at, q.p));
                    let (t0, t1) = (p.s, p.s + x.gap(d, p.s, q.s));
                    let curve = line.trimmed(t0, t1).map_err(|_| ())?;
                    covered.push((t0, t1));
                    cuts.push(Cut {
                        curve: Curve::Nurbs(Arc::new(curve)),
                        t0,
                        t1,
                        a: c,
                        b: e,
                    });
                }
                let mut seam = [0.0; 2];
                seam[d] = a;
                if cyclic {
                    seam[1 - d] = x.clear(1 - d, covered).ok_or(())?;
                }
                Ok((cuts, 0, seam))
            }
            [] => {
                let holes_only = (0..n).all(|i| !x.encloses(i));
                if !round || !holes_only {
                    let u = x.clear(0, Vec::new()).ok_or(())?;
                    let v = if round {
                        x.clear(1, Vec::new()).ok_or(())?
                    } else {
                        0.0
                    };
                    return Ok((Vec::new(), 0, [u, v]));
                }
                // All of a surface that is closed both ways, perhaps with holes.
                let trace = |l: &Vec<Track>| l.iter().flat_map(|t| &t.at).map(|x| x.1).collect();
                let traces: Vec<Vec<Vec2>> = x.laps.iter().map(trace).collect();
                let open = Open::new(
                    &traces,
                    &|d, a| self.free_stops(x, d, a.rem_euclid(TAU)),
                    &|p| sheet.s.eval(p.x, p.y),
                    &|p| x.outline.contains(sheet, p),
                );
                let Open { at, pieces: [tubes, rings] } = open.ok_or(())?;
                let [u, v] = at.map(|a| a.rem_euclid(TAU));
                let part = |c: NurbsCurve| {
                    move |from: f64, gap: f64| {
                        let from = from.rem_euclid(TAU);
                        let part = c.trimmed(from, from + gap).map_err(|_| ())?;
                        Ok((Curve::Nurbs(Arc::new(part)), from, from + gap))
                    }
                };
                let cross = &mut None;
                let rings = self.cuts(x.b, rings, cross, part(sheet.s.iso_v(v)))?;
                let tubes = self.cuts(x.b, tubes, cross, part(sheet.s.iso_u(u)))?;
                Ok(([&rings[..], &tubes[..]].concat(), rings.len(), [u, v]))
            }
            _ => Err(()),
        }
    }

    /// Parameters at which to try a cut, the most promising ones first.
    fn free_candidates(&self, x: &OnFree, loops: &[usize], d: usize) -> Vec<f64> {
        let (mut first, mut second, mut third) = (Vec::new(), Vec::new(), Vec::new());
        for &l in loops.iter().filter(|&&l| l < x.laps.len()) {
            for (fin, t) in x.f.loops[l].iter().zip(&x.laps[l]).take(16) {
                for s in self.on_edge(fin.edge).take(4) {
                    let after =
                        t.at.iter()
                            .min_by(|a, b| (a.0 - s.0).abs().total_cmp(&(b.0 - s.0).abs()));
                    let p = self.extra[s.1 as usize].p;
                    first.push(get(x.sheet.foot(p, after.map(|a| a.1)).0, d));
                }
                let start = get(t.at[0].1, d);
                if x.b.edge(fin.edge).is_ring() {
                    second.push(start);
                } else if t.tips[0].is_none() {
                    first.push(start);
                }
                third.push(get(t.at[t.at.len() / 2].1, d));
            }
        }
        first.extend(second);
        first.extend(third);
        first.extend((0..24).map(|k| k as f64 * 2.399963));
        first.iter().map(|&a| x.at_joint(d, a)).collect()
    }

    /// Every place where a line of constant parameter meets the boundary.
    /// `None` when it only touches it, or runs along an edge.
    fn free_stops(&self, x: &OnFree, d: usize, a: f64) -> Option<Vec<Stop>> {
        let sheet = &x.sheet;
        let mut out: Vec<Stop> = Vec::new();
        for (group, lap) in x.laps.iter().enumerate() {
            let fins = &x.f.loops[group];
            // Side of the line, edge, and number of the place on it.
            let mut all: Vec<(f64, usize, usize)> = Vec::new();
            for (k, t) in lap.iter().enumerate() {
                let off = |p: &(f64, Vec2)| sheet.step(d, get(p.1, d), a);
                let from = all.len();
                all.extend(t.at.iter().enumerate().map(|(i, p)| (off(p), k, i)));
                if all[from..].iter().all(|x| x.0.abs() < ZERO) {
                    return None;
                }
            }
            let first = all.iter().position(|x| x.0.abs() >= ZERO)?;
            all.rotate_left(first);
            if self.turns_close(x, group, d, a, &all) {
                return None;
            }
            all.push(all[0]);
            let mut last = 0;
            for i in 1..all.len() {
                if all[i].0.abs() < ZERO {
                    continue;
                }
                let (p, q) = (all[last], all[i]);
                let between = std::mem::replace(&mut last, i);
                let crosses = (p.0 > 0.0) != (q.0 > 0.0);
                if crosses && (p.0 - q.0).abs() > PI {
                    // On the far side of the surface.
                    continue;
                }
                let on = &all[between + 1..i];
                if !crosses {
                    if on.is_empty() {
                        continue;
                    }
                    return None;
                }
                let (edge, t, uv) = if let Some(z) = on.first() {
                    let at = lap[z.1].at[z.2];
                    (fins[z.1].edge, at.0, at.1)
                } else if p.1 == q.1 {
                    let c = &x.b.edge(fins[p.1].edge).geom.curve;
                    let t = &lap[p.1].at;
                    let (s, uv) = sheet.meet(c, t[p.2], t[q.2], d, a);
                    (fins[p.1].edge, s, uv)
                } else {
                    // From one edge to the next: round a tip, or a small gap.
                    let at = lap[q.1].at[q.2];
                    (fins[q.1].edge, at.0, at.1)
                };
                let p = x.b.edge(edge).geom.curve.eval(t);
                let at = self.place(x.b, edge, t, p);
                if out.iter().any(|o| o.at == at) {
                    continue;
                }
                if let Place::Corner(Corner::Old(v)) = at {
                    let start =
                        |x: &heartwood::topo::Fin, b: &Body| b.edge(x.edge).v[!x.fwd as usize].0;
                    if x.f.fins().filter(|y| start(y, x.b) == v).count() != 1 {
                        return None;
                    }
                }
                let mut s = get(uv, 1 - d);
                if sheet.period[1 - d] > 0.0 {
                    s = s.rem_euclid(sheet.period[1 - d]);
                }
                out.push(Stop { s, p, group, at });
            }
        }
        Some(out)
    }

    /// Whether a loop comes too close to a line and turns back. `all` has the distances
    /// along the loop as in [`Plan::free_stops`]. Where one is smaller than those around it,
    /// the loop turns somewhere near it.
    fn turns_close(
        &self,
        x: &OnFree,
        group: usize,
        d: usize,
        a: f64,
        all: &[(f64, usize, usize)],
    ) -> bool {
        let (sheet, n) = (&x.sheet, all.len());
        let clear = self.clear.max(ON);
        (0..n).any(|i| {
            let (y, k, m) = all[i];
            // Where two edges meet, the same place is there twice.
            let grows = |step: usize| {
                let mut on = (1..n).map(|j| all[(i + j * step) % n].0);
                let z = on.find(|z| (z - y).abs() >= ZERO);
                z.is_some_and(|z| z * y > 0.0 && z.abs() > y.abs())
            };
            if !grows(1) || !grows(n - 1) {
                return false;
            }
            if sheet.long(d, y.abs()) < clear {
                return true;
            }
            let c = &x.b.edge(x.f.loops[group][k].edge).geom.curve;
            let places = &x.laps[group][k].at;
            let (t, uv) = places[m];
            let off = |t: f64| {
                let (at, _) = sheet.foot(c.eval(t), Some(uv));
                sheet.long(d, sheet.step(d, get(at, d), a) * y.signum())
            };
            // Between two places an edge does not bend farther than they are apart.
            let next = [m.wrapping_sub(1), m + 1];
            next.iter().filter_map(|&j| places.get(j)).any(|&(end, _)| {
                if off(t) > c.eval(t).dist(c.eval(end)) {
                    return false;
                }
                let (mut lo, mut hi) = (t, end);
                for _ in 0..40 {
                    let (p, q) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                    if off(p) < off(q) { hi = q } else { lo = p }
                }
                off(lo) < clear
            })
        })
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

    /// What a cut between two loops costs at least: a new vertex on each that
    /// has none. Poles, with numbers behind those of the loops, need none.
    fn least(&self, b: &Body, f: &Face, ends: &[usize]) -> usize {
        let bare = |e: EdgeId| b.edge(e).is_ring() && self.first[e.0 as usize] == NONE;
        let loops = ends.iter().filter_map(|&i| f.loops.get(i));
        loops.filter(|l| l.iter().all(|x| bare(x.edge))).count()
    }

    /// The cheapest path over all candidate angles. None costs less than
    /// `least`.
    fn best(
        &self,
        angles: Vec<f64>,
        least: usize,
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
                let done = cost <= least;
                best = Some((cost, p, a));
                if done {
                    break;
                }
            }
        }
        best
    }

    /// Every place where a line meets the boundary of a face. `None` when the
    /// line runs along an edge, or touches one without crossing it.
    fn stops(&self, b: &Body, f: &Face, s: &Surface, line: Line) -> Option<Vec<Stop>> {
        let frame = s.frame();
        let mut out: Vec<Stop> = Vec::new();
        let (sn, cs) = match line {
            Line::Meridian(a) | Line::Parallel(a) => sin_cos(a),
        };
        let major = if let Surface::Torus { major, .. } = s { *major } else { 0.0 };
        // How far a point is to the side of the line with the way there, and whether it is
        // on the half of the surface that has the line.
        let off = |p: Point| match line {
            Line::Meridian(_) => {
                let side = frame.y * cs - frame.x * sn;
                ((p - frame.o).dot(side), side)
            }
            Line::Parallel(_) => {
                let l = p - frame.o;
                let out = l.reject(frame.z);
                let side = frame.z * cs - out.try_unit().unwrap_or(Vec3::ZERO) * sn;
                (l.dot(frame.z) * cs - (out.norm() - major) * sn, side)
            }
        };
        let half = |p: Point| {
            let l = p - frame.o;
            match line {
                Line::Meridian(_) => l.dot(frame.x * cs + frame.y * sn) > 0.0,
                Line::Parallel(_) => {
                    l.dot(frame.z) * sn + (l.reject(frame.z).norm() - major) * cs > 0.0
                }
            }
        };
        for (group, l) in f.loops.iter().enumerate() {
            for x in l.iter() {
                let e = b.edge(x.edge);
                let g = &e.geom;
                // Skip edges whose box lies on one side of the plane of a meridian.
                let (c, h) = (g.bbox.center(), g.bbox.size() * 0.5);
                let flat = matches!(line, Line::Meridian(_));
                let (d, side) = off(c);
                let reach = h.x * side.x.abs() + h.y * side.y.abs() + h.z * side.z.abs();
                if flat && d.abs() > reach + SAME.max(self.clear) {
                    continue;
                }
                let turning = if flat && !matches!(g.curve, Curve::Section(_)) {
                    g.curve.turning_params(|p| off(p).0, 1, g.t0, g.t1, 1e-6 * ON)
                } else {
                    turning(e, off)
                };
                // What comes close without crossing: a turning point, or a vertex.
                let ends = [g.t0, g.t1].into_iter().filter(|_| !e.is_ring());
                let near = |t: f64, least: f64| {
                    let p = g.curve.eval(t);
                    let d = off(p).0.abs();
                    d >= least && d < self.clear.max(ON) && half(p)
                };
                let all = zeros(|t| off(g.curve.eval(t)).0, g.t0, g.t1, &turning, ON);
                if matches!(all, Zeros::Everywhere) {
                    if half(g.mid()) {
                        return None;
                    }
                    continue;
                }
                if turning.iter().any(|&t| near(t, 0.0)) || ends.into_iter().any(|t| near(t, ON)) {
                    return None;
                }
                for z in all.points() {
                    // The end of a ring is its start.
                    if e.is_ring() && z.after == 0 {
                        continue;
                    }
                    let t = z.t;
                    let p = g.curve.eval(t);
                    if !half(p) {
                        continue;
                    }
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
        for (i, v) in edge.v.into_iter().enumerate().filter(|(_, v)| v.is_some()) {
            // A vertex can lie beside the end of its curve by its tolerance. The end
            // takes long to work out, so only a vertex close by is worth it.
            let end = || if i == 0 { edge.geom.start() } else { edge.geom.end() };
            let d = b.vertex(v).p.dist(p);
            if d < SAME || d < 100.0 * SAME && end().dist(p) < SAME {
                return Place::Corner(Corner::Old(v.0));
            }
        }
        if let Some(c) = self.known(e, p) {
            return Place::Corner(c);
        }
        Place::Inside(e, t)
    }
}

/// A face on a free-form surface with its boundary laid out in `u` and `v`.
struct OnFree<'b> {
    b: &'b Body,
    f: &'b Face,
    sheet: Sheet<'b>,
    laps: Vec<Vec<Track>>,
    outline: Outline,
}

impl OnFree<'_> {
    /// The way from one stop to the next along a line of constant `d`.
    fn gap(&self, d: usize, from: f64, to: f64) -> f64 {
        let t = self.sheet.period[1 - d];
        if t == 0.0 {
            return to - from;
        }
        (to - from).rem_euclid(t)
    }

    /// The joints between the patches in a closed direction. The first is where
    /// the surface starts.
    fn joints(&self, d: usize) -> &[f64] {
        let (u, v) = self.sheet.s.breaks();
        let all = if d == 0 { u } else { v };
        &all[..all.len() - 1]
    }

    /// A parameter of a closed direction, within the domain. Right next to a
    /// joint it is the joint, since a surface that starts between the two would
    /// have a sliver of a patch at its end.
    fn at_joint(&self, d: usize, a: f64) -> f64 {
        let t = self.sheet.period[d];
        let joints = self.joints(d);
        let near = |j: &&f64| unwrap_near(a - **j, 0.0, t).abs() < 1e-10 * t;
        joints.iter().find(near).copied().unwrap_or(a.rem_euclid(t))
    }

    /// A place in the widest range of a closed direction that neither a loop nor
    /// one of the `covered` ranges reaches. If it can be, this is where the
    /// surface starts already, or else another joint.
    fn clear(&self, d: usize, covered: Vec<(f64, f64)>) -> Option<f64> {
        let t = self.sheet.period[d];
        let mut all = covered;
        for lap in &self.laps {
            let places = lap
                .iter()
                .flat_map(|t| t.at.iter().map(|x| &x.1).chain(&t.round));
            let r = places.fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| {
                (r.0.min(get(*p, d)), r.1.max(get(*p, d)))
            });
            all.push(r);
        }
        if all.is_empty() {
            return Some(0.0);
        }
        for r in &mut all {
            let by = (r.0 / t).floor() * t;
            *r = (r.0 - by, r.1 - by);
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Go round once from the first start, and look for the widest gap.
        let start = all[0].0;
        let mut reach = start;
        let mut best = (0.0, 0.0);
        for turn in [0.0, t] {
            for r in &all {
                let lo = (r.0 + turn).min(start + t);
                if lo - reach > best.0 {
                    best = (lo - reach, 0.5 * (lo + reach));
                }
                reach = reach.max(r.1 + turn);
            }
        }
        let (wide, middle) = best;
        if wide <= 1e-6 * t {
            return None;
        }
        let off = |j: f64| unwrap_near(j - middle, 0.0, t).abs();
        let joints = self.joints(d);
        let good = |j: &f64| off(*j) < 0.35 * wide;
        let first = joints.first().copied().filter(good);
        let near = joints.iter().copied().filter(good);
        let near = near.min_by(|a, b| off(*a).total_cmp(&off(*b)));
        first.or(near).or_else(|| Some(self.at_joint(d, middle)))
    }

    /// Whether a loop that does not run round the surface bounds the face from
    /// outside. Otherwise it is a hole.
    fn encloses(&self, l: usize) -> bool {
        let places: Vec<Vec2> = self.laps[l]
            .iter()
            .flat_map(|t| t.at.iter().map(|x| x.1).chain(t.round.iter().copied()))
            .collect();
        let Some(&o) = places.first() else {
            return false;
        };
        let area: f64 = places.windows(2).map(|w| (w[0] - o).cross(w[1] - o)).sum();
        (area > 0.0) == self.f.sense
    }
}

/// How a whole torus is cut open: along one line round its tube and one round its axis. A
/// line that meets holes ends at a hole and goes on behind it. Only the pieces that are
/// needed to get round are cuts, since any more would cut the face in two.
struct Open {
    /// The angle of the line round the tube, and that of the other one.
    at: [f64; 2],
    /// The pieces of the two lines, in the direction of rising angles. The place where the
    /// lines cross is a [`Place::Pole`].
    pieces: [Vec<(Stop, Stop)>; 2],
}

impl Open {
    /// Looks for two lines. `loops` has places all along each hole that go on from each
    /// other without a jump. `stops` finds where the line on which coordinate `d` is `a`
    /// meets the holes.
    fn new(
        loops: &[Vec<Vec2>],
        stops: &dyn Fn(usize, f64) -> Option<Vec<Stop>>,
        eval: &dyn Fn(Vec2) -> Point,
        inside: &dyn Fn(Vec2) -> bool,
    ) -> Option<Open> {
        // The first line that meets nothing, or else all that are clear about what they meet.
        let lines = |d: usize| {
            let mut all = Vec::new();
            for a in (0..48).map(|k| angle_diff(k as f64 * 2.399963, 0.0)) {
                let Some(mut s) = stops(d, a) else { continue };
                if s.is_empty() {
                    return vec![(a, s)];
                }
                s.sort_by(|a, b| a.s.total_cmp(&b.s));
                all.push((a, s));
            }
            all
        };
        let [tubes, rings] = [lines(0), lines(1)];
        let pairs = tubes.iter().flat_map(|t| rings.iter().map(move |r| (t, r)));
        pairs.take(200).find_map(|(t, r)| Open::along(loops, t, r, eval, inside))
    }

    fn along(
        loops: &[Vec<Vec2>],
        (u, tube): &(f64, Vec<Stop>),
        (v, ring): &(f64, Vec<Stop>),
        eval: &dyn Fn(Vec2) -> Point,
        inside: &dyn Fn(Vec2) -> bool,
    ) -> Option<Open> {
        let at = [*u, *v];
        let place = |d: usize, s: f64| if d == 0 { Vec2::new(*u, s) } else { Vec2::new(s, *v) };
        // The place where a hole meets a line, in the turn in which the hole goes on there.
        let lift = |d: usize, s: &Stop| -> Option<Vec2> {
            let p = place(d, s.s);
            let way = |q: &Vec2| Vec2::new(angle_diff(p.x, q.x), angle_diff(p.y, q.y));
            let near = |x: &&Vec2, y: &&Vec2| way(x).norm().total_cmp(&way(y).norm());
            loops[s.group].iter().min_by(near).map(|q| *q + way(q))
        };
        let turns = |x: f64| (x / TAU).round() as i32;
        let middle = |d: usize, x: &Stop, y: &Stop| {
            let gap = if x.at == y.at { TAU } else { (y.s - x.s).rem_euclid(TAU) };
            place(d, x.s + 0.5 * gap)
        };
        let good = |d: usize, s: &[Stop]| -> Vec<bool> {
            (0..s.len()).map(|i| inside(middle(d, &s[i], &s[(i + 1) % s.len()]))).collect()
        };
        let cross = eval(Vec2::new(*u, *v));
        let cross = |s: f64| Stop { s, p: cross, group: loops.len(), at: Place::Pole };

        // Round the tube first.
        let mut first: Vec<(Stop, Stop)> = Vec::new();
        // The holes on it, and how many turns round the axis they are away from it.
        let mut held: Vec<(usize, i32)> = vec![(loops.len(), 0)];
        let mut crossed = tube.is_empty();
        if tube.is_empty() {
            first.push((cross(*v), cross(*v)));
        } else {
            let lifts: Option<Vec<Vec2>> = tube.iter().map(|s| lift(0, s)).collect();
            let lifts = lifts?;
            let nodes: Vec<(usize, i32)> =
                tube.iter().zip(&lifts).map(|(s, l)| (s.group, turns(s.s - l.y))).collect();
            for i in once_round(&nodes, &good(0, tube), None)? {
                let j = (i + 1) % tube.len();
                for k in [i, j] {
                    let own = (tube[k].group, turns(lifts[k].x - u));
                    match held.iter().find(|h| h.0 == own.0) {
                        Some(h) if h.1 != own.1 => return None,
                        Some(_) => {}
                        None => held.push(own),
                    }
                }
                let (x, y) = (tube[i], tube[j]);
                let far = (v - x.s).rem_euclid(TAU);
                if x.at != y.at && far > (y.s - x.s).rem_euclid(TAU) {
                    first.push((x, y));
                } else {
                    crossed = true;
                    let c = cross(x.s + far);
                    first.extend([(x, c), (c, y)]);
                }
            }
        }

        // Then round the axis, from the first line back to it. All its holes count as one.
        let mut ring = ring.clone();
        if crossed {
            ring.push(cross(*u));
            ring.sort_by(|a, b| a.s.total_cmp(&b.s));
        }
        let node = |s: &Stop| -> Option<(usize, i32)> {
            let away = held.iter().find(|h| h.0 == s.group);
            let group = if away.is_some() { loops.len() } else { s.group };
            let x = if s.group == loops.len() { *u } else { lift(1, s)?.x };
            Some((group, turns(s.s - x) + away.map_or(0, |h| h.1)))
        };
        let nodes: Vec<(usize, i32)> = ring.iter().map(node).collect::<Option<_>>()?;
        let second = once_round(&nodes, &good(1, &ring), Some(loops.len()))?;
        let second: Vec<_> =
            second.into_iter().map(|i| (ring[i], ring[(i + 1) % ring.len()])).collect();

        // Holes and cuts are a net on the torus. What is left of the torus is in one piece,
        // and flat, when there is one cut more than there are knots in the net.
        let mut knots: Vec<usize> =
            first.iter().chain(&second).flat_map(|(x, y)| [x.group, y.group]).collect();
        knots.sort_unstable();
        knots.dedup();
        (first.len() + second.len() == knots.len() + 1)
            .then_some(Open { at, pieces: [first, second] })
    }
}

/// The shortest way once round a closed line. `stops` are the places on it where it meets
/// something, each with the number of the thing and the turn in which that is there. `good`
/// says whether the line is free from each stop to the next one, and the things themselves
/// can be passed. The way starts at the thing `from`, or anywhere. Returns the stops at which
/// the free stretches of the way start.
fn once_round(
    stops: &[(usize, i32)],
    good: &[bool],
    from: Option<usize>,
) -> Option<Vec<usize>> {
    let mut starts: Vec<usize> = stops.iter().map(|s| s.0).collect();
    starts.sort_unstable();
    starts.dedup();
    starts.retain(|&s| from.is_none_or(|f| f == s));
    let ways = starts.into_iter().filter_map(|start| {
        // A thing in a turn, the stretch that led there, and the entry before it.
        let mut came: Vec<((usize, i32), usize, usize)> = vec![((start, 0), 0, 0)];
        let mut i = 0;
        while i < came.len() {
            let (thing, turn) = came[i].0;
            if (thing, turn) == (start, 1) {
                let mut way = Vec::new();
                while i > 0 {
                    way.push(came[i].1);
                    i = came[i].2;
                }
                return Some(way);
            }
            for k in (0..stops.len()).filter(|&k| good[k]) {
                let last = k + 1 == stops.len();
                let (a, b) = (stops[k], stops[(k + 1) % stops.len()]);
                let step = b.1 - a.1 + last as i32;
                for (x, y, step) in [(a.0, b.0, step), (b.0, a.0, -step)] {
                    let next = (y, turn + step);
                    if x == thing && next.1.abs() < 3 && !came.iter().any(|c| c.0 == next) {
                        came.push((next, k, i));
                    }
                }
            }
            i += 1;
        }
        None
    });
    ways.min_by_key(Vec::len)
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

/// Where an edge stops going to one side of a line and turns back, looked for from place to
/// place in steps in which the edge bends only a little. `off` is the distance from the line
/// with its direction.
fn turning(e: &Edge, off: impl Fn(Point) -> (f64, Vec3)) -> Params {
    let g = &e.geom;
    let m = if let Curve::Section(c) = &g.curve { (2 * c.nodes.len()).max(8) } else { 48 };
    let rise = |t: f64| {
        let (p, d) = g.curve.d1(t);
        d.dot(off(p).1)
    };
    let mut out = Params::new();
    let mut a = (g.t0, rise(g.t0));
    let first = a.1;
    for i in 1..=m {
        let t = g.t0 + (g.t1 - g.t0) * i as f64 / m as f64;
        let b = (t, rise(t));
        if a.1 == 0.0 {
            out.push(a.0);
        } else if a.1 * b.1 < 0.0 {
            out.push(find_root(rise, a.0, a.1, b.0, b.1));
        }
        a = b;
    }
    // A ring can turn where it starts.
    if e.is_ring() && first * a.1 <= 0.0 {
        out.push(g.t0);
    }
    out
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
        Surface::Nurbs(_) => {}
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
        Curve::Nurbs(s) => (4 * s.breaks().len()).max(32),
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
