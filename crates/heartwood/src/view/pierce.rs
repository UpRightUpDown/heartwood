//! Lines that go into another body.
//!
//! Within one solid no edge passes through a face. Bodies that are drawn together may reach
//! into each other, and then a line goes behind a face without passing any border of it. At
//! such a place the count of what lies in front has to begin anew.

use super::arc::{Event, Meet};
use super::rim::Path;
use super::scene::Scene;
use crate::TOL;
use crate::bvh::Bvh;
use crate::intersect::curve_surface;
use crate::math::poly::{Params, turning_points_of, zeros};
use crate::math::{Aabb, Transform, Vec3};
use crate::topo::Spot;
use crate::{Body, par};

pub(super) fn stops(scene: &Scene, events: &mut Vec<Event>) {
    if scene.parts.len() < 2 {
        return;
    }
    let boxes = scene.parts.iter().enumerate();
    let boxes = boxes.map(|(k, p)| (p.eye.box_of(&p.body.bbox()).grow(2.0 * TOL), k as u32));
    let tree = Bvh::new(boxes.collect());
    let ids: Vec<u32> = (0..scene.sources.len() as u32).collect();
    let found = par::gather(&ids, 2_000, |&i, out: &mut Vec<Event>| {
        let source = &scene.sources[i as usize];
        let own = &scene.parts[source.part as usize];
        for a in source.arcs.clone() {
            let arc = &scene.arcs[a as usize];
            tree.visit(
                |b| b.overlaps(&arc.bbox),
                |k| {
                    if k != source.part {
                        pierce(source, own, &scene.parts[k as usize], arc, a, out);
                    }
                },
            );
        }
    });
    events.extend(found);
}

fn pierce(
    source: &super::scene::Source,
    own: &super::scene::Part,
    other: &super::scene::Part,
    arc: &super::arc::Arc,
    a: u32,
    out: &mut Vec<Event>,
) {
    let body: &Body = other.body;
    // From the coordinates of one body to those of the other.
    let move_ = {
        let x = [Vec3::X, Vec3::Y, Vec3::Z];
        let o = other.eye.back(own.eye.to(Vec3::ZERO));
        let scale = own.eye.scale / other.eye.scale;
        Transform { cols: x.map(|d| other.eye.back_dir(own.eye.dir(d)) / scale), t: o, scale }
    };
    let tol = TOL / other.eye.scale;
    let mut push = |t: f64| {
        if t > arc.t0 && t < arc.t1 {
            out.push(Event { arc: a, t, what: Meet::Stop, by: a });
        }
    };
    match &source.path {
        Path::Curve(c) => {
            let moved = c.transformed(&move_);
            let k = c.param_scale(move_.scale);
            let (t0, t1) = (arc.t0 * k, arc.t1 * k);
            let b = moved.bbox(t0, t1).grow(tol);
            body.index.overlapping(body, &b, |f| {
                for z in curve_surface(&moved, t0, t1, &body.face(f).surface, 0.1 * tol).points() {
                    if body.locate(f, moved.eval(z.t), tol) != Spot::Out {
                        push(z.t / k);
                    }
                }
            });
        }
        Path::Rim(_) => {
            // The curve has no formula that the intersection knows. Between the ends of a
            // short piece it is followed by the signs of the distance.
            let at = |t: f64| move_.point(source.path.eval(t));
            const N: usize = 8;
            let ts: [f64; N + 1] =
                std::array::from_fn(|i| arc.t0 + (arc.t1 - arc.t0) * i as f64 / N as f64);
            let ps = ts.map(at);
            let mut b = Aabb::from_points(ps);
            b = b.grow(0.1 * b.diagonal() + tol);
            body.index.overlapping(body, &b, |f| {
                let s = &body.face(f).surface;
                let g = |t: f64| s.dist(at(t));
                let mut turning = Params::new();
                turning_points_of(&g, arc.t0, arc.t1, tol, &mut turning);
                for z in zeros(g, arc.t0, arc.t1, &turning, 0.1 * tol).points() {
                    if body.locate(f, at(z.t), tol) != Spot::Out {
                        push(z.t);
                    }
                }
            });
        }
    }
}
