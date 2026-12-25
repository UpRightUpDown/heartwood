//! Random bodies, random edges and random sizes. Every result has to be sound
//! and close to the input, or be refused.
//!
//! `BLEND_CASES=20000 cargo test --release --test blend_random -- --nocapture`
//! runs more cases and lists why blends were refused.

use heartwood::audit::{AuditFailure, Rng, audit_body, winding};
use heartwood::blend::{BlendError, Chamfer, chamfer, edge_faces, fillet, smooth_chain};
use heartwood::boolean::{subtract, union};
use heartwood::mass::{face_mass, volume};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Transform, Vec2, Vec3, sin_cos};
use heartwood::primitives::*;
use heartwood::topo::{Body, EdgeId, check};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

struct Dice {
    r: Rng,
    /// Sizes from a coarse lattice, so that things line up and touch.
    lattice: bool,
}

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        (self.r.next_u64() % n as u64) as usize
    }
    fn size(&mut self, lo: f64, hi: f64) -> f64 {
        let x = lo + (hi - lo) * self.r.unit();
        if self.lattice { x.round().max(lo.ceil()) } else { x }
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

fn polygon(d: &mut Dice) -> Vec<Vec2> {
    match d.below(4) {
        0 => {
            let n = 3 + d.below(5);
            let r = d.size(8.0, 16.0);
            (0..n)
                .map(|i| {
                    let (s, c) = sin_cos(std::f64::consts::TAU * (i as f64 + 0.31) / n as f64);
                    vec2(c, s) * r
                })
                .collect()
        }
        1 => {
            let (a, b) = (d.size(14.0, 26.0), d.size(14.0, 26.0));
            let (s, t) = (d.size(3.0, 10.0), d.size(3.0, 10.0));
            [(0.0, 0.0), (a, 0.0), (a, s), (t, s), (t, b), (0.0, b)]
                .map(|p| vec2(p.0, p.1))
                .to_vec()
        }
        2 => {
            let (a, b) = (d.size(18.0, 30.0), d.size(10.0, 18.0));
            let (s, t) = (d.size(4.0, 7.0), d.size(3.0, 8.0));
            [(0.0, 0.0), (a, 0.0), (a, b), (a - s, b), (a - s, b - t), (s, b - t), (s, b), (0.0, b)]
                .map(|p| vec2(p.0, p.1))
                .to_vec()
        }
        _ => {
            let (a, b) = (d.size(12.0, 26.0), d.size(10.0, 20.0));
            let s = d.size(1.0, 6.0);
            [(0.0, 0.0), (a, 0.0), (a, b), (s, b)].map(|p| vec2(p.0, p.1)).to_vec()
        }
    }
}

fn body(d: &mut Dice) -> Option<Body> {
    let mut b = if d.one_in(3) {
        let s = vec3(d.size(10.0, 30.0), d.size(10.0, 30.0), d.size(4.0, 20.0));
        block(&Frame::WORLD, s)
    } else {
        let h = d.size(4.0, 20.0);
        prism(&Frame::WORLD, &polygon(d), h)
    };
    let trace = std::env::var("BLEND_TRACE").is_ok();
    if trace {
        let v: Vec<_> = b.vertices().map(|v| v.1.p).collect();
        eprintln!("base {v:?}");
    }
    for _ in 0..d.below(4) {
        let bb = b.bbox();
        let s = bb.size();
        let at = |d: &mut Dice, i: usize| {
            let x = bb.min[i] + s[i] * d.r.unit();
            if d.lattice { x.round() } else { x }
        };
        let (x, y) = (at(d, 0), at(d, 1));
        let top = bb.max.z;
        let kind = d.below(6);
        let cylinder = |o: &Frame, r: f64, h: f64| {
            if trace {
                eprintln!("step {kind}: cylinder at {:?} along {:?}, r {r}, h {h}", o.o, o.z);
            }
            cylinder(o, r, h)
        };
        let block = |o: &Frame, s: Vec3| {
            if trace {
                eprintln!("step {kind}: block at {:?}, size {s:?}", o.o);
            }
            block(o, s)
        };
        b = match kind {
            0 | 1 => {
                // A hole, right through or blind.
                let r = d.size(1.0, 5.0);
                let z = if d.one_in(2) { bb.min.z - 1.0 } else { top - d.size(1.0, s.z) };
                let o = Frame::WORLD.at(vec3(x, y, z));
                subtract(&b, &cylinder(&o, r, top - z + 1.0)).ok()?
            }
            2 => {
                let r = d.size(1.0, 5.0);
                let o = Frame::WORLD.at(vec3(x, y, top - 1.0));
                union(&b, &cylinder(&o, r, 1.0 + d.size(1.0, 8.0))).ok()?
            }
            3 => {
                let (w, l) = (d.size(2.0, 9.0), d.size(2.0, 9.0));
                let o = Frame::WORLD.at(vec3(x, y, top - 1.0));
                union(&b, &block(&o, vec3(w, l, 1.0 + d.size(1.0, 8.0)))).ok()?
            }
            4 => {
                let (w, l) = (d.size(2.0, 9.0), d.size(2.0, 9.0));
                let h = d.size(1.0, s.z);
                let o = Frame::WORLD.at(vec3(x, y, top - h));
                subtract(&b, &block(&o, vec3(w, l, h + 1.0))).ok()?
            }
            _ => {
                // A hole from the side.
                let r = d.size(1.0, 3.0);
                let z = at(d, 2);
                let o = Frame::from_z(vec3(x, bb.min.y - 1.0, z), Vec3::Y);
                subtract(&b, &cylinder(&o, r, s.y + 2.0)).ok()?
            }
        };
        if b.is_empty() {
            return None;
        }
    }
    if d.one_in(3) {
        let axis = vec3(d.r.unit() - 0.5, d.r.unit() - 0.5, d.r.unit() - 0.4);
        b = b.transformed(&Transform::rotate(vec3(3.0, 1.0, -2.0), axis, 6.0 * d.r.unit()));
    }
    check(&b, 1e-6).ok()?;
    audit_body(&b).ok()?;
    Some(b)
}

fn pick(d: &mut Dice, b: &Body) -> Vec<EdgeId> {
    let all: Vec<EdgeId> = b.edges().map(|e| e.0).collect();
    let one = all[d.below(all.len())];
    match d.below(6) {
        0 | 1 => smooth_chain(b, &[one]),
        2 => {
            let two = all[d.below(all.len())];
            smooth_chain(b, &[one, two])
        }
        3 => {
            // All edges of one face.
            let f = b.edge(one).uses[0].face;
            let list: Vec<EdgeId> = b.face(f).fins().map(|x| x.edge).collect();
            smooth_chain(b, &list)
        }
        4 => {
            let v = b.edge(one).v[0];
            let list: Vec<EdgeId> =
                b.edges().filter(|(_, e)| v.is_some() && e.v.contains(&v)).map(|e| e.0).collect();
            smooth_chain(b, if list.is_empty() { &all[..1] } else { &list })
        }
        _ => all,
    }
}

/// Outcome of one case: nothing to do, a good result, or the refusal.
enum Ran {
    Skipped,
    Good,
    Refused(BlendError, bool),
}

fn run(seed: u64) -> Ran {
    let mut d = Dice { r: Rng::new(seed), lattice: seed.is_multiple_of(2) };
    let trace = std::env::var("BLEND_TRACE").is_ok();
    let Some(b) = body(&mut d) else { return Ran::Skipped };
    if trace {
        for (id, f) in b.faces() {
            eprintln!("face {} {} {:?}", id.0, f.sense, f.surface);
            for l in &f.loops {
                eprintln!("   {:?}", l.iter().map(|x| (x.edge.0, x.fwd)).collect::<Vec<_>>());
            }
        }
        for (id, e) in b.edges() {
            eprintln!("edge {} {:?} {:?} {:?}", id.0, e.geom.start(), e.geom.end(), e.v);
        }
    }
    let edges = pick(&mut d, &b);
    let size = d.size(0.3, 4.0) * if d.lattice { 1.0 } else { 0.7 };
    // To look at one seed with another size.
    let given = std::env::var("BLEND_SIZE").ok().and_then(|s| s.parse().ok());
    let size: f64 = given.unwrap_or(size);
    let flat = d.one_in(3);
    let angle = flat && !d.one_in(2);
    if trace {
        eprintln!(
            "edges {:?} size {size} flat {flat}",
            edges.iter().map(|e| e.0).collect::<Vec<_>>()
        );
    }
    let kind = match (flat, angle) {
        (false, _) => "round",
        (_, false) => "flat",
        _ => "angle",
    };
    let blend = |size: f64| match kind {
        "round" => fillet(&b, &edges.iter().map(|&e| (e, size)).collect::<Vec<_>>()),
        _ => {
            let c = if angle { Chamfer::Angle(size, 0.6) } else { Chamfer::Equal(size) };
            chamfer(&b, &edges.iter().map(|&e| (e, c)).collect::<Vec<_>>())
        }
    };
    let clock = Instant::now();
    let got = blend(size);
    let took = clock.elapsed();
    if trace {
        eprintln!("took {took:?}");
    }
    let what = || format!("seed {seed}, {} edges, size {size}, flat {flat}", edges.len());
    // A blend takes less than a millisecond. The limit leaves room for a debug
    // build, and on a busy machine only the best of three counts.
    let is_slow = |t: Duration| t > Duration::from_millis(500);
    let again = || {
        let clock = Instant::now();
        let _ = blend(size);
        clock.elapsed()
    };
    if is_slow(took) && is_slow(again()) && is_slow(again()) {
        panic!("{}: took {took:?}", what());
    }
    if trace {
        eprintln!("{:?}", got.as_ref().map(|c| (c.face_count(), c.edge_count())));
    }
    let c = match got {
        Err(e) => {
            if std::env::var("BLEND_WHY").is_ok() {
                // Whether it is the size or the shape that does not work.
                let small = match blend(0.02) {
                    Ok(_) => {
                        // The largest size that works, against the room there is.
                        let (mut lo, mut hi) = (0.02, size);
                        while hi / lo > 1.05 {
                            let m = (lo * hi).sqrt();
                            if blend(m).is_ok() { lo = m } else { hi = m }
                        }
                        format!("size {:.2} of {:.2}", lo / room(&b, &edges), size)
                    }
                    Err(e) => format!("shape: {}", why(&b, &edges, &e)),
                };
                eprintln!("why {kind} {} | {small}", why(&b, &edges, &e));
                eprintln!("seed {seed} why");
                if trace {
                    explain(&b, &edges, &blend(0.02).err().unwrap_or(e.clone()));
                }
            }
            return Ran::Refused(e, flat);
        }
        Ok(c) => c,
    };
    if trace {
        for (id, f) in c.faces() {
            eprint!("new face {} {} {:?}", id.0, f.sense, f.surface);
            eprintln!(
                "   {:?}",
                f.loops
                    .iter()
                    .map(|l| l.iter().map(|x| (x.edge.0, x.fwd)).collect::<Vec<_>>())
                    .collect::<Vec<_>>()
            );
        }
        for (id, e) in c.edges() {
            let kind = format!("{:?}", e.geom.curve);
            let g = &e.geom;
            eprintln!(
                "new edge {} {} {:.3}..{:.3} {:?} {:?} {:?}",
                id.0,
                kind.split(' ').next().unwrap(),
                g.t0,
                g.t1,
                g.start(),
                g.end(),
                e.v
            );
        }
        for (id, e) in c.edges() {
            if let heartwood::geom::Curve::Section(sc) = &e.geom.curve {
                eprintln!("section {} {:?} {:?} nodes", id.0, sc.a, sc.b);
                for n in &sc.nodes {
                    eprintln!("   {:?}", n);
                }
                let g = &e.geom;
                for k in 0..12 {
                    let h = 0.1f64.powi(k);
                    for t in [g.t0 + h * 0.1 * (g.t1 - g.t0), g.t1 - 0.1 * h * (g.t1 - g.t0)] {
                        let (p, d) = sc.d1(t);
                        eprintln!("   t {t:.12} d {:?} |d| {}", d.unit(), d.norm());
                        let _ = p;
                    }
                }
            }
        }
        for (id, _) in c.faces() {
            let t = Instant::now();
            let m = heartwood::mass::face_mass(&c, id);
            eprintln!("mass of face {}: {:e} {:?}", id.0, m.error, t.elapsed());
        }
    }
    if let Err(e) = check(&c, 1e-7) {
        panic!("{}: {e}", what());
    }
    let is_whole = |w: f64| w.abs().min((w - 1.0).abs()) <= 1e-3;
    match audit_body(&c) {
        // The boolean before it went wrong.
        Err(AuditFailure::Winding { p, .. }) if !is_whole(winding(&b, p)) => return Ran::Skipped,
        // It left a face without an area, which counts as inside out or not by
        // chance.
        Err(AuditFailure::InsideOutFace(f, _))
            if b.get_face(f).is_some() && face_mass(&b, f).area.abs() < 1e-9 =>
        {
            return Ran::Skipped;
        }
        Err(e) => panic!("{}: {e}", what()),
        Ok(()) => {}
    }
    // Blends of outer edges only take away, and blends of inner edges only add.
    let convex: Vec<bool> = edges.iter().map(|&e| is_convex(&b, e)).collect();
    let (no_less, no_more) = (!convex.contains(&true), !convex.contains(&false));
    if no_more && volume(&c) > volume(&b) || no_less && volume(&c) < volume(&b) {
        panic!("{}: volume from {} to {}", what(), volume(&b), volume(&c));
    }
    let (old, new) = (b.bbox(), c.bbox());
    if no_more {
        let room = old.grow(1e-6);
        for (id, e) in c.edges() {
            let g = &e.geom;
            for k in 0..=8 {
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 8.0);
                if !room.contains(p) {
                    panic!("{}: edge {} leaves the old body at {p:?}", what(), id.0);
                }
            }
        }
    }
    // Far from the edges nothing may change.
    let bb = old.union(new);
    let s = bb.size();
    // An angle against a curved face can lead to a long way on the other one.
    // In a sharp corner a round lies far from the edge.
    let sharp = |&e: &EdgeId| {
        let [f, g] = edge_faces(&b, e).unwrap();
        let p = b.edge(e).geom.mid();
        let c = b.face(f).normal(p).dot(b.face(g).normal(p));
        if is_convex(&b, e) { ((1.0 - c) / (1.0 + c).max(1e-3)).sqrt() } else { 1.0 }
    };
    let sharp = edges.iter().map(sharp).fold(1.0, f64::max);
    let reach = if angle { 20.0 } else { 4.0 * sharp } * size;
    let mut any = || vec3(2.0 * d.r.unit() - 1.0, 2.0 * d.r.unit() - 1.0, 2.0 * d.r.unit() - 1.0);
    for k in 0..90 {
        let v = any();
        let p = if k % 3 == 0 {
            // Close to one of the edges, most often where the strip ends.
            let g = &b.edge(edges[k % edges.len()]).geom;
            let u = [0.0, 0.02, 0.5, 0.98, 1.0][k / 3 % 5];
            g.curve.eval(g.t0 + (g.t1 - g.t0) * u) + v * (1.5 * size)
        } else {
            bb.center() + vec3(s.x * v.x, s.y * v.y, s.z * v.z) * 0.5
        };
        let (x, y) = (winding(&b, p), winding(&c, p));
        if !is_whole(x) {
            return Ran::Skipped;
        }
        if !is_whole(y) {
            panic!("{}: winds {y} times around {p:?}", what());
        }
        if (x - y).abs() <= 1e-3 {
            continue;
        }
        if !edges.iter().any(|&e| b.edge(e).geom.nearest(p).1 < reach) {
            panic!("{}: changed far away at {p:?}", what());
        }
        if y > x && no_more || y < x && no_less {
            panic!("{}: from {x:.3} to {y:.3} at {p:?}", what());
        }
    }
    Ran::Good
}

