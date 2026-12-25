//! Drawings of bodies of every kind, compared with rays by a judge that shares no code with
//! them. The seeds are fixed. `heartwood-bench draw` asks the same of thousands of bodies.

mod common;
mod drawing_judge;

use common::parts;
use drawing_judge::{Judge, direction};
use heartwood::audit::Rng;
use heartwood::boolean::{subtract, union};
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::sweep::{Path, Profile, extrude, pipe, revolve};
use heartwood::view::{Drawing, Kind, Options, View, draw};
use heartwood::{Body, Placed};
use std::f64::consts::PI;

/// Draws the bodies from some sides, special ones among them, and asks the judge.
fn judged(name: &str, b: &[Placed], seed: u64, views: usize, bad: &mut Vec<String>) {
    let mut rng = Rng::new(seed);
    for k in 0..views {
        let v = View::along(direction(&mut rng, seed as usize + 3 * k));
        match draw(b, &v, &Options::default()) {
            Err(e) => bad.push(format!("{name} along {:?}: {e}", v.direction)),
            Ok(d) => {
                let all = Judge::new(b, &d).faults(&mut rng, 60);
                bad.extend(all.iter().map(|e| format!("{name} along {:?}: {e}", v.direction)));
            }
        }
    }
}

fn good(bad: Vec<String>) {
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn bodies_with_formulas() {
    let mut bad = Vec::new();
    for (i, (name, b)) in parts().into_iter().enumerate() {
        judged(name, &[b.into()], i as u64, 8, &mut bad);
    }
    good(bad);
}

#[test]
fn turned_and_far_from_the_origin() {
    let mut bad = Vec::new();
    let mut rng = Rng::new(5);
    for (i, (name, b)) in parts().into_iter().enumerate() {
        let mut r = || 2.0 * rng.unit() - 1.0;
        let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(r(), r(), r()), 3.0 * r());
        let far = Transform::translate(vec3(1e5 * r(), 1e5 * r(), 1e5 * r())).after(&turn);
        judged(name, &[b.transformed(&turn).into()], i as u64, 3, &mut bad);
        judged(name, &[b.transformed(&far).into()], i as u64, 3, &mut bad);
    }
    good(bad);
}

#[test]
fn free_form_bodies() {
    let mut bad = Vec::new();
    for (i, (name, b)) in parts().into_iter().enumerate() {
        let b = heartwood::convert::to_nurbs(&b).unwrap();
        judged(name, &[b.into()], i as u64, 2, &mut bad);
    }
    good(bad);
}

/// A disc with a hub and rounds, a plate with round corners, and a bent pipe: bodies whose
/// faces meet smoothly.
fn rounded() -> Vec<(&'static str, Body)> {
    let f = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
    let mut d = Profile::on(f);
    let s = 0.5 * std::f64::consts::FRAC_1_SQRT_2;
    d.move_to((0.0, 0.0)).line_to((5.0, 0.0)).line_to((5.0, 2.0));
    d.tangent_arc_to((4.0, 3.0)).line_to((2.5, 3.0));
    // The hollow round between the disc and its hub.
    d.arc_through((2.5 - s, 3.5 - s), (2.0, 3.5)).line_to((2.0, 5.0));
    d.tangent_arc_to((1.5, 5.5)).line_to((0.0, 5.5)).close();
    let hub = revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, 2.0 * PI).unwrap();
    let mut d = Profile::on(Frame::WORLD);
    d.rounded_rectangle((-3.0, -2.0), (3.0, 2.0), 0.8);
    let plate = extrude(&d.build().unwrap(), vec3(0.0, 0.0, 1.0)).unwrap();
    let path = Path::rounded(
        &[vec3(0.0, 0.0, 0.0), vec3(6.0, 0.0, 0.0), vec3(6.0, 5.0, 0.0), vec3(6.0, 5.0, 6.0)],
        1.5,
    );
    let mut d = Profile::on(path.start_frame());
    d.circle((0.0, 0.0), 0.5);
    let bent = pipe(&d.build().unwrap(), &path).unwrap();
    vec![("hub", hub), ("plate with round corners", plate), ("bent pipe", bent)]
}

#[test]
fn rounded_bodies() {
    let mut bad = Vec::new();
    for (i, (name, b)) in rounded().into_iter().enumerate() {
        let hole = cylinder(&Frame::WORLD.at(vec3(1.0, 0.7, -9.0)), 0.3, 20.0);
        if let Ok(b) = subtract(&b, &hole) {
            judged(&format!("drilled {name}"), &[b.into()], i as u64, 6, &mut bad);
        }
        judged(name, &[b.into()], i as u64, 8, &mut bad);
    }
    good(bad);
}

