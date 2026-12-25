//! Bodies that break one promise of `check` each.

#[path = "common/lists.rs"]
mod lists;

use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere};
use heartwood::sweep::{Profile, extrude};
use heartwood::topo::{Body, CheckError, EdgeGeom, VertId, check};
use lists::{Lists, sheet, walled_ring};
use std::f64::consts::TAU;
use std::sync::Arc;

const W: Frame = Frame::WORLD;
const TOL: f64 = 1e-6;

fn cube() -> Lists {
    Lists::of(&block(&W, Vec3::splat(2.0)))
}
fn small_cube(x: f64, y: f64, z: f64) -> Lists {
    Lists::of(&block(&W.at(vec3(x, y, z)), Vec3::splat(0.5)))
}
/// Its wall is face 0. Edge 0 is below and edge 1 above.
fn rod() -> Lists {
    Lists::of(&cylinder(&W, 1.0, 2.0))
}
/// Its round face is the last one.
fn tip() -> Lists {
    Lists::of(&cone(&W, 0.0, 1.0, 2.0))
}
/// A quarter of a rod.
fn wedge() -> Lists {
    let mut p = Profile::on(W);
    p.move_to((0.0, 0.0)).line_to((1.0, 0.0)).arc_to(
        (0.0, 0.0),
        (0.0, 1.0),
        heartwood::sweep::Turn::Left,
    );
    Lists::of(&extrude(&p.line_to((0.0, 0.0)).close().build().unwrap(), Vec3::Z).unwrap())
}

fn asked(l: &Lists) -> Result<(), CheckError> {
    check(&l.body(), TOL)
}

/// Asserts that the check refuses each body for the reason given.
macro_rules! refused {
    ($($name:literal: $body:expr => $why:pat,)+) => {
        $({
            let got = asked(&$body);
            assert!(matches!(got, Err($why)), "{}: {got:?}", $name);
        })+
    };
}

/// Changes the frame of a surface.
fn frame(s: &mut Surface, change: impl FnOnce(&mut Frame)) {
    match s {
        Surface::Plane(f)
        | Surface::Cylinder { f, .. }
        | Surface::Cone { f, .. }
        | Surface::Sphere { f, .. }
        | Surface::Torus { f, .. } => change(f),
        Surface::Nurbs(_) => unreachable!(),
    }
}

#[test]
fn numbers_of_vertices_and_surfaces() {
    use CheckError::*;
    let ring = |major: f64, minor: f64| {
        walled_ring(&W, 3.0, 1.0, &[]).but(|l| l.faces[0].0 = Surface::Torus { f: W, major, minor })
    };
    let slope = |x: f64, y: f64| {
        tip().but(|l| {
            let Surface::Cone { sin, cos, .. } = &mut l.faces[1].0 else { panic!() };
            (*sin, *cos) = (*sin * x, *cos * y);
        })
    };
    refused! {
        "a point not a number": cube().but(|l| l.verts[0].0.x = f64::NAN) => BadVertex(VertId(0)),
        "a point without an end": cube().but(|l| l.verts[3].0.z = f64::INFINITY) => BadVertex(VertId(3)),
        "a tolerance below zero": cube().but(|l| l.verts[0].1 = -1e-7) => BadVertex(VertId(0)),
        // The cube is 3.46 long from corner to corner.
        "a tolerance of a part of the body": cube().but(|l| l.verts[0].1 = 5e-3) => BadVertex(VertId(0)),
        "a frame for the left hand": cube().but(|l| frame(&mut l.faces[0].0, |f| f.y = -f.y)) => BadSurface(_),
        "x of length 1.000001": cube().but(|l| frame(&mut l.faces[0].0, |f| {
            f.x = f.x * 1.000_001;
            f.y = f.y * 1.000_001;
        })) => BadSurface(_),
        "z of length 1.000001": cube().but(|l| frame(&mut l.faces[0].0, |f| {
            f.z = f.z * 1.000_001;
            f.y = f.y * 1.000_001;
        })) => BadSurface(_),
        "x leaning along z": cube().but(|l| frame(&mut l.faces[0].0, |f| {
            f.x = (f.x + f.z * 1e-3).unit();
            f.y = f.z.cross(f.x);
        })) => BadSurface(_),
        "an origin without an end": cube().but(|l| frame(&mut l.faces[0].0, |f| f.o.x = f64::INFINITY)) => BadSurface(_),
        "a cone whose sine is too large": slope(1.0 + 1e-6, 1.0) => BadSurface(_),
        "a cone whose cosine is too small": slope(1.0, 1.0 - 1e-6) => BadSurface(_),
        "a cone that is a cylinder": rod().but(|l| l.faces[0].0 = Surface::Cone { f: W, r: 1.0, sin: 0.0, cos: 1.0 }) => BadSurface(_),
        "a cone that is a plane": cube().but(|l| l.faces[0].0 = Surface::Cone { f: W, r: 1.0, sin: 1.0, cos: 0.0 }) => BadSurface(_),
        "a cone that opens backwards": slope(-1.0, 1.0) => BadSurface(_),
        "a cone upside down": slope(1.0, -1.0) => BadSurface(_),
        "a ring through itself": ring(0.5, 1.0) => BadSurface(_),
        "a ring on the wrong side of its axis": ring(-3.0, 1.0) => BadSurface(_),
        // The numbers of a whole ring are only compared. What stops this one is that its
        // volume is not a number.
        "a ring without a middle": ring(f64::INFINITY, 1.0) => InsideOut(_),
    }
    // What is allowed at the same places.
    for good in [
        cube().but(|l| l.verts[0].1 = 3e-3),
        // A small body may still have the tolerance of a coarse file.
        Lists::of(&block(&W, Vec3::splat(0.01))).but(|l| l.verts[0].1 = 5e-5),
        // The tip of this cone is in the origin of its frame, so its radius there is 0.
        tip(),
    ] {
        assert_eq!(asked(&good), Ok(()));
    }
}

