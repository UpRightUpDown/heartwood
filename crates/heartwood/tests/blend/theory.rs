//! What must hold for every fillet, whatever way it is made.
//!
//! - A ball of the radius that fits into a body still fits after its outer edges
//!   are rounded, and a ball that fits beside it still fits after inner edges are
//!   filled. No strip cuts deeper than the ball does.
//! - For one radius the order of the edges does not matter.
//! - The volume of a body with all edges rounded follows from Steiner's formula.
//! - The sizes that work for an edge go from zero to a limit, and a larger one
//!   takes away more.
//! - A blend at the tip of a bar with a hole takes the part that hangs together
//!   with the edge.
//!
//! `THEORY_FROM` and `THEORY_CASES` choose other seeds for the random ones.

use super::*;
use heartwood::audit::Rng;
use heartwood::mass::volume;
use heartwood::math::sin_cos;
use heartwood::query::{Side, closest_point, contains};
use std::f64::consts::TAU;

struct Dice(Rng);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n as u64) as usize
    }
    fn within(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.0.unit()
    }
}

fn seeds(cases: u64) -> std::ops::Range<u64> {
    let env = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let from = env("THEORY_FROM", 0);
    from..from + env("THEORY_CASES", cases)
}

/// 1 for an outer edge, -1 for an inner one and 0 for a smooth one.
fn bend(b: &Body, e: EdgeId) -> i32 {
    let Some([f, g]) = edge_faces(b, e) else { return 0 };
    let geom = &b.edge(e).geom;
    let (p, d) = geom.curve.d1(geom.mid_param());
    let s = b.face(f).normal(p).cross(b.face(g).normal(p)).dot(d.unit());
    if s.abs() < 1e-6 { 0 } else { s.signum() as i32 }
}

fn bent(b: &Body, side: i32) -> Vec<EdgeId> {
    b.edges().map(|e| e.0).filter(|&e| bend(b, e) == side).collect()
}

/// A bar, a prism or an L, with up to two holes, pockets or bosses.
fn part(r: &mut Dice) -> Body {
    let mut b = match r.below(3) {
        0 => {
            let (x, y) = (r.within(14.0, 26.0), r.within(14.0, 26.0));
            let (s, t) = (r.within(3.0, 10.0), r.within(3.0, 10.0));
            let l = [(0.0, 0.0), (x, 0.0), (x, s), (t, s), (t, y), (0.0, y)];
            prism(&Frame::WORLD, &l.map(|(x, y)| vec2(x, y)), r.within(4.0, 20.0))
        }
        1 => {
            let (n, q) = (3 + r.below(4), r.within(8.0, 16.0));
            let corner = |i: usize| sin_cos(TAU * (i as f64 + 0.31) / n as f64);
            let p: Vec<_> = (0..n).map(corner).map(|(s, c)| vec2(c, s) * q).collect();
            prism(&Frame::WORLD, &p, r.within(4.0, 20.0))
        }
        _ => {
            let size = vec3(r.within(10.0, 30.0), r.within(10.0, 30.0), r.within(4.0, 20.0));
            block(&Frame::WORLD, size)
        }
    };
    for _ in 0..r.below(3) {
        let bb = b.bbox();
        let s = bb.size();
        let at = |z: f64, r: &mut Dice| {
            Frame::WORLD.at(vec3(bb.min.x + s.x * r.0.unit(), bb.min.y + s.y * r.0.unit(), z))
        };
        let box_size = |h: f64, r: &mut Dice| vec3(r.within(2.0, 9.0), r.within(2.0, 9.0), h);
        let top = bb.max.z;
        let next = match r.below(4) {
            0 => subtract(&b, &cylinder(&at(bb.min.z - 1.0, r), r.within(1.0, 5.0), s.z + 2.0)),
            1 => union(&b, &cylinder(&at(top - 1.0, r), r.within(1.0, 5.0), r.within(2.0, 9.0))),
            2 => {
                let h = r.within(2.0, 9.0);
                union(&b, &block(&at(top - 1.0, r), box_size(h, r)))
            }
            _ => {
                let h = r.within(1.0, s.z);
                subtract(&b, &block(&at(top - h, r), box_size(h + 1.0, r)))
            }
        };
        match next {
            Ok(n) if !n.is_empty() && n.shells().len() == 1 => b = n,
            _ => {}
        }
    }
    b
}

