//! What a plane cuts out of a solid, and the parts on both sides of it.

use super::{RelateError, check};
use crate::TOL;
use crate::boolean::BooleanError;
use crate::boolean::plane::{Side, halves, outlines};
use crate::geom::{Curve, Surface};
use crate::mass::face_mass;
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, atan2, vec::vec2};
use crate::sweep::{Profile, Turn};
use crate::topo::chart::Under;
use crate::topo::{Body, EdgeGeom, Face, FaceId, Fin, VertId};
use std::sync::Arc;

/// A curve of the outline of a section.
#[derive(Clone, Debug)]
pub struct SectionCurve {
    /// The exact curve and its range of parameters.
    pub geom: Arc<EdgeGeom>,
    /// Whether the outline runs along the curve or against it.
    pub fwd: bool,
    /// The face of the solid that the plane cuts here. Where the plane runs along an
    /// edge, it is the face below the edge.
    pub face: FaceId,
}

impl SectionCurve {
    /// Where the outline enters the curve and where it leaves it.
    pub fn ends(&self) -> [Point; 2] {
        let (a, b) = (self.geom.start(), self.geom.end());
        if self.fwd { [a, b] } else { [b, a] }
    }
}

/// A closed chain of curves. The solid is on its left, seen against the normal of
/// the plane, so outer boundaries run counter-clockwise and holes clockwise.
#[derive(Clone, Debug)]
pub struct Outline {
    pub curves: Vec<SectionCurve>,
    pub hole: bool,
}

/// What a plane cuts out of a solid.
#[derive(Clone, Debug)]
pub struct Section {
    /// Lies in the plane, with `z` along its normal.
    pub frame: Frame,
    /// Every outer boundary is followed by its holes. None where the plane misses the
    /// solid.
    pub outlines: Vec<Outline>,
    /// The section as a single face.
    sheet: Body,
}

/// The parts of a solid on the two sides of a plane. Either can be empty, or have
/// several separate lumps.
#[derive(Clone, Debug)]
pub struct Parts {
    /// Against the normal of the plane.
    pub below: Body,
    /// On the side of its normal.
    pub above: Body,
}

/// The frame of the plane through `o` with the normal `n`, next to a body.
fn plane(b: &Body, o: Point, n: Vec3) -> Result<Frame, RelateError> {
    check(b)?;
    if !(o.is_finite() && n.is_finite()) {
        return Err(RelateError::BadNumber);
    }
    // First to about unit length, as the square of a long or short one has no place.
    let z = (n / n.abs().max_elem()).try_unit().ok_or(RelateError::NoNormal)?;
    // A point of the plane close to the body, for accuracy.
    let c = b.bbox().center();
    // The sum of the three products can be beyond the largest number, and infinity times
    // a nought is no number. Any plane this far away has the body on the same side.
    const FARTHEST: f64 = 0.5 * f64::MAX;
    let away = (c - o).dot(z).clamp(-FARTHEST, FARTHEST);
    Ok(Frame::from_z(c - z * away, z))
}

/// How far a box reaches below and above the plane of a frame.
fn heights(b: &Aabb, f: &Frame) -> (f64, f64) {
    let (m, h) = ((b.center() - f.o).dot(f.z), 0.5 * b.size().dot(f.z.abs()));
    (m - h, m + h)
}

/// Cuts a solid with the plane through `o` with the normal `n`, which can have any
/// length.
///
/// Where the plane lies in a face, runs along an edge or passes through a vertex,
/// the section is that of the solid right below it, on the side against the normal.
/// So a plane in the top of a block gives the top, and one in the bottom gives
/// nothing. For what is right above, turn the normal around. A plane that only
/// touches a solid gives nothing.
///
/// ```
/// use heartwood::math::{Frame, Vec3, vec::vec3};
/// use heartwood::primitives::cylinder;
/// use heartwood::relate::section;
/// use heartwood::sweep::extrude;
///
/// let rod = cylinder(&Frame::WORLD, 2.0, 10.0);
/// let cut = section(&rod, vec3(0.0, 0.0, 5.0), Vec3::Z)?;
/// assert!((cut.area() - 4.0 * std::f64::consts::PI).abs() < 1e-12);
/// let disc = extrude(&cut.profile()?, Vec3::Z)?;
/// assert_eq!(disc.face_count(), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn section(b: &Body, o: Point, n: Vec3) -> Result<Section, RelateError> {
    let frame = plane(b, o, n)?;
    let (low, high) = heights(&b.bbox(), &frame);
    let mut out = Section { frame, outlines: Vec::new(), sheet: Body::new() };
    if low >= -TOL || high < -TOL {
        return Ok(out);
    }
    for careful in [false, true] {
        let loops = outlines(b, &frame, careful).map_err(RelateError::Cut)?;
        // Outlines that bound nothing are a sign that a curve was judged wrongly.
        if out.fill(loops) {
            return Ok(out);
        }
    }
    Err(RelateError::Cut(BooleanError::Open))
}

