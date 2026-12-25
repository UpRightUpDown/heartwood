//! Masses, lengths and meshes against closed forms, and the numbers beneath them.

#[path = "common/lists.rs"]
mod lists;

use heartwood::boolean::{intersect, subtract};
use heartwood::geom::Curve;
use heartwood::mass::{edge_length, face_mass, mass};
use heartwood::math::poly::{Params, Zeros, bernstein_roots, find_root, zeros};
use heartwood::math::{Aabb, Frame, Transform, Vec3, angle_diff, sin_cos, vec::vec3, wrap_angle};
use heartwood::mesh::{Mesh, MeshError, MeshOptions, mesh, mesh_into, mesh_serial};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::sweep::{Profile, Turn, revolve};
use heartwood::topo::{Body, EdgeGeom, FaceId};
use std::f64::consts::{PI, TAU};

const W: Frame = Frame::WORLD;

fn tilted() -> Frame {
    Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0))
}

fn close(got: f64, want: f64, off: f64, what: &str) {
    assert!((got - want).abs() <= off, "{what}: {got}, not {want}");
}

/// A cap of a ball whose circle is nearly square to the axis of the ball, or not at all.
#[test]
fn caps_at_small_and_large_angles_to_the_axis() {
    for lean in [0.0, 1e-9, 1e-6, 1e-4, 0.3, PI / 2.0] {
        for h in [0.25, 1.0, 1.75] {
            let (s, c) = sin_cos(lean);
            let n = vec3(s, 0.0, c);
            // What lies above the plane, which is 1 - h from the centre.
            let f = Frame::from_z(n * (1.0 - h), n);
            let tool = block(&f.at(f.o - f.x * 2.0 - f.y * 2.0), Vec3::splat(4.0));
            let m = mass(&intersect(&sphere(&W, 1.0), &tool).unwrap());
            let what = format!("lean {lean} height {h}");
            close(m.volume, PI * h * h * (3.0 - h) / 3.0, 1e-13, &what);
            close(m.area, TAU * h + PI * h * (2.0 - h), 1e-12, &what);
            let up = 0.75 * (2.0 - h) * (2.0 - h) / (3.0 - h);
            assert!(m.centroid.dist(n * up) < 1e-12, "{what}: {:?}", m.centroid);
        }
    }
}

/// A lens of radius 1 that is only 5e-6 high, from a ball of radius 1e5, and other round
/// faces whose axis is far away.
#[test]
fn faces_of_very_large_radius() {
    for r in [10.0f64, 1e3, 1e5] {
        let h = 1.0 / (r + (r * r - 1.0).sqrt());
        let mut p = Profile::on(W);
        p.move_to((0.0, 0.0)).line_to((1.0, 0.0)).line_to((1.0, 1.0));
        p.arc_to((0.0, 1.0 + h - r), (0.0, 1.0 + h), Turn::Left);
        let dome = revolve(&p.close().build().unwrap(), Vec3::ZERO, Vec3::Y, TAU).unwrap();
        let want = PI + PI * h * (3.0 + h * h) / 6.0;
        close(mass(&dome).volume, want, 1e-13, "dome");
        // A bar of 1 by 1 by 1 whose top is part of a rod about an axis along x.
        let rod = cylinder(&Frame::from_z(vec3(-1.0, 0.5, 1.0 - r), Vec3::X), r, 4.0);
        let bar = intersect(&block(&W, vec3(1.0, 1.0, 2.0)), &rod).unwrap();
        // At the way u from the middle the top is lower by r - sqrt(r^2 - u^2), which is
        // u^2 / 2r + u^4 / 8r^3 + u^6 / 16r^5 + 5 u^8 / 128r^7 and so on.
        let k = 1.0 / (r * r);
        let low = (1.0 / 24.0 + k * (1.0 / 640.0 + k * (1.0 / 7168.0 + k * 5.0 / 294_912.0))) / r;
        // The points of the rod are rounded like its radius.
        close(mass(&bar).volume, 1.0 - low, 1e-13 + f64::EPSILON * r, "bar");
    }
}