/// A judge that finds nothing proves something only if it finds mistakes. So lines of good
/// drawings are turned from visible to hidden or left out, one at a time.
#[test]
fn the_judge_notices_spoilt_drawings() {
    let (mut flipped, mut missing, mut all) = (0, 0, 0);
    for (name, b) in parts() {
        let b = [Placed::from(b)];
        let v = View::along(vec3(0.3, 0.8, -0.6));
        let good = draw(&b, &v, &Options::default()).unwrap();
        for i in (0..good.lines.len()).step_by(3) {
            let notices = |change: &dyn Fn(&mut Drawing)| {
                let mut d = good.clone();
                change(&mut d);
                let faults = Judge::new(&b, &d).faults(&mut Rng::new(i as u64), 80);
                faults.iter().any(|f| !f.starts_with("KERNEL"))
            };
            all += 1;
            flipped += notices(&|d| d.lines[i].visible ^= true) as usize;
            missing += notices(&|d| drop(d.lines.remove(i))) as usize;
        }
        assert!(!good.lines.is_empty(), "{name}");
    }
    println!("of {all} lines, {flipped} noticed when flipped and {missing} when left out");
    // Each line is asked about, so none can be flipped unnoticed. A line that is left out is
    // only found by a pair of rays that happens to pass it, which takes many for a short one.
    assert!(flipped == all && 4 * missing >= all);
}

fn plate(n: usize) -> Body {
    let mut b = block(&Frame::WORLD, vec3(2.0 * n as f64, 2.0 * n as f64, 1.0));
    for k in 0..n * n {
        let at = vec3(2.0 * (k % n) as f64 + 1.0, 2.0 * (k / n) as f64 + 1.0, -1.0);
        b = subtract(&b, &cylinder(&Frame::WORLD.at(at), 0.6, 3.0)).unwrap();
    }
    b
}

fn visible(d: &Drawing) -> usize {
    d.lines.iter().filter(|l| l.visible).count()
}

/// From above each hole is one circle. From a slant that shows none of the far ends, each
/// hole has its upper circle, and below it hidden ones.
#[test]
fn a_drilled_plate() {
    let b = plate(5);
    let d = draw(&[b.clone().into()], &View::TOP, &Options::default()).unwrap();
    assert_eq!((visible(&d), d.lines.len()), (4 + 25, 4 + 25));
    let flat = View::along(vec3(0.0, 1.0, -0.5));
    let d = draw(&[b.clone().into()], &flat, &Options::default()).unwrap();
    // The walls at the sides lie along the view, so seven edges of the plate are seen.
    assert_eq!(visible(&d), 7 + 25);
    let mut bad = Vec::new();
    judged("plate", &[b.into()], 3, 8, &mut bad);
    good(bad);
}

#[test]
fn several_bodies_and_copies() {
    let mut bad = Vec::new();
    let all = parts();
    let mut rng = Rng::new(9);
    for (i, w) in all.windows(2).enumerate() {
        let mut r = || 2.0 * rng.unit() - 1.0;
        let turn = Transform::rotate(Vec3::ZERO, vec3(r(), r(), r()), 3.0 * r());
        let mirror = Transform::mirror(vec3(0.5, 0.0, 0.0), vec3(r(), r(), r()));
        let two = [w[0].1.clone().into(), Placed::new(w[1].1.clone(), mirror.after(&turn))];
        judged(&format!("{} and {}", w[0].0, w[1].0), &two, i as u64, 2, &mut bad);
    }
    good(bad);
}

/// A drawing is the same bits, however many threads there are and whatever was drawn before.
#[test]
fn drawings_repeat() {
    for (name, b) in parts() {
        let one = || {
            let d = draw(&[b.clone().into()], &View::ISO, &Options::default()).unwrap();
            heartwood::view::svg(&d)
        };
        let first = one();
        let all: Vec<String> = std::thread::scope(|s| {
            let run: Vec<_> = (0..4).map(|_| s.spawn(one)).collect();
            run.into_iter().map(|r| r.join().unwrap()).collect()
        });
        assert!(all.iter().all(|x| *x == first), "{name}");
    }
}

/// Two rods of one size on one axis are one rod after they are united, and their joint is
/// no edge. Without that, the joint is drawn.
#[test]
fn the_joint_of_two_rods_goes_away_when_they_are_united() {
    let a = cylinder(&Frame::WORLD, 1.0, 2.0);
    let b = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, 2.0)), 1.0, 3.0);
    let both = [Placed::from(a.clone()), Placed::from(b.clone())];
    let apart = draw(&both, &View::FRONT, &Options::default()).unwrap();
    let one = draw(&[union(&a, &b).unwrap().into()], &View::FRONT, &Options::default()).unwrap();
    let level = |d: &Drawing| {
        d.lines.iter().filter(|l| l.visible && (d.point(l, 0.5).z - 2.0).abs() < 1e-9).count()
    };
    assert_eq!(level(&apart), 1);
    let sharp = one.lines.iter().filter(|l| l.kind == Kind::Sharp).count();
    assert_eq!(sharp, 2);
}