#[test]
fn numbers_and_ranges_of_curves() {
    use CheckError::*;
    let wedge = wedge();
    let arc = |g: &EdgeGeom| matches!(g.curve, Curve::Circle { .. });
    let bow = wedge.edges.iter().position(|e| arc(&e.0)).unwrap();
    let round = |l: &mut Lists, change: fn(&mut Frame, &mut f64)| {
        l.curve(0, |g| {
            let Curve::Circle { mut f, mut r } = g.curve else { panic!() };
            change(&mut f, &mut r);
            (Curve::Circle { f, r }, g.t0, g.t1)
        })
    };
    refused! {
        // The same line, run through at another speed.
        "a direction of length 2": cube().but(|l| l.curve(0, |g| {
            let Curve::Line { o, d } = g.curve else { panic!() };
            (Curve::Line { o, d: d * 2.0 }, 0.0, 1.0)
        })) => BadCurve(_),
        // The same circle, half a turn on.
        "a radius below zero": rod().but(|l| round(l, |_, r| *r = -*r)) => BadCurve(_),
        // The same circle, run through the other way.
        "a circle for the left hand": rod().but(|l| round(l, |f, _| f.y = -f.y)) => BadCurve(_),
        "an ellipse with a half axis below zero": rod().but(|l| l.curve(0, |_| {
            (Curve::Ellipse { f: W, a: 1.0, b: -1.0 }, 0.0, TAU)
        })) => BadCurve(_),
        "a ring of 3 radians": rod().but(|l| l.curve(0, |g| (g.curve, 0.0, 3.0))) => BadRange(_),
        "a ring of two turns": rod().but(|l| l.curve(0, |g| (g.curve, 0.0, 2.0 * TAU))) => BadRange(_),
        // Its ends are right.
        "an arc of five quarters": wedge.clone().but(|l| {
            l.curve(bow, |g| (g.curve, g.t0, g.t1 + TAU))
        }) => BadRange(_),
        "a ring that is a line": rod().but(|l| l.curve(0, |_| {
            (Curve::line(vec3(1.0, 0.0, 0.0), vec3(1.0, 1.0, 0.0)), 0.0, 1.0)
        })) => BadRange(_),
        // Its ends are right.
        "a line that runs backwards": cube().but(|l| l.curve(0, |g| {
            let back = Curve::line(g.end(), g.start());
            (back, g.t1, g.t0)
        })) => BadRange(_),
        "edges of 5e-8": Lists::of(&block(&W, Vec3::splat(5e-8))) => BadRange(_),
    }
    // Two rods that cross meet in two closed curves without a formula. One of them is run
    // through twice.
    let side = Frame::from_z(vec3(-3.0, 0.0, 1.0), Vec3::X);
    let cross = heartwood::boolean::union(&cylinder(&W, 1.0, 2.0), &cylinder(&side, 0.5, 6.0));
    let cross = Lists::of(&cross.unwrap());
    let curve = cross.edges.iter().position(|e| matches!(e.0.curve, Curve::Section(_))).unwrap();
    assert_eq!(asked(&cross), Ok(()));
    let twice = cross.but(|l| l.curve(curve, |g| (g.curve, g.t0, 2.0 * g.t1 - g.t0)));
    assert!(matches!(asked(&twice), Err(BadRange(_))), "{:?}", asked(&twice));
    // Two boxes that do not hold the whole edge.
    for (low, high) in [(0.0, 0.5), (0.5, 1.0)] {
        let l = cube().but(|l| {
            let g = &mut l.edges[0].0;
            let ends = [g.start().lerp(g.end(), low), g.start().lerp(g.end(), high)];
            g.bbox = heartwood::math::Aabb::from_points(ends);
        });
        assert_eq!(asked(&l), Err(BadCurve(heartwood::topo::EdgeId(0))));
    }
    assert_eq!(asked(&wedge), Ok(()));
    assert_eq!(asked(&Lists::of(&block(&W, Vec3::splat(2e-5)))), Ok(()));
}

