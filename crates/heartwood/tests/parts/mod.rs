//! Bodies for tests and benchmarks of meshes on free-form faces.

use heartwood::audit::Rng;
use heartwood::boolean::{subtract, union as unite};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::math::{Frame, Point, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::sweep::extrude_surface;
use heartwood::topo::Body;

/// The solids of `tests/free_form.rs`: every kind of analytic face, also with
/// poles, an apex, holes and faces that go all the way round.
pub fn parts() -> Vec<(&'static str, Body)> {
    let f = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.2, -0.4, 0.9), Vec3::X);
    let at = |x: f64, y: f64, z: f64| f.at(f.to_world(vec3(x, y, z)));
    let cut = |a: &Body, b: &Body| subtract(a, b).unwrap();
    let block = block(&f, vec3(4.0, 3.0, 2.0));
    let ball = sphere(&f, 1.5);
    let ring = torus(&f, 3.0, 1.0);
    let rod = cylinder(&Frame::from_zx(f.o - f.x * 2.0, f.x, f.z), 0.8, 4.0);
    vec![
        ("sphere", ball.clone()),
        ("torus", ring.clone()),
        ("cylinder", cylinder(&f, 1.2, 2.5)),
        ("cone", cone(&f, 1.5, 0.0, 2.0)),
        ("frustum", cone(&f, 1.5, 0.7, 2.0)),
        (
            "drilled block",
            cut(&block, &cylinder(&at(2.0, 1.5, -1.0), 0.6, 4.0)),
        ),
        (
            "block with a dent",
            cut(&block, &sphere(&at(1.0, 1.0, 2.0), 0.7)),
        ),
        ("notched sphere", cut(&ball, &block)),
        (
            "drilled sphere",
            cut(&ball, &cylinder(&at(0.2, 0.1, -3.0), 0.5, 6.0)),
        ),
        ("cut torus", cut(&ring, &block)),
        (
            "drilled torus",
            cut(&ring, &cylinder(&at(3.0, 0.0, -3.0), 0.5, 6.0)),
        ),
        (
            "crossing rods",
            unite(&cylinder(&at(0.0, 0.0, -2.0), 1.0, 4.0), &rod).unwrap(),
        ),
        ("notched cone", cut(&cone(&f, 1.5, 0.0, 2.0), &block)),
    ]
}

/// The surface of benchmark case C13: bicubic, with five by five patches and
/// random heights.
pub fn c13_surface(seed: u64) -> NurbsSurface {
    let mut rng = Rng::new(seed);
    let knots = [
        0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0,
    ];
    let at = [
        0.0,
        8.0 / 3.0,
        8.0,
        16.0,
        24.0,
        32.0,
        112.0 / 3.0,
        40.0,
    ];
    let mut heights = [[0.0; 8]; 8];
    for z in heights.iter_mut().flatten() {
        *z = 10.0 + 6.0 * (rng.unit() - 0.5);
    }
    // Control points run along u first.
    let points: Vec<Point> = (0..64)
        .map(|k| (k % 8, k / 8))
        .map(|(i, j)| vec3(at[i], at[j], heights[i][j]))
        .collect();
    NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points, None).unwrap()
}

/// The slab of benchmark case C13. Its volume is 32000.
pub fn slab(seed: u64) -> Body {
    extrude_surface(&c13_surface(seed), vec3(0.0, 0.0, -20.0)).unwrap()
}