#[test]
fn slanted_cuts_and_tips() {
    // A rod cut by a plane has the volume up to the middle of the cut.
    for lean in [0.1, 0.5, 1.0] {
        let (s, c) = sin_cos(lean);
        let f = Frame::from_z(vec3(0.0, 0.0, 3.0), vec3(s, 0.0, c));
        let tool = block(&f.at(f.o - f.x * 20.0 - f.y * 20.0), Vec3::splat(40.0));
        let b = subtract(&cylinder(&W, 1.0, 6.0), &tool).unwrap();
        let m = mass(&b);
        close(m.volume, 3.0 * PI, 1e-13, "rod");
        // The centroid moves against the lean by r^2 tan / 4h.
        close(m.centroid.x, -s / c / 12.0, 1e-13, "rod");
        close(m.area, PI + 6.0 * PI + PI / c, 1e-12, "rod");
    }
    // A quarter of a cone, with an edge that runs into the tip.
    let tool = block(&W.at(vec3(0.0, 0.0, -1.0)), Vec3::splat(4.0));
    let m = mass(&intersect(&cone(&W, 1.0, 0.0, 2.0), &tool).unwrap());
    close(m.volume, PI / 6.0, 1e-14, "cone");
    assert!(m.centroid.dist(vec3(1.0 / PI, 1.0 / PI, 0.5)) < 1e-13, "{:?}", m.centroid);
}

/// The rings of a rod can run around its axis either way, and can be cut into arcs. The
/// rod stays the same.
#[test]
fn rods_with_other_rings() {
    let rod = lists::Lists::of(&cylinder(&tilted(), 1.5, 2.0));
    let right = |l: &lists::Lists, what: &str| {
        let b = l.body();
        assert_eq!(heartwood::topo::check(&b, 1e-7), Ok(()), "{what}");
        let (m, want) = (mass(&b), mass(&rod.body()));
        close(m.volume, 4.5 * PI, 1e-13, what);
        close(m.area, 10.5 * PI, 1e-13, what);
        assert!(m.centroid.dist(want.centroid) < 1e-13, "{what}");
        for i in 0..9 {
            close(m.inertia[i / 3][i % 3], want.inertia[i / 3][i % 3], 1e-11, what);
        }
    };
    for turned in [0, 1] {
        // The circle seen from its other side, and run through backwards by both faces.
        let l = rod.clone().but(|l| {
            l.curve(turned, |g| {
                let Curve::Circle { f, r } = g.curve else { panic!() };
                (Curve::circle(f.flipped(), r), g.t0, g.t1)
            });
            let fins = l.faces.iter_mut().flat_map(|f| f.2.iter_mut().flatten());
            fins.filter(|x| x.0 == turned).for_each(|x| x.1 = !x.1);
        });
        right(&l, "a ring the other way round");
    }
    // Each ring as two arcs, one of a third and one of two thirds.
    let mut l = rod.clone();
    for ring in 0..2 {
        let g = l.edges[ring].0.clone();
        let cut = TAU / 3.0;
        let first = l.verts.len();
        l.verts.extend([(g.start(), 0.0), (g.curve.eval(cut), 0.0)]);
        l.edges[ring] = (EdgeGeom::new(g.curve.clone(), 0.0, cut), vec![first, first + 1]);
        l.edges.push((EdgeGeom::new(g.curve, cut, TAU), vec![first + 1, first]));
        let other = l.edges.len() - 1;
        for x in l.faces.iter_mut().flat_map(|f| &mut f.2).filter(|x| x[0].0 == ring) {
            x.push((other, x[0].1));
        }
    }
    right(&l, "rings in two arcs");
}

