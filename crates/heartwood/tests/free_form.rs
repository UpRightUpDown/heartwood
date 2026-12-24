//! Solids with free-form faces.

use heartwood::audit::{Rng, audit_body};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::mass;
use heartwood::math::{Point, Vec3, vec::vec3};
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Body, check::check};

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
