//! The walls between the sections of a sweep, put together into a body.
//!
//! The walls form a grid: a column for each segment of the profile, a layer for
//! each stretch between two sections. Neighbours on one plane, cylinder or cone
//! become one face, and two edges on one line or circle become one edge where
//! nothing else ends between them.

use super::carrier::Wall;
use super::profile::{EXACT, Wire};
use super::section::{arc, fin, line, regions};
use crate::geom::{Curve, Surface};
use crate::math::{Frame, Point};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, Fin, Loop, VertId};
use std::f64::consts::TAU;
use std::sync::Arc;

const NONE: u32 = u32::MAX;

/// What closes one end of a sweep.
#[derive(Clone, Copy, Debug)]
pub(super) enum End {
    /// A flat face, with `z` along the sweep.
    Cap(Frame),
    /// All walls run together in one point.
    Apex(Point),
    /// The sweep goes on at its other end.
    Joined,
}

pub(super) struct Grid<'a> {
    /// The wires of every section, as ranges of columns.
    pub wires: &'a [Wire],
    /// Layer after layer.
    pub walls: Vec<Wall>,
    pub ends: [End; 2],
    /// A length that no wall exceeds, for telling whether two planes are one.
    pub size: f64,
}

/// The curves of a grid. A section is given by its number, a layer by that of
/// the section below it.
pub(super) struct Shape<C, R, P> {
    /// The corner at the start of a segment in a section.
    pub corner: C,
    /// The edge of a segment in a section, between two points.
    pub rim: R,
    /// The edge between the corners at the start of a segment, upwards.
    pub post: P,
}

/// An edge before it goes into the body.
struct Proto {
    ends: [u32; 2],
    g: Option<EdgeGeom>,
    /// The edge that this one became a part of.
    part_of: u32,
}

