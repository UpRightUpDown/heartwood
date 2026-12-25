//! A body taken apart into plain lists. A test changes one entry of the lists, and the
//! rest stays right.

#![allow(dead_code)]

use heartwood::geom::{Curve, Surface};
use heartwood::math::Frame;
use heartwood::math::Point;
use heartwood::topo::{Body, EdgeGeom, EdgeId, Face, Fin, VertId};
use std::sync::Arc;

/// Edges with their directions.
pub type Chain = Vec<(usize, bool)>;
/// A surface, its sense, and the loops of the face on it.
pub type Sheet = (Surface, bool, Vec<Chain>);

#[derive(Clone, Default)]
pub struct Lists {
    /// Points with their tolerances.
    pub verts: Vec<(Point, f64)>,
    /// The curves, and the numbers of their vertices: two, or none for a ring.
    pub edges: Vec<(EdgeGeom, Vec<usize>)>,
    pub faces: Vec<Sheet>,
}

impl Lists {
    /// The lists of a body from which nothing was removed.
    pub fn of(b: &Body) -> Lists {
        let ends =
            |v: [VertId; 2]| v.iter().filter(|v| v.is_some()).map(|v| v.0 as usize).collect();
        Lists {
            verts: b.vertices().map(|(_, v)| (v.p, v.tol)).collect(),
            edges: b.edges().map(|(_, e)| ((*e.geom).clone(), ends(e.v))).collect(),
            faces: b
                .faces()
                .map(|(_, f)| {
                    let fins = f.loops.iter().map(|l| l.iter().map(|x| (x.edge.0 as usize, x.fwd)));
                    (f.surface.clone(), f.sense, fins.map(|l| l.collect()).collect())
                })
                .collect(),
        }
    }

    pub fn body(&self) -> Body {
        let mut b = Body::new();
        for (p, tol) in &self.verts {
            b.add_vertex_tol(*p, *tol);
        }
        for (g, v) in &self.edges {
            let end = |i: usize| v.get(i).map_or(VertId::NONE, |v| VertId(*v as u32));
            b.add_edge(Arc::new(g.clone()), [end(0), end(1)]);
        }
        for (s, sense, loops) in &self.faces {
            let fin = |x: &(usize, bool)| Fin { edge: EdgeId(x.0 as u32), fwd: x.1 };
            let loops = loops.iter().map(|l| l.iter().map(fin).collect::<Vec<_>>());
            b.add_face(Face::new(s.clone(), *sense, loops));
        }
        b
    }

    /// The same with one change.
    pub fn but(mut self, change: impl FnOnce(&mut Lists)) -> Lists {
        change(&mut self);
        self
    }

    /// The same with all faces turned over.
    pub fn turned(mut self) -> Lists {
        for (_, sense, loops) in &mut self.faces {
            *sense = !*sense;
            for l in loops {
                l.reverse();
                l.iter_mut().for_each(|x| x.1 = !x.1);
            }
        }
        self
    }

    /// Both together, without looking at how they meet.
    pub fn with(mut self, o: Lists) -> Lists {
        let (nv, ne) = (self.verts.len(), self.edges.len());
        self.verts.extend(o.verts);
        let edges = o.edges.into_iter();
        self.edges.extend(edges.map(|(g, v)| (g, v.iter().map(|v| v + nv).collect())));
        self.faces.extend(o.faces.into_iter().map(|(s, sense, mut loops)| {
            loops.iter_mut().flatten().for_each(|x| x.0 += ne);
            (s, sense, loops)
        }));
        self
    }

    /// Gives an edge another curve or range.
    pub fn curve(&mut self, edge: usize, change: impl FnOnce(EdgeGeom) -> (Curve, f64, f64)) {
        let (c, t0, t1) = change(self.edges[edge].0.clone());
        self.edges[edge].0 = EdgeGeom::new(c, t0, t1);
    }
}

/// The two sides of one face as a body of no thickness.
pub fn sheet(b: &Body, face: usize) -> Lists {
    let l = Lists::of(b);
    let front = l.faces[face].clone();
    let used: Vec<usize> = front.2.iter().flatten().map(|x| x.0).collect();
    let mut out = Lists { verts: Vec::new(), edges: Vec::new(), faces: vec![front] };
    let mut names: Vec<usize> = Vec::new();
    for &e in &used {
        let (g, v) = &l.edges[e];
        let v = v.iter().map(|v| {
            let known = names.iter().position(|n| n == v);
            known.unwrap_or_else(|| {
                names.push(*v);
                out.verts.push(l.verts[*v]);
                names.len() - 1
            })
        });
        let v = v.collect();
        out.edges.push((g.clone(), v));
    }
    let new = |e: usize| used.iter().position(|&u| u == e).unwrap();
    out.faces[0].2.iter_mut().flatten().for_each(|x| x.0 = new(x.0));
    let back = out.clone().turned().faces.remove(0);
    out.faces.push(back);
    out
}

/// A ring around the z axis of `f`, whose tube is cut across at some angles. At each
/// angle there is a flat wall across the tube, and `ways` says for each of them whether
/// the round face runs along its circle.
pub fn walled_ring(f: &Frame, major: f64, minor: f64, ways: &[(f64, bool)]) -> Lists {
    let mut out = Lists::default();
    let mut loops = Vec::new();
    for (i, &(angle, fwd)) in ways.iter().enumerate() {
        let (s, c) = heartwood::math::sin_cos(angle);
        let x = f.x * c + f.y * s;
        let g = Frame { o: f.o + x * major, x, y: f.z, z: x.cross(f.z) };
        let circle = EdgeGeom::new(Curve::circle(g, minor), 0.0, std::f64::consts::TAU);
        out.edges.push((circle, vec![]));
        loops.push(vec![(i, fwd)]);
        let wall = Surface::Plane(if fwd { g.flipped() } else { g });
        out.faces.push((wall, true, vec![vec![(i, !fwd)]]));
    }
    out.faces.push((Surface::Torus { f: *f, major, minor }, true, loops));
    out
}
