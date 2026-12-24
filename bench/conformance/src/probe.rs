//! Functions that Heartwood has no single call for, put together from several.
//! They help to find faults and never count for a score.

use crate::shapes::frame;
use crate::{array, refused};
use brep_protocol::Refusal;
use brep_protocol::model::{self, Primitive};
use heartwood::boolean::{intersect, subtract};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::math::{Frame, Point, Vec3, vec::vec3};
use heartwood::primitives::block;
use heartwood::query::{Side, closest_many, contains_many};
use heartwood::sweep::extrude_surface;
use heartwood::topo::Body;

/// A block with a free-form top: the top pushed down through the floor, and
/// what lies above the floor kept.
pub fn slab(p: &Primitive) -> Result<Body, Refusal> {
    let Primitive::Slab { frame: f, size, knots_u, knots_v, heights } = p else {
        unreachable!("asked for a slab");
    };
    let f = frame(f);
    let greville = |k: &[f64], i: usize| (k[i + 1] + k[i + 2] + k[i + 3]) / 3.0;
    let (nu, nv) = (knots_u.len() - 4, knots_v.len() - 4);
    let control = |i: usize, j: usize| {
        f.to_world(vec3(greville(knots_u, i) * size[0], greville(knots_v, j) * size[1], heights[i][j]))
    };
    // Control points run along the first parameter.
    let points = (0..nu * nv).map(|k| control(k % nu, k / nu)).collect();
    let s = NurbsSurface::new(3, 3, knots_u.clone(), knots_v.clone(), points, None)
        .map_err(|e| Refusal::invalid(format!("{e:?}")))?;
    let top = heights.iter().flatten().fold(0.0f64, |a, b| a.max(*b));
    let deep = extrude_surface(&s, f.z * (-2.0 * top)).map_err(|e| Refusal::failed(e.to_string()))?;
    let room = block(&f, vec3(size[0], size[1], 2.0 * top));
    intersect(&deep, &room).map_err(refused)
}

pub fn closest(s: &Body, at: &[Point]) -> Vec<model::Vec3> {
    let inside = contains_many(s, at, 1e-7);
    let near = closest_many(s, at);
    let pick = |((p, side), c): ((&Point, Side), Option<heartwood::query::Closest>)| match (side, c) {
        (Side::Out, Some(c)) => array(c.p),
        _ => array(*p),
    };
    at.iter().zip(inside).zip(near).map(pick).collect()
}

pub fn split(s: &Body, o: Point, n: Vec3) -> Result<(Body, Body), Refusal> {
    if s.is_empty() {
        return Ok((Body::new(), Body::new()));
    }
    let b = s.bbox();
    let reach = 2.0 * (b.size().norm() + o.dist(b.center())) + 1.0;
    let mut f = Frame::from_z(o, n.unit());
    f.o = o - f.x * reach - f.y * reach;
    let half = block(&f, vec3(2.0 * reach, 2.0 * reach, reach));
    Ok((intersect(s, &half).map_err(refused)?, subtract(s, &half).map_err(refused)?))
}
