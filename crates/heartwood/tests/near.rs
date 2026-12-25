//! Booleans on faces that agree almost, by less than a tolerance or a little
//! more. A closed body with the right volume can still be the wrong one here, so
//! these tests also ask points.

use heartwood::TOL;
use heartwood::audit::Rng;
use heartwood::boolean::{
    BooleanError, Op, attempt, boolean, intersect, point_in_body, subtract, union,
};
use heartwood::mass::volume;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains};
use heartwood::topo::{Body, check};
use std::f64::consts::{FRAC_PI_2, PI};

const OPS: [Op; 3] = [Op::Union, Op::Subtract, Op::Intersect];

fn turn(axis: Vec3, angle: f64) -> Transform {
    Transform::rotate(Vec3::ZERO, axis.unit(), angle)
}

/// Faces and shells.
fn parts(b: &Body) -> [usize; 2] {
    [b.face_count(), b.shells().len()]
}

/// The farthest that an edge is from one of its faces, in tolerances.
fn edges_off(b: &Body) -> f64 {
    let off = |(_, e): (_, &heartwood::topo::Edge)| {
        let at = |i: i32| e.geom.curve.eval(e.geom.t0 + (e.geom.t1 - e.geom.t0) * i as f64 / 4.0);
        let far = |f| (0..5).map(|i| b.face(f).surface.dist(at(i)).abs()).fold(0.0, f64::max);
        e.uses.iter().map(|u| far(u.face)).fold(0.0, f64::max)
    };
    b.edges().map(off).fold(0.0, f64::max) / TOL
}

/// Without contact between the faces that agree, the plug would stay a body of
/// its own inside the plate, and the pocket would stay closed under a skin.
#[test]
fn a_plug_that_is_flush_within_a_tolerance() {
    let plate = block_between(Vec3::ZERO, vec3(100.0, 100.0, 10.0));
    let few = turn(vec3(1.0, 2.0, 3.0), 1e-3);
    for h in [1e-9, 2e-9, 1e-8, 9e-8, -5e-8, 9e-7] {
        let round = cylinder(&Frame::from_z(vec3(40.0, 40.0, 5.0), Vec3::Z), 10.0, 5.0 + h);
        let square = block_between(vec3(20.0, 20.0, 5.0), vec3(60.0, 60.0, 10.0 + h));
        for plug in [square, round] {
            let v = volume(&plug);
            for (op, want) in OPS.into_iter().zip([1e5, 1e5 - v, v]) {
                let c = boolean(&plate, &plug, op).unwrap();
                let d = boolean(&plate.transformed(&few), &plug.transformed(&few), op).unwrap();
                assert!((volume(&c) - want).abs() < 0.01, "{h:e} {op:?}: {}", volume(&c));
                assert_eq!(parts(&c), parts(&d), "{h:e} {op:?}, along the axes and turned");
            }
        }
    }
}

/// The small pad agrees with the plate where they meet. Its plane is far off at
/// the other end of the plate.
#[test]
fn a_small_pad_does_not_tilt_a_large_plate() {
    for tilt in [1e-10, 5e-10, 4e-8, 9e-8] {
        for t in [turn(Vec3::Z, 0.0), turn(vec3(1.0, 2.0, 3.0), 0.4)] {
            let lean = Transform::rotate(vec3(0.0, 0.0, 10.0), Vec3::Y, -tilt);
            let plate = block_between(Vec3::ZERO, vec3(1000.0, 1000.0, 10.0)).transformed(&t);
            let pad = block_between(vec3(-1.0, 10.0, 5.0), vec3(1.0, 12.0, 10.0));
            let pad = pad.transformed(&t.after(&lean));
            let corner = block_between(vec3(900.0, 900.0, 5.0), vec3(950.0, 950.0, 15.0));
            for (a, b) in [(&plate, &pad), (&pad, &plate)] {
                let c = union(a, b).unwrap();
                assert!(edges_off(&c) < 1.01, "{tilt:e}: {} tolerances", edges_off(&c));
                assert!((volume(&c) - 1e7 - 10.0).abs() < 0.2);
                let cut = volume(&c) - volume(&subtract(&c, &corner.transformed(&t)).unwrap());
                assert!((cut - 12500.0).abs() < 0.01, "{tilt:e}: the pocket takes {cut}");
            }
        }
    }
}

