//! Random pairs of solids with curved faces, held against laws that any correct
//! boolean obeys and against slower ways to get the same answer.

mod common;

use common::{any_move, mesh_fault, parts};
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::geom::Surface;
use heartwood::intersect::curve_surface;
use heartwood::mass::mass;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains};
use heartwood::topo::check::check;

/// Inclusion and exclusion have to give back the volumes of the parts, and the
/// meshes have to have the same volumes.
#[test]
fn volumes_add_up() {
    let all = parts();
    let mut bad = Vec::new();
    // Seeds that failed once come after the first two.
    for seed in [0, 1, 7, 11, 19, 78] {
        let mut rng = Rng::new(seed);
        for (i, (x, a)) in all.iter().enumerate() {
            for (y, b) in &all[i..] {
                let b = b.transformed(&any_move(&mut rng));
                let mut say = |s: String| bad.push(format!("seed {seed} {x} / {y}: {s}"));
                let mut v = [0.0; 3];
                for (v, op) in v.iter_mut().zip([Op::Union, Op::Subtract, Op::Intersect]) {
                    match boolean(a, &b, op) {
                        Err(e) => say(format!("{op:?} {e:?}")),
                        Ok(c) => {
                            *v = mass(&c).volume;
                            if let Err(e) = check(&c, 1e-7) {
                                say(format!("{op:?} {e:?}"));
                            }
                            if let Some(e) = mesh_fault(&c, *v, 0.01) {
                                say(format!("{op:?} mesh: {e}"));
                            }
                        }
                    }
                }
                let (va, vb) = (mass(a).volume, mass(&b).volume);
                let off = (va + vb - v[0] - v[2]).abs().max((va - v[1] - v[2]).abs());
                if off > 1e-9 {
                    say(format!("volumes off by {off:e}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

/// The torus face of a torus with a block cut out of it holds exactly the
/// points outside the block.
#[test]
fn points_are_found_on_cut_tori_in_any_position() {
    let f = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.2, -0.4, 0.9), Vec3::X);
    let (all, block) = (parts(), block(&f, vec3(4.0, 3.0, 2.0)));
    let part = &all.iter().find(|x| x.0 == "cut torus").unwrap().1;
    let mut rng = Rng::new(1);
    for _ in 0..40 {
        let t = any_move(&mut rng);
        let (c, k) = (part.transformed(&t), block.transformed(&t));
        let (id, face) =
            c.faces().find(|x| matches!(x.1.surface, Surface::Torus { .. })).unwrap();
        let bb = c.bbox();
        let s = bb.size();
        for _ in 0..500 {
            let mut r = || rng.unit() - 0.5;
            let p = face.surface.closest(bb.center() + vec3(s.x * r(), s.y * r(), s.z * r()));
            let want = contains(&k, p, 1e-7);
            if !matches!(want, Side::On { .. }) {
                assert_eq!(c.chart(id).contains(p), matches!(want, Side::Out), "{t:?} {p:?}");
            }
        }
    }
}

/// Edges cross faces' surfaces where dense sampling sees a change of side.
#[test]
fn edges_cross_surfaces_where_samples_change_side() {
    const N: usize = 4000;
    let all = parts();
    let mut rng = Rng::new(0);
    let mut seen = 0;
    for (i, (x, a)) in all.iter().enumerate() {
        for (y, b) in &all[i..] {
            let b = b.transformed(&any_move(&mut rng));
            for (a, b) in [(a, &b), (&b, a)] {
                for (id, e) in a.edges() {
                    let (c, t0, t1) = (&e.geom.curve, e.geom.t0, e.geom.t1);
                    let at = |k: usize| c.eval(t0 + (t1 - t0) * k as f64 / N as f64);
                    let step = 4.0 * (t1 - t0) / N as f64 * c.d1(t0).1.norm();
                    for (j, g) in b.faces() {
                        let d: Vec<f64> = (0..=N).map(|k| g.surface.dist(at(k))).collect();
                        // The distance to a cone jumps on its far side.
                        let real = |w: &&[f64]| {
                            (w[0] > 0.0) != (w[1] > 0.0) && w[0].abs() < step && w[1].abs() < step
                        };
                        let want = d.windows(2).filter(real).count();
                        let got = curve_surface(c, t0, t1, &g.surface, 1e-7);
                        let got = got.points().iter().filter(|z| z.crosses()).count();
                        assert_eq!(got, want, "{x} {y}: {id:?} {j:?}\n{c:?}\n{:?}", g.surface);
                        seen += got;
                    }
                }
            }
        }
    }
    assert!(seen > 500, "{seen}");
}
