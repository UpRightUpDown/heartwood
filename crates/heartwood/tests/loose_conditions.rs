//! What a body has to meet whose edges lie a little off their faces. The
//! conditions go back to Jackson, Segal, and Qi and Shapiro, and are listed in
//! `docs/plan.md` under decision 6.

#[path = "common/loose.rs"]
mod loose;

use heartwood::audit::Rng;
use heartwood::boolean::{BooleanError, Input, Op, boolean, subtract, union};
use heartwood::geom::{Curve, Surface};
use heartwood::mass::mass;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains, ray};
use heartwood::topo::*;
use loose::*;
use std::sync::Arc;

/// The same body with other gaps and radii.
fn with_gaps(b: &Body, gap: impl Fn(&EdgeGeom) -> f64, radius: impl Fn(&Vertex) -> f64) -> Body {
    let mut out = Body::new();
    let verts: Vec<_> =
        b.vertices().map(|(id, v)| (id, out.add_vertex_tol(v.p, radius(v)))).collect();
    let vert = |v: VertId| verts.iter().find(|x| x.0 == v).map_or(VertId::NONE, |x| x.1);
    let edges: Vec<_> = b
        .edges()
        .map(|(id, e)| {
            let g = (*e.geom).clone();
            let gap = gap(&g);
            (id, out.add_edge(Arc::new(g.with_gap(gap)), e.v.map(vert)))
        })
        .collect();
    for (_, f) in b.faces() {
        let edge = |e: EdgeId| edges.iter().find(|x| x.0 == e).unwrap().1;
        let fins = |l: &Loop| l.iter().map(|x| Fin { edge: edge(x.edge), fwd: x.fwd }).collect();
        let loops: Vec<Vec<Fin>> = f.loops.iter().map(fins).collect();
        out.add_face(Face::new(f.surface.clone(), f.sense, loops));
    }
    out
}

/// The face at the far end of a block in the direction `n`, moved by `off`.
fn move_side(b: &Body, n: Vec3, off: f64) -> Body {
    let mut out = b.clone();
    let c = b.bbox().center();
    let far = |f: &Face| f.surface.closest(c + n * 1e3).dot(n) - (1.0 - f.normal(c).dot(n)) * 1e6;
    let id = b.faces().max_by(|x, y| far(x.1).total_cmp(&far(y.1))).unwrap().0;
    let f = out.remove_face(id).unwrap();
    let s = f.surface.transformed(&Transform::translate(n * off)).0;
    let loops: Vec<Vec<Fin>> = f.loops.iter().map(|l| l.iter().copied().collect()).collect();
    out.add_face(Face::new(s, f.sense, loops));
    honest(&out)
}

/// Condition 1: The radius of a vertex is at least the gap of every edge that ends there.
#[test]
fn a_vertex_holds_the_ends_of_its_edges() {
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let nested = |b: &Body| {
        b.edges().all(|(_, e)| e.v.iter().all(|&v| v.is_none() || b.vertex(v).tol >= e.geom.gap))
    };
    let part = with_gaps(&plate, |_| 1e-3, |_| 1e-5);
    assert!(nested(&part) && part.gap() == 1e-3);
    check(&part, 1e-7).unwrap();
    let tool =
        cylinder(&Frame::from_z(vec3(0.0, 0.0, -1.0), vec3(0.1, 0.0, 1.0).unit()), 4.0, 20.0);
    for op in [Op::Subtract, Op::Union, Op::Intersect] {
        let got = boolean(&part, &tool, op).unwrap();
        assert!(nested(&got), "{op:?}");
        assert!(nested(&got.transformed(&Transform::scale(Vec3::ZERO, 3.0))));
    }
}

/// Condition 2: The gap holds along the whole edge, and not only where one happens to look.
#[test]
fn a_gap_holds_along_the_whole_edge() {
    // The rim of a rod whose end is tilted: it is off the end by a sine, whose
    // largest values can lie anywhere.
    let (r, tilt) = (5.0, 1e-4);
    for k in 0..20 {
        let rod = cylinder(&Frame::WORLD, r, 10.0);
        let mut b = rod.clone();
        let top = rod.faces().find(|(_, f)| f.surface.is_plane() && f.surface.frame().o.z > 5.0);
        let f = b.remove_face(top.unwrap().0).unwrap();
        let axis = Transform::rotate(Vec3::ZERO, Vec3::Z, 0.05 * k as f64).dir(Vec3::X);
        let turn = Transform::rotate(vec3(0.0, 0.0, 10.0), axis, tilt);
        let loops: Vec<Vec<Fin>> = f.loops.iter().map(|l| l.iter().copied().collect()).collect();
        b.add_face(Face::new(f.surface.transformed(&turn).0, f.sense, loops));
        let most = r * tilt;
        let up = |g: &EdgeGeom| g.start().z > 5.0;
        let says = |x: f64| with_gaps(&b, |g| if up(g) { x * most } else { 0.0 }, |v| v.tol);
        check(&says(1.0001), 1e-9).unwrap();
        let e = check(&says(0.999), 1e-9);
        assert!(matches!(e, Err(CheckError::EdgeOffFace(..))), "turn {k}: {e:?}");
    }
}