#[test]
fn edges_faces_and_vertices_that_refer_to_each_other() {
    use CheckError::*;
    refused! {
        "an edge without a face": cube().but(|l| {
            l.edges.push((EdgeGeom::new(Curve::circle(W, 0.5), 0.0, TAU), vec![]));
        }) => EdgeUses(_, 0),
        "a face is missing": cube().but(|l| _ = l.faces.pop()) => EdgeUses(_, 1),
        "one face turned over": cube().but(|l| {
            let one = Lists { faces: vec![l.faces[0].clone()], ..Lists::default() }.turned();
            l.faces[0] = one.faces[0].clone();
        }) => EdgeUses(_, 2),
        "one face twice": cube().but(|l| l.faces.push(l.faces[0].clone())) => EdgeUses(_, 3),
        "a vertex without an edge": cube().but(|l| l.verts.push((Vec3::splat(1.0), 0.0))) => LooseVertex(VertId(8)),
        "the ends of an edge exchanged": cube().but(|l| l.edges[0].1.reverse()) => VertexOffEdge(_, _),
        "a vertex next to the start of an edge": cube().but(|l| l.verts[0].0.x -= 5e-6) => VertexOffEdge(_, _),
        "a vertex next to the end of an edge": cube().but(|l| l.verts[7].0.x += 5e-6) => VertexOffEdge(_, _),
        "a loop without edges": cube().but(|l| l.faces[0].2.push(vec![])) => OpenLoop(_, 1),
        "edges of a loop in the wrong order": cube().but(|l| l.faces[2].2[0].swap(1, 2)) => OpenLoop(_, 0),
        "two rings as one loop": rod().but(|l| l.faces[0].2 = vec![vec![(0, true), (1, false)]]) => OpenLoop(_, 0),
    }
    let far = cube().but(|l| {
        l.verts[7].0.x += 5e-6;
        l.verts[7].1 = 4.5e-6;
    });
    assert_eq!(asked(&far), Ok(()), "the tolerance of the vertex counts");

    // An edge can be there before its vertices are. Then nobody has counted its ends.
    let l = cube();
    let mut b = Body::new();
    let ends = |v: &[usize]| [VertId(v[0] as u32), VertId(v[1] as u32)];
    b.add_edge(Arc::new(l.edges[0].0.clone()), ends(&l.edges[0].1));
    l.verts.iter().for_each(|v| _ = b.add_vertex(v.0));
    l.edges[1..].iter().for_each(|(g, v)| _ = b.add_edge(Arc::new(g.clone()), ends(v)));
    for (_, f) in l.body().faces() {
        b.add_face(f.clone());
    }
    assert!(matches!(check(&b, TOL), Err(LooseVertex(_))));
    let mut gone = l.body();
    gone.remove_edge(heartwood::topo::EdgeId(0));
    assert_eq!(check(&gone, TOL), Ok(()), "an edge in use stays");
    gone.remove_vertex(VertId(0));
    assert_eq!(check(&gone, TOL), Ok(()), "a vertex in use stays");
}

