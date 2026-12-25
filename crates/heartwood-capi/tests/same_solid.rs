//! Which bodies are copies of one solid, and which faces are new in a body.

use heartwood::audit::Rng;
use heartwood::boolean::{intersect, subtract, union};
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::{block, cylinder};
use heartwood::{Body, Placed};
use heartwood_capi::args::*;
use heartwood_capi::copies::{hw_copies, hw_faces_since};
use heartwood_capi::object::{HwBody, add};
use heartwood_capi::types::*;
use std::sync::Arc;

const NO_PLACE: HwTransform = HwTransform { m: [[0.0; 4]; 3] };

fn object(b: impl Into<Placed>) -> Handle<HwBody> {
    add::<HwBody>(Arc::new(b.into()))
}

fn copies(list: &[Handle<HwBody>]) -> (Vec<usize>, Vec<HwTransform>) {
    let (mut first, mut places) = (vec![9; list.len()], vec![NO_PLACE; list.len()]);
    // SAFETY: all arrays are as long as the list.
    let (l, f, p) = unsafe {
        let places = OutList::new(places.as_mut_ptr());
        (List::new(list.as_ptr()), OutList::new(first.as_mut_ptr()), places)
    };
    assert_eq!(hw_copies(l, list.len(), f, p), HW_OK);
    (first, places)
}

fn since(new: &Placed, old: &Placed) -> Vec<u32> {
    let (mut ids, mut count) = ([0; 40], 0);
    // SAFETY: places on the stack, and the array has 40 entries.
    let (i, c) = unsafe { (OutList::new(ids.as_mut_ptr()), Out::new(&mut count)) };
    assert_eq!(hw_faces_since(object(new.clone()), object(old.clone()), i, 40, c), HW_OK);
    ids[..count].to_vec()
}

fn apply(t: &HwTransform, p: Vec3) -> Vec3 {
    let row = |r: [f64; 4]| r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3];
    vec3(row(t.m[0]), row(t.m[1]), row(t.m[2]))
}

fn part() -> Body {
    let b = block(&Frame::WORLD, vec3(4.0, 3.0, 2.0));
    subtract(&b, &cylinder(&Frame::WORLD.at(vec3(1.0, 1.0, -1.0)), 0.5, 4.0)).unwrap()
}

#[test]
fn copies_name_the_first_one_and_lead_onto_each_other() {
    let mut rng = Rng::new(7);
    let mut r = |by: f64| by * (2.0 * rng.unit() - 1.0);
    let one = Placed::from(part());
    let mut all = vec![one.clone(), Placed::from(part())];
    for i in 0..30 {
        let turn = Transform::rotate(vec3(r(9.0), 0.0, r(9.0)), vec3(r(1.0), r(1.0), 1.0), r(3.0));
        let far = if i % 5 == 4 { 1e6 } else { 100.0 };
        let mut t = Transform::translate(vec3(r(far), r(far), r(far))).after(&turn);
        if i % 3 == 0 {
            t = Transform::mirror(vec3(r(5.0), 0.0, 0.0), vec3(1.0, r(1.0), r(1.0))).after(&t);
        }
        // Moved again from the copy before, so that errors of rounding add up.
        all.push(if i % 2 == 0 { one.moved(&t) } else { all[all.len() - 1].moved(&t) });
    }
    // In another order the first one is a copy that stands anywhere.
    for turn in [0, 5, 9] {
        all.rotate_left(turn);
        let lone = all.iter().position(|b| !Arc::ptr_eq(b.original(), one.original())).unwrap();
        let lead = if lone == 0 { 1 } else { 0 };
        let (first, places) = copies(&all.iter().cloned().map(object).collect::<Vec<_>>());
        for (i, b) in all.iter().enumerate() {
            assert_eq!(first[i], if i == lone { lone } else { lead });
            for (_, v) in b.body().vertices() {
                // The same corner has the same place in the table of the first copy.
                let near = all[first[i]].body().vertices().map(|(_, w)| apply(&places[i], w.p));
                let off = near.map(|p| (p - v.p).norm()).fold(f64::MAX, f64::min);
                assert!(off < 1e-7, "{off:e}");
            }
        }
        assert_eq!(places[lead].m, [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]]);
    }
}

#[test]
fn another_size_is_another_solid() {
    let one = Placed::from(part());
    let double = one.moved(&Transform::scale(Vec3::ZERO, 2.0));
    let there = double.moved(&Transform::translate(vec3(5.0, 0.0, 0.0)));
    let (first, places) = copies(&[one, double, there].map(object));
    assert_eq!(first, [0, 1, 1]);
    assert_eq!(apply(&places[2], vec3(1.0, 2.0, 3.0)), vec3(6.0, 2.0, 3.0));
    assert_eq!(copies(&[]).0, [0; 0]);
}

#[test]
fn a_cut_has_new_faces_and_a_moved_body_only_new_ones() {
    let plate = Placed::from(block(&Frame::WORLD, vec3(40.0, 10.0, 5.0)));
    let tool = |x: f64| cylinder(&Frame::WORLD.at(vec3(x, 5.0, 0.0)), 2.0, 5.0);
    let once = Placed::from(subtract(&plate, &tool(10.0)).unwrap());
    let twice = Placed::from(subtract(&once, &tool(30.0)).unwrap());
    assert!(since(&once, &once).is_empty());
    assert_eq!(since(&once, &plate).len(), 1);
    let two = since(&twice, &plate);
    assert_eq!(two.len(), 2);
    assert_eq!(two[..1], since(&once, &plate)[..]);
    let there = once.moved(&Transform::translate(vec3(1.0, 1.0, 1.0)));
    assert_eq!(since(&there, &once).len(), 7);
    // `Body::faces_since` says that nothing is new here, because the numbers are lower.
    let ball = Placed::from(tool(0.0));
    assert_eq!(since(&ball, &twice).len(), 3);
    let corner = intersect(&plate, &block(&Frame::WORLD, vec3(9.0, 9.0, 9.0))).unwrap();
    let new = since(&corner.into(), &plate);
    assert!(new.len() >= 2, "{new:?}");
    let pin = union(&plate, &cylinder(&Frame::WORLD.at(vec3(9.0, 5.0, 0.0)), 2.0, 9.0)).unwrap();
    assert_eq!(since(&pin.into(), &plate).len(), 2);
}
