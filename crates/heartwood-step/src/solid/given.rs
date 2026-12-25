//! Solids whose edges and faces come from somewhere else than a STEP file.
//!
//! A reader of another format fills in a [`Given`], and [`sew`] does with it what
//! the STEP reader does with its own: seams go, faces on creased surfaces are
//! cut into smooth ones, and every edge is made to lie on both of its faces.

use super::{Made, NONE, RawFace, Shape, Slots, Solid, Use, attempts};
use crate::error::{ErrorKind, StepError};
use crate::geometry::{Geometry, extrusion, revolution};
use crate::part21::{File, Result};
use heartwood::Body;
use heartwood::geom::Curve;
use heartwood::math::{Frame, Point, Vec3};
use std::cell::Cell;

pub use super::{CHECK_TOL, MAX_GAP};
pub use crate::geometry::SurfaceIn;
pub use crate::sweep::Sweep;
pub use crate::verify::verify;

/// The surface that a curve sweeps along a direction, with the normal that is the
/// curve's direction times `d`. A plane or cylinder comes out as such.
pub fn extruded(profile: Curve, d: Vec3) -> std::result::Result<SurfaceIn, &'static str> {
    let d = d.try_unit().ok_or("the direction of the sweep has no length")?;
    if let Some(s) = extrusion(&profile, d) {
        return Ok(s);
    }
    if profile.plane().is_some_and(|(_, n)| n.dot(d).abs() < 1e-9) {
        return Err("a flat curve swept within its own plane is no surface");
    }
    if matches!(profile, Curve::Line { .. }) {
        return Err("a line swept along itself is no surface");
    }
    Ok(SurfaceIn::Swept(Sweep::Along { profile, d }))
}

/// The surface that a curve sweeps about the z axis of a frame, with the normal
/// that is the direction of the motion times that of the curve.
pub fn revolved(profile: Curve, axis: Frame) -> std::result::Result<SurfaceIn, &'static str> {
    if let Some(s) = revolution(&profile, &axis) {
        return Ok(s);
    }
    if matches!(&profile, Curve::Line { d, .. } if d.cross(axis.z).norm() < 1e-9) {
        return Err("a line turned about itself is no surface");
    }
    Ok(SurfaceIn::Swept(Sweep::About { profile, axis }))
}

/// An edge from one corner to another. A closed edge has one corner twice, also
/// if nothing else needs that corner.
#[derive(Clone, Debug)]
pub struct GivenEdge {
    /// A number of the caller's choice, which errors name.
    pub id: u64,
    /// It may be longer than the edge.
    pub curve: Curve,
    /// The edge runs in the direction of its curve.
    pub along: bool,
    /// Indices into [`Given::corners`].
    pub ends: [u32; 2],
}

/// A face with its loops. Seen from outside, the face lies to the left of them.
pub struct GivenFace {
    pub id: u64,
    pub surface: SurfaceIn,
    /// The outward normal is that of the surface.
    pub outward: bool,
    /// For each loop the edges, as indices into [`Given::edges`], and whether
    /// the loop runs from the first end of the edge to the second.
    pub loops: Vec<Vec<(u32, bool)>>,
}

/// The faces of one connected piece of the boundary.
#[derive(Default)]
pub struct GivenShell {
    pub faces: Vec<GivenFace>,
    /// It is the inner boundary around a hollow.
    pub hollow: bool,
}

/// A solid in millimetres.
#[derive(Default)]
pub struct Given {
    pub id: u64,
    pub corners: Vec<Point>,
    pub edges: Vec<GivenEdge>,
    pub shells: Vec<GivenShell>,
}

/// What became of a solid.
#[derive(Debug)]
pub struct Sewn {
    pub body: Body,
    /// What had to be put right.
    pub notes: Vec<StepError>,
    /// The largest distance of an edge from one of its faces.
    pub off: f64,
    /// For each face of the body the number of the face that it comes from.
    pub from: Vec<u64>,
}

/// Makes a body of faces and edges. Refuses with the number of the edge or face
/// that is at fault.
pub fn sew(g: &Given) -> std::result::Result<Sewn, StepError> {
    let edges = g.edges.iter().map(|e| e.id);
    let faces = g.shells.iter().flat_map(|s| &s.faces).map(|f| f.id);
    let file = File::bare(edges.chain(faces).chain([g.id]).collect());
    let budget = Cell::new(usize::MAX);
    let geo = Geometry::new(&file, 1.0, 1.0, &budget);
    let e = geo.get(g.id)?;
    let made = attempts(&geo, &mut Slots::new(0), e, &|s| s.take(g))?;
    let Made { body, notes, off, from, .. } = made;
    Ok(Sewn { body, notes, off, from })
}