/// Area of what lies between the edge at `(20, 0)` and a blend of size `s`, on a
/// bar that goes to `x = 20` and `y = w` and has a hole. Only the part that hangs
/// together with the edge counts.
fn at_the_edge(w: f64, (cx, cy, r): (f64, f64, f64), s: f64, flat: bool) -> f64 {
    let n = 40_000;
    let mut rows: Vec<[Option<(f64, f64, bool)>; 2]> = Vec::with_capacity(n);
    for i in 0..n {
        let y = w * (i as f64 + 0.5) / n as f64;
        let start = match flat {
            _ if y >= s => 20.0,
            true => 20.0 - s + y,
            false => 20.0 - s + (y * (2.0 * s - y)).sqrt(),
        };
        let k = r * r - (y - cy) * (y - cy);
        let (a, b) = if k > 0.0 { (cx - k.sqrt(), cx + k.sqrt()) } else { (20.0, 20.0) };
        let parts = [(start, a.min(20.0)), (start.max(b), 20.0)];
        rows.push(parts.map(|(a, b)| (b > a).then_some((a, b, false))));
    }
    // The edge is at the end of the first row. From there the part spreads down
    // and up again until nothing is added.
    for x in rows[0].iter_mut().flatten() {
        x.2 = x.1 == 20.0;
    }
    loop {
        let mut grew = false;
        for i in (1..n).chain((0..n - 1).rev().map(|i| i + n)) {
            let (i, from) = if i < n { (i, i - 1) } else { (i - n, i - n + 1) };
            let near = rows[from];
            for x in rows[i].iter_mut().flatten().filter(|x| !x.2) {
                if near.iter().flatten().any(|p| p.2 && x.0 < p.1 && p.0 < x.1) {
                    x.2 = true;
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    let sum: f64 = rows.iter().flatten().flatten().filter(|x| x.2).map(|x| x.1 - x.0).sum();
    sum * w / n as f64
}

/// What a blend of one upright edge takes from the end of a bar 5 high.
fn tip(w: f64, (x, y, r): (f64, f64, f64), s: f64, flat: bool) -> Option<Result<f64, BlendError>> {
    let bar = block(&Frame::WORLD, vec3(20.0, w, 5.0));
    let b = subtract(&bar, &cylinder(&Frame::WORLD.at(vec3(x, y, -1.0)), r, 7.0)).ok()?;
    let upright = |p: Point| (p.x - 20.0).abs() < 1e-9 && p.y.abs() < 1e-9 && p.z % 5.0 > 1e-6;
    let e = edges_where(&b, upright);
    let c = if flat { cut(&b, &e[..1], Chamfer::Equal(s)) } else { round(&b, &e[..1], s) };
    Some(c.map(|c| {
        sound(&c);
        volume(&b) - volume(&c)
    }))
}

#[test]
fn a_chamfer_at_the_tip_of_a_bar_with_a_hole() {
    // The whole corner that a chamfer of 4.5 takes from a solid bar has 50.6.
    let got = tip(3.0, (18.2, 3.0, 2.0), 4.5, true).unwrap().unwrap();
    assert!((got - 24.255).abs() < 1e-3, "{got}");
    // This one was a valid body, but not the right one.
    let hole = (19.1158, 2.2367, 1.0219);
    let got = tip(5.6720, hole, 3.6194, true).unwrap().unwrap();
    assert!((got - 20.603).abs() < 1e-3, "{got}");
}

#[test]
fn a_setback_does_not_go_once_around_a_hole() {
    let hole = cylinder(&Frame::WORLD.at(vec3(10.0, 0.5, -1.0)), 1.5, 7.0);
    let b = subtract(&block(&Frame::WORLD, vec3(20.0, 10.0, 5.0)), &hole).unwrap();
    let on = |p: Point| p.y.abs() < 1e-9 && p.x > 5.0 && p.x < 10.0 && p.z > 0.1 && p.z < 4.9;
    let e = edges_where(&b, on)[0];
    let took = |c: Chamfer| cut(&b, &[e], c).map(|c| volume(&b) - volume(&c));
    for (s, want) in [(0.5, 0.578), (1.0, 2.182), (1.5, 4.433)] {
        let got = took(Chamfer::Equal(s)).unwrap();
        assert!((got - want).abs() < 1e-3, "{s}: {got}");
    }
    // Once around is 9.4248.
    for s in [9.0, 9.4, 9.5, 10.0, 19.0] {
        match took(Chamfer::Equal(s)) {
            Err(BlendError::TooLarge { limit: Some(l), .. }) => {
                assert!((l - 1.963).abs() < 1e-3, "{s}: {l}");
                took(Chamfer::Equal(l - 1e-6)).unwrap();
            }
            r => panic!("{s}: {r:?}"),
        }
        for c in [Chamfer::Setbacks(1.0, s), Chamfer::Setbacks(s, 1.0), Chamfer::Angle(s, 0.7)] {
            // One of the two sides is flat, and there a long setback is fine.
            if let Ok(v) = took(c) {
                assert!(v > 2.182, "{c:?} takes {v}");
            }
        }
    }
}

#[test]
fn random_tips_of_bars_with_a_hole() {
    for flat in [true, false] {
        let (mut good, mut bad) = (0, Vec::new());
        for seed in seeds(150) {
            let mut d = Dice(Rng::new(seed));
            let (w, r) = (d.within(2.0, 6.0), d.within(1.0, 4.0));
            let x = d.within(20.0 - r, 20.0 + 0.7 * r);
            let y = d.within(1.0, w + 0.9 * r);
            let s = d.within(1.0, 9.0);
            // The hole must leave the edge.
            if (x - 20.0).hypot(y) <= r + 1e-3 {
                continue;
            }
            let Some(Ok(got)) = tip(w, (x, y, r), s, flat) else { continue };
            let want = 5.0 * at_the_edge(w, (x, y, r), s, flat);
            good += 1;
            if (got - want).abs() > 1e-3 * (1.0 + want) {
                println!("seed {seed} flat {flat}: takes {got}, not {want}");
                bad.push(seed);
            }
        }
        println!("flat {flat}: {good} made");
        assert!(good > 0 && bad.is_empty(), "wrong: {bad:?}");
    }
}

/// With growing sizes on one edge, more and more goes, and nothing works above a
/// limit that an error names.
#[test]
fn sizes_that_work_go_from_zero_to_a_limit() {
    let (mut made, mut bad) = (0, Vec::new());
    for seed in seeds(120) {
        let mut d = Dice(Rng::new(seed));
        let b = part(&mut d);
        let pool: Vec<_> = b.edges().map(|e| e.0).filter(|&e| bend(&b, e) != 0).collect();
        let e = pool[d.below(pool.len())];
        let chain = smooth_chain(&b, &[e]);
        let flat = d.below(2) == 0;
        let (mut most, mut limit) = (0.0f64, f64::INFINITY);
        for k in 1..=24 {
            let s = 0.5 * k as f64;
            let c = if flat { cut(&b, &chain, Chamfer::Equal(s)) } else { round(&b, &chain, s) };
            match c {
                Ok(c) => {
                    made += 1;
                    let took = (volume(&b) - volume(&c)) * bend(&b, e) as f64;
                    if took < most - 1e-9 * volume(&b)
                        || s > limit + 1e-9
                        || audit_body(&c).is_err()
                    {
                        println!("seed {seed} {e:?} flat {flat} size {s}: {took}, {most}, {limit}");
                        bad.push(seed);
                    }
                    most = most.max(took);
                }
                Err(BlendError::TooLarge { limit: Some(l), .. }) => limit = limit.min(l),
                Err(_) => {}
            }
        }
    }
    println!("{made} made");
    assert!(bad.is_empty(), "wrong: {bad:?}");
}

/// Edges of one radius in random order, against all of them at once.
#[test]
fn one_radius_gives_one_body_in_any_order() {
    let (mut same, mut bad) = (0, Vec::new());
    'seeds: for seed in seeds(400) {
        let mut d = Dice(Rng::new(seed));
        let b = part(&mut d);
        let r = d.within(0.1, 2.0);
        let pool = bent(&b, 1);
        let mut pick: Vec<_> = (0..2 + d.below(2)).map(|_| pool[d.below(pool.len())]).collect();
        pick.sort();
        pick.dedup();
        let Ok(once) = round(&b, &pick, r) else { continue };
        for i in (1..pick.len()).rev() {
            pick.swap(i, d.below(i + 1));
        }
        // What is left of an edge is found again by the middle of the old one.
        let has = |x: &Body, e: EdgeId, p: Point| x.edge(e).geom.nearest(p).1 < 1e-7;
        let mut x = b.clone();
        for &e in &pick {
            let mid = b.edge(e).geom.mid();
            let Some(&e) = bent(&x, 1).iter().find(|&&e| has(&x, e, mid)) else { continue 'seeds };
            let chain = smooth_chain(&x, &[e]);
            // The chain can go on over edges that are not on the list.
            let is_other = |&k: &EdgeId| {
                let p = x.edge(k).geom.mid();
                b.edges().any(|(e, _)| !pick.contains(&e) && bend(&b, e) != 0 && has(&b, e, p))
            };
            if chain.iter().any(is_other) {
                continue 'seeds;
            }
            let Ok(next) = round(&x, &chain, r) else { continue 'seeds };
            x = next;
        }
        same += 1;
        let (v, w) = (volume(&once), volume(&x));
        if (v - w).abs() > 1e-9 * v {
            println!("seed {seed} r {r} edges {pick:?}: {v} at once, {w} one by one");
            bad.push(seed);
        }
    }
    println!("{same} compared");
    assert!(same > 0 && bad.is_empty(), "differ: {bad:?}");
}

/// Distance to the boundary, positive inside the body.
fn depth(b: &Body, p: Point) -> f64 {
    let d = closest_point(b, p).map_or(f64::INFINITY, |c| c.dist);
    match contains(b, p, 1e-7) {
        Side::In => d,
        Side::On(_) => 0.0,
        _ => -d,
    }
}

/// Every ball that fits still fits, and nothing changes on the wrong side.
///
/// Two places are left out, because the ball does something else there. Past the
/// end of a chosen edge it has no two faces to touch. At a corner with an edge
/// that stays, two strips are drawn on until they cut each other, where the ball
/// would turn around the edge.
#[test]
fn balls_that_fit_still_fit() {
    let (mut balls, mut bad) = (0, Vec::new());
    for seed in seeds(150) {
        let mut d = Dice(Rng::new(seed));
        let b = part(&mut d);
        let side = if d.below(3) == 0 { -1 } else { 1 };
        let pool = bent(&b, side);
        if pool.is_empty() {
            continue;
        }
        let r = d.within(0.1, 3.0);
        let mut pick = pool.clone();
        if d.below(3) > 0 {
            pick = (0..1 + d.below(4)).map(|_| pool[d.below(pool.len())]).collect();
            pick.sort();
            pick.dedup();
        }
        let Ok(c) = round(&b, &pick, r) else { continue };
        let ends: Vec<_> = pick.iter().flat_map(|&e| b.edge(e).v).filter(|v| v.is_some()).collect();
        let stays =
            |v| b.edges().any(|(e, x)| x.v.contains(&v) && bend(&b, e) != 0 && !pick.contains(&e));
        let open: Vec<_> = ends.iter().filter(|&&v| stays(v)).map(|&v| b.vertex(v).p).collect();
        for _ in 0..40 {
            let g = &b.edge(pick[d.below(pick.len())]).geom;
            let q = 1.8 * r;
            let off = vec3(d.within(-q, q), d.within(-q, q), d.within(-q, q));
            let p = g.curve.eval(d.within(g.t0, g.t1)) + off;
            let (old, new) = (depth(&b, p) * side as f64, depth(&c, p) * side as f64);
            let wrong_side = new > old + 1e-6;
            let cut_deep = old >= r && new < r - 1e-6 && !open.iter().any(|v| v.dist(p) < 3.0 * r);
            balls += (old >= r) as usize;
            if wrong_side || cut_deep {
                println!("seed {seed} r {r} edges {pick:?} side {side}: {p:?} {old} to {new}");
                bad.push(seed);
            }
        }
    }
    println!("{balls} balls");
    assert!(balls > 0 && bad.is_empty(), "wrong: {bad:?}");
}

/// The volume of the points within `r` of a convex body.
fn grown(size: [f64; 3], r: f64) -> f64 {
    let [a, b, c] = size;
    a * b * c
        + 2.0 * (a * b + b * c + c * a) * r
        + PI * (a + b + c) * r * r
        + 4.0 / 3.0 * PI * r * r * r
}

#[test]
fn steiner_knows_the_volume_of_a_round_block() {
    let size = [20.0, 14.0, 9.0];
    let b = block(&Frame::WORLD, vec3(size[0], size[1], size[2]));
    for r in [0.5, 2.0, 4.4] {
        let c = round(&b, &all_edges(&b), r).unwrap();
        let want = grown(size.map(|x| x - 2.0 * r), r);
        assert!((volume(&c) - want).abs() < 1e-11 * want, "{r}: {} not {want}", volume(&c));
    }
    // No ball of this size fits.
    assert!(matches!(round(&b, &all_edges(&b), 4.6), Err(BlendError::TooLarge { .. })));
    // It does not have to fit when one edge alone is rounded.
    let plate = block(&Frame::WORLD, vec3(20.0, 20.0, 5.0));
    let e = edges_where(&plate, |p| p.z > 4.9 && p.y < 0.1);
    for r in [2.4, 2.6, 4.0, 4.999] {
        let want = 2000.0 - (1.0 - PI / 4.0) * r * r * 20.0;
        assert!((volume(&round(&plate, &e, r).unwrap()) - want).abs() < 1e-9, "{r}");
    }
}

/// Four bodies that each hold all points within `d` of the first, at equal steps
/// of `d`. Their volumes give the number of holes through the body, and nothing
/// else about it.
#[test]
fn four_volumes_count_the_holes() {
    let h = 0.5;
    for holes in 0..3 {
        let near = |d: f64| {
            let f = Frame::WORLD.at(vec3(-d, -d, -d));
            let mut b = block(&f, vec3(30.0 + 2.0 * d, 14.0 + 2.0 * d, 9.0 + 2.0 * d));
            for i in 0..holes {
                let f = Frame::WORLD.at(vec3(8.0 + 14.0 * i as f64, 7.0, -10.0));
                b = subtract(&b, &cylinder(&f, 4.0 - d, 30.0)).unwrap();
            }
            if d == 0.0 { b } else { round(&b, &bent(&b, 1), d).unwrap() }
        };
        let [v0, v1, v2, v3] = [0.0, 1.0, 2.0, 3.0].map(|k| volume(&near(k * h)));
        let count = 1.0 - (v3 - 3.0 * v2 + 3.0 * v1 - v0) / (8.0 * PI * h * h * h);
        assert!((count - holes as f64).abs() < 1e-8, "{count}, not {holes}");
    }
}