/// Each block is a little higher than the one before, so that neighbours agree
/// and the first and the last do not.
#[test]
fn a_row_of_blocks_does_not_carry_the_top_away() {
    for swap in [false, true] {
        let mut row = block_between(Vec3::ZERO, vec3(10.0, 10.0, 10.0));
        for i in 1..14 {
            let x = 10.0 * i as f64;
            let top = 10.0 + 0.9 * TOL * i as f64;
            let next = block_between(vec3(x, 0.0, 0.0), vec3(x + 10.0, 10.0, top));
            row = if swap { union(&next, &row) } else { union(&row, &next) }.unwrap();
            check(&row, TOL).unwrap();
            assert!(edges_off(&row) < 1.01, "{i}: {} tolerances", edges_off(&row));
        }
        for angle in [1.0f64, 0.1, 0.01, 0.003] {
            let tilt = Transform::rotate(Vec3::ZERO, Vec3::Y, angle);
            let tool = block_between(vec3(-500.0, -7.0, 0.0), vec3(500.0, 33.0, 400.0));
            let tool = tool.transformed(&Transform::translate(vec3(72.3, 0.0, 10.0)).after(&tilt));
            let cut = volume(&row) - volume(&attempt(&row, &tool, Op::Subtract, TOL).unwrap());
            // The cut goes down from the top at 72.3, and may come out below.
            let (all, long) = (140.0 - 72.3, (10.0 / angle.tan()).min(140.0 - 72.3));
            let want = 10.0 * (10.0 * (all - long) + long * long * angle.tan() / 2.0);
            assert!((cut - want).abs() < 1e-3, "at {angle}: {cut} and not {want}");
        }
    }
}

/// The rounded corner of the prism has a hundred facets, and the cut goes through all
/// of them. With facets of half a tolerance each corner of the cut is within the
/// tolerance of the next, but the row of them is fifty tolerances long. It is not one
/// corner.
#[test]
fn a_row_of_tiny_facets_is_not_one_corner() {
    let cut = block_between(vec3(5.0, 5.0, 5.0), vec3(20.0, 20.0, 20.0));
    for facet in [3e-8, 5e-8, 9e-8, 1.1e-7, 2e-7, 1e-6] {
        let r = 100.0 * facet / FRAC_PI_2;
        let round = (0..=100).map(|i| {
            let a = FRAC_PI_2 * i as f64 / 100.0;
            vec2(10.0 - r + r * f64::cos(a), 10.0 - r + r * f64::sin(a))
        });
        let mut base = vec![vec2(0.0, 0.0), vec2(10.0, 0.0)];
        base.extend(round);
        base.push(vec2(0.0, 10.0));
        let whole = prism(&Frame::WORLD, &base, 10.0);
        if facet < 0.95 * TOL {
            let first = attempt(&whole, &cut, Op::Subtract, TOL);
            assert_eq!(first.err(), Some(BooleanError::Crowded), "facets of {facet:e}");
        }
        let rest = subtract(&whole, &cut).unwrap();
        assert_eq!(rest.face_count(), whole.face_count() + 3, "facets of {facet:e}");
        assert!((volume(&rest) - 875.0).abs() < 1e-6, "facets of {facet:e}");
    }
}

/// Two pairs of balls in one operation. The first two overlap by about the tolerance,
/// so it is doubtful whether they have anything in common. The other two share a lens
/// that is eight tolerances thick. A coarser tolerance settles the doubt, but it also
/// takes the lens away, and nothing in the result would show that.
#[test]
fn a_thin_lens_beside_a_doubtful_one_is_kept() {
    let ball = |x: f64, y: f64| sphere(&Frame::from_z(vec3(x, y, 0.0), Vec3::Z), 10.0);
    let two = |x: f64, y: f64| union(&ball(x, 0.0), &ball(y, 50.0)).unwrap();
    let lens = vec3(10.0 - 4.0 * TOL, 50.0, 0.0);
    for overlap in [0.5, 0.95, 1.0, 1.05, 1.1, 1.5, 3.0] {
        let (a, b) = (two(0.0, 0.0), two(20.0 - overlap * TOL, 20.0 - 8.0 * TOL));
        for (a, b) in [(&a, &b), (&b, &a)] {
            for coarse in [10.0, 100.0] {
                assert!(attempt(a, b, Op::Intersect, coarse * TOL).is_ok_and(|c| c.is_empty()));
            }
            if let Ok(c) = intersect(a, b) {
                assert_eq!(contains(&c, lens, 0.0), Side::In, "beside an overlap of {overlap}");
            }
        }
    }
}

/// Half spaces, each a point on the plane and the outward normal.
type Planes = Vec<(Point, Vec3)>;

fn holds(planes: &[(Point, Vec3)], p: Point) -> bool {
    planes.iter().all(|&(o, n)| (p - o).dot(n) < 0.0)
}