/// Whether the body is on the inner side of the angle between the faces.
fn is_convex(b: &Body, e: EdgeId) -> bool {
    let [f, g] = edge_faces(b, e).unwrap();
    let geom = &b.edge(e).geom;
    let (p, d) = geom.curve.d1(geom.mid_param());
    b.face(f).normal(p).cross(d).dot(b.face(g).normal(p)) < 0.0
}

/// The smallest distance between a blended edge and an edge that does not touch
/// it, or the length of an edge that does.
fn room(b: &Body, edges: &[EdgeId]) -> f64 {
    let at = |e: EdgeId| {
        let g = &b.edge(e).geom;
        (0..=24).map(move |k| g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 24.0))
    };
    let mut best = f64::INFINITY;
    for &e in edges {
        for (id, x) in b.edges() {
            let touch = id == e || x.v.iter().any(|v| v.is_some() && b.edge(e).v.contains(v));
            let d = if touch {
                at(id).zip(at(id).skip(1)).map(|(p, q)| p.dist(q)).sum()
            } else {
                at(e).map(|p| x.geom.nearest(p).1).fold(f64::INFINITY, f64::min)
            };
            best = best.min(d);
        }
    }
    best
}

/// Prints the edges at the place of a refusal, seen from there.
fn explain(b: &Body, edges: &[EdgeId], e: &BlendError) {
    let at = match e {
        BlendError::Corner { vertex, .. } => vec![*vertex],
        BlendError::Unsupported(e) | BlendError::Continues { edge: e, .. } => b.edge(*e).v.to_vec(),
        _ => return,
    };
    for v in at.into_iter().filter(|v| v.is_some()) {
        eprintln!("at {v:?} {:?}", b.vertex(v).p);
        for (id, e) in b.edges().filter(|(_, e)| e.v.contains(&v)) {
            let end = usize::from(e.v[0] != v);
            let (p, d) = e.geom.curve.d1(if end == 0 { e.geom.t0 } else { e.geom.t1 });
            let d = d.unit() * if end == 0 { 1.0 } else { -1.0 };
            let faces: Vec<_> =
                e.uses.iter().map(|u| (u.face.0, b.face(u.face).normal(p))).collect();
            let kind = &format!("{:?}", e.geom.curve)[..4];
            let len = e.geom.start().dist(e.geom.end());
            let mark = if edges.contains(&id) { "*" } else { " " };
            eprintln!("at {mark} {} {kind} {len:.2} way {d:.2?} faces {faces:.2?}", id.0);
        }
    }
}

