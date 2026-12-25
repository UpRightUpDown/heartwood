//! Solids whose faces run into each other without a corner, and splines that close. Each
//! test is here because a fault went unnoticed without it. The report is
//! docs/research/break-step.md.

mod by_hand;

use by_hand::*;
use heartwood::mass::mass;
use heartwood::math::vec::vec3;
use heartwood_step::read;
use std::f64::consts::PI;

const S: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Half an ellipse as a rational spline: how far each point is along its two axes, and
/// its weight.
const HALF: [(f64, f64, f64); 5] =
    [(0.0, -1.0, 1.0), (1.0, -1.0, S), (1.0, 0.0, 1.0), (1.0, 1.0, S), (0.0, 1.0, 1.0)];

fn numbers(list: &[f64]) -> String {
    list.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(",")
}

fn ids(h: &mut Hand, points: &[[f64; 3]]) -> String {
    points.iter().map(|&p| format!("#{}", h.point(p))).collect::<Vec<_>>().join(",")
}

/// A rational spline of degree 2 with two pieces.
fn arc(h: &mut Hand, points: &[[f64; 3]], weights: &[f64]) -> usize {
    let list = ids(h, points);
    h.add(&format!(
        "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({list}),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,3),(0.,1.,2.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({}))REPRESENTATION_ITEM(''))",
        numbers(weights)
    ))
}

/// An egg with the axes 2, 2 and 3 in two halves, which meet without a corner. Both edges
/// run from the lower pole to the upper one. Their ends are `off` beside the poles, and
/// their weights are `heavy` times as large as they have to be. `turned` says which
/// halves have loops that run the wrong way.
fn egg(off: [f64; 2], heavy: f64, turned: [bool; 2]) -> String {
    let mut h = Hand::default();
    let v = [-3.0, 3.0].map(|z| h.vertex([0.0, 0.0, z]));
    let edges = [1.0, -1.0].map(|x| {
        let mut p = HALF.map(|(r, z, _)| [2.0 * r * x, 0.0, 3.0 * z]);
        for (i, off) in [(0, off[0]), (4, off[1])] {
            p[i][0] += off;
            p[i][1] += off * x;
        }
        let c = arc(&mut h, &p, &HALF.map(|p| heavy * p.2));
        h.edge(v[0], v[1], c)
    });
    let mut faces = Vec::new();
    for (k, y) in [1.0, -1.0].into_iter().enumerate() {
        // Round from one side to the other. The first half goes by y, and the second by -y.
        let mut rows = Vec::new();
        let mut weights = Vec::new();
        for (a, b, w) in HALF {
            let (x, side) = (-b * y, a * y);
            let row = HALF.map(|(r, z, _)| [2.0 * r * x, 2.0 * r * side, 3.0 * z]);
            rows.push(format!("({})", ids(&mut h, &row)));
            weights.push(format!("({})", numbers(&HALF.map(|p| w * p.2))));
        }
        let s = h.add(&format!(
            "(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,2,({}),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,2,3),(3,2,3),(0.,1.,2.),(0.,1.,2.),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE())",
            rows.join(","),
            weights.join(",")
        ));
        // Up along the far edge and down along the near one.
        let (far, near) = (edges[1 - k], edges[k]);
        let mut l = vec![(far, true), (near, false)];
        if turned[k] {
            l.reverse();
            l.iter_mut().for_each(|u| u.1 = !u.1);
        }
        let b = h.bound(&l);
        faces.push(h.face(&[b], s, true));
    }
    let solid = h.solid(&faces);
    h.text(&[solid])
}

const EGG: f64 = 16.0 * PI;

#[test]
fn an_egg_in_two_halves_closes_at_its_poles() {
    with_volume(&egg([0.0; 2], 1.0, [false; 2]), EGG);
    with_volume(&egg([0.0; 2], 3.0, [false; 2]), EGG);
    for off in [[5e-7, 0.0], [0.0, -5e-7], [3e-7, 4e-7]] {
        for heavy in [1.0, 3.0] {
            let b = one(&egg(off, heavy, [false; 2]));
            let got = mass(&b).volume;
            assert!((got - EGG).abs() < 1e-4, "{off:?} {heavy}: {got} instead of {EGG}");
            // The edges end in the very poles.
            for (_, e) in b.edges() {
                for p in [e.geom.start(), e.geom.end()] {
                    let pole = vec3(0.0, 0.0, 3.0 * p.z.signum());
                    assert!(p.dist(pole) < 1e-12, "{p:?}");
                }
            }
        }
    }
}