impl Grid<'_> {
    /// `rings` says whether a column is a wire of its own without a corner.
    pub fn assemble<C, R, P>(&self, rings: &[bool], shape: &Shape<C, R, P>) -> Body
    where
        C: Fn(usize, usize) -> Point,
        R: Fn(usize, usize, Point, Point) -> EdgeGeom,
        P: Fn(usize, usize, Point, Point) -> EdgeGeom,
    {
        let n = rings.len();
        let m = self.walls.len() / n;
        let closed = matches!(self.ends[0], End::Joined);
        let sections = if closed { m } else { m + 1 };
        let at = |j: usize| if closed { j % m } else { j };
        let apex = |j: usize| match (j, &self.ends) {
            (0, [End::Apex(p), _]) => Some((0, *p)),
            (j, [_, End::Apex(p)]) if j == m => Some((1, *p)),
            _ => None,
        };
        let (mut next, mut prev) = (vec![0; n], vec![0; n]);
        for w in self.wires {
            for k in w.range() {
                next[k] = w.next(k);
                prev[w.next(k)] = k;
            }
        }
        // Which walls belong to one face, and which edges that leaves.
        let same = |a: usize, b: usize| one_surface(&self.walls[a], &self.walls[b], self.size);
        let mut face: Vec<u32> = (0..self.walls.len() as u32).collect();
        let mut rims = vec![true; sections * n];
        let mut posts = vec![true; m * n];
        for i in 0..m {
            for k in 0..n {
                let here = i * n + k;
                if closed || i > 0 {
                    let below = if i > 0 { here - n } else { (m - 1) * n + k };
                    // A single layer that closes is one smooth wall.
                    rims[here] = below != here && !same(below, here);
                    if !rims[here] {
                        unite(&mut face, below, here);
                    }
                }
                let beside = i * n + prev[k];
                posts[here] = !rings[k] && !same(beside, here);
                if !posts[here] && !rings[k] {
                    unite(&mut face, beside, here);
                }
            }
        }
        // Corners by number. An apex is one corner for all columns.
        let corner = |j: usize, k: usize| match apex(j) {
            Some((i, _)) => (sections * n + i) as u32,
            None if rings[k] => NONE,
            None => (at(j) * n + k) as u32,
        };
        let place = |v: u32| match v as usize {
            i if i >= sections * n => match self.ends[i - sections * n] {
                End::Apex(p) => p,
                _ => unreachable!("only an apex has such a number"),
            },
            i => (shape.corner)(i / n, i % n),
        };
        let mut protos: Vec<Proto> = Vec::with_capacity((sections + m) * n);
        let mut touching = vec![[NONE; 4]; sections * n + 2];
        let mut degree = vec![0u32; sections * n + 2];
        let mut add = |live: bool, ends: [u32; 2], g: &dyn Fn(Point, Point) -> EdgeGeom| {
            let i = protos.len() as u32;
            let g = live.then(|| {
                let [p, q] = ends.map(|v| if v == NONE { Point::ZERO } else { place(v) });
                g(p, q)
            });
            for v in ends.into_iter().filter(|&v| g.is_some() && v != NONE) {
                let v = v as usize;
                if degree[v] < 4 {
                    touching[v][degree[v] as usize] = i;
                }
                degree[v] += 1;
            }
            protos.push(Proto { ends, g, part_of: NONE });
        };
        for j in 0..sections {
            for k in 0..n {
                let live = rims[j * n + k] && apex(j).is_none();
                let ends = [corner(j, k), corner(j, next[k])];
                add(live, ends, &|p, q| (shape.rim)(j, k, p, q));
            }
        }
        for i in 0..m {
            for k in 0..n {
                let ends = [corner(i, k), corner(i + 1, k)];
                add(posts[i * n + k], ends, &|p, q| (shape.post)(i, k, p, q));
            }
        }
        for v in 0..degree.len() {
            if degree[v] == 2 {
                go_on(&mut protos, v as u32, touching[v], &mut degree);
            }
        }

        // From here on the body itself.
        let mut b = Body::new();
        let mut verts = vec![VertId::NONE; degree.len()];
        for (v, id) in verts.iter_mut().enumerate().filter(|(v, _)| degree[*v] > 0) {
            *id = b.add_vertex(place(v as u32));
        }
        let vert = |v: u32| if v == NONE { VertId::NONE } else { verts[v as usize] };
        let edges: Vec<EdgeId> = protos
            .iter_mut()
            .map(|p| match p.g.take() {
                Some(g) if p.part_of == NONE => b.add_edge(Arc::new(g), p.ends.map(vert)),
                _ => EdgeId::NONE,
            })
            .collect();
        let rim = |j: usize, k: usize| edges[at(j) * n + k];
        let post = |i: usize, k: usize| edges[(sections + i) * n + k];

        // Every wall has four sides, in the order of its loop.
        let side = |s: usize| {
            let (i, k) = (s / 4 / n, s / 4 % n);
            match s % 4 {
                0 => (rim(i, k), true),
                1 => (post(i, next[k]), true),
                2 => (rim(i + 1, k), false),
                _ => (post(i, k), false),
            }
        };
        // The side after `s` around the face.
        let after = |s: usize| {
            let mut s = s / 4 * 4 + (s + 1) % 4;
            loop {
                let (cell, i, k) = (s / 4, s / 4 / n, s / 4 % n);
                let across = match s % 4 {
                    0 if !rims[i * n + k] => {
                        Some(if i > 0 { cell - n } else { (m - 1) * n + k } * 4 + 2)
                    }
                    2 if (closed || i + 1 < m) && !rims[at(i + 1) * n + k] => {
                        Some((at(i + 1) * n + k) * 4)
                    }
                    1 if !posts[i * n + next[k]] => Some((i * n + next[k]) * 4 + 3),
                    3 if !posts[cell] => Some((i * n + prev[k]) * 4 + 1),
                    // Nothing to follow where the walls run into an apex.
                    0 if apex(i).is_some() => None,
                    2 if apex(i + 1).is_some() => None,
                    _ => return s,
                };
                let t = across.unwrap_or(s);
                s = t / 4 * 4 + (t + 1) % 4;
            }
        };
        let mut done = vec![false; 4 * m * n];
        let mut loops: Vec<(u32, Loop)> = Vec::with_capacity(m * n);
        let mut fins: Vec<Fin> = Vec::new();
        for s in 0..4 * m * n {
            let (i, k) = (s / 4 / n, s / 4 % n);
            let root = find(&mut face, s as u32 / 4);
            if rings[k] {
                let bare = s % 4 % 2 == 1 || side(s).0.is_none();
                if !bare {
                    let (e, fwd) = side(s);
                    loops.push((root, Loop::from(&[fin(e, fwd)][..])));
                }
                continue;
            }
            let gone = match s % 4 {
                0 => !rims[i * n + k] || apex(i).is_some(),
                1 => !posts[i * n + next[k]],
                2 => ((closed || i + 1 < m) && !rims[at(i + 1) * n + k]) || apex(i + 1).is_some(),
                _ => !posts[i * n + k],
            };
            if done[s] || gone {
                continue;
            }
            fins.clear();
            let mut t = s;
            while !done[t] {
                done[t] = true;
                let (e, fwd) = side(t);
                if e.is_some() {
                    fins.push(fin(e, fwd));
                }
                t = after(t);
            }
            loops.push((root, Loop::from(&fins[..])));
        }
        loops.sort_by_key(|l| l.0);
        let mut rest = &loops[..];
        for cell in 0..self.walls.len() as u32 {
            if find(&mut face, cell) != cell {
                continue;
            }
            // A wall that closes both ways has no loops.
            let (own, others) = rest.split_at(rest.partition_point(|l| l.0 <= cell));
            let (surface, sense) = self.walls[cell as usize].clone();
            b.add_face(Face::with_loops(surface, sense, own.iter().map(|l| l.1.clone())));
            rest = others;
        }
        for (j, end) in [(0, &self.ends[0]), (m, &self.ends[1])] {
            let End::Cap(plane) = end else { continue };
            for region in regions(self.wires) {
                let around = region.iter().map(|w| {
                    let live = w.range().map(|k| rim(j, k)).filter(|e| e.is_some());
                    let mut fins: Vec<Fin> = live.map(|e| fin(e, j > 0)).collect();
                    if j == 0 {
                        fins.reverse();
                    }
                    Loop::from(&fins[..])
                });
                let plane = if j == 0 { plane.flipped() } else { *plane };
                b.add_face(Face::with_loops(Surface::Plane(plane), true, around));
            }
        }
        b
    }
}

