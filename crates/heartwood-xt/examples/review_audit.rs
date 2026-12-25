//! Sound solids with B-spline faces that `audit_body` calls unsound.
#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/review_writer/mod.rs"]
mod review_writer;
use heartwood::audit::audit_body;
use heartwood::boolean::subtract;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::geom::{Curve, Surface};
use heartwood::mass::mass;
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::primitives::{cylinder, sphere};
use heartwood::topo::{Body, EdgeGeom, Face, Fin, VertId, check};
use review_writer::as_splines;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;
fn main() {
    if std::env::args().nth(1).is_some() {
        return caps();
    }
    let o = Frame::WORLD;
    let side = |d: heartwood::math::Vec3| Frame::from_z(vec3(0.0, 0.0, 0.0) - d.unit() * 9.0, d);
    let mut n = 0;
    for (name, a) in [("ball", sphere(&o, 5.0)), ("can", cylinder(&o, 5.0, 8.0))] {
        for d in [vec3(1.0, 0.0, 0.0), vec3(1.0, 0.3, 0.2), vec3(0.2, 0.1, 1.0)] {
            for (tool, t) in [
                ("can", cylinder(&side(d), 2.0, 18.0)),
                ("half", cylinder(&side(d), 6.0, 9.5)),
                ("ball", sphere(&Frame::WORLD.at(d.unit() * 4.0), 3.0)),
            ] {
                let Ok(b) = subtract(&a, &t) else { continue };
                let want = mass(&b).volume;
                assert!(audit_body(&b).is_ok());
                for from in 0..12 {
                    let c = as_splines(&b, from as f64 * 0.5);
                    n += 1;
                    let (x, y) = (audit_body(&c), check(&c, 1e-6));
                    let v = mass(&c).volume / want - 1.0;
                    if x.is_err() || y.is_err() || v.abs() > 1e-9 {
                        println!(
                            "{name} minus {tool} along {d:?}, seam {}: volume off by {v:.0e}, check {y:?}, audit {x:?}",
                            from as f64 * 0.5
                        );
                    }
                }
            }
        }
    }
    println!("{n} tried");
}

fn caps() {
    // The part of a ball of radius 5 above the height h, with the ball as a spline.
    for h in [-4.0, -1.0, 0.5, 3.0] {
        for from in [0.0, 1.0, 4.0] {
            for turned in [false, true] {
                let f = Frame::WORLD;
                // The poles lie on the axis of the cut, or square to it.
                let g = if turned { Frame::from_zx(f.o, f.x, f.y) } else { f };
                let s =
                    NurbsSurface::sphere_patch(&g, 5.0, (from, from + TAU), (-PI / 2.0, PI / 2.0));
                let s = Surface::nurbs(&s.unwrap()).unwrap();
                let mut b = Body::new();
                let r = (25.0f64 - h * h).sqrt();
                let at = f.at(vec3(0.0, 0.0, h));
                let e = b.add_edge(
                    Arc::new(EdgeGeom::new(Curve::Circle { f: at, r }, 0.0, TAU)),
                    [VertId::NONE; 2],
                );
                b.add_face(Face::new(s, true, vec![vec![Fin { edge: e, fwd: true }]]));
                b.add_face(Face::new(
                    Surface::Plane(at),
                    false,
                    vec![vec![Fin { edge: e, fwd: false }]],
                ));
                let d = 5.0 - h;
                let want = PI * d * d * (15.0 - d) / 3.0;
                let v = mass(&b).volume / want - 1.0;
                println!(
                    "h {h} seam {from} turned {turned}: volume off by {v:.0e}, check {:?}, audit {:?}",
                    check(&b, 1e-6).is_ok(),
                    audit_body(&b)
                );
            }
        }
    }
}