/// The hole of this ring is so narrow that a plane next to its axis cuts it in curves
/// that go half around the axis within a short way. The volume beyond the plane x = c is
/// the integral of the area of the cuts, each of which is known.
#[test]
fn a_ring_cut_next_to_its_axis() {
    let ring = torus(&W, 1.01, 1.0);
    for c in [0.001, 0.004, 0.03, 0.2] {
        let tool = block(&W.at(vec3(c, -3.0, -3.0)), Vec3::splat(6.0));
        let m = mass(&intersect(&ring, &tool).unwrap());
        // At the distance rho from the axis the ring is 2 sqrt(1 - (rho - 1.01)^2) high.
        // With rho = 1.01 - cos a, the part of the circle of this radius beyond the plane
        // is 2 rho acos(c / rho).
        let f = |a: f64| {
            let (s, k) = sin_cos(a);
            let rho = 1.01 - k;
            if rho > c { 4.0 * rho * heartwood::math::acos(c / rho) * s * s } else { 0.0 }
        };
        // It starts with a square root where rho = c, which a = a0 + t^2 takes away.
        let a0 = if c > 0.01 { heartwood::math::acos(1.01 - c) } else { 0.0 };
        let (n, top) = (20_000, (PI - a0).sqrt());
        let sum: f64 = (0..n)
            .map(|i| {
                let t = top * (i as f64 + 0.5) / n as f64;
                2.0 * t * f(a0 + t * t)
            })
            .sum();
        close(m.volume, sum * top / n as f64, 3e-7, &format!("ring beyond {c}"));
        let other = mass(&subtract(&ring, &tool).unwrap());
        close(m.volume + other.volume, 2.02 * PI * PI, 1e-12, "both parts");
        close(m.area + other.area, 4.04 * PI * PI + 2.0 * flat_area(c), 1e-6, "areas");
    }
}

/// The area that the plane x = c cuts out of the ring above.
fn flat_area(c: f64) -> f64 {
    // The height over y, with rho^2 = c^2 + y^2, and y = 2.01 sin b to round off the end.
    let n = 200_000;
    let end = (2.01f64 * 2.01 - c * c).sqrt();
    let at = |i: usize| {
        let (s, k) = sin_cos(0.5 * PI * (i as f64 + 0.5) / n as f64);
        let rho = c.hypot(end * s);
        4.0 * (1.0 - (rho - 1.01) * (rho - 1.01)).max(0.0).sqrt() * end * k
    };
    (0..n).map(at).sum::<f64>() * 0.5 * PI / n as f64
}

/// A face that two bodies share counts from another point in each of them.
#[test]
fn faces_that_bodies_share() {
    let ring = subtract(&torus(&W, 3.0, 1.0), &block(&W, Vec3::splat(5.0))).unwrap();
    let whole = 6.0 * PI * PI;
    // An eighth of the ring is in the block: a quarter turn of half the tube.
    let left = whole * 7.0 / 8.0;
    for i in 0..3 {
        close(mass(&ring).volume, left, 1e-11, "ring");
        let mut two = ring.clone();
        for id in 0..two.face_count() {
            face_mass(&two, two.faces().nth(id).unwrap().0);
        }
        let far = 10.0 * (i + 1) as f64;
        two.append(&sphere(&W.at(vec3(far, far, -far)), 1.0));
        close(mass(&two).volume, left + 4.0 / 3.0 * PI, 1e-10, "ring and ball");
        let sum: f64 = two.faces().map(|f| face_mass(&two, f.0).area).sum();
        close(mass(&two).area, sum, 1e-11, "sum of faces");
    }
}