/// One point in each cell into which the planes cut space, as long as the cell
/// is not a sliver. Every cell has a corner where three planes meet.
fn cells(planes: &Planes) -> Vec<Point> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    let n = planes.len();
    for (i, j, k) in (0..n).flat_map(|i| (0..i).flat_map(move |j| (0..j).map(move |k| (i, j, k)))) {
        let [(a, x), (b, y), (c, z)] = [planes[i], planes[j], planes[k]];
        let det = x.dot(y.cross(z));
        if det.abs() < 0.3 {
            continue;
        }
        let p = (y.cross(z) * a.dot(x) + z.cross(x) * b.dot(y) + x.cross(y) * c.dot(z)) / det;
        for s in 0..8 {
            let way = |bit: i32| if s & bit == 0 { 0.1 } else { -0.13 };
            let q = p + x * way(1) + y * way(2) + z * way(4);
            let key: Vec<bool> = planes.iter().map(|&(o, n)| (q - o).dot(n) < 0.0).collect();
            if planes.iter().all(|&(o, n)| (q - o).dot(n).abs() > 1e-3) && seen.insert(key) {
                out.push(q);
            }
        }
    }
    out
}

/// A block and its six planes.
fn block_of(a: Vec3, b: Vec3, t: &Transform) -> (Body, Planes) {
    let sides = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().flat_map(|n| [(b, n), (a, -n)]);
    let planes = sides.map(|(p, n)| (t.point(p), t.dir(n).unit())).collect();
    (block_between(a, b).transformed(t), planes)
}

/// Two blocks with corners on a lattice, one of them moved and turned by next to
/// nothing.
fn random_pair(r: &mut Rng) -> [(Body, Planes); 2] {
    fn pick<T: Copy>(r: &mut Rng, of: &[T]) -> T {
        of[(r.next_u64() % of.len() as u64) as usize]
    }
    let way = |r: &mut Rng| match pick(r, &[0, 1, 2, 3]) {
        0 => Vec3::X,
        1 => Vec3::Z,
        _ => vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit(),
    };
    let angle = [0.0, 0.0, 1e-12, 1e-10, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2];
    let off = [0.0, 0.0, 1e-10, 1e-9, 1e-8, 5e-8, 9e-8, 2e-7, 5e-7, 1e-6, 1e-5, 1e-4];
    let (angle, off) = (pick(r, &angle), pick(r, &off));
    let at =
        vec3(pick(r, &[0.0, 2.0, 4.0, 10.0]), pick(r, &[0.0, 2.0, 4.0]), pick(r, &[0.0, 4.0, 8.0]));
    let lean = Transform::rotate(at, way(r), angle);
    let move_by = Transform::translate(way(r) * off).after(&lean);
    let whole = match pick(r, &[0, 0, 1]) {
        0 => turn(Vec3::Z, 0.0),
        _ => {
            let far = Transform::translate(vec3(400.0, -300.0, 100.0));
            far.after(&turn(vec3(0.3, -0.5, 0.8), 0.83))
        }
    };
    let a = block_of(Vec3::ZERO, vec3(10.0, 10.0, 10.0), &whole);
    [a, block_of(at, at + vec3(6.0, 6.0, 6.0), &whole.after(&move_by))]
}

/// What went wrong, or `None` for a refusal.
fn judge([(a, p), (b, q)]: &[(Body, Planes); 2]) -> Result<(), Option<String>> {
    let points = cells(&p.iter().chain(q).copied().collect());
    let few = turn(vec3(1.0, 2.0, 3.0), 1e-3);
    let mut refused = false;
    for op in OPS {
        let Ok(c) = boolean(a, b, op) else {
            refused = true;
            continue;
        };
        let bad = points.iter().find(|&&x| {
            let want = op.keeps(holds(p, x), holds(q, x));
            if c.is_empty() {
                want
            } else {
                point_in_body(&c, x, TOL).is_some_and(|got| got != want)
            }
        });
        if let Some(x) = bad {
            return Err(Some(format!("{op:?} is wrong at {x:?}")));
        }
        check(&c, TOL).map_err(|e| Some(format!("{op:?}: {e}")))?;
        if op != Op::Subtract
            && let Ok(d) = boolean(b, a, op)
            && (volume(&c) - volume(&d)).abs() > 1e-4
        {
            let (v, w) = (volume(&c), volume(&d));
            return Err(Some(format!("{op:?} gives {v} or {w}, by the order")));
        }
        // Along the axes and turned, unless a contact is so close to a tolerance
        // that rounding decides.
        if let (Ok(c), Ok(d)) =
            (attempt(a, b, op, TOL), attempt(&a.transformed(&few), &b.transformed(&few), op, TOL))
            && parts(&c)[1] != parts(&d)[1]
        {
            return Err(Some(format!("{op:?}: {:?} and turned {:?}", parts(&c), parts(&d))));
        }
    }
    if refused { Err(None) } else { Ok(()) }
}

