//! Solids with free-form faces.

use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{subtract, union as unite};
use heartwood::convert::to_nurbs;
use heartwood::geom::Curve;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::curve_surface;
use heartwood::mass::mass;
use heartwood::math::poly::Zeros;
use heartwood::math::{Frame, Point, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::contains;
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Body, check::check};
use std::f64::consts::TAU;

fn grid(seed: u64, shift: Vec3) -> NurbsSurface {
    let mut rng = Rng::new(seed);
    let knots = [0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let mut heights = [[0.0; 8]; 8];
    for row in &mut heights {
        for z in row {
            *z = 10.0 + 6.0 * (rng.unit() - 0.5);
        }
    }
    // Control points run along u first.
    let points: Vec<Point> =
        (0..8).flat_map(|j| (0..8).map(move |i| (i, j))).map(|(i, j)| vec3(at[i], at[j], heights[i][j]) + shift).collect();
    NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points, None).unwrap()
}

fn slab(seed: u64, shift: Vec3) -> Body {
    extrude_surface(&grid(seed, shift), vec3(0.0, 0.0, -20.0)).unwrap()
}

#[test]
fn a_slab_has_its_exact_volume() {
    let b = slab(1, Vec3::ZERO);
    check(&b, 1e-7).unwrap();
    let m = mass(&b);
    assert!((m.volume - 32000.0).abs() < 1e-8, "{}", m.volume);
    audit_body(&b).unwrap();
}

/// Solids with every kind of analytic face, also with poles, an apex, holes and
/// faces that go all the way round.
fn parts() -> Vec<(&'static str, Body)> {
    let f = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.2, -0.4, 0.9), Vec3::X);
    let at = |x: f64, y: f64, z: f64| f.at(f.to_world(vec3(x, y, z)));
    let cut = |a: &Body, b: &Body| subtract(a, b).unwrap();
    let block = block(&f, vec3(4.0, 3.0, 2.0));
    vec![
        ("sphere", sphere(&f, 1.5)),
        ("torus", torus(&f, 3.0, 1.0)),
        ("cylinder", cylinder(&f, 1.2, 2.5)),
        ("cone", cone(&f, 1.5, 0.0, 2.0)),
        ("frustum", cone(&f, 1.5, 0.7, 2.0)),
        ("drilled block", cut(&block, &cylinder(&at(2.0, 1.5, -1.0), 0.6, 4.0))),
        ("block with a dent", cut(&block, &sphere(&at(1.0, 1.0, 2.0), 0.7))),
        ("notched sphere", cut(&sphere(&f, 1.5), &block)),
        ("drilled sphere", cut(&sphere(&f, 1.5), &cylinder(&at(0.2, 0.1, -3.0), 0.5, 6.0))),
        ("cut torus", cut(&torus(&f, 3.0, 1.0), &block)),
        ("drilled torus", cut(&torus(&f, 3.0, 1.0), &cylinder(&at(3.0, 0.0, -3.0), 0.5, 6.0))),
        ("crossing rods", unite(&cylinder(&at(0.0, 0.0, -2.0), 1.0, 4.0), &rod(&f)).unwrap()),
        ("notched cone", cut(&cone(&f, 1.5, 0.0, 2.0), &block)),
    ]
}

fn rod(f: &Frame) -> Body {
    cylinder(&Frame::from_zx(f.o - f.x * 2.0, f.x, f.z), 0.8, 4.0)
}

#[test]
fn faces_measure_the_same_as_nurbs() {
    for (name, a) in parts() {
        let b = to_nurbs(&a).unwrap_or_else(|e| panic!("{name}: {e}"));
        check(&b, 1e-7).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let (m, n) = (mass(&a), mass(&b));
        assert!((m.volume - n.volume).abs() < 1e-10, "{name}: {} {}", m.volume, n.volume);
        assert!((m.area - n.area).abs() < 1e-9, "{name}: {} {}", m.area, n.area);
        assert!(m.centroid.dist(n.centroid) < 1e-10, "{name}");
    }
}