#[test]
fn edges_that_leave_their_faces() {
    use CheckError::*;
    // From corner to corner in the plane of the bottom, but round: an arc that rises by h.
    let bulge = |h: f64| {
        cube().but(|l| {
            l.curve(0, |g| {
                let (p, q) = (g.start(), g.end());
                let half = 0.5 * p.dist(q);
                let (r, along) = ((half * half + h * h) / (2.0 * h), (q - p).unit());
                let up = along.cross(Vec3::Z);
                // It runs from up towards along.
                let f = Frame::from_zx(p.lerp(q, 0.5) - up * (r - h), up.cross(along), up);
                let a = heartwood::math::asin(half / r);
                (Curve::circle(f, r), -a, a)
            })
        })
    };
    refused! {
        "an edge that is round": bulge(0.01) => EdgeOffFace(_, _, _),
        "a bottom 1e-5 too low": cube().but(|l| frame(&mut l.faces[0].0, |f| f.o.z -= 1e-5)) => EdgeOffFace(_, _, _),
        "a bottom 1e-5 too high": cube().but(|l| frame(&mut l.faces[0].0, |f| f.o.z += 1e-5)) => EdgeOffFace(_, _, _),
        "a wall 1e-5 too wide": rod().but(|l| l.faces[0].0 = Surface::Cylinder { f: W, r: 1.0 + 1e-5 }) => EdgeOffFace(_, _, _),
        "a wall 1e-5 too narrow": rod().but(|l| l.faces[0].0 = Surface::Cylinder { f: W, r: 1.0 - 1e-5 }) => EdgeOffFace(_, _, _),
    }
}

/// A rod whose two rings have these directions on the wall.
fn wound(low: bool, high: bool) -> Lists {
    rod().but(|l| {
        l.faces[0].2 = vec![vec![(0, low)], vec![(1, high)]];
        (l.faces[1].2, l.faces[2].2) = (vec![vec![(0, !low)]], vec![vec![(1, !high)]]);
    })
}

#[test]
fn loops_that_bound_no_region() {
    use CheckError::*;
    let whole = |s: Surface| cube().but(|l| l.faces.push((s, true, vec![])));
    let two_tops = |n: usize| {
        // Separate lumps, whose tops lie in one plane and are given as one face.
        let all = [cube(), Lists::of(&block(&W.at(vec3(5.0, 0.0, 0.0)), Vec3::splat(2.0)))];
        let hole = Lists::of(
            &heartwood::boolean::subtract(
                &block(&W.at(vec3(0.0, 5.0, 0.0)), Vec3::splat(2.0)),
                &cylinder(&W.at(vec3(1.0, 6.0, -1.0)), 0.5, 4.0),
            )
            .unwrap(),
        );
        let mut l = all[0].clone();
        l = l.with(if n == 2 { all[1].clone() } else { hole });
        let top = |f: &lists::Sheet| match &f.0 {
            Surface::Plane(p) => p.z.z > 0.5 && p.o.z > 1.0,
            _ => false,
        };
        let (tops, rest): (Vec<_>, Vec<_>) = l.faces.into_iter().partition(top);
        assert_eq!(tops.len(), 2);
        let loops = tops.iter().flat_map(|f| f.2.clone()).collect();
        l.faces = rest;
        l.faces.push((tops[0].0.clone(), true, loops));
        l
    };
    refused! {
        "a cylinder without rings": whole(Surface::Cylinder { f: W, r: 1.0 }) => Unbounded(_),
        "a cone without rings": whole(Surface::cone(W, 1.0, 0.5)) => Unbounded(_),
        "a plane without a loop": whole(Surface::Plane(W)) => Unbounded(_),
        // A disc with a wall that goes up without an end.
        "a rod without a lid": rod().but(|l| {
            l.faces.pop();
            l.edges.pop();
            l.faces[0].2.pop();
        }) => Unbounded(_),
        "both rings to the left": wound(true, true) => Unbounded(_),
        "both rings to the right": wound(false, false) => Unbounded(_),
        "a wall outside its rings": wound(false, true) => Loops(_),
        "two squares as one face": two_tops(2) => Loops(_),
        "a square with a hole and another square": two_tops(3) => Loops(_),
        "a ring cut twice, both cuts to one side": walled_ring(&W, 3.0, 1.0, &[(0.0, true), (1.0, true)]) => Loops(_),
        "the same to the other side": walled_ring(&W, 3.0, 1.0, &[(0.0, false), (1.0, false)]) => Loops(_),
        // A side of a flat bar, 1e-4 high.
        "a narrow face outside its loop": Lists::of(&block(&W, vec3(2.0, 2.0, 1e-4))).but(|l| l.faces[2].1 = false) => Outside(_),
    }
    assert_eq!(asked(&wound(true, false)), Ok(()));
    // The bulging side of a barrel is on a ring that runs through itself, but the face
    // keeps away from that place.
    let mut barrel = Profile::on(W);
    barrel.move_to((0.0, -1.0)).line_to((1.0, -1.0));
    barrel.arc_to((-1.0, 0.0), (1.0, 1.0), heartwood::sweep::Turn::Left).line_to((0.0, 1.0));
    let barrel = barrel.close().build().unwrap();
    let barrel = heartwood::sweep::revolve(&barrel, Vec3::ZERO, Vec3::Y, TAU).unwrap();
    let round = |s: &Surface| matches!(s, Surface::Torus { major, .. } if *major < 0.0);
    assert!(barrel.faces().any(|f| round(&f.1.surface)));
    assert_eq!(check(&barrel, TOL), Ok(()));
}