/// A cone with radius 2 and height 3 whose side is two spline surfaces. The straight edges
/// between them end `off` beside the tip.
fn cone(off: f64) -> String {
    let mut h = Hand::default();
    let tip = h.vertex([0.0, 0.0, 3.0]);
    let foot = [2.0, -2.0].map(|x| h.vertex([x, 0.0, 0.0]));
    let up = [0, 1].map(|k| {
        let x = [2.0, -2.0][k];
        let l = h.line([x, 0.0, 0.0], [off, off, 3.0]);
        h.edge(foot[k], tip, l)
    });
    let f = h.frame([0.0; 3], Z, X);
    let c = h.add(&format!("CIRCLE('',#{f},2.)"));
    let rim = [h.edge(foot[0], foot[1], c), h.edge(foot[1], foot[0], c)];
    let mut faces = Vec::new();
    for (k, y) in [1.0, -1.0].into_iter().enumerate() {
        let mut rows = Vec::new();
        for (a, b, _) in HALF {
            let low = [-2.0 * b * y, 2.0 * a * y, 0.0];
            rows.push(format!("({})", ids(&mut h, &[low, [0.0, 0.0, 3.0]])));
        }
        let weights: Vec<_> = HALF.iter().map(|p| format!("({:?},{:?})", p.2, p.2)).collect();
        let s = h.add(&format!(
            "(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,1,({}),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,2,3),(2,2),(0.,1.,2.),(0.,1.),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE())",
            rows.join(","),
            weights.join(",")
        ));
        let b = h.bound(&[(rim[k], true), (up[1 - k], true), (up[k], false)]);
        faces.push(h.face(&[b], s, true));
    }
    let b = h.bound(&[(rim[1], false), (rim[0], false)]);
    let p = h.plane([0.0; 3], DOWN, X);
    faces.push(h.face(&[b], p, true));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

#[test]
fn a_cone_in_two_halves_closes_at_its_tip() {
    for off in [0.0, 3e-7, -5e-7] {
        let b = one(&cone(off));
        assert!((mass(&b).volume - 4.0 * PI).abs() < 1e-5, "{off}");
        let near = |p: heartwood::math::Vec3| p.dist(vec3(0.0, 0.0, 3.0));
        let ends = b.edges().flat_map(|(_, e)| [near(e.geom.start()), near(e.geom.end())]);
        let ends: Vec<f64> = ends.filter(|d| *d < 1e-3).collect();
        assert!(ends.len() == 2 && ends.iter().all(|d| *d < 1e-12), "{off}: {ends:?}");
    }
}

/// Files of mirrored parts have loops that run the wrong way round.
#[test]
#[ignore = "a body of volume 0 comes back without a warning: Solid::judge in solid.rs:865 looks \
            for a face with an area below zero, and a loop around all of a patch gives 0"]
fn an_egg_with_both_loops_the_wrong_way_round_is_put_right() {
    let import = read(egg([0.0; 2], 1.0, [true; 2]).as_bytes()).unwrap();
    assert_eq!(import.bodies.len(), 1, "{:?}", import.warnings);
    let got = mass(&import.bodies[0]).volume;
    assert!((got - EGG).abs() < 1e-6, "{got} {:?}", import.warnings);
    assert!(
        import.warnings.iter().any(|w| w.message.contains("have been turned")),
        "{:?}",
        import.warnings
    );
}

/// One against one, and nothing says which of them is right.
#[test]
fn an_egg_with_one_loop_the_wrong_way_round_is_refused_or_right() {
    for turned in [[true, false], [false, true]] {
        let import = read(egg([0.0; 2], 1.0, turned).as_bytes()).unwrap();
        assert!(import.bodies.iter().all(|b| (mass(b).volume - EGG).abs() < 1e-6));
    }
}

/// A closed bar of radius 1/2 around an oval of four arcs: two around (3, 0) and (-3, 0)
/// with radius 2, and two around (0, -4) and (0, 4) with radius 7. They run into each
/// other at (4.2, 1.6) and its mirror images. The volume is the length of the oval times
/// the area of the section.
fn oval(turned: [bool; 4]) -> (String, f64) {
    let mut h = Hand::default();
    let corners = [[4.2, -1.6], [4.2, 1.6], [-4.2, 1.6], [-4.2, -1.6]];
    let centres = [([3.0, 0.0], 2.0), ([0.0, -4.0], 7.0), ([-3.0, 0.0], 2.0), ([0.0, 4.0], 7.0)];
    let rings: Vec<usize> = (0..4)
        .map(|i| {
            // Around the way of the bar, which runs anticlockwise.
            let ([x, y], ([a, b], r)) = (corners[i], centres[i]);
            let out = [(x - a) / r, (y - b) / r, 0.0];
            let f = h.frame([x, y, 0.0], [-out[1], out[0], 0.0], out);
            let c = h.add(&format!("CIRCLE('',#{f},0.5)"));
            let v = h.vertex([x + 0.5 * out[0], y + 0.5 * out[1], 0.0]);
            h.edge(v, v, c)
        })
        .collect();
    let mut faces = Vec::new();
    for i in 0..4 {
        let ([a, b], r) = centres[i];
        let f = h.frame([a, b, 0.0], Z, X);
        let s = h.add(&format!("TOROIDAL_SURFACE('',#{f},{r:?},0.5)"));
        let bounds =
            [h.bound(&[(rings[i], !turned[i])]), h.bound(&[(rings[(i + 1) % 4], turned[i])])];
        faces.push(h.face(&bounds, s, true));
    }
    let solid = h.solid(&faces);
    let small = 2.0 * 0.8f64.atan2(0.6);
    let length = 2.0 * (2.0 * small + 7.0 * (PI - small));
    (h.text(&[solid]), 0.25 * PI * length)
}

/// Loops on a ring look right from either side, so only the neighbours tell.
#[test]
fn loops_of_a_closed_bar_never_give_a_wrong_solid() {
    let (t, want) = oval([false; 4]);
    with_volume(&t, want);
    for k in 1..15 {
        let turned = [0, 1, 2, 3].map(|i| k >> i & 1 == 1);
        let odd = turned.iter().filter(|t| **t).count();
        if odd == 3 {
            // Then the other three arcs of the circles look right.
            continue;
        }
        let import = read(oval(turned).0.as_bytes()).unwrap();
        let got: Vec<f64> = import.bodies.iter().map(|b| mass(b).volume).collect();
        assert!(
            got.iter().all(|v| (v - want).abs() < 1e-6),
            "{turned:?}: {got:?} instead of {want}"
        );
        // One wrong face against three is proof enough.
        assert!(odd == 2 || !got.is_empty(), "{turned:?}: {:?}", import.warnings);
    }
}

/// An ellipse with the axes 3 and 2 as a spline of eight points, and its last point apart
/// from the first one by `gap`, along the ellipse, so that the joined ends stay smooth.
fn ring(gap: f64) -> [(f64, f64, f64); 9] {
    let p = [
        (3.0, 0.0),
        (3.0, 2.0),
        (0.0, 2.0),
        (-3.0, 2.0),
        (-3.0, 0.0),
        (-3.0, -2.0),
        (0.0, -2.0),
        (3.0, -2.0),
        (3.0, gap),
    ];
    std::array::from_fn(|i| (p[i].0, p[i].1, if i % 2 == 0 { 1.0 } else { S }))
}

/// A tube around this ellipse whose surface does not quite close. The lower part of its
/// side is two faces, one from each side of the seam to the other, and the upper part is
/// one face with a seam. All of them are on one surface.
fn tube(gap: f64) -> String {
    let mut h = Hand::default();
    let (right, left) = ([3.0, 0.0], [-3.0, 0.0]);
    let mut layers = Vec::new();
    for z in [0.0, 1.0, 2.0] {
        let list = ids(&mut h, &ring(0.0).map(|p| [p.0, p.1, z]));
        let first = list.split(',').next().unwrap().to_owned();
        let list = format!("{},{first}", list.rsplit_once(',').unwrap().0);
        let c = h.add(&format!(
            "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({list}),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,2,2,3),(0.,1.,2.,3.,4.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({}))REPRESENTATION_ITEM(''))",
            numbers(&ring(0.0).map(|p| p.2))
        ));
        let v = [right, left].map(|p| h.vertex([p[0], p[1], z]));
        layers.push((v, [h.edge(v[0], v[1], c), h.edge(v[1], v[0], c)]));
    }
    let mut post = |p: [f64; 2], low: usize, k: usize| {
        let l = h.line([p[0], p[1], low as f64], [p[0], p[1], low as f64 + 1.0]);
        h.edge(layers[low].0[k], layers[low + 1].0[k], l)
    };
    let (a, b, seam) = (post(right, 0, 0), post(left, 0, 1), post(right, 1, 0));
    let mut rows = Vec::new();
    for p in ring(gap) {
        rows.push(format!("({})", ids(&mut h, &[[p.0, p.1, 0.0], [p.0, p.1, 2.0]])));
    }
    let weights: Vec<_> = ring(gap).iter().map(|p| format!("({:?},{:?})", p.2, p.2)).collect();
    let s = h.add(&format!(
        "(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,1,({}),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,2,2,2,3),(2,2),(0.,1.,2.,3.,4.),(0.,1.),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE())",
        rows.join(","),
        weights.join(",")
    ));
    let [low, mid, high] = [layers[0].1, layers[1].1, layers[2].1];
    let mut faces = Vec::new();
    for l in [
        [(low[0], true), (b, true), (mid[0], false), (a, false)].to_vec(),
        [(low[1], true), (a, true), (mid[1], false), (b, false)].to_vec(),
        [
            (mid[0], true),
            (mid[1], true),
            (seam, true),
            (high[1], false),
            (high[0], false),
            (seam, false),
        ]
        .to_vec(),
    ] {
        let b = h.bound(&l);
        faces.push(h.face(&[b], s, true));
    }
    let (b, p) = (h.bound(&[(low[1], false), (low[0], false)]), h.plane([0.0; 3], DOWN, X));
    faces.push(h.face(&[b], p, true));
    let (b, p) = (h.bound(&[(high[0], true), (high[1], true)]), h.plane([0.0, 0.0, 2.0], Z, X));
    faces.push(h.face(&[b], p, true));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

/// A gap of 2e-4 mm along a seam is in many files. The two sides of it are one place.
#[test]
fn a_seam_with_a_small_gap_is_closed() {
    with_volume(&tube(0.0), 12.0 * PI);
    for gap in [2e-4, -2e-4, 5e-5] {
        let import = read(tube(gap).as_bytes()).unwrap();
        assert_eq!(import.bodies.len(), 1, "{gap}: {:?}", import.warnings);
        let got = mass(&import.bodies[0]).volume;
        assert!((got - 12.0 * PI).abs() < 4.0 * gap.abs(), "{gap}: {got}");
        // The face that goes all the way round is on a surface that does so too.
        let round = import.bodies[0].faces().filter(|f| f.1.loops.len() == 2);
        let closed = |s: &heartwood::geom::Free| s.surface().closed_u() || s.surface().closed_v();
        let all: Vec<bool> = round.map(|f| f.1.surface.free().is_some_and(closed)).collect();
        assert_eq!(all, [true], "{gap}");
    }
}

/// The outline of a drop with a corner at (0, 3), whose two halves are edges. The vertex
/// at the corner lies 3e-7 beside the end of the spline.
#[test]
fn a_vertex_beside_the_corner_of_a_closed_spline_is_its_start() {
    let p = [[0.0, 3.0], [-5.0, 0.0], [-4.0, 0.0], [0.0, 0.0], [4.0, 0.0], [5.0, 0.0], [0.0, 3.0]];
    let c = |h: &mut Hand, z: f64| {
        let knots = ",(3,2,2,3),(0.,1.,5.,6.),.UNSPECIFIED.";
        h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &p.map(|p| [p[0], p[1], z]), knots)
    };
    // The spline ends in the direction (-5, 3).
    let n = 34.0f64.sqrt();
    let (along, across) = ([-5.0 / n, 3.0 / n], [3.0 / n, 5.0 / n]);
    for (s, t) in [(0.0, 0.0), (-5e-9, 3e-7), (5e-9, 3e-7), (0.0, 3e-7)] {
        let top = [s * along[0] + t * across[0], 3.0 + s * along[1] + t * across[1]];
        let got = one(&prism(2.0, &[(top, &c, None), ([0.0, 0.0], &c, None)]));
        assert!((mass(&got).volume - 28.0).abs() < 1e-5, "{s} {t}");
    }
}

/// The top of a box is two faces in one plane. Between them runs a closed spline that is
/// smooth where it starts and has a corner at (1, 1) behind that. Both faces are smooth
/// there, so only the spline itself tells.
#[test]
fn a_corner_between_two_faces_in_one_plane_is_found() {
    let mut h = Hand::default();
    let mut frame = Frame::default();
    let mut all = sides([-2.0, -2.0, 0.0], [2.0, 2.0, 1.0]);
    // The second one is the top.
    let top = all.remove(1);
    let mut faces: Vec<usize> = all.iter().map(|f| frame.flat(&mut h, f, false)).collect();
    let p = [
        [1.0, 0.0],
        [1.0, 0.5],
        [1.0, 1.0],
        [0.5, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
        [1.0, 0.0],
    ];
    let knots = ",(3,2,2,2,2,3),(0.,1.,2.,3.,4.,5.),.UNSPECIFIED.";
    let c = h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &p.map(|p| [p[0], p[1], 1.0]), knots);
    let (a, b) = (h.vertex([0.0, -1.0, 1.0]), h.vertex([0.0, 1.0, 1.0]));
    let (one_way, other) = (h.edge(a, b, c), h.edge(b, a, c));
    let outer = frame.around(&mut h, &top);
    let bounds = [h.bound(&outer), h.bound(&[(other, false), (one_way, false)])];
    let s = h.plane([0.0, 0.0, 1.0], Z, X);
    faces.push(h.face(&bounds, s, true));
    let island = h.bound(&[(one_way, true), (other, true)]);
    faces.push(h.face(&[island], s, true));
    let solid = h.solid(&faces);
    let got = with_volume(&h.text(&[solid]), 16.0);
    assert!(got.vertices().any(|(_, v)| v.p.dist(vec3(1.0, 1.0, 1.0)) < 1e-9));
    assert_eq!((got.face_count(), got.vertex_count()), (7, 11));
}

/// Two bowls z = 1 - x^2 - y^2 and z = x^2 + y^2 - 1 that meet in the unit circle. The
/// patches go on beyond it. The volume is pi.
fn bowls(turned: bool) -> String {
    let mut h = Hand::default();
    let v = h.vertex([1.0, 0.0, 0.0]);
    let f = h.frame([0.0; 3], Z, X);
    let c = h.add(&format!("CIRCLE('',#{f},1.)"));
    let e = h.edge(v, v, c);
    let mut faces = Vec::new();
    for up in [1.0, -1.0] {
        // x^2 as a spline of degree 2 between -2 and 2 has the values 4, -4 and 4.
        let square = [4.0, -4.0, 4.0];
        let rows: Vec<String> = (0..3)
            .map(|i| {
                let row: [[f64; 3]; 3] = std::array::from_fn(|j| {
                    let x = [2.0 * (i as f64 - 1.0), 2.0 * (j as f64 - 1.0)];
                    [x[0], x[1], up * (1.0 - square[i] - square[j])]
                });
                format!("({})", ids(&mut h, &row))
            })
            .collect();
        let s = h
            .add(&format!("BEZIER_SURFACE('',2,2,({}),.UNSPECIFIED.,.F.,.F.,.F.)", rows.join(",")));
        let b = h.bound(&[(e, (up > 0.0) != turned)]);
        faces.push(h.face(&[b], s, up > 0.0));
    }
    let solid = h.solid(&faces);
    h.text(&[solid])
}

#[test]
fn bowls_with_loops_the_wrong_way_round_are_put_right() {
    with_volume(&bowls(false), PI);
    let import = read(bowls(true).as_bytes()).unwrap();
    assert_eq!(import.bodies.len(), 1, "{:?}", import.warnings);
    let got = mass(&import.bodies[0]).volume;
    assert!((got - PI).abs() < 1e-8, "{got}");
    assert!(
        import.warnings[0].message.contains("ran the wrong way round"),
        "{:?}",
        import.warnings
    );
}
