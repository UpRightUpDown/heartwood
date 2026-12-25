//! What a boolean did not do. A tool that misses is no error for the kernel, but it is
//! nearly always a mistake of whoever placed it.
//!
//! Nothing here is guessed from volumes or boxes: a tool is named only when the kernel says
//! that it shares no space with the body. Where the kernel has no answer, nothing is said.
//!
//! That question is not asked for a tool that has left a new face in the result, because
//! then it did something. In one case this hides a tool that did nothing: the body has a
//! face from the very same tool already, and another tool cuts that face in two.

use heartwood::Body;
use heartwood::boolean::{Op, intersect, subtract, subtract_all, union_all};
use heartwood::geom::Surface;
use heartwood::math::{Aabb, Vec3};
use heartwood::relate::{Clash, clash};
use heartwood::topo::{CheckError, EdgeId, Face, FaceId, check};
use std::collections::HashSet;

pub use heartwood::boolean::BooleanError;

/// Combines a body with any number of others, in the way that is quickest for them.
///
/// An intersection keeps what all of them have in common.
pub fn combine(a: &Body, others: &[Body], op: Op) -> Result<Body, BooleanError> {
    match (op, others) {
        (Op::Subtract, [b]) => subtract(a, b),
        (Op::Subtract, _) => subtract_all(a, others),
        (Op::Union, [b]) => heartwood::boolean::union(a, b),
        (Op::Union, _) => {
            let mut all = Vec::with_capacity(others.len() + 1);
            all.push(a.clone());
            all.extend_from_slice(others);
            union_all(&all)
        }
        (Op::Intersect, _) => {
            let mut out = a.clone();
            for b in others {
                out = intersect(&out, b)?;
            }
            Ok(out)
        }
    }
}

/// Says when a cut or an intersection changed nothing or left nothing, and which of the
/// tools did nothing. `what` is what to call one of them, such as "tool".
///
/// A union is never remarked upon.
pub fn remark(a: &Body, others: &[Body], op: Op, result: &Body, what: &str) -> Option<String> {
    if a.is_empty() || others.is_empty() || op == Op::Union {
        return None;
    }
    if op == Op::Subtract {
        if result.is_empty() {
            return Some(format!(
                "the cut left nothing: the body, {}, is inside of what was cut away",
                place(a)
            ));
        }
        // One tool that did something changed these numbers nearly always.
        if others.len() == 1 && !same_counts(a, result) {
            return None;
        }
        let new: HashSet<Key> = result.faces_since(a).filter_map(|f| key(f.1)).collect();
        let left = |b: &Body| b.faces().any(|f| key(f.1).is_some_and(|k| new.contains(&k)));
        let apart = |b: &Body| matches!(clash(a, b), Ok(c) if c != Clash::Overlap);
        let idle = |b: &Body| b.is_empty() || !left(b) && apart(b);
        let idle: Vec<usize> = (0..others.len()).filter(|&i| idle(&others[i])).collect();
        return list(a, others, &idle, what);
    }
    if result.is_empty() {
        let b = &others[0];
        return Some(match others.len() {
            1 if b.is_empty() => format!("the intersection left nothing: the {what} is empty"),
            1 => format!(
                "the intersection left nothing: the bodies have no space in common. One is {}, \
                 the other {}",
                place(a),
                place(b)
            ),
            n => format!(
                "the intersection left nothing: the {} bodies have no space in common",
                n + 1
            ),
        });
    }
    // Only a body that is as large as before, and has no other surfaces, can be the same.
    if !same_counts(a, result) || !same_box(&a.bbox(), &result.bbox()) {
        return None;
    }
    let old: HashSet<Key> = a.faces().filter_map(|f| key(f.1)).collect();
    if result.faces().any(|f| key(f.1).is_some_and(|k| !old.contains(&k))) {
        return None;
    }
    let inside = |b: &Body| matches!(subtract(a, b), Ok(rest) if rest.is_empty());
    others.iter().all(inside).then(|| {
        format!(
            "the intersection changed nothing: the first body, {}, is inside of the rest",
            place(a)
        )
    })
}

/// The bits of a surface with a formula. A boolean hands surfaces on as they are, so equal
/// bits tell that a face comes from the same one. Free-form surfaces have none.
type Key = [u64; 7];