/// Describes the place of a refusal: for a corner each edge there, as convex
/// or not, capital when it is to be blended, and with the faces beside it.
fn why(b: &Body, edges: &[EdgeId], e: &BlendError) -> String {
    let face = |f: heartwood::topo::FaceId| {
        let f = b.face(f);
        let k = format!("{:?}", f.surface);
        format!("{}{}", &k[..2], if f.sense { "" } else { "'" })
    };
    let sign = |e: EdgeId| {
        let g = &b.edge(e).geom;
        let [f, h] = edge_faces(b, e).unwrap();
        let (p, d) = g.curve.d1(g.t0);
        let turn = b.face(f).normal(p).cross(d.unit()).dot(b.face(h).normal(p));
        if turn.abs() < 1e-6 {
            "0"
        } else if turn < 0.0 {
            "v"
        } else {
            "c"
        }
    };
    let list = |v| {
        let mut l: Vec<String> = Vec::new();
        for (id, e) in b.edges().filter(|(_, e)| e.v.contains(&v)) {
            let k = sign(id);
            let k = if edges.contains(&id) { k.to_uppercase() } else { k.to_string() };
            let mut f: Vec<_> = e.uses.iter().map(|u| face(u.face)).collect();
            f.sort();
            l.push(format!("{k}:{}", f.join("-")));
        }
        l.sort();
        // Two edges that leave in one direction, as at a hole that just touches
        // the side of a body.
        let ways: Vec<Vec3> = b
            .edges()
            .filter(|(_, e)| e.v.contains(&v))
            .map(|(_, e)| {
                let (t, s) = if e.v[0] == v { (e.geom.t0, 1.0) } else { (e.geom.t1, -1.0) };
                e.geom.curve.d1(t).1.unit() * s
            })
            .collect();
        let cusp = (0..ways.len()).any(|i| ways[..i].iter().any(|w| w.dist(ways[i]) < 1e-6));
        if cusp { "with a cusp".to_string() } else { l.join(" ") }
    };
    match e {
        BlendError::Corner { vertex, .. } => format!("corner {}", list(*vertex)),
        BlendError::Unsupported(e) => {
            let [f, h] = edge_faces(b, *e).unwrap();
            let k = format!("{:?}", b.edge(*e).geom.curve);
            format!("unsupported {} {} {}", &k[..4], face(f), face(h))
        }
        e => format!("{e:?}").split(['(', ' ']).next().unwrap().to_string(),
    }
}