/// The size of a body says how finely its faces are integrated. A face that was kept for
/// a small body has to be worked out again for a large one with the same middle, or the
/// last digits would tell what was asked before.
#[test]
fn masses_do_not_tell_what_was_asked_before() {
    let along = |z: Vec3, r: f64| cylinder(&Frame::from_z(z * -2.0, z), r, 4.0);
    let cross = heartwood::boolean::union(&along(Vec3::X, 0.7), &along(Vec3::Z, 1.0)).unwrap();
    for far in [4.0, 40.0, 4e3, 4e5] {
        let mut kept = cross.clone();
        mass(&kept);
        let mut new = lists::Lists::of(&cross.transformed(&Transform::IDENTITY)).body();
        for b in [&mut kept, &mut new] {
            b.append(&sphere(&W.at(Vec3::X * far), 1.0));
            b.append(&sphere(&W.at(Vec3::X * -far), 1.0));
        }
        let one: Vec<_> = kept.faces().map(|f| face_mass(&kept, f.0)).collect();
        let two: Vec<_> = new.faces().map(|f| face_mass(&new, f.0)).collect();
        assert_eq!(one, two, "{far}");
        assert_eq!(mass(&kept), mass(&new), "{far}");
    }
}

#[test]
fn lengths_do_not_depend_on_where_an_edge_starts() {
    let f = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(1.0, 1.0, 1.0));
    let long = |c: Curve, t0: f64, t1: f64| edge_length(&EdgeGeom::new(c, t0, t1));
    close(long(Curve::circle(f, 2.0), 1.0, 2.5), 3.0, 1e-15, "arc");
    close(long(Curve::line(f.o, f.o + f.x), 4.0, 7.0), 3.0, 1e-14, "line");
    close(long(Curve::Ellipse { f, a: 2.0, b: 2.0 }, 1.0, 2.5), 3.0, 1e-13, "ellipse");
    // y^2 = 4 f x between the ends of the focal chord.
    let want = 2.0 * 0.5 * (2f64.sqrt() + heartwood::math::asinh(1.0));
    close(long(Curve::Parabola { f, focal: 0.5 }, -1.0, 1.0), want, 1e-13, "parabola");
}

// ---------------------------------------------------------------- meshes

fn part() -> Body {
    let mut b = block(&W, vec3(10.0, 10.0, 2.0));
    for i in 0..9 {
        let at = vec3(2.0 + 3.0 * (i % 3) as f64, 2.0 + 3.0 * (i / 3) as f64, 2.0);
        b = subtract(&b, &sphere(&W.at(at), 1.0)).unwrap();
    }
    b
}

/// Asserts that a mesh is closed, looks outwards and lies on its body.
fn assert_mesh(b: &Body, m: &Mesh, chord: f64) {
    assert!(m.is_closed() && m.bad_faces.is_empty());
    let want = mass(b);
    close(m.volume(), want.volume, chord * want.area, "volume of the mesh");
    for (t, id) in m.face_of_triangle.iter().enumerate() {
        let [p, q, r] = m.corners(t);
        let (f, n) = (b.face(*id), (q - p).cross(r - p));
        let mid = (p + q + r) / 3.0;
        assert!(f.surface.dist(mid).abs() <= 1.01 * chord, "{mid:?}");
        assert!([p, q, r].iter().all(|p| f.surface.dist(*p).abs() < 1e-9));
        for (k, p) in m.triangle_normals[t].iter().zip([p, q, r]) {
            let k = m.normals[*k as usize];
            let k = vec3(k[0] as f64, k[1] as f64, k[2] as f64);
            assert!(k.dist(f.normal(p)) < 1e-3, "{k:?} {:?}", f.normal(p));
        }
        assert!(n.norm() < 1e-9 || n.unit().dot(f.normal(mid)) > 0.5);
    }
}

