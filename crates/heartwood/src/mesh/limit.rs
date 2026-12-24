//! What a mesh may ask for. Tolerances that are too small by a few zeros would
//! otherwise take for ever or use up all memory.

use super::MeshOptions;
use crate::geom::curve::arc_step;
use crate::geom::{Curve, Free, Surface};
use crate::math::{Aabb, vec::vec2};
use crate::topo::{Body, EdgeGeom, Face, FaceId};
use std::fmt;

/// The largest number of points that a mesh may have.
pub const MOST_POINTS: f64 = if cfg!(target_pointer_width = "32") { 5e6 } else { 5e7 };

/// Why a body was not meshed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MeshError {
    /// A tolerance is zero, negative or not a number.
    Options,
    /// Curves cannot be split this finely. For this body the chord and the angle
    /// have to be at least this large.
    TooFine { chord: f64, angle: f64 },
    /// The mesh would have about this many points, more than [`MOST_POINTS`].
    TooLarge(f64),
    /// The body is not [closed](Body::is_closed).
    NotSolid,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            MeshError::Options => {
                write!(f, "the chord and angle of a mesh must be positive numbers")
            }
            MeshError::TooFine { chord, angle } => write!(
                f,
                "the mesh is too fine for a body with curves this large; \
                 the chord must be at least {chord:.1e} and the angle at least {angle:e}"
            ),
            MeshError::TooLarge(n) => write!(
                f,
                "the mesh would have about {:.0} million points; use a larger chord or angle",
                n / 1e6
            ),
            MeshError::NotSolid => write!(f, "the body is not closed: a face is missing"),
        }
    }
}
impl std::error::Error for MeshError {}

/// Whether [`mesh`](super::mesh) would accept these options.
pub fn check(body: &Body, opt: &MeshOptions) -> Result<(), MeshError> {
    let edges = body.edges().map(|(_, e)| edge_radius(&e.geom));
    let faces = body.faces().map(|(_, f)| match &f.surface {
        Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
        Surface::Torus { major, minor, .. } => major + minor,
        Surface::Cone { f: axis, .. } => {
            let ends = f.fins().flat_map(|x| {
                let g = &body.edge(x.edge).geom;
                [g.start(), g.mid(), g.end()]
            });
            ends.map(|p| axis.radial(p - axis.o).0).fold(0.0, f64::max)
        }
        _ => 0.0,
    });
    allow(opt, edges.chain(faces).fold(0.0, f64::max), || points(body, opt))
}

/// Whether an edge can be drawn with these options.
pub(super) fn check_edge(g: &EdgeGeom, opt: &MeshOptions) -> Result<(), MeshError> {
    allow(opt, edge_radius(g), || edge_points(g, opt))
}

/// The radius of a circle, and 0 for other curves, which are split as finely as
/// they have to be.
fn edge_radius(g: &EdgeGeom) -> f64 {
    if let Curve::Circle { r, .. } = g.curve { r } else { 0.0 }
}

/// [`arc_step`] makes no steps smaller than this. When the chord asks for more, the
/// mesher keeps adding points that cannot help, for minutes.
const LEAST_ANGLE: f64 = 1e-4;

fn allow(opt: &MeshOptions, radius: f64, points: impl FnOnce() -> f64) -> Result<(), MeshError> {
    if !(opt.chord > 0.0 && opt.chord.is_finite() && opt.angle > 0.0 && opt.angle.is_finite()) {
        return Err(MeshError::Options);
    }
    // The height of such a step, where less than half of the chord is left for one
    // direction.
    let least = radius * LEAST_ANGLE * LEAST_ANGLE / 8.0 / 0.48;
    if opt.chord < least || opt.angle < LEAST_ANGLE {
        return Err(MeshError::TooFine { chord: least, angle: LEAST_ANGLE });
    }
    let n = points();
    // Not a number is too large as well.
    if n <= MOST_POINTS { Ok(()) } else { Err(MeshError::TooLarge(n)) }
}