thread_local! {
    /// The module outside of this one in which the last panic happened.
    static OUTSIDE: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Notes where panics come from, next to printing them.
fn watch_panics() {
    // Loading the names takes seconds the first time, which would look like a
    // case that does not finish.
    let _ = std::backtrace::Backtrace::force_capture().to_string();
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        let from = ["intersect::", "boolean::"]
            .into_iter()
            .find(|m| trace.lines().any(|l| l.contains(&format!("heartwood::{m}"))));
        OUTSIDE.set(from);
        print(info);
    }));
}

// UNFINISHED: seed 5274465 still gives a wrong body, so it is not in the list yet.
// Rounding edges 31, 44 and 45 leaves face 8 with an outline that crosses itself,
// where the arc 57 meets the line 60. `audit_body` finds it, the guard does not.

/// Seeds that once gave a wrong body. A plain run does them as well.
const ONCE_WRONG: [u64; 43] = [
    1810, 7378, 8887, 11750, 12470, 14932, 24531, 25180, 35290, 36467, 1210075, 1400528, 1402188,
    1403091, 1403447, 1404855, 1419272, 1435077, 1435885, 1441786, 1469878, 1471878, 1471909,
    1492374, 1493241, 1502866, 1599032, 1648830, 1684553, 1687838, 1840540, 1861220, 1884882,
    1885876, 1914850, 1950894, 2119569, 59188, 1010583, 1039061, 1064345, 1088872, 3059993,
];