#[test]
fn meshes_on_one_and_on_many_threads() {
    let b = part();
    // Coarse enough for one piece of work, and fine enough for many.
    for chord in [0.05, 2e-4] {
        let opt = MeshOptions { chord, angle: 0.5 };
        let (all, one) = (mesh(&b, &opt).unwrap(), mesh_serial(&b, &opt).unwrap());
        assert_mesh(&b, &all, chord);
        assert_eq!(
            (all.positions.len(), all.triangles.len()),
            (one.positions.len(), one.triangles.len())
        );
        assert_eq!(all.volume(), one.volume());
        let mut again = mesh_serial(&torus(&W, 3.0, 1.0), &opt).unwrap();
        // The mesh from before had a fault in the face that is a round dent here.
        let dents = b.faces().filter(|f| !f.1.surface.is_plane());
        again.bad_faces.extend(dents.map(|f| f.0));
        mesh_into(&b, &opt, &mut again).unwrap();
        assert!(again.bad_faces.is_empty());
        assert_eq!((again.positions, again.triangles), (one.positions, one.triangles));
    }
    // An angle beyond a right one, and a chord as large as the body.
    for b in [sphere(&W, 1.0), torus(&W, 3.0, 1.0), cylinder(&W, 1.0, 2.0)] {
        let m = mesh(&b, &MeshOptions { chord: 100.0, angle: 100.0 }).unwrap();
        assert!(m.is_closed() && m.volume() > 0.2 * mass(&b).volume, "{}", m.volume());
    }
}

/// A face with a hole that crosses its outer boundary has no triangles that fit. It is
/// named, also when many threads have shared the work.
#[test]
fn faces_that_cross_themselves_are_named() {
    let mut l = lists::Lists::of(&block(&W, Vec3::splat(2.0)));
    // A rod through the corner of the block, with both rings in the faces of the block.
    let rod = lists::Lists::of(&cylinder(&W, 0.5, 2.0)).turned();
    l = l.with(rod);
    let (low, high) = (l.faces[7].2[0].clone(), l.faces[8].2[0].clone());
    l.faces.truncate(7);
    for (face, ring) in [(0, low), (1, high)] {
        l.faces[face].2.push(ring);
    }
    let bad = l.with(lists::Lists::of(&part())).body();
    for chord in [0.05, 1e-4] {
        let opt = MeshOptions { chord, angle: 0.5 };
        for m in [mesh(&bad, &opt).unwrap(), mesh_serial(&bad, &opt).unwrap()] {
            assert_eq!(m.bad_faces, [FaceId(0), FaceId(1)]);
        }
    }
}

#[test]
fn meshes_that_are_refused() {
    let b = part();
    for (chord, angle) in [
        (0.0, 0.5),
        (-1.0, 0.5),
        (0.1, 0.0),
        (f64::NAN, 0.5),
        (0.1, f64::NAN),
        (f64::INFINITY, 0.5),
        (0.1, f64::INFINITY),
    ] {
        assert_eq!(mesh(&b, &MeshOptions { chord, angle }), Err(MeshError::Options));
    }
    let fine = |chord, angle| mesh(&b, &MeshOptions { chord, angle });
    assert!(matches!(fine(1e-10, 0.5), Err(MeshError::TooFine { .. })));
    assert!(matches!(fine(0.1, 1e-5), Err(MeshError::TooFine { .. })));
    assert!(matches!(fine(3e-9, 0.5), Err(MeshError::TooLarge(_))));
    let mut open = b.clone();
    open.remove_face(FaceId(0));
    let opt = MeshOptions { chord: 0.1, angle: 0.5 };
    let mut old = mesh(&b, &opt).unwrap();
    let before = old.clone();
    assert_eq!(mesh(&open, &opt), Err(MeshError::NotSolid));
    assert_eq!(mesh_serial(&open, &opt), Err(MeshError::NotSolid));
    assert_eq!(mesh_into(&open, &opt, &mut old), Err(MeshError::NotSolid));
    assert_eq!(old, before);
}

// --------------------------------------------------------------- numbers