impl Solid<'_, '_, '_> {
    fn take(&mut self, g: &Given) -> Result<()> {
        for p in &g.corners {
            self.add_vertex(*p);
        }
        let wrong = |id: u64| {
            StepError::new(ErrorKind::Missing, 0, "a corner or edge does not exist").entity(id)
        };
        let mut same = Vec::with_capacity(g.edges.len());
        for e in &g.edges {
            let [a, b] = e.ends;
            if a.max(b) as usize >= g.corners.len() || a.max(b) == NONE {
                return Err(wrong(e.id));
            }
            let at = self.geo.get(e.id)?;
            let (edge, fwd) = self.edge_between(at, a, b, e.curve.clone(), e.along)?;
            self.edges.push(edge);
            same.push(fwd);
        }
        for shell in &g.shells {
            for f in &shell.faces {
                let mut loops = Vec::with_capacity(f.loops.len());
                for l in &f.loops {
                    let mut out = Vec::with_capacity(l.len());
                    for &(edge, fwd) in l {
                        let &same = same.get(edge as usize).ok_or_else(|| wrong(f.id))?;
                        if !matches!(self.edges[edge as usize].shape, Shape::Gone) {
                            out.push(Use { edge, fwd: fwd == same });
                        }
                    }
                    if !out.is_empty() {
                        loops.push(out);
                    }
                }
                self.raw.push(RawFace {
                    id: f.id,
                    surface: f.surface.clone(),
                    keep: f.outward,
                    loops,
                    hollow: shell.hollow,
                });
            }
            self.shells.push(self.raw.len());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::geom::Surface;
    use heartwood::mass::volume;
    use heartwood::math::vec::vec3;

    /// A cylinder as files have it: with a seam and a corner on it.
    fn cylinder(f: &Frame, r: f64, h: f64) -> Given {
        let top = f.at(f.o + f.z * h);
        let corners = vec![f.o + f.x * r, top.o + f.x * r];
        let edge = |id, curve, ends| GivenEdge { id, curve, along: true, ends };
        let edges = vec![
            edge(1, Curve::Circle { f: *f, r }, [0, 0]),
            edge(2, Curve::Circle { f: top, r }, [1, 1]),
            edge(3, Curve::line(corners[0], corners[1]), [0, 1]),
        ];
        let face = |id, surface, outward, l: &[(u32, bool)]| GivenFace {
            id,
            surface: SurfaceIn::Exact { surface, same: true },
            outward,
            loops: vec![l.to_vec()],
        };
        let side = [(0, true), (2, true), (1, false), (2, false)];
        let faces = vec![
            face(4, Surface::Plane(*f), false, &[(0, false)]),
            face(5, Surface::Plane(top), true, &[(1, true)]),
            face(6, Surface::Cylinder { f: *f, r }, true, &side),
        ];
        Given { id: 7, corners, edges, shells: vec![GivenShell { faces, hollow: false }] }
    }

    #[test]
    fn a_seam_goes_and_faces_keep_their_numbers() {
        let turned = Frame::from_zx(vec3(3e4, -2.0, 7.0), vec3(1.0, 2.0, 3.0), vec3(1.0, 0.0, 0.0));
        for f in [Frame::WORLD, turned] {
            let s = sew(&cylinder(&f, 2.0, 5.0)).unwrap();
            assert_eq!(s.from, [4, 5, 6]);
            assert_eq!((s.body.face_count(), s.notes.len()), (3, 0));
            assert!((volume(&s.body) / (20.0 * std::f64::consts::PI) - 1.0).abs() < 1e-12);
            verify(&s.body, s.off).unwrap();
        }
    }

    #[test]
    fn faults_name_their_edge_or_face() {
        let mut g = cylinder(&Frame::WORLD, 2.0, 5.0);
        g.shells[0].faces[1].loops[0][0].0 = 9;
        assert_eq!(sew(&g).unwrap_err().instance(), Some(5));
        let mut g = cylinder(&Frame::WORLD, 2.0, 5.0);
        g.edges[1].ends[0] = 9;
        assert_eq!(sew(&g).unwrap_err().instance(), Some(2));
        let mut g = cylinder(&Frame::WORLD, 2.0, 5.0);
        g.shells[0].faces.pop();
        assert_eq!(sew(&g).unwrap_err().kind(), ErrorKind::Topology);
    }
}