/// Conditions 3 and 7: A gap does not grow so far that the edge would touch what it does not
/// meet. The operation is refused and names the edge.
#[test]
fn a_gap_does_not_grow_into_a_neighbour() {
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let off = 5e-5;
    let part = move_side(&plate, Vec3::Z, off);
    // A pad that is flush with the top as the edges have it, and so ends a little
    // below the face. The rim of its foot has to reach the face.
    let pad = |slit: f64| {
        let low = block_between(vec3(5.0, 5.0, 10.0), vec3(35.0, 40.0, 15.0));
        subtract(&low, &block_between(vec3(20.0, 10.0, 9.0), vec3(20.0 + slit, 20.0, 12.0)))
            .unwrap()
    };
    let got = union(&part, &pad(0.5)).unwrap();
    assert!(got.gap() < 1.1 * off, "{:e}", got.gap());
    check(&got, 1e-7).unwrap();
    // The two sides of a slit that is narrower than that would become one.
    match union(&part, &pad(0.8 * off)) {
        Err(BooleanError::TooWide(Input::Second, e)) => {
            let e = pad(0.8 * off).edge(e).geom.clone();
            assert!((e.mid().x - 20.0).abs() < off && (e.mid().z - 10.0).abs() < off);
        }
        x => panic!("{:?}", x.map(|b| (b.face_count(), b.gap()))),
    }
}

/// Condition 4: Two edges meet within the sum of what each of them may be off.
#[test]
fn two_edges_meet_within_the_sum_of_their_gaps() {
    // The side of one block runs along that of another, a little apart.
    let a = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let b = block_between(vec3(40.0, 0.0, 0.0), vec3(60.0, 30.0, 10.0));
    for (g, h) in [(1e-4, 1e-4), (1e-4, 2e-5), (2e-5, 1e-4)] {
        // More than the larger one, less than both together.
        let apart = 0.9 * (g + h);
        let part = with_gaps(&a, |_| g, |v| v.tol);
        let tool =
            with_gaps(&b.transformed(&Transform::translate(Vec3::X * apart)), |_| h, |v| v.tol);
        let got = union(&part, &tool).unwrap();
        assert_eq!(got.shells().len(), 1, "gaps {g:e} and {h:e}");
        let exact = union(&a, &b.transformed(&Transform::translate(Vec3::X * apart))).unwrap();
        assert_eq!(exact.shells().len(), 2);
    }
}

/// Condition 5: A point as close to an edge as its gap is on the boundary, and no ray gets
/// through there.
#[test]
fn a_point_within_the_gap_is_on_the_edge() {
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let part = move_side(&move_side(&plate, Vec3::Z, 1e-3), Vec3::X, 1e-3);
    let edge = vec3(40.0, 12.0, 10.0);
    // Between the two faces, past the end of both.
    for d in [vec3(5e-4, 0.0, 5e-4), vec3(-5e-4, 0.0, 5e-4), Vec3::ZERO] {
        assert!(matches!(contains(&part, edge + d, 1e-7), Side::On(_)), "{d:?}");
    }
    assert_eq!(contains(&part, edge + vec3(3e-3, 0.0, 3e-3), 1e-7), Side::Out);
    assert_eq!(contains(&part, edge - vec3(3e-3, 0.0, 3e-3), 1e-7), Side::In);
    for k in -20..=20 {
        let o = edge + vec3(1.0, 0.0, 1.0) * (k as f64 * 1e-4) + vec3(1.0, 0.0, -1.0) * 20.0;
        let hits = ray(&part, o, vec3(-1.0, 0.01, 1.0));
        assert!(hits.is_empty() || hits.len() == 2, "{k}: {hits:?}");
        let through = ray(&part, edge + vec3(k as f64 * 1e-4, 0.0, 20.0), vec3(-0.5, 0.0, -1.0));
        assert_eq!(through.len(), 2, "{k}: {through:?}");
    }
}