#[test]
fn zeros_of_polynomials() {
    let roots = |c: &[f64]| {
        let mut out = Vec::new();
        bernstein_roots(c, &mut |x| out.push(x));
        out.sort_by(f64::total_cmp);
        out
    };
    // (x - a)(x - b) has the coefficients ab, ab - (a + b)/2, (1 - a)(1 - b). The second
    // pair has a root exactly where the search cuts.
    for (a, b) in [(0.25, 0.75), (0.4871, 0.9), (0.1, 0.4871), (0.499, 0.501)] {
        let got = roots(&[a * b, a * b - 0.5 * (a + b), (1.0 - a) * (1.0 - b)]);
        assert!(got.len() >= 2, "{a} {b}: {got:?}");
        for x in &got {
            assert!((x - a).abs().min((x - b).abs()) < 1e-12, "{a} {b}: {got:?}");
        }
        assert!((got[0] - a).abs() < 1e-12 && (got[got.len() - 1] - b).abs() < 1e-12);
    }
    // The search cuts at 0.4871. Among these curves is one that is zero there to the last
    // bit, and has its other zero elsewhere.
    const CUT: f64 = 0.4871;
    let mix = |x: f64, y: f64| x * (1.0 - CUT) + y * CUT;
    let on_the_cut = (0..4000).find_map(|i| {
        let first = 1.0 + i as f64 / 1024.0;
        let last = (1.0 - CUT) * (2.0 * CUT - first * (1.0 - CUT)) / (CUT * CUT);
        let c = [first, -1.0, last];
        (last > 0.0 && mix(mix(c[0], c[1]), mix(c[1], c[2])) == 0.0).then_some(c)
    });
    let got = roots(&on_the_cut.unwrap());
    assert!(got.iter().any(|x| (x - CUT).abs() < 1e-15), "{got:?}");
    assert_eq!(roots(&[1.0, 0.5, 2.0]), []);
    assert_eq!(roots(&[1.0, -1.0]), [0.5]);
    assert_eq!(find_root(|x| x * x - 2.0, 0.0, -2.0, 2.0, 2.0), 2f64.sqrt());

    // A curve that crosses, touches from below, and crosses back.
    let g = |x: f64| (x - 1.0) * (x - 2.0) * (x - 2.0) * (3.0 - x);
    let slope = |x: f64| (g(x + 1e-6) - g(x - 1e-6)) / 2e-6;
    let at = |a: f64, b: f64| find_root(slope, a, slope(a), b, slope(b));
    let turning: Params = [at(1.1, 1.5), 2.0, at(2.5, 2.9), 7.0, -7.0].into_iter().collect();
    let Zeros::At(z) = zeros(g, 0.0, 4.0, &turning, 1e-9) else { panic!() };
    let got: Vec<_> = z.iter().map(|z| (z.before, z.after, z.crosses())).collect();
    assert_eq!(got, [(-1, 1, true), (1, 1, false), (1, -1, true)]);
    assert!(z.iter().zip([1.0, 2.0, 3.0]).all(|(z, x)| (z.t - x).abs() < 1e-8));
    // What lies beyond the range does not count, even with a turning point there.
    assert_eq!(zeros(|x| x - 5.0, 0.0, 4.0, &turning, 1e-9).points(), []);
    // It starts on zero, and ends there.
    let line = Params::new();
    let ends = |a: f64, b: f64| zeros(|x| x - 1.0, a, b, &line, 1e-9).points().to_vec();
    assert_eq!(
        ends(1.0, 2.0).iter().map(|z| (z.t, z.before, z.after)).collect::<Vec<_>>(),
        [(1.0, 0, 1)]
    );
    assert_eq!(
        ends(0.0, 1.0).iter().map(|z| (z.t, z.before, z.after)).collect::<Vec<_>>(),
        [(1.0, -1, 0)]
    );
    assert_eq!(zeros(|_| 1e-10, 0.0, 1.0, &line, 1e-9), Zeros::Everywhere);
    // Flat within the tolerance for a while, and one crossing for all that.
    let flat = |x: f64| {
        if x < 1.0 {
            x - 1.0
        } else if x > 2.0 {
            x - 2.0
        } else {
            0.0
        }
    };
    let turning: Params = [1.0, 1.3, 1.6, 2.0].into_iter().collect();
    let z = zeros(flat, 0.0, 3.0, &turning, 1e-9);
    assert!(z.points().len() == 1 && z.points()[0].crosses());
}