/// Seeds of good blends that a check once refused by mistake: a slot at the end
/// of the edge, rims of grooves with both ends on one face, and a point just
/// under a round, which the audit took for a gap.
const ONCE_REFUSED: [u64; 6] = [10, 1131, 2603, 3106, 3363, 5079674];

#[test]
fn good_blends_are_not_refused() {
    for seed in ONCE_REFUSED {
        assert!(matches!(run(seed), Ran::Good), "seed {seed}");
    }
}

#[test]
fn random_blends_are_sound_or_refused() {
    watch_panics();
    let cases: u64 = std::env::var("BLEND_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    let from: u64 = std::env::var("BLEND_FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let old: &[u64] = if std::env::var("BLEND_FROM").is_ok() { &[] } else { &ONCE_WRONG };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1) as u64;
    type Kinds = BTreeMap<String, (usize, Vec<u64>)>;
    // A case that never ends is as bad as a wrong one, so say which it is.
    let at: Vec<AtomicU64> = (0..threads).map(|_| AtomicU64::new(u64::MAX)).collect();
    let done = AtomicBool::new(false);
    let work = |k: u64| {
        let (mut good, mut bad, mut kinds) = (0, Vec::new(), Kinds::new());
        let seeds = (from..from + cases).chain(old.iter().copied());
        for seed in seeds.filter(|s| s % threads == k) {
            at[k as usize].store(seed, Ordering::Relaxed);
            match std::panic::catch_unwind(|| run(seed)) {
                Ok(Ran::Skipped) => {}
                Ok(Ran::Good) => good += 1,
                Ok(Ran::Refused(e, flat)) => {
                    let name = format!("{e:?}");
                    let name = name.split(['(', ' ']).next().unwrap().to_string();
                    let k = kinds
                        .entry(format!("refused as {name}{}", if flat { " (flat)" } else { "" }))
                        .or_default();
                    k.0 += 1;
                    k.1.push(seed);
                }
                // Bugs in other modules are listed, and do not fail this test.
                Err(_) => match OUTSIDE.take() {
                    Some(name) => {
                        let k = kinds.entry(format!("panics in {name}")).or_default();
                        k.0 += 1;
                        k.1.push(seed);
                    }
                    None => bad.push(seed),
                },
            }
        }
        at[k as usize].store(u64::MAX, Ordering::Relaxed);
        (good, bad, kinds)
    };
    let watch = || {
        let mut last: Vec<(u64, Instant)> = vec![(u64::MAX, Instant::now()); at.len()];
        while !done.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            for (l, a) in last.iter_mut().zip(&at) {
                let seed = a.load(Ordering::Relaxed);
                if seed != l.0 {
                    *l = (seed, Instant::now());
                } else if seed != u64::MAX && l.1.elapsed() > Duration::from_secs(30) {
                    eprintln!("seed {seed} does not finish");
                    std::process::exit(3);
                }
            }
        }
    };
    let parts: Vec<_> = std::thread::scope(|s| {
        let work = &work;
        s.spawn(watch);
        let list: Vec<_> = (0..threads).map(|k| s.spawn(move || work(k))).collect();
        let parts = list.into_iter().map(|h| h.join().unwrap()).collect();
        done.store(true, Ordering::Relaxed);
        parts
    });
    let (mut good, mut bad, mut kinds) = (0, Vec::new(), Kinds::new());
    for (g, b, k) in parts {
        good += g;
        bad.extend(b);
        for (name, (n, seeds)) in k {
            let e = kinds.entry(name).or_default();
            e.0 += n;
            e.1.extend(seeds);
        }
    }
    println!("{good} good");
    for (name, (n, seeds)) in &mut kinds {
        seeds.sort();
        println!("{n:6} {name}, for example {:?}", &seeds[..seeds.len().min(12)]);
    }
    bad.sort();
    assert!(bad.is_empty(), "{} wrong results: {:?}", bad.len(), &bad[..bad.len().min(40)]);
    assert!(good * 3 >= cases as usize, "only {good} of {cases} went through");
}