/// Condition 6: A gap at one edge does not blur what is elsewhere.
#[test]
fn a_gap_only_matters_where_it_is() {
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let part = move_side(&plate, -Vec3::X, -1e-3);
    // A hole half as large as the gap, a step and a pad a tenth as high, and a
    // cut that leaves a wall as thin.
    let hole = cylinder(&Frame::from_z(vec3(35.0, 15.0, -1.0), Vec3::Z), 5e-4, 12.0);
    let step = block_between(vec3(30.0, 20.0, 10.0 - 1e-4), vec3(41.0, 31.0, 11.0));
    let pad = block_between(vec3(20.0, 2.0, 10.0), vec3(25.0, 6.0, 10.0 + 1e-4));
    let slots =
        [35.0, 36.0 + 1e-4].map(|x| block_between(vec3(x, 2.0, 5.0), vec3(x + 1.0, 8.0, 11.0)));
    let build = |b: &Body| {
        let b = subtract(&subtract(b, &hole).unwrap(), &step).unwrap();
        slots.iter().fold(union(&b, &pad).unwrap(), |b, s| subtract(&b, s).unwrap())
    };
    let (got, want) = (build(&part), build(&plate));
    assert_eq!(got.face_count(), want.face_count());
    assert_eq!(got.gap(), part.gap());
    let loose = got.edges().filter(|(_, e)| e.geom.gap > 0.0).count();
    assert_eq!(loose, 4, "only the edges of the side that has moved");
    let d = mass(&got).volume - mass(&want).volume;
    assert!((d + 1e-3 * 300.0).abs() < 1e-6, "{d}");
}

/// Condition 8: Gaps and radii grow with the body, and a turn or a move leaves them alone.
#[test]
fn gaps_scale_with_the_body() {
    let part = honest(&shifted(&rounded_block(), 5e-4, &mut Rng::new(5)));
    let of = |b: &Body| -> Vec<f64> {
        let edges = b.edges().map(|(_, e)| e.geom.gap);
        edges.chain(b.vertices().map(|(_, v)| v.tol)).collect()
    };
    let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.2, 0.3, 0.9).unit(), 1.0);
    let old = of(&part);
    for (t, k) in [
        (turn, 1.0),
        (Transform::translate(vec3(1e3, 0.0, 0.0)), 1.0),
        (Transform::scale(Vec3::ZERO, 25.4), 25.4),
        (Transform::scale(Vec3::ZERO, 0.1), 0.1),
    ] {
        let new = part.transformed(&t);
        check(&new, 1e-8 * f64::max(k, 1.0)).unwrap();
        for (x, y) in old.iter().zip(of(&new)) {
            assert!((x * k - y).abs() <= 1e-12 * k, "{x:e} times {k} became {y:e}");
        }
    }
}

/// Condition 9: What is good as it is stays as it is, also if two of its corners are closer
/// together than their radii.
#[test]
fn an_operation_leaves_the_rest_alone() {
    // A plate with a short edge between two corners.
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let corner = block_between(vec3(-1.0, -1.0, -1.0), vec3(1e-3, 1e-3, 11.0));
    let part = with_gaps(&subtract(&plate, &corner).unwrap(), |_| 8e-4, |v| v.tol);
    let near = |b: &Body| {
        let list = b.vertices().filter(|(_, v)| v.p.x < 1.0 && v.p.y < 1.0);
        list.map(|(id, v)| (id, v.p, v.tol)).collect::<Vec<_>>()
    };
    assert_eq!(near(&part).len(), 6);
    let tool = cylinder(&Frame::from_z(vec3(30.0, 15.0, -1.0), Vec3::Z), 3.0, 20.0);
    for op in [Op::Subtract, Op::Union] {
        let got = boolean(&part, &tool, op).unwrap();
        assert_eq!(near(&got), near(&part), "{op:?}");
        assert_eq!(got.gap(), part.gap());
    }
}

/// Two faces only become one if every edge stays as close to its face as it says
/// (Theorem D). Otherwise both stay, and no gap grows to make them fit.
#[test]
fn faces_become_one_only_within_the_gaps() {
    let a = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let b = block_between(vec3(40.0, 0.0, 0.0), vec3(60.0, 30.0, 10.0));
    // The second block is higher by half a gap, and its edges are exact or loose.
    let up = Transform::translate(vec3(0.0, 0.0, 5e-5));
    let part = with_gaps(&a, |_| 1e-4, |v| v.tol);
    let exact = union(&part, &b.transformed(&up)).unwrap();
    assert_eq!(exact.face_count(), 6 + 2, "top and bottom stay apart");
    let both = union(&part, &with_gaps(&b.transformed(&up), |_| 1e-4, |v| v.tol)).unwrap();
    assert_eq!(both.face_count(), 6);
    for got in [exact, both] {
        check(&got, 1e-7).unwrap();
        assert!(got.gap() <= 1e-4 * 1.0001, "{:e}", got.gap());
        for (_, e) in got.edges() {
            let line = matches!(e.geom.curve, Curve::Line { .. });
            assert!(
                line && e
                    .uses
                    .iter()
                    .all(|u| matches!(got.face(u.face).surface, Surface::Plane(_)))
            );
        }
    }
}