/// Makes the two edges at a corner into one if they are one curve.
fn go_on(protos: &mut [Proto], v: u32, touching: [u32; 4], degree: &mut [u32]) {
    let whole = |mut e: u32, protos: &[Proto]| {
        while protos[e as usize].part_of != NONE {
            e = protos[e as usize].part_of;
        }
        e as usize
    };
    let (e, f) = (whole(touching[0], protos), whole(touching[1], protos));
    let (Some(p), Some(q)) = (&protos[e].g, &protos[f].g) else { return };
    if e == f {
        // The curve closes here. It is an edge without a corner if it is smooth.
        let smooth = match &p.curve {
            Curve::Circle { .. } | Curve::Ellipse { .. } => p.t1 - p.t0 == TAU,
            Curve::Nurbs(c) => c.is_closed(),
            _ => false,
        };
        if smooth {
            protos[e].ends = [NONE; 2];
            degree[v as usize] = 0;
        }
        return;
    }
    let (i, j) = ((protos[e].ends[1] == v) as usize, (protos[f].ends[1] == v) as usize);
    let Some(g) = as_one((p, i), (q, j)) else { return };
    protos[e].ends[i] = protos[f].ends[1 - j];
    protos[e].g = Some(g);
    protos[f].part_of = e as u32;
    degree[v as usize] = 0;
}

/// Two edges that meet at the given ends as one that runs the way of the first,
/// if both are on one line, or follow each other on one circle or ellipse.
fn as_one((p, i): (&EdgeGeom, usize), (q, j): (&EdgeGeom, usize)) -> Option<EdgeGeom> {
    if let (Curve::Line { .. }, Curve::Line { .. }) = (&p.curve, &q.curve) {
        let ends = |g: &EdgeGeom| [g.start(), g.end()];
        let (from, mid, to) = (ends(p)[1 - i], ends(p)[i], ends(q)[1 - j]);
        let d = to - from;
        let on = (mid - from).cross(d).norm() <= EXACT * d.norm();
        let on = on && (mid - from).dot(to - mid) > 0.0;
        return on.then(|| if i == 1 { line(from, to) } else { line(to, from) });
    }
    if i == j {
        return None;
    }
    let (a, b) = if i == 1 { (p, q) } else { (q, p) };
    let turn = a.t1 - a.t0 + b.t1 - b.t0;
    let turn = if (turn - TAU).abs() < 1e-9 { TAU } else { turn };
    let near = |f: &Frame, g: &Frame, r: f64| {
        f.o.dist(g.o) <= EXACT && f.z.dot(g.z) > 0.0 && f.z.cross(g.z).norm() * r <= EXACT
    };
    match (&a.curve, &b.curve) {
        (&Curve::Circle { f, r }, &Curve::Circle { f: g, r: q })
            if near(&f, &g, r) && (r - q).abs() <= EXACT && a.t0 == 0.0 && turn <= TAU =>
        {
            Some(arc(f, r, turn, a.start(), b.end()))
        }
        (&Curve::Ellipse { f, a: x, b: y }, &Curve::Ellipse { f: g, a: u, b: v })
            if near(&f, &g, x)
                && (f.x - g.x).norm() * x <= EXACT
                && (x - u).abs().max((y - v).abs()) <= EXACT
                && turn <= TAU =>
        {
            Some(EdgeGeom::new(a.curve.clone(), a.t0, a.t0 + turn))
        }
        _ => None,
    }
}

fn find(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

fn unite(up: &mut [u32], a: usize, b: usize) {
    let (a, b) = (find(up, a as u32), find(up, b as u32));
    up[a.max(b) as usize] = a.min(b);
}

/// Whether two walls lie on one plane, cylinder or cone with the solid on the
/// same side.
fn one_surface((a, s): &Wall, (b, t): &Wall, size: f64) -> bool {
    if s != t {
        return false;
    }
    let apart = |f: &Frame, g: &Frame| f.z.cross(g.z).norm() * size;
    let off_axis = |f: &Frame, p: Point| (p - f.o).reject(f.z).norm();
    match (a, b) {
        (Surface::Plane(f), Surface::Plane(g)) => {
            f.z.dot(g.z) > 0.0 && apart(f, g) <= EXACT && (g.o - f.o).dot(f.z).abs() <= EXACT
        }
        (Surface::Cylinder { f, r }, Surface::Cylinder { f: g, r: q }) => {
            apart(f, g) <= EXACT && off_axis(f, g.o) <= EXACT && (r - q).abs() <= EXACT
        }
        (&Surface::Cone { f, r, sin, cos }, &Surface::Cone { f: g, r: q, sin: u, .. }) => {
            let at = r + (g.o - f.o).dot(f.z) * sin / cos;
            f.z.dot(g.z) > 0.0
                && apart(&f, &g) <= EXACT
                && off_axis(&f, g.o) <= EXACT
                && (at - q).abs() <= EXACT
                && (sin - u).abs() * size <= EXACT
        }
        _ => false,
    }
}