#[test]
fn points_are_inside_or_outside_alike() {
    let mut rng = Rng::new(3);
    for (name, a) in parts() {
        let b = to_nurbs(&a).unwrap();
        let bb = a.bbox();
        for (id, f) in a.faces() {
            let g = b.face(id);
            for _ in 0..100 {
                let s = a.face_bbox(id);
                let d = s.size();
                let p = s.center() + vec3(d.x * (rng.unit() - 0.5), d.y * (rng.unit() - 0.5), d.z * (rng.unit() - 0.5));
                let p = f.surface.closest(p);
                if g.surface.dist(p).abs() < 1e-9 {
                    assert_eq!(a.chart(id).contains(p), b.chart(id).contains(p), "{name} {id:?} {p:?}");
                }
            }
        }
        for _ in 0..200 {
            let s = bb.size();
            let p = bb.center() + vec3(s.x * (rng.unit() - 0.5), s.y * (rng.unit() - 0.5), s.z * (rng.unit() - 0.5));
            assert_eq!(contains(&a, p, 1e-7), contains(&b, p, 1e-7), "{name} at {p:?}");
        }
    }
}

#[test]
fn the_audit_agrees_on_free_form_faces() {
    for (name, a) in parts() {
        audit_body(&to_nurbs(&a).unwrap()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

/// Curves of every kind that pass near a point, some of them touching the
/// surface there.
fn curves(rng: &mut Rng, p: Point, n: Vec3) -> Vec<(Curve, f64, f64)> {
    let mut dir = || loop {
        let d = vec3(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5);
        if d.norm() > 0.1 && d.norm() < 0.5 {
            return d.unit();
        }
    };
    let d = dir();
    let along = d.reject(n).unit();
    let f = Frame::from_zx(p - d * 0.7, dir().cross(d).unit(), d);
    let touch = Frame::from_zx(p + n * 0.4, along.cross(n), -n);
    vec![
        (Curve::Line { o: p, d }, -3.0, 3.3),
        (Curve::Line { o: p, d: along }, -0.8, 0.9),
        (Curve::Circle { f, r: 0.7 }, -1.0, TAU - 1.0),
        (Curve::Circle { f: touch, r: 0.4 }, -1.0, TAU - 1.0),
        (Curve::Ellipse { f, a: 0.7, b: 0.3 }, 0.4, 5.0),
        (Curve::Parabola { f: touch, focal: 0.3 }, -1.5, 1.2),
    ]
}

#[test]
fn curves_meet_nurbs_where_they_meet_the_same_analytic_surface() {
    let mut rng = Rng::new(11);
    let mut seen = [0; 2];
    for (name, a) in parts().into_iter().take(5) {
        let b = to_nurbs(&a).unwrap();
        for (id, f) in a.faces() {
            let (s, t) = (&f.surface, &b.face(id).surface);
            let near = a.face_bbox(id);
            for _ in 0..60 {
                let w = near.size();
                let p = near.min + vec3(w.x * rng.unit(), w.y * rng.unit(), w.z * rng.unit());
                let p = s.closest(p);
                for (c, t0, t1) in curves(&mut rng, p, s.normal(p)) {
                    let all = curve_surface(&c, t0, t1, s, 1e-7);
                    let free = curve_surface(&c, t0, t1, t, 1e-7);
                    if all == Zeros::Everywhere {
                        // The patch may end before the curve does.
                        assert!(free == Zeros::Everywhere || free.points().len() == 1);
                        continue;
                    }
                    // Only where both surfaces go on.
                    let want: Vec<_> = all
                        .points()
                        .iter()
                        .copied()
                        .filter(|z| near.contains(c.eval(z.t)))
                        .collect();
                    let same = f.sense == b.face(id).sense;
                    let got: Vec<_> = free
                        .points()
                        .iter()
                        .copied()
                        .filter(|z| near.contains(c.eval(z.t)))
                        .collect();
                    let all = format!("{name} {s:?}\n{c:?} {t0} {t1}\nwant {want:?}\ngot {got:?}");
                    assert_eq!(want.len(), got.len(), "{all}");
                    for (x, y) in want.iter().zip(&got) {
                        let k = if same { 1 } else { -1 };
                        assert!((x.before, x.after) == (k * y.before, k * y.after), "{all}");
                        let off = c.eval(x.t).dist(c.eval(y.t));
                        assert!(off < if x.crosses() { 1e-6 } else { 2e-3 }, "{all}\noff {off:e}");
                        seen[!x.crosses() as usize] += 1;
                    }
                }
            }
        }
    }
    assert!(seen[0] > 2000 && seen[1] > 500, "{seen:?}");
}