fn key(f: &Face) -> Option<Key> {
    let (kind, numbers) = match &f.surface {
        Surface::Plane(_) => (0, [0.0; 2]),
        Surface::Cylinder { r, .. } => (1, [*r, 0.0]),
        Surface::Cone { r, sin, .. } => (2, [*r, *sin]),
        Surface::Sphere { r, .. } => (3, [*r, 0.0]),
        Surface::Torus { major, minor, .. } => (4, [*major, *minor]),
        Surface::Nurbs(_) => return None,
    };
    let (o, z) = (f.surface.frame().o, f.surface.frame().z);
    // The direction of a plane can be turned around, and planes with one origin have it
    // along different axes.
    let way = z.x.abs() + 2.0 * z.y.abs() + 4.0 * z.z.abs();
    let list = [o.x, o.y, o.z, way, numbers[0], numbers[1]].map(|x| (x + 0.0).to_bits());
    Some([kind, list[0], list[1], list[2], list[3], list[4], list[5]])
}

fn same_counts(a: &Body, b: &Body) -> bool {
    let counts = |x: &Body| (x.face_count(), x.edge_count(), x.vertex_count());
    counts(a) == counts(b)
}

fn same_box(a: &Aabb, b: &Aabb) -> bool {
    let near = 10.0 * heartwood::TOL;
    a.min.dist(b.min) <= near && a.max.dist(b.max) <= near
}

fn list(a: &Body, others: &[Body], idle: &[usize], what: &str) -> Option<String> {
    let (&first, n) = (idle.first()?, others.len());
    let at = |i: usize| match others[i].is_empty() {
        true => "which is empty".to_owned(),
        false => place(&others[i]),
    };
    Some(if n == 1 {
        format!(
            "the cut changed nothing: the {what}, {}, shares no space with the body, {}",
            at(0),
            place(a)
        )
    } else if idle.len() == n {
        format!(
            "the cut changed nothing: none of the {n} {what}s shares any space with the body, {}. \
             The first is {}",
            place(a),
            at(0)
        )
    } else if idle.len() == 1 {
        format!(
            "{what} {first} of {n}, counted from 0, cut nothing: it is {}, and the body {}",
            at(first),
            place(a)
        )
    } else {
        // A few numbers are enough to find the mistake.
        let some: Vec<String> = idle.iter().take(5).map(|i| i.to_string()).collect();
        let more = if idle.len() > 5 { ", ..." } else { "" };
        format!(
            "{} of {n} {what}s cut nothing: numbers {}{more}, counted from 0. {} {first} is {}, \
             and the body {}",
            idle.len(),
            some.join(", "),
            upper(what),
            at(first),
            place(a)
        )
    })
}