/// About how many points the mesh of a body will have, usually a little too many.
pub fn points(body: &Body, opt: &MeshOptions) -> f64 {
    let mut edges = vec![0.0; body.edges.capacity()];
    for (id, e) in body.edges() {
        edges[id.0 as usize] = edge_points(&e.geom, opt);
    }
    // Half of the chord is left for the second direction.
    let step = |r: f64| arc_step(r, 0.5 * opt.chord, opt.angle);
    let inner = |(id, f): (FaceId, &Face)| {
        let full = match &f.surface {
            Surface::Sphere { r, .. } => 13.0 / (step(*r) * step(*r)),
            Surface::Torus { major, minor, .. } => 40.0 / (step(major + minor) * step(*minor)),
            // The rim says little about a patch, which can be as bumpy as any.
            Surface::Nurbs(s) => return free_points(s, &body.face_bbox(id), opt),
            _ => return 0.0,
        };
        if f.loops.is_empty() {
            return full;
        }
        let rim: f64 = f.fins().map(|x| edges[x.edge.0 as usize]).sum();
        full.min(rim * rim / 8.0)
    };
    edges.iter().sum::<f64>() + body.faces().map(inner).sum::<f64>()
}

/// About how many points the inside of a free-form face needs. Triangles have
/// to be smaller the more a surface bends in both directions, so this adds up
/// the Gaussian curvature of its pieces, but only near the face.
fn free_points(s: &Free, face: &Aabb, opt: &MeshOptions) -> f64 {
    const MOST: usize = 1024;
    let near = face.grow(0.01 * face.diagonal());
    let (us, vs) = s.surface().breaks();
    let (nu, nv) = (us.len() - 1, vs.len() - 1);
    // A few pieces speak for the others when there are very many.
    let every = (nu * nv).div_ceil(MOST);
    let mut sum = 0.0;
    for i in (0..nu * nv).step_by(every) {
        let (u, v) = (&us[i % nu..], &vs[i / nu..]);
        let (du, dv) = (u[1] - u[0], v[1] - v[0]);
        for (a, b) in [(0.21, 0.21), (0.79, 0.21), (0.21, 0.79), (0.79, 0.79)] {
            let d = s.d2(vec2(u[0] + du * a, v[0] + dv * b));
            if !near.contains(d.p) {
                continue;
            }
            let across = d.du.cross(d.dv);
            let n = across.unit();
            let bend = (d.duu.dot(n) * d.dvv.dot(n) - d.duv.dot(n) * d.duv.dot(n)).abs();
            // Measured: these are 1 to 2 times the real number.
            let by_chord = bend.sqrt() / (3.0 * opt.chord);
            let by_angle = 1.5 * bend / across.norm() / (opt.angle * opt.angle);
            let most = by_chord.max(by_angle);
            // There is no normal at a pole.
            sum += if most.is_finite() { 0.25 * most * du * dv } else { 0.0 };
        }
    }
    sum * every as f64
}

/// About how many points an edge needs to stay within the tolerances.
fn edge_points(g: &EdgeGeom, opt: &MeshOptions) -> f64 {
    let chord = 0.5 * opt.chord;
    match &g.curve {
        Curve::Line { .. } => 2.0,
        Curve::Circle { r, .. } => 2.0 + (g.t1 - g.t0) / arc_step(*r, chord, opt.angle),
        c => {
            // `n` even pieces of a curve with length `l` that turns by `a` are
            // off by `l a / 8 n^2`. Halving the pieces wastes up to half.
            const PIECES: usize = 16;
            let at = |i: usize| c.d1(g.t0 + (g.t1 - g.t0) * i as f64 / PIECES as f64);
            let (mut l, mut a, mut last) = (0.0, 0.0, at(0));
            for i in 1..=PIECES {
                let next = at(i);
                l += last.0.dist(next.0);
                a += last.1.angle(next.1);
                last = next;
            }
            2.0 + 2.0 * (l * a / (8.0 * chord)).sqrt().max(a / opt.angle)
        }
    }
}