#[test]
fn shells_that_are_no_solid_and_no_void() {
    use CheckError::*;
    let bowl = sphere(&W.at(Vec3::splat(1.0)), 0.5);
    let cap = heartwood::boolean::subtract(&bowl, &block(&W, vec3(2.0, 2.0, 1.2))).unwrap();
    let lens = cap.faces().position(|(_, f)| !f.surface.is_plane()).unwrap();
    refused! {
        "a void beside": cube().with(small_cube(5.0, 0.0, 0.0).turned()) => InsideOut(_),
        "a void that sticks out": cube().with(small_cube(1.75, 0.5, 0.5).turned()) => InsideOut(_),
        "nothing but a void": cube().turned() => InsideOut(_),
        "a ring with one wall and no space inside": walled_ring(&W, 3.0, 1.0, &[(0.0, false)]) => InsideOut(_),
        "a flat sheet in a cube": cube().with(sheet(&small_cube(0.5, 0.5, 0.5).body(), 1)) => Flat(_, _),
        "a round sheet in a cube": cube().with(sheet(&cap, lens)) => Flat(_, _),
    }
    assert_eq!(asked(&cube().with(small_cube(0.5, 0.5, 0.5).turned())), Ok(()));
    assert_eq!(asked(&cube().with(small_cube(5.0, 0.0, 0.0))), Ok(()));
    // The same two planes, but with space between them.
    let thin = Lists::of(&block(&W, vec3(2.0, 2.0, 1e-5)));
    assert_eq!(asked(&thin), Ok(()));
}

/// The comment of `check` accepts gaps up to `tol`.
#[test]
#[ignore = "check accepts an edge that is up to four times the tolerance off its face"]
fn an_edge_farther_from_its_face_than_the_tolerance() {
    let low = cube().but(|l| frame(&mut l.faces[0].0, |f| f.o.z -= 3.9 * TOL));
    assert!(matches!(asked(&low), Err(CheckError::EdgeOffFace(..))), "{:?}", asked(&low));
}

/// A solid may touch itself at a point, and STEP files hold such rings.
#[test]
#[ignore = "check refuses a ring whose hole is closed up to a point"]
fn a_ring_whose_hole_is_a_point() {
    let horn = Surface::Torus { f: W, major: 1.0, minor: 1.0 };
    let b = walled_ring(&W, 3.0, 1.0, &[]).but(|l| l.faces[0].0 = horn).body();
    let volume = heartwood::mass::mass(&b).volume;
    assert!((volume - 2.0 * std::f64::consts::PI.powi(2)).abs() < 1e-13 * volume);
    assert_eq!(check(&b, TOL), Ok(()));
}

/// Points closer than 1e-7 are the same point, so no edge may be that short. A second
/// block stands on the first one, 9e-8 too high and 9e-8 too far to the side.
#[test]
#[ignore = "a union of blocks that are not quite flush has edges shorter than the tolerance"]
fn a_block_that_is_almost_flush_with_the_one_below() {
    let next = heartwood::primitives::block_between(
        vec3(0.0, 0.0, 2.0 + 9e-8),
        vec3(2.0 + 9e-8, 2.0, 3.0),
    );
    let both = heartwood::boolean::union(&block(&W, Vec3::splat(2.0)), &next).unwrap();
    assert_eq!(check(&both, TOL), Ok(()));
}