fn upper(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

/// Where a body is, for a message.
pub fn place(b: &Body) -> String {
    let around = b.bbox();
    if around.is_empty() {
        return "without any faces".into();
    }
    format!("from {} to {}", at(around.min), at(around.max))
}

/// A point for a message, with as many digits as somebody can use.
pub fn at(p: Vec3) -> String {
    format!("({}, {}, {})", short(p.x), short(p.y), short(p.z))
}

/// Six digits or the micrometre, whichever says more.
pub fn short(x: f64) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let size = x.abs();
    if size < 1e-12 {
        // Rounding, far below any tolerance.
        return "0".into();
    }
    if !(1e-3..1e9).contains(&size) {
        return format!("{x:.3e}");
    }
    let text = format!("{x:.*}", if size < 1.0 { 6 } else { 4 });
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What is wrong with a body, or `None`. An edge may say itself how far it is off its
/// faces, and [`check`](heartwood::topo::check) goes by that. Whoever asks with a tolerance
/// wants to know about it when it is more.
pub fn fault_in(b: &Body, tolerance: f64) -> Option<String> {
    if let Err(e) = check(b, tolerance) {
        return Some(fault(b, &e, tolerance));
    }
    let (id, e) = b.edges().find(|(_, e)| e.geom.gap > 4.0 * tolerance)?;
    Some(format!(
        "edge {} is {:.1e} off its faces, and {:.1e} is allowed, near {}",
        id.0,
        e.geom.gap,
        4.0 * tolerance,
        at(e.geom.mid())
    ))
}

/// What [`check`](heartwood::topo::check) found, with the place in coordinates. The number
/// of a face says little about a body that nobody can see.
pub fn fault(b: &Body, e: &CheckError, tolerance: f64) -> String {
    let edge = |e: &EdgeId| b.get_edge(*e).map(|e| at(e.geom.mid()));
    let face = |f: &FaceId| {
        let around = b.get_face(*f).map(|_| b.face_bbox(*f))?;
        (!around.is_empty()).then(|| at(around.center()))
    };
    let near = match e {
        CheckError::EdgeUses(e, _)
        | CheckError::StrayUse(e)
        | CheckError::VertexOffEdge(e, _)
        | CheckError::OpenEdge(e, _)
        | CheckError::EdgeOffFace(e, ..) => edge(e),
        CheckError::OpenLoop(f, _) | CheckError::Loops(f) | CheckError::Unbounded(f) => face(f),
        CheckError::LooseVertex(v)
        | CheckError::WideVertex(v, _)
        | CheckError::VertexInEdge(v, _) => b.get_vertex(*v).map(|v| at(v.p)),
    };
    let limit = match e {
        CheckError::EdgeOffFace(..) => format!(", and {:.1e} is allowed", 4.0 * tolerance),
        CheckError::VertexOffEdge(..) => format!(", and {tolerance:.1e} is allowed"),
        _ => String::new(),
    };
    format!("{e}{limit}{}", near.map_or(String::new(), |p| format!(", near {p}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::vec::vec3;
    use heartwood::math::{Frame, Transform};
    use heartwood::primitives::{block, cylinder, sphere};

    fn at(x: f64, y: f64, z: f64) -> Frame {
        Frame::WORLD.at(vec3(x, y, z))
    }

    /// What is said about a cut, at the origin, turned, and far away.
    fn said(a: &Body, tools: &[Body], op: Op) -> Option<String> {
        let mut first = None;
        let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.3, -0.5, 0.7), 1.1);
        let far = Transform::translate(vec3(3e5, -2e5, 1e5));
        for (i, t) in [Transform::IDENTITY, turn, far.after(&turn)].iter().enumerate() {
            let (a, tools) =
                (a.transformed(t), tools.iter().map(|b| b.transformed(t)).collect::<Vec<_>>());
            let result = combine(&a, &tools, op).unwrap();
            let text = remark(&a, &tools, op, &result, "tool");
            if i == 0 {
                first = text;
            } else {
                assert_eq!(first.is_some(), text.is_some(), "{first:?} {text:?}");
            }
        }
        first
    }

    #[test]
    fn a_cut_that_does_nothing_is_named() {
        let plate = block(&Frame::WORLD, vec3(40.0, 20.0, 5.0));
        let plate = subtract(&plate, &cylinder(&at(30.0, 10.0, 0.0), 3.0, 5.0)).unwrap();
        let rod = |x, y, z| cylinder(&at(x, y, z), 2.0, 5.0);
        let good = rod(10.0, 10.0, 0.0);
        // Misses, touches from above, at the side, and along a line, and stands in the hole.
        for idle in [
            rod(100.0, 0.0, 0.0),
            rod(10.0, 10.0, 5.0),
            block(&at(40.0, 2.0, 0.0), vec3(3.0, 3.0, 3.0)),
            rod(-2.0, 10.0, 0.0),
            cylinder(&at(30.0, 10.0, -1.0), 3.0, 9.0),
            rod(30.0, 10.0, 0.0),
            Body::new(),
        ] {
            let text = said(&plate, std::slice::from_ref(&idle), Op::Subtract).unwrap();
            assert!(text.starts_with("the cut changed nothing: the tool, "), "{text}");
            let text = said(&plate, &[good.clone(), idle.clone()], Op::Subtract).unwrap();
            assert!(text.starts_with("tool 1 of 2, counted from 0, cut nothing"), "{text}");
            let text =
                said(&plate, &[idle.clone(), good.clone(), idle.clone()], Op::Subtract).unwrap();
            assert!(text.starts_with("2 of 3 tools cut nothing: numbers 0, 2, counted"), "{text}");
            let text = said(&plate, &[idle.clone(), idle], Op::Subtract).unwrap();
            assert!(text.contains("none of the 2 tools"), "{text}");
        }
        // The same number of faces, edges and corners, and yet a cut.
        let slab = block(&at(35.0, -1.0, -1.0), vec3(9.0, 40.0, 40.0));
        assert_eq!(said(&plate, &[slab], Op::Subtract), None);
        assert_eq!(said(&plate, std::slice::from_ref(&good), Op::Subtract), None);
        // A tool inside of another one still cuts the body.
        assert_eq!(said(&plate, &[good.clone(), rod(10.0, 10.0, 0.0)], Op::Subtract), None);
        assert_eq!(said(&plate, &[rod(100.0, 0.0, 0.0)], Op::Union), None);
        assert_eq!(said(&Body::new(), &[good], Op::Subtract), None);
        assert_eq!(said(&plate, &[], Op::Subtract), None);
    }

    #[test]
    fn a_tool_that_leaves_no_face_is_asked_about() {
        // Two lumps. One tool takes a whole lump away, and one touches the other lump.
        let lump = |x: f64| block(&at(x, 0.0, 0.0), vec3(5.0, 5.0, 5.0));
        let both = union_all(&[lump(0.0), lump(20.0)]).unwrap();
        let cover = block(&at(18.0, -1.0, -1.0), vec3(9.0, 9.0, 9.0));
        let beside = block(&at(5.0, 0.0, 0.0), vec3(2.0, 5.0, 5.0));
        assert_eq!(said(&both, std::slice::from_ref(&cover), Op::Subtract), None);
        let text = said(&both, &[cover, beside], Op::Subtract).unwrap();
        assert!(text.starts_with("tool 1 of 2"), "{text}");
        // A cut that keeps the box and the number of faces is no intersection for nothing.
        let shaft = heartwood::boolean::union(
            &cylinder(&Frame::WORLD, 4.0, 5.0),
            &block(&at(-6.0, -1.0, 0.0), vec3(12.0, 2.0, 5.0)),
        );
        let round = cylinder(&Frame::WORLD, 6.0, 5.0);
        assert_eq!(said(&shaft.unwrap(), &[round], Op::Intersect), None);
    }

    #[test]
    fn nothing_left_is_named() {
        let small = block(&Frame::WORLD, vec3(4.0, 4.0, 4.0));
        let large = sphere(&at(2.0, 2.0, 2.0), 9.0);
        let away = sphere(&at(50.0, 0.0, 0.0), 9.0);
        let text = said(&small, std::slice::from_ref(&large), Op::Subtract).unwrap();
        assert_eq!(
            text,
            "the cut left nothing: the body, from (0, 0, 0) to (4, 4, 4), is inside of what was cut away"
        );
        let text = said(&small, std::slice::from_ref(&away), Op::Intersect).unwrap();
        assert!(text.contains("no space in common. One is from (0, 0, 0)"), "{text}");
        let text = said(&small, &[large.clone(), away], Op::Intersect).unwrap();
        assert!(text.contains("the 3 bodies have no space in common"), "{text}");
        let text = said(&small, std::slice::from_ref(&large), Op::Intersect).unwrap();
        assert!(text.contains("changed nothing"), "{text}");
        // The larger one did change, and this one lost a side of the same size.
        assert_eq!(said(&large, std::slice::from_ref(&small), Op::Intersect), None);
        assert_eq!(said(&small, &[block(&Frame::WORLD, vec3(4.0, 4.0, 3.0))], Op::Intersect), None);
        assert!(said(&small, &[Body::new()], Op::Intersect).unwrap().contains("empty"));
    }

    #[test]
    fn a_fault_says_where_it_is() {
        // A face that lies beside its edges, and one that is not there.
        let plate = block(&Frame::WORLD, vec3(4.0, 4.0, 4.0));
        let mut wrong = Body::new();
        for (_, v) in plate.vertices() {
            wrong.add_vertex(v.p);
        }
        for (_, e) in plate.edges() {
            wrong.add_edge(e.geom.clone(), e.v);
        }
        for (i, (_, f)) in plate.faces().enumerate() {
            let shift = Transform::translate(vec3(0.0, 0.0, if i == 0 { 0.5 } else { 0.0 }));
            let (surface, _) = f.surface.transformed(&shift);
            wrong.add_face(heartwood::topo::Face::with_loops(
                surface,
                f.sense,
                f.loops.iter().cloned(),
            ));
        }
        let e = heartwood::topo::check(&wrong, 1e-6).unwrap_err();
        let text = fault(&wrong, &e, 1e-6);
        assert!(text.contains(" off face 0, and 4.0e-6 is allowed, near ("), "{text}");
        let first = wrong.faces().next().unwrap().0;
        wrong.remove_face(first);
        let e = heartwood::topo::check(&wrong, 1e-6).unwrap_err();
        assert!(fault(&wrong, &e, 1e-6).contains(" near ("), "{e}");
    }

    #[test]
    fn numbers_for_people() {
        let shown = [0.0, -0.0, 2.0, 0.1 + 0.2, -12.34567, 1e-5, 3e-16, 123456.7, 2e9, f64::NAN];
        let shown = shown.map(short);
        assert_eq!(
            shown,
            ["0", "0", "2", "0.3", "-12.3457", "1.000e-5", "0", "123456.7", "2.000e9", "NaN"]
        );
    }
}