impl Section {
    /// Sorts closed curves into regions. Returns false when they bound none.
    fn fill(&mut self, loops: Vec<Vec<Side>>) -> bool {
        if loops.is_empty() {
            return true;
        }
        // The section as a face, which knows its area and which loops go together.
        let mut sheet = Body::new();
        let mut fins: Vec<Vec<Fin>> = Vec::with_capacity(loops.len());
        for l in &loops {
            let edge = |(g, fwd, _): &Side| Fin {
                edge: sheet.add_edge(g.clone(), [VertId::NONE; 2]),
                fwd: *fwd,
            };
            fins.push(l.iter().map(edge).collect());
        }
        let face = sheet.add_face(Face::new(Surface::Plane(self.frame), true, fins));
        let chart = sheet.chart(face);
        let Some(groups) = chart.regions() else { return false };
        // The largest boxes first, and the outer boundary before all of them. It has the
        // largest one as a rule, but a box can be larger than its loop.
        let size = |i: usize| chart.loops[i].bbox.diagonal();
        let mut order: Vec<usize> = (0..loops.len()).collect();
        order.sort_by(|&i, &j| {
            groups[i].cmp(&groups[j]).then(size(j).total_cmp(&size(i))).then(i.cmp(&j))
        });
        let mut loops: Vec<_> = loops.into_iter().map(Some).collect();
        for region in order.chunk_by_mut(|&i, &j| groups[i] == groups[j]) {
            if region.len() > 1 {
                let outer = region.iter().position(|&i| chart.under(i) == Some(Under::Nothing));
                let Some(k) = outer else { return false };
                region[..=k].rotate_right(1);
            }
            for (k, &mut i) in region.iter_mut().enumerate() {
                let curves = loops[i].take().into_iter().flatten();
                let curves = curves.map(|(geom, fwd, face)| SectionCurve { geom, fwd, face });
                self.outlines.push(Outline { curves: curves.collect(), hole: k > 0 });
            }
        }
        self.sheet = sheet;
        true
    }

    /// The area, which is worked out when it is first asked for.
    pub fn area(&self) -> f64 {
        // The sum of nothing is -0.
        self.sheet.faces().map(|f| face_mass(&self.sheet, f.0).area).sum::<f64>() + 0.0
    }
}

/// Cuts a solid in two along the plane through `o` with the normal `n`. A plane that
/// misses the solid, or only touches it, leaves it as it is on its side.
pub fn split(b: &Body, o: Point, n: Vec3) -> Result<Parts, RelateError> {
    let frame = plane(b, o, n)?;
    let (low, high) = heights(&b.bbox(), &frame);
    if low >= -TOL {
        return Ok(Parts { below: Body::new(), above: b.clone() });
    }
    if high <= TOL {
        return Ok(Parts { below: b.clone(), above: Body::new() });
    }
    let (below, above) = halves(b, &frame).map_err(RelateError::Cut)?;
    Ok(Parts { below, above })
}

impl Section {
    /// Whether the plane misses the solid.
    pub fn is_empty(&self) -> bool {
        self.outlines.is_empty()
    }

    /// The section as a profile, which can be extruded, turned or moved along a path.
    /// A profile holds lines, circles and ellipses. A section with any other curve is
    /// refused, and its curves are still there as they are.
    pub fn profile(&self) -> Result<Profile, RelateError> {
        let f = &self.frame;
        let flat = |p: Point| vec2((p - f.o).dot(f.x), (p - f.o).dot(f.y));
        let along = |d: Vec3| vec2(d.dot(f.x), d.dot(f.y));
        let mut draw = Profile::on(*f);
        for l in &self.outlines {
            let ends: Vec<Vec2> = l.curves.iter().map(|c| flat(c.ends()[0])).collect();
            let Some(&first) = ends.first() else { continue };
            draw.move_to(first);
            for (i, c) in l.curves.iter().enumerate() {
                let to = ends[(i + 1) % ends.len()];
                // The curve runs around its own normal to the left.
                let turn = |g: &Frame| {
                    if (g.z.dot(f.z) > 0.0) == c.fwd { Turn::Left } else { Turn::Right }
                };
                match &c.geom.curve {
                    Curve::Line { .. } => draw.line_to(to),
                    Curve::Circle { f: g, .. } => draw.arc_to(flat(g.o), to, turn(g)),
                    Curve::Ellipse { f: g, a, b } => {
                        let x = along(g.x);
                        let tilt = atan2(x.y, x.x);
                        draw.ellipse_arc_to(flat(g.o), (*a, *b), tilt, to, turn(g))
                    }
                    _ => return Err(RelateError::Curve(c.face)),
                };
            }
            draw.close();
        }
        draw.build().map_err(RelateError::Profile)
    }
}