/// Number of pairs that were refused.
fn run(seeds: std::ops::Range<u64>) -> usize {
    let all = seeds.map(|seed| (seed, judge(&random_pair(&mut Rng::new(seed)))));
    let bad: Vec<_> = all.filter_map(|(seed, r)| Some((seed, r.err()?))).collect();
    let wrong = bad.iter().filter_map(|(seed, e)| Some(format!("pair {seed}: {}", e.as_ref()?)));
    let wrong: Vec<String> = wrong.collect();
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    bad.len()
}

#[test]
fn random_pairs_that_agree_almost() {
    // Faces can be a few tolerances apart at an angle of a tenth of a millionth. Then
    // even the order of their edges is not known, and a refusal is right.
    let refused = run(0..300);
    assert!(refused <= 5, "{refused} of 300 refused");
}

#[test]
#[ignore = "takes minutes"]
fn many_random_pairs_that_agree_almost() {
    let refused = run(1000..31000);
    println!("{refused} of 30000 refused");
}

/// A boolean invents no surface and no corner, so what is cut out and put back
/// leaves every corner where it was, to the last bit.
#[test]
fn a_piece_that_is_put_back_leaves_no_trace() {
    let whole = turn(vec3(0.3, -0.5, 0.8), 0.83);
    let block = block_between(Vec3::ZERO, vec3(10.0, 10.0, 10.0)).transformed(&whole);
    let corners = |b: &Body| {
        let mut list: Vec<[u64; 3]> =
            b.vertices().map(|(_, v)| [v.p.x, v.p.y, v.p.z].map(f64::to_bits)).collect();
        list.sort_unstable();
        list
    };
    let mut r = Rng::new(7);
    let mut body = block.clone();
    for _ in 0..40 {
        let mut any = || vec3(r.unit(), r.unit(), r.unit());
        let (at, axis) = (any() * 10.0, any() - vec3(0.5, 0.5, 0.5));
        let t = Transform::translate(at).after(&turn(axis, 6.0 * r.unit()));
        let tool = match r.next_u64() % 3 {
            0 => cylinder(&Frame::from_z(Vec3::ZERO, Vec3::Z), 2.0, 7.0),
            1 => cone(&Frame::from_z(Vec3::ZERO, Vec3::Z), 2.0, 1.0, 5.0),
            _ => block_between(vec3(-2.0, -2.0, -2.0), vec3(2.0, 3.0, 4.0)),
        };
        let tool = tool.transformed(&whole.after(&t));
        let piece = intersect(&body, &tool).unwrap();
        body = union(&subtract(&body, &tool).unwrap(), &piece).unwrap();
        assert_eq!(corners(&body), corners(&block));
        assert_eq!(body.face_count(), 6);
    }
}

/// A hole that reaches a wall within a tolerance can touch it at one end and cut it at
/// the other. There the edge of the hole is a straight line for a thousandth of a
/// millimetre, across the hole and not along it. The volume once left such lines out,
/// and was off by 0.05.
#[test]
fn a_hole_that_just_reaches_a_wall_has_its_whole_volume() {
    let mut rng = Rng::new(5);
    let (mut cut, mut across) = (0, 0);
    for k in 0..600 {
        let mut d = || vec3(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5);
        let f = Frame::from_zx(d() * 200.0, d(), d());
        let at = |x: f64, y: f64, z: f64| f.at(f.o + f.x * x + f.y * y + f.z * z);
        let plate = block(&f, vec3(20.0, 20.0, 10.0));
        let (tool, hole) = if k % 2 == 0 {
            (cylinder(&at(5.0 - TOL, 9.0, -1.0), 5.0, 12.0), 250.0 * PI)
        } else {
            (cone(&at(5.0 - TOL, 9.0, 0.0), 3.0, 5.0, 10.0), 490.0 / 3.0 * PI)
        };
        let Ok(b) = subtract(&plate, &tool) else { continue };
        cut += 1;
        let line = |e: &heartwood::topo::Edge| {
            let short = e.geom.start().dist(e.geom.end()) < 0.01;
            short && matches!(e.geom.curve, heartwood::geom::Curve::Line { .. })
        };
        across += b.edges().any(|(_, e)| line(e)) as i32;
        check(&b, TOL).unwrap();
        assert!((volume(&b) - (4000.0 - hole)).abs() < 1e-5, "{k}: {}", volume(&b));
    }
    assert!(cut > 500 && across > 20, "{cut} cuts, {across} with a line across");
}