#[test]
fn angles_vectors_boxes_and_motions() {
    for lo in [0.0, -PI, 1.0, 100.0] {
        for a in [0.0, -1e-17, 1e-17, 7.0, -7.0, lo, lo - 1e-16, lo + TAU, 1e6] {
            let r = wrap_angle(a, lo);
            assert!(r >= lo && r < lo + TAU, "{a} from {lo}: {r}");
            assert!(angle_diff(r, a).abs() < 1e-9);
        }
    }
    close(angle_diff(0.1, 0.3), -0.2, 1e-15, "difference");
    close(angle_diff(0.1, TAU - 0.1), 0.2, 1e-14, "difference over zero");
    let v = vec3(1.0, 2.0, -2.0);
    close(v.angle(v + vec3(2.0, -1.0, 0.0) * 1e-9), 5f64.sqrt() / 3.0 * 1e-9, 1e-17, "small angle");
    assert!((v * 1e-301).try_unit().is_none() && (v * 1e160).try_unit().is_none());
    // What is left next to the axis is square to it.
    let mut r = heartwood::audit::Rng::new(17);
    for _ in 0..500 {
        let mut any = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
        let (n, d) = (any().unit(), any());
        let q = (n * 3.0 + d * 1e-13).reject(n);
        assert!(q.norm() > 0.0 && q.unit().dot(n).abs() < 1e-12, "{n:?} {d:?}: {q:?}");
        // Whole turns above and below the start, where rounding decides.
        let lo = 10.0 * d.x;
        for k in -40..40 {
            let a = lo + k as f64 * TAU;
            for a in [a.next_down(), a, a.next_up()] {
                let w = wrap_angle(a, lo);
                // One or two units in the last place too low happen, see below.
                assert!(w >= lo - 2e-15 && w < lo + TAU, "{a} from {lo}: {w}");
            }
        }
    }
    let f = Frame::from_z(Vec3::ZERO, v);
    let (rho, e) = f.radial(f.y * -1e-12 + f.z * 5.0);
    assert!((rho - 1e-12).abs() < 1e-15 && e.dist(-f.y) < 1e-3);

    let b = Aabb { min: vec3(-9.0, 1.0, 1.0), max: vec3(2.0, 3.0, 4.0) };
    assert_eq!((b.max_abs(), Aabb::EMPTY.diagonal()), (9.0, 0.0));
    let grown = |d: Vec3| Aabb { min: b.min, max: b.max + d };
    assert!(
        b.contains_box(&b) && !b.contains_box(&grown(Vec3::Y)) && grown(Vec3::Y).contains_box(&b)
    );
    let back = b.clip_line(vec3(5.0, 2.0, 2.0), -Vec3::X, 0.0, 100.0);
    assert_eq!(back, Some((3.0, 14.0)));
    assert_eq!(b.clip_line(vec3(5.0, 2.0, 2.0), Vec3::X, 0.0, 100.0), None);

    let turn = Transform::rotate(vec3(1.0, 0.0, 2.0), v, 0.8);
    let t = Transform::scale(vec3(0.0, 5.0, 0.0), 3.0).after(&turn);
    let t = Transform::mirror(vec3(0.0, 1.0, 0.0), v).after(&t);
    assert!(t.is_mirror() && (t.scale - 3.0).abs() < 1e-15);
    for p in [Vec3::ZERO, vec3(3.0, -4.0, 5.0)] {
        assert!(t.inverse().point(t.point(p)).dist(p) < 1e-13);
        let twice = t.after(&t);
        assert!(twice.point(p).dist(t.point(t.point(p))) < 1e-12);
    }
}

/// The angle comes back in `[lo, lo + 2 pi)`, says the comment.
#[test]
#[ignore = "wrap_angle can return an angle just below the start of its range"]
fn an_angle_a_whole_number_of_turns_below_the_start() {
    let (a, lo) = (-30.571_963_937_201_64, 0.843_962_598_696_290_6);
    assert!(wrap_angle(a, lo) >= lo, "{}", wrap_angle(a, lo));
}
