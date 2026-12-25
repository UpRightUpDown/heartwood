//! Tells inside from outside by counting signed crossings along a ray.

use crate::geom::Curve;
use crate::intersect::curve_surface;
use crate::math::poly::Zeros;
use crate::math::{Aabb, Point, Vec3, vec::vec3};
use crate::topo::{Body, FaceId, Spot};

/// Whether a point is inside a solid. Returns `None` for a point on the
/// boundary, or so close to it that no ray gives a clear answer.
pub fn point_in_body(body: &Body, p: Point, tol: f64) -> Option<bool> {
    let bb = body.bbox();
    if !bb.grow(tol).contains(p) {
        return Some(false);
    }
    // Slightly tilted axes. Start with the shortest way out.
    let tilt = [
        vec3(1.0, 0.0371, 0.0213),
        vec3(-1.0, 0.0297, -0.0411),
        vec3(0.0193, 1.0, 0.0353),
        vec3(-0.0317, -1.0, 0.0271),
        vec3(0.0239, 0.0419, 1.0),
        vec3(0.0383, -0.0229, -1.0),
        vec3(0.5773, 0.6191, 0.5311),
        vec3(-0.6421, 0.5237, -0.5619),
        vec3(0.5437, -0.5981, 0.5903),
        vec3(-0.5153, -0.6317, 0.5789),
    ];
    let mut order: Vec<(f64, Vec3)> = tilt
        .into_iter()
        .map(|d| {
            let d = d.unit();
            (
                exit(&bb, p, d)
                    * if d.x.abs().max(d.y.abs()).max(d.z.abs()) > 0.9 { 1.0 } else { 9.0 },
                d,
            )
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    order.into_iter().find_map(|(_, d)| cast(body, &bb, p, d, tol))
}

fn exit(bb: &Aabb, p: Point, d: Vec3) -> f64 {
    bb.clip_line(p, d, 0.0, f64::INFINITY).map_or(0.0, |r| r.1)
}

/// Sum of signed crossings along one ray, or `None` when it grazes something.
fn cast(body: &Body, bb: &Aabb, p: Point, d: Vec3, tol: f64) -> Option<bool> {
    let len = exit(&bb.grow(1.0 + 0.01 * bb.diagonal()), p, d);
    let ray = Curve::Line { o: p, d };
    let mut faces: Vec<FaceId> = Vec::new();
    body.index.along_ray(body, p, d, tol + 3.0 * body.loose, |f| faces.push(f));
    faces.sort_unstable();
    faces.dedup();
    let mut sum = 0i32;
    for f in faces {
        let face = body.face(f);
        if body.slips(face, p, d, len) {
            return None;
        }
        let Zeros::At(zs) = curve_surface(&ray, 0.0, len, &face.surface, tol) else {
            return None;
        };
        for z in zs {
            let q = p + d * z.t;
            match body.locate(f, q, 4.0 * tol) {
                Spot::Out => continue,
                Spot::On => return None,
                Spot::In => {}
            }
            let c = d.dot(face.normal(q));
            if !z.crosses() || z.before == 0 || z.after == 0 || c.abs() < 1e-4 {
                return None;
            }
            sum += if c > 0.0 { 1 } else { -1 };
        }
    }
    match sum {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
