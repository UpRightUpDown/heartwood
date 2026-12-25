//! Random parts with random edits of their faces.
//!
//! Every result has to pass the checks or be refused, and has to be the right
//! body as far as an independent measure can tell: distances of random points
//! for offsets and shells, the way back for moves and drafts, and the body
//! before a feature was added for deletions.
//!
//! `DIRECT_SEEDS=5000` runs more parts, `DIRECT_FIRST=17` starts at another
//! one, and `-- --nocapture` prints how many edits were refused and why.

use heartwood::audit::{AuditFailure, Rng, audit_body, winding};
use heartwood::boolean::{subtract, union};
use heartwood::direct::*;
use heartwood::geom::Surface;
use heartwood::mass;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, closest_point, contains};
use heartwood::topo::{Body, Edge, Face, FaceId, VertId, check};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Dice(Rng);

impl Dice {
    fn unit(&mut self) -> f64 {
        self.0.unit()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n as u64) as usize
    }
    fn in_range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    /// A length between `a` and `b`, half of the time a whole number.
    fn length(&mut self, a: f64, b: f64) -> f64 {
        let x = self.in_range(a, b);
        if self.below(2) == 0 { x.round().clamp(a.ceil(), b.floor()) } else { x }
    }
}

/// A part, and the last feature that was added to it.
struct Part {
    before: Body,
    body: Body,
    /// The faces that came with the last feature.
    feature: Vec<FaceId>,
    /// Whether the feature left the rest of the part alone.
    clean: bool,
    /// Whether the feature took away all edges between some two faces. A slot
    /// that a boss plugged can then end at another wall when the boss goes.
    covers: bool,
}

fn base(r: &mut Dice) -> Body {
    match r.below(5) {
        0 => cylinder(&Frame::WORLD, r.length(8.0, 16.0), r.length(8.0, 24.0)),
        1 => {
            let (a, b) = (r.length(8.0, 16.0), r.length(4.0, 16.0));
            cone(&Frame::WORLD, a, b, r.length(8.0, 20.0))
        }
        2 => {
            let (w, h, t) = (r.length(24.0, 40.0), r.length(24.0, 40.0), r.length(4.0, 12.0));
            let p = [(0.0, 0.0), (w, 0.0), (w, t), (t, t), (t, h), (0.0, h)];
            prism(&Frame::WORLD, &p.map(|p| vec2(p.0, p.1)), r.length(6.0, 20.0))
        }
        _ => {
            let s = vec3(r.length(16.0, 40.0), r.length(16.0, 40.0), r.length(6.0, 24.0));
            block_between(Vec3::ZERO, s)
        }
    }
}

fn tool(r: &mut Dice, bb: &Aabb) -> Body {
    let s = bb.size();
    let mut at = |lo: f64, hi: f64| {
        let mut f = |a: f64, w: f64| {
            let x = a + w * r.in_range(lo, hi);
            if r.below(2) == 0 { x.round() } else { x }
        };
        vec3(f(bb.min.x, s.x), f(bb.min.y, s.y), f(bb.min.z, s.z))
    };
    let p = at(-0.1, 0.9);
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    match r.below(4) {
        0 | 1 => {
            let q = vec3(r.length(2.0, 12.0), r.length(2.0, 12.0), r.length(2.0, 30.0));
            block_between(p, p + q)
        }
        2 => {
            let z = axes[r.below(3)];
            cylinder(&Frame::from_z(p, z), r.length(1.0, 6.0), r.length(4.0, 40.0))
        }
        _ => {
            let z = axes[r.below(3)];
            let (a, b) = (r.length(1.0, 6.0), r.length(1.0, 6.0));
            cone(&Frame::from_z(p, z), a, b, r.length(4.0, 20.0))
        }
    }
}

fn part(r: &mut Dice) -> Part {
    let mut body = base(r);
    let mut before = body.clone();
    let mut feature = Vec::new();
    let (mut clean, mut covers) = (false, false);
    for _ in 0..r.below(4) {
        let t = tool(r, &body.bbox());
        let made = if r.below(3) == 0 { union(&body, &t) } else { subtract(&body, &t) };
        let Ok(b) = made else { continue };
        if b.is_empty() || b.shells().len() != 1 || b.face_count() == body.face_count() {
            continue;
        }
        feature = b
            .faces()
            .filter(|(_, f)| !body.faces().any(|(_, g)| same_carrier(&f.surface, &g.surface)))
            .map(|f| f.0)
            .collect();
        // The rest is as before when each surface has as many faces as it had.
        let on = |b: &Body, g: &Face| {
            b.faces().filter(|(_, f)| same_carrier(&f.surface, &g.surface)).count()
        };
        clean = body.faces().all(|(_, g)| on(&b, g) == on(&body, g));
        let sides = |b: &Body, e: &Edge| [0, 1].map(|i| b.face(e.uses[i].face).surface.clone());
        covers = !body.edges().all(|(_, e)| {
            let [f, g] = sides(&body, e);
            b.edges().any(|(_, x)| {
                let [p, q] = sides(&b, x);
                same_carrier(&p, &f) && same_carrier(&q, &g)
                    || same_carrier(&p, &g) && same_carrier(&q, &f)
            })
        });
        before = std::mem::replace(&mut body, b);
    }
    // Anywhere and at any size.
    if r.below(2) == 0 {
        let z = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.4).unit();
        let t = Transform::rotate(Vec3::ZERO, z, r.in_range(0.0, 6.0));
        let t = Transform::translate(vec3(r.in_range(-50.0, 50.0), 3.0, -9.0)).after(&t);
        // Handles start from zero again, in the same order.
        let ids: Vec<FaceId> = body.faces().map(|f| f.0).collect();
        body = body.transformed(&t);
        before = before.transformed(&t);
        feature.iter_mut().for_each(|f| *f = FaceId(ids.binary_search(f).unwrap() as u32));
    }
    Part { before, body, feature, clean, covers }
}

fn same_carrier(a: &heartwood::geom::Surface, b: &heartwood::geom::Surface) -> bool {
    a.coincides(b, &Aabb { min: Vec3::ZERO, max: vec3(40.0, 40.0, 40.0) }, 1e-6).is_some()
}

fn sound(b: &Body, what: &str) {
    if let Err(e) = check(b, 1e-6) {
        panic!("{what}: invalid: {e}");
    }
    if let Err(e) = audit_body(b) {
        // Very close to a round wall the audit can miss a narrow peak of what it
        // integrates. A real gap shows all around the point as well.
        let p = match e {
            AuditFailure::Winding { p, .. } => p,
            _ => panic!("{what}: unsound: {e:?}"),
        };
        let step = 1e-3 * b.bbox().diagonal();
        for d in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().flat_map(|d| [d, -d]) {
            let q = p + d * step;
            let inside = contains(b, q, 1e-6) == Side::In;
            let w = winding(b, q);
            assert!((w - inside as u8 as f64).abs() < 1e-3, "{what}: unsound: {e:?}");
        }
    }
}

fn counts(b: &Body) -> [usize; 3] {
    [b.face_count(), b.edge_count(), b.vertex_count()]
}

/// Counts of what happened to each kind of edit.
#[derive(Default)]
struct Tally {
    done: BTreeMap<&'static str, usize>,
    refused: BTreeMap<(&'static str, String), (usize, u64)>,
    /// Seconds spent in the edits themselves.
    spent: f64,
}

impl Tally {
    fn note(&mut self, kind: &'static str, seed: u64, r: &Result<Body, DirectError>) {
        if std::env::var_os("DIRECT_VERBOSE").is_some()
            && let Err(e) = r
        {
            println!("seed {seed}, {kind}: {e:?}");
        }
        match r {
            Ok(_) => *self.done.entry(kind).or_default() += 1,
            Err(e) => {
                let why = format!("{e:?}");
                let why = why.split('(').next().unwrap().to_string();
                let e = self.refused.entry((kind, why)).or_insert((0, seed));
                e.0 += 1;
            }
        }
    }
}

impl Tally {
    fn add(&mut self, o: Tally) {
        for (k, n) in o.done {
            *self.done.entry(k).or_default() += n;
        }
        for (k, (n, seed)) in o.refused {
            let e = self.refused.entry(k).or_insert((0, seed));
            *e = (e.0 + n, e.1.min(seed));
        }
        self.spent += o.spent;
    }
    /// Runs an edit and counts it.
    fn run(
        &mut self,
        kind: &'static str,
        seed: u64,
        f: impl FnOnce() -> Result<Body, DirectError>,
    ) -> Result<Body, DirectError> {
        let t = Instant::now();
        let r = f();
        let t = t.elapsed().as_secs_f64();
        self.spent += t;
        if t > 0.05 {
            println!("SLOW seed {seed}, {kind}: {:.0} ms", 1000.0 * t);
        }
        self.note(kind, seed, &r);
        r
    }
}

fn random_point(r: &mut Dice, b: &Aabb) -> Point {
    let s = b.size();
    b.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit())
}

/// Whether a surface of the body, carried on past its face, comes within `d` of
/// a point. An offset by `d` can only move a point from one side to the other
/// where that is so.
fn is_swept(b: &Body, p: Point, d: f64) -> bool {
    b.faces().any(|(_, f)| f.surface.dist(p).abs() < d + 1e-6)
}

/// Checks an offset of the whole body by the distance of points from it.
fn offset_is_right(a: &Body, b: &Body, d: f64, r: &mut Dice, what: &str) {
    let room = a.bbox().grow(4.5 * d.abs());
    for _ in 0..60 {
        let p = random_point(r, &room);
        let in_a = match contains(a, p, 1e-6) {
            Side::On(_) => continue,
            s => s == Side::In,
        };
        let in_b = match contains(b, p, 1e-6) {
            Side::On(_) => continue,
            s => s == Side::In,
        };
        let far = closest_point(a, p).unwrap().dist;
        let slack = 1e-6;
        if d > 0.0 {
            // Everything closer than d belongs to it.
            assert!(!in_a || in_b, "{what}: lost a point at {p:?}");
            assert!(in_a || far > d - slack || in_b, "{what}: a gap at {p:?}, {far} away");
        } else {
            assert!(in_a || !in_b, "{what}: too much at {p:?}");
            assert!(!in_a || far > -d - slack || !in_b, "{what}: thin at {p:?}, {far} away");
        }
        if in_a != in_b {
            assert!(is_swept(a, p, d.abs()), "{what}: {p:?} is {far} away and changed sides");
        }
    }
}

/// Whether a corner only divides a curve. An edit can take such corners out.
fn is_loose(b: &Body, v: VertId) -> bool {
    b.edges().filter(|e| e.1.v.contains(&v)).count() < 3
}

/// The number of faces, edges and corners without those that only divide a
/// curve.
fn tight(b: &Body) -> [usize; 3] {
    let n = b.vertices().filter(|v| is_loose(b, v.0)).count();
    let [f, e, v] = counts(b);
    [f, e - n, v - n]
}

/// Whether the same pairs of faces share edges in both bodies.
fn same_neighbours(a: &Body, b: &Body) -> bool {
    let pairs = |b: &Body| {
        let pair = |e: &heartwood::topo::Edge| {
            let mut f: Vec<FaceId> = e.uses.iter().map(|u| u.face).collect();
            f.sort_unstable();
            f
        };
        let mut all: Vec<_> = b.edges().map(|e| pair(e.1)).collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    pairs(a) == pairs(b)
}

fn same_body(a: &Body, b: &Body, what: &str) {
    assert_eq!(tight(a), tight(b), "{what}: counts");
    let (v, w) = (mass::volume(a), mass::volume(b));
    assert!((v - w).abs() < 1e-6 * (1.0 + v.abs()), "{what}: volume {v} became {w}");
    // A corner that only divides a curve can be anywhere on it, or gone.
    for (id, v) in a.vertices().filter(|v| !is_loose(a, v.0)) {
        let near = b.vertices().map(|w| w.1.p).min_by(|x, y| x.dist2(v.p).total_cmp(&y.dist2(v.p)));
        let Some(p) = near else { continue };
        // Where two surfaces touch, a corner can slide a long way along them
        // without leaving either, so it is measured against the surfaces.
        let off = a
            .edges()
            .filter(|e| e.1.v.contains(&id))
            .flat_map(|e| e.1.uses.iter().map(|u| u.face).collect::<Vec<_>>())
            .map(|f| a.face(f).surface.dist(p).abs())
            .fold(0.0, f64::max);
        let w = p.dist(v.p);
        assert!(
            off < 1e-6 && w < 1e-2,
            "{what}: corner {id:?} is {w} away and {off} off its faces"
        );
    }
}

fn try_seed(seed: u64, tally: &mut Tally) {
    let mut r = Dice(Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1EC7));
    let part = part(&mut r);
    let b = &part.body;
    if check(b, 1e-6).is_err() || audit_body(b).is_err() {
        // Not a matter of this module.
        eprintln!("seed {seed}: the boolean result is not sound");
        return;
    }
    if std::env::var_os("DIRECT_SHOW").is_some() {
        show(b);
    }
    let ids: Vec<FaceId> = b.faces().map(|f| f.0).collect();

    // Offsets of everything, and back.
    let tiny = r.in_range(0.001, 0.003);
    for d in [
        tiny,
        -tiny,
        r.in_range(0.05, 0.4),
        -r.in_range(0.05, 0.4),
        r.length(0.5, 5.0),
        -r.length(0.5, 5.0),
    ] {
        let what = format!("seed {seed}, offset {d}");
        let c = tally.run(
            match d.abs() {
                0.0..0.004 => "tiny offset",
                0.004..0.45 => "small offset",
                _ => "offset",
            },
            seed,
            || offset_body(b, d),
        );
        let Ok(c) = c else { continue };
        if std::env::var_os("DIRECT_SHOW").is_some() {
            println!("SHOW {what}");
            show(&c);
        }
        sound(&c, &what);
        offset_is_right(b, &c, d, &mut r, &what);
        if counts(&c) == counts(b) {
            let back = tally.run("offset back", seed, || offset_body(&c, -d));
            if let Ok(back) = back {
                if std::env::var_os("DIRECT_SHOW").is_some() {
                    println!("SHOW back from {what}");
                    show(&back);
                }
                sound(&back, &what);
                if same_neighbours(b, &c) {
                    same_body(b, &back, &what);
                } else {
                    // Out and back fills what is narrower than the offset, in
                    // and back takes it away.
                    let (v, w) = (mass::volume(b), mass::volume(&back));
                    let more = (w - v) * d.signum();
                    assert!(more > -1e-6 * (1.0 + v), "{what}: volume {v} became {w}");
                }
            }
        }
    }
    // One face.
    for _ in 0..3 {
        let f = ids[r.below(ids.len())];
        let d = r.length(-6.0, 6.0) + 0.013;
        let what = format!("seed {seed}, offset face {} by {d}", f.0);
        let c = tally.run("one face", seed, || offset_faces(b, &[(f, d)]));
        if let Ok(c) = c {
            if std::env::var_os("DIRECT_SHOW").is_some() {
                println!("SHOW {what}");
                show(&c);
            }
            sound(&c, &what);
            if counts(&c) == counts(b)
                && c.face(f).sense == b.face(f).sense
                && let Ok(back) = offset_faces(&c, &[(f, -d)])
            {
                sound(&back, &what);
                same_body(b, &back, &what);
            }
        }
    }
    // Shells.
    for _ in 0..3 {
        let t = if r.below(4) == 0 { -r.length(0.3, 3.0) } else { r.length(0.3, 3.0) };
        let mut open: Vec<FaceId> = (0..r.below(4)).map(|_| ids[r.below(ids.len())]).collect();
        open.sort_unstable();
        open.dedup();
        let what = format!("seed {seed}, shell {t} open {open:?}");
        let c =
            tally.run(if open.is_empty() { "closed shell" } else { "open shell" }, seed, || {
                shell(b, t, &open)
            });
        if let Ok(c) = c {
            if std::env::var_os("DIRECT_SHOW").is_some() {
                println!("SHOW {what}");
                show(&c);
            }
            sound(&c, &what);
            if t > 0.0 {
                // Close to the closed faces there is a wall, and all of it is
                // within the part.
                let bb = b.bbox();
                for _ in 0..60 {
                    let p = random_point(&mut r, &bb);
                    let (in_b, in_c) = (contains(b, p, 1e-6), contains(&c, p, 1e-6));
                    if matches!(in_b, Side::On(_)) || matches!(in_c, Side::On(_)) {
                        continue;
                    }
                    let wall = in_c == Side::In;
                    assert!(!wall || in_b == Side::In, "{what}: material outside at {p:?}");
                    let near = |f: FaceId| b.face(f).surface.dist(p).abs() < t + 1e-6;
                    if wall {
                        let ok = ids.iter().any(|&f| !open.contains(&f) && near(f));
                        assert!(ok, "{what}: material at {p:?}, away from every wall");
                    }
                    if in_b == Side::In && open.is_empty() {
                        let far = closest_point(b, p).unwrap().dist;
                        assert!(wall || far > t - 1e-6, "{what}: thin at {p:?}, {far}");
                    }
                }
            }
        }
    }
    // Drafts of the upright walls, and back.
    let up = [Vec3::X, Vec3::Y, Vec3::Z][r.below(3)];
    let up = if r.below(2) == 0 { up } else { -up };
    let up = first_axis(b, up);
    let sides: Vec<FaceId> = b
        .faces()
        .filter(|(_, f)| f.surface.frame().z.dot(up).abs() < 1e-9 && f.surface.is_plane())
        .map(|f| f.0)
        .collect();
    if !sides.is_empty() {
        let bb = b.bbox();
        let base = Frame::from_z(random_point(&mut r, &bb), up);
        let angle = r.in_range(-0.3, 0.3);
        let n = 1 + r.below(sides.len());
        let list: Vec<FaceId> = sides[..n].to_vec();
        let what = format!("seed {seed}, draft {angle} of {list:?}");
        let c = tally.run("draft", seed, || draft(b, &list, &base, up, angle));
        if let Ok(c) = c {
            if std::env::var_os("DIRECT_SHOW").is_some() {
                println!("SHOW {what}");
                show(&c);
            }
            sound(&c, &what);
            if counts(&c) == counts(b)
                && let Ok(back) = draft(&c, &list, &base, up, 0.0)
            {
                sound(&back, &what);
                same_body(b, &back, &what);
            }
        }
    }
    // The last feature, and any face.
    if !part.feature.is_empty() {
        let what = format!("seed {seed}, delete {:?}", part.feature);
        let c = tally.run(if part.clean { "delete feature" } else { "delete mixed" }, seed, || {
            delete_faces(b, &part.feature)
        });
        if let Ok(c) = c {
            if std::env::var_os("DIRECT_SHOW").is_some() {
                println!("SHOW {what}");
                show(&c);
                println!("SHOW before the feature");
                show(&part.before);
            }
            sound(&c, &what);
            if part.clean {
                let (v, w) = (mass::volume(&part.before), mass::volume(&c));
                let same = (v - w).abs() < 1e-6 * (1.0 + v);
                assert!(same || part.covers, "{what}: volume {w}, not {v}");
            }
        }
    }
    let f = ids[r.below(ids.len())];
    let c = tally.run("delete one", seed, || delete_faces(b, &[f]));
    if let Ok(c) = c {
        sound(&c, &format!("seed {seed}, delete {f:?}"));
    }
    // A shift of some faces.
    let n = 1 + r.below(3);
    let some: Vec<FaceId> = {
        let mut s: Vec<_> = (0..n).map(|_| ids[r.below(ids.len())]).collect();
        s.sort_unstable();
        s.dedup();
        s
    };
    let t = if r.below(3) == 0 {
        let z = vec3(r.unit() - 0.5, r.unit() - 0.5, 0.3).unit();
        Transform::rotate(b.bbox().center(), z, r.in_range(-0.3, 0.3))
    } else {
        Transform::translate(vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5) * 6.0)
    };
    let c = tally.run("move", seed, || move_faces(b, &some, &t));
    if let Ok(c) = c {
        sound(&c, &format!("seed {seed}, move {some:?}"));
    }
}

/// One of the shapes a part is made of. `axis` counts x, y and z.
#[derive(Clone, Debug)]
enum Shape {
    Block { p: Point, size: [f64; 3] },
    Round { p: Point, axis: usize, r: [f64; 2], h: f64 },
}

impl Shape {
    fn random(r: &mut Dice, within: Option<&Aabb>) -> Shape {
        let Some(bb) = within else {
            let size = [r.length(16.0, 40.0), r.length(16.0, 40.0), r.length(6.0, 24.0)];
            if r.below(3) > 0 {
                return Shape::Block { p: Vec3::ZERO, size };
            }
            let (a, b) = (r.length(8.0, 16.0), r.length(4.0, 16.0));
            let r = if r.below(2) == 0 { [a, a] } else { [a, b] };
            return Shape::Round { p: Vec3::ZERO, axis: 2, r, h: size[2] };
        };
        let s = bb.size();
        let mut at = |a: f64, w: f64| a + w * r.in_range(-0.1, 0.9);
        let p = vec3(at(bb.min.x, s.x), at(bb.min.y, s.y), at(bb.min.z, s.z));
        if r.below(2) == 0 {
            let size = [r.length(2.0, 12.0), r.length(2.0, 12.0), r.length(2.0, 30.0)];
            return Shape::Block { p, size };
        }
        let (a, b) = (r.length(1.0, 6.0), r.length(1.0, 6.0));
        let ends = if r.below(2) == 0 { [a, a] } else { [a, b] };
        Shape::Round { p, axis: r.below(3), r: ends, h: r.length(4.0, 24.0) }
    }

    fn body(&self) -> Body {
        match *self {
            Shape::Block { p, size: [x, y, z] } => block_between(p, p + vec3(x, y, z)),
            Shape::Round { p, axis, r: [a, b], h } => {
                let f = Frame::from_z(p, [Vec3::X, Vec3::Y, Vec3::Z][axis]);
                if a == b { cylinder(&f, a, h) } else { cone(&f, a, b, h) }
            }
        }
    }

    /// The shape with one of its sides moved outwards by `d`.
    fn with_side_moved(&self, side: usize, d: f64) -> Option<Shape> {
        let mut s = self.clone();
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let sizes = match &mut s {
            Shape::Block { p, size } => {
                size[side % 3] += d;
                if side >= 3 {
                    *p -= axes[side % 3] * d;
                }
                *size
            }
            Shape::Round { p, axis, r, h } => {
                let slope = (r[1] - r[0]) / *h;
                match side % 3 {
                    0 => {
                        *p -= axes[*axis] * d;
                        r[0] -= slope * d;
                        *h += d;
                    }
                    1 => {
                        r[1] += slope * d;
                        *h += d;
                    }
                    _ => r.iter_mut().for_each(|r| *r += d * (1.0 + slope * slope).sqrt()),
                }
                [r[0], r[1], *h]
            }
        };
        sizes.iter().all(|&x| x > 0.1).then_some(s)
    }
}

/// Puts shapes together, with cavities and loose pieces if that is what comes
/// out. `None` when nothing is left or the result is not sound.
fn assembled(shapes: &[(Shape, bool)]) -> Option<Body> {
    let mut b = shapes[0].0.body();
    for (s, adds) in &shapes[1..] {
        b = if *adds { union(&b, &s.body()) } else { subtract(&b, &s.body()) }.ok()?;
    }
    (!b.is_empty() && check(&b, 1e-6).is_ok() && audit_body(&b).is_ok()).then_some(b)
}

/// Whether two bodies have as many faces on each surface.
fn same_surfaces(a: &Body, b: &Body) -> bool {
    let on = |b: &Body, g: &Face| {
        b.faces().filter(|(_, f)| same_carrier(&f.surface, &g.surface)).count()
    };
    a.faces().all(|(_, g)| on(a, g) == on(b, g))
}

/// Whether the edges of two bodies lie between the same surfaces.
fn same_edges(a: &Body, b: &Body) -> bool {
    let sides = |b: &Body, e: &Edge| [0, 1].map(|i| b.face(e.uses[i].face).surface.clone());
    let between = |b: &Body, [f, g]: &[Surface; 2]| {
        let pairs = b.edges().map(|(_, e)| sides(b, e));
        pairs
            .filter(|[h, k]| {
                (same_carrier(f, h) && same_carrier(g, k))
                    || (same_carrier(f, k) && same_carrier(g, h))
            })
            .count()
    };
    a.edges().all(|(_, e)| {
        let s = sides(a, e);
        between(a, &s) == between(b, &s)
    })
}

/// Moves one side of one of two shapes that a part is made of. Building the
/// part from the other shape gives the same body, unless something comes to
/// light that the faces of the part do not show. Then the two mostly differ in
/// how many faces there are on some surface as well.
fn try_shape(seed: u64, tally: &mut Tally) {
    let mut r = Dice(Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x51DE));
    // With more shapes, too much of them is hidden inside the others.
    let first = Shape::random(&mut r, None);
    let second = Shape::random(&mut r, Some(&first.body().bbox()));
    let shapes = [(first, true), (second, r.below(2) == 0)];
    let Some(b) = assembled(&shapes) else { return };
    if std::env::var_os("DIRECT_SHOW").is_some() {
        println!("SHOW {shapes:?}");
        show(&b);
    }
    for _ in 0..8 {
        let (i, side, d) = (r.below(shapes.len()), r.below(6), r.in_range(-6.0, 6.0));
        let Some(moved) = shapes[i].0.with_side_moved(side, d) else { continue };
        let surfaces = |s: &Shape| -> Vec<_> {
            s.body().faces().map(|f| f.1.surface.clone()).collect::<Vec<_>>()
        };
        let (old, new) = (surfaces(&shapes[i].0), surfaces(&moved));
        let Some(from) = old.iter().find(|x| !new.iter().any(|y| same_carrier(x, y))) else {
            continue;
        };
        let faces: Vec<(FaceId, f64)> = b
            .faces()
            .filter(|f| same_carrier(&f.1.surface, from))
            .map(|f| (f.0, if shapes[i].1 { d } else { -d }))
            .collect();
        let shared = shapes
            .iter()
            .enumerate()
            .any(|(j, s)| j != i && surfaces(&s.0).iter().any(|x| same_carrier(x, from)));
        if faces.is_empty() || shared {
            continue;
        }
        let mut list = shapes.clone();
        list[i].0 = moved;
        let what = format!("seed {seed}, shape {i}, side {side} by {d}, faces {faces:?}");
        let Ok(c) = tally.run("side of a shape", seed, || offset_faces(&b, &faces)) else {
            continue;
        };
        if std::env::var_os("DIRECT_SHOW").is_some() {
            println!("SHOW {what}");
            show(&c);
        }
        sound(&c, &what);
        let Some(want) = assembled(&list) else { continue };
        let (v, w) = (mass::volume(&want), mass::volume(&c));
        let same = (v - w).abs() < 1e-9 * (1.0 + v);
        let alike = tight(&want) == tight(&c) && same_surfaces(&want, &c);
        assert!(same || !alike, "{what}: volume {w}, not {v}");
        *tally.done.entry(if same { "as built" } else { "not as built" }).or_default() += 1;
        if !same && std::env::var_os("DIRECT_VERBOSE").is_some() {
            println!("OTHER {what}: volume {w}, not {v}, {:?} {:?}", tight(&c), tight(&want));
        }
    }
}

/// What an offset does to one of the shapes of a part.
enum Offset {
    Shape(Shape),
    /// Nothing is left of the shape.
    Gone,
    /// Too little is left to build a sound body from.
    Unclear,
}

impl Shape {
    /// The shape with each side moved outwards by its own distance.
    fn with_sides_moved(&self, by: &[f64]) -> Offset {
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let out = match self.clone() {
            Shape::Block { mut p, mut size } => {
                for i in 0..3 {
                    size[i] += by[i] + by[i + 3];
                    p -= axes[i] * by[i + 3];
                }
                Shape::Block { p, size }
            }
            Shape::Round { mut p, axis, mut r, mut h } => {
                let slope = (r[1] - r[0]) / h;
                let wall = by[2] * (1.0 + slope * slope).sqrt();
                r = [r[0] - slope * by[0] + wall, r[1] + slope * by[1] + wall];
                h += by[0] + by[1];
                p -= axes[axis] * by[0];
                // What lies beyond the tip of a cone is not part of it.
                if h > 0.0 && r[0].min(r[1]) < 0.0 && r[0].max(r[1]) > 0.0 {
                    let rest = r[0].max(r[1]) / slope.abs();
                    if r[0] < 0.0 {
                        p += axes[axis] * (h - rest);
                    }
                    r = r.map(|r| r.max(0.0));
                    h = rest;
                }
                Shape::Round { p, axis, r, h }
            }
        };
        let least = match &out {
            Shape::Block { size, .. } => size.iter().copied().fold(f64::MAX, f64::min),
            Shape::Round { r, h, .. } => h.min(r[0].max(r[1])),
        };
        match least {
            x if x > 1e-3 => Offset::Shape(out),
            x if x < 0.0 => Offset::Gone,
            _ => Offset::Unclear,
        }
    }

    /// Which sides the faces of a body show, in the order of
    /// [`with_side_moved`](Shape::with_side_moved).
    fn sides_seen(&self, adds: bool, b: &Body, r: &mut Dice) -> Vec<bool> {
        let own = self.body();
        let count = if matches!(self, Shape::Block { .. }) { 6 } else { 3 };
        let side = |i: usize| {
            let moved = self.with_side_moved(i, 0.5).unwrap().body();
            let stays = |f: &Face| moved.faces().any(|(_, g)| same_carrier(&f.surface, &g.surface));
            own.faces().find(|(_, f)| !stays(f)).map(|(id, _)| id)
        };
        // Random points of the side, because a part of it can be hidden.
        let mut shows = |id: FaceId| {
            let (f, room) = (own.face(id), own.face_bbox(id));
            let on = |b: &Body, p: Point| match contains(b, p, 1e-6) {
                Side::On(g) => Some(b.face(g).normal(p)),
                _ => None,
            };
            (0..300).any(|_| {
                let p = f.surface.closest(random_point(r, &room));
                match (on(&own, p), on(b, p)) {
                    (Some(m), Some(n)) => {
                        (m.dot(n) - if adds { 1.0 } else { -1.0 }).abs() < 1e-6
                            && m.dot(f.normal(p)) > 0.999
                    }
                    _ => false,
                }
            })
        };
        (0..count).map(|i| side(i).is_some_and(&mut shows)).collect()
    }
}

/// Whether each side of a box around one shape is on the same side of those of
/// the others in both lists.
fn same_order(a: &[Shape], b: &[Shape]) -> bool {
    let sides = |list: &[Shape]| -> Vec<[f64; 3]> {
        let boxes = list.iter().map(|s| s.body().bbox());
        boxes.flat_map(|b| [b.min, b.max]).map(|p| [p.x, p.y, p.z]).collect()
    };
    let (a, b) = (sides(a), sides(b));
    let above = |x: &[[f64; 3]], i: usize, j: usize| [0, 1, 2].map(|k| x[i][k] > x[j][k]);
    (0..a.len()).all(|i| (0..i).all(|j| above(&a, i, j) == above(&b, i, j)))
}

/// Offsets a part, and builds it once more from its shapes with their sides
/// moved. Sides that no face of the part shows do not move with it, and nothing
/// says where they should be. Several places are tried for these.
///
/// The bodies can still differ, because a side that is seen in part moves as a
/// whole. When it passes the side of another shape, a piece that had been cut
/// away comes back. Such an offset is compared with the distances from the part
/// instead. The same goes for a corner of four faces that comes apart: the small
/// piece between their surfaces is left out of moved shapes, but it is farther
/// from the outside than the faces moved. When no side passes another one and
/// both bodies have edges between the same surfaces, they have to be the same.
fn try_offset(seed: u64, tally: &mut Tally) {
    let mut r = Dice(Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x0FF5));
    let mut shapes = vec![(Shape::random(&mut r, None), true)];
    let bb = shapes[0].0.body().bbox();
    for _ in 0..1 + r.below(3) {
        shapes.push((Shape::random(&mut r, Some(&bb)), r.below(3) == 0));
    }
    let Some(b) = assembled(&shapes).filter(|b| b.shells().len() == 1) else { return };
    if std::env::var_os("DIRECT_SHOW").is_some() {
        println!("SHOW {shapes:?}");
        show(&b);
    }
    let seen: Vec<_> = shapes.iter().map(|(s, adds)| s.sides_seen(*adds, &b, &mut r)).collect();
    for most in [6.0, 6.0, 2.0, 0.5] {
        let d = r.in_range(-most, most);
        let what = format!("seed {seed}, offset by {d}");
        let Ok(c) = tally.run("offset of shapes", seed, || offset_body(&b, d)) else { continue };
        if std::env::var_os("DIRECT_SHOW").is_some() {
            println!("SHOW {what}");
            show(&c);
        }
        sound(&c, &what);
        let v = mass::volume(&c);
        let far = d.abs();
        let rest = [4.0 * far + 1.0, far, 2.0 * far, 1.3 * far]
            .into_iter()
            .flat_map(|cut| [0.0, far, 3.0 * far].map(|joined| (cut, joined)));
        // The body from moved shapes for each choice, where there is one.
        let built = rest.filter_map(|(cut, joined)| {
            let mut list = Vec::new();
            for ((s, adds), seen) in shapes.iter().zip(&seen) {
                // A shape that shows nowhere is no part of the body.
                if !seen.contains(&true) {
                    continue;
                }
                let (by, hidden) = if *adds { (d, -joined) } else { (-d, cut) };
                let by: Vec<f64> = seen.iter().map(|&x| if x { by } else { hidden }).collect();
                match s.with_sides_moved(&by) {
                    Offset::Shape(s) => list.push((s, *adds)),
                    Offset::Gone => {}
                    Offset::Unclear => return None,
                }
            }
            let first = list.iter().position(|x| x.1)?;
            let moved: Vec<Shape> = list.iter().map(|x| x.0.clone()).collect();
            Some((assembled(&list[first..])?, moved))
        });
        let mut nearest: Option<(f64, Body, Vec<Shape>)> = None;
        for (want, moved) in built {
            let gap = (mass::volume(&want) - v).abs();
            if nearest.as_ref().is_none_or(|n| gap < n.0) {
                nearest = Some((gap, want, moved));
            }
            if gap < 1e-9 * (1.0 + v) {
                break;
            }
        }
        let Some((gap, want, moved)) = nearest else { continue };
        let same = gap < 1e-9 * (1.0 + v);
        *tally.done.entry(if same { "as built" } else { "not as built" }).or_default() += 1;
        if !same {
            let alike =
                tight(&want) == tight(&c) && same_surfaces(&want, &c) && same_edges(&want, &c);
            let shown = shapes.iter().zip(&seen).filter(|x| x.1.contains(&true));
            let old: Vec<Shape> = shown.map(|x| x.0.0.clone()).collect();
            let passed = old.len() != moved.len() || !same_order(&old, &moved);
            assert!(passed || !alike, "{what}: volume {v}, not {}", mass::volume(&want));
            offset_is_right(&b, &c, d, &mut r, &what);
            if std::env::var_os("DIRECT_VERBOSE").is_some() {
                println!("OTHER {what}: volume {v}, not {}", mass::volume(&want));
            }
        }
    }
}

/// Prints a body, for looking into a single seed.
fn show(b: &Body) {
    let v = |p: Vec3| format!("({:.3} {:.3} {:.3})", p.x, p.y, p.z);
    for (id, f) in b.faces() {
        let g = f.surface.frame();
        let size = match &f.surface {
            Surface::Plane(_) => "plane".to_string(),
            Surface::Cylinder { r, .. } => format!("cylinder r {r:.3}"),
            Surface::Cone { r, sin, cos, .. } => format!("cone r {r:.3} tan {:.3}", sin / cos),
            Surface::Sphere { r, .. } => format!("sphere r {r:.3}"),
            other => format!("{other:?}"),
        };
        let loops: Vec<Vec<u32>> =
            f.loops.iter().map(|l| l.iter().map(|x| x.edge.0).collect()).collect();
        println!("SHOW f{} {size} {} at {} z {} {loops:?}", id.0, f.sense, v(g.o), v(g.z));
    }
    for (id, e) in b.edges() {
        let c = format!("{:?}", e.geom.curve);
        let kind: String = c.chars().take_while(|c| c.is_alphabetic()).collect();
        let ends = e.v.map(|v| v.0 as i32);
        let uses: Vec<u32> = e.uses.iter().map(|u| u.face.0).collect();
        let (p, q) = (v(e.geom.start()), v(e.geom.end()));
        println!("SHOW e{} {kind} {ends:?} {p} {q} faces {uses:?}", id.0);
    }
}

/// A direction of a flat face of the body that is closest to `up`.
fn first_axis(b: &Body, up: Vec3) -> Vec3 {
    b.faces()
        .filter(|f| f.1.surface.is_plane())
        .map(|f| f.1.surface.frame().z)
        .max_by(|x, y| x.dot(up).total_cmp(&y.dot(up)))
        .unwrap_or(up)
}

/// Parts that once went wrong. They are tried every time.
const HARD: [u64; 46] = [
    676, 716, 745, 995, 1023, 1036, 1043, 1075, 1161, 1576, 1966, 1977, 2402, 2647, 2718, 3066,
    3276, 4293, 4625, 5060, 6079, 6189, 7598, 8883, 9528, 9785, 11393, 20529, 22270, 24480, 27976,
    28233, 29641, 30488, 45276, 56393, 56799, 63338, 64974, 65347, 69338, 69462, 76043, 77406,
    92250, 110077,
];

#[test]
fn direct_edits_of_random_parts() {
    try_all(&HARD, try_seed);
}

#[test]
fn a_side_of_a_shape_moves_as_if_built_that_way() {
    // In all of these an edge meets a face in its middle.
    try_all(
        &[831, 1115, 1161, 1225, 2831, 5104, 7976, 10272, 11726, 13037, 22270, 22467, 26692],
        try_shape,
    );
}

#[test]
fn an_offset_is_the_same_as_building_from_moved_shapes() {
    let tally = try_all(&[], try_offset);
    let [same, other] = ["as built", "not as built"].map(|k| tally.done.get(k).unwrap_or(&0));
    assert!(*same > 20 * other, "{same} offsets are as built and {other} are not");
}

/// Runs all seeds and says what came of them.
fn try_all(hard: &[u64], one: fn(u64, &mut Tally)) -> Tally {
    let get =
        |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (first, n) = (get("DIRECT_FIRST", 0), get("DIRECT_SEEDS", 150));
    let hard = if first == 0 { hard } else { &[] };
    let seeds: Vec<u64> =
        (first..first + n).chain(hard.iter().copied().filter(|&s| s >= n)).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        let (mut tally, mut failed) = (Tally::default(), Vec::new());
        loop {
            let Some(&seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed)) else {
                return (tally, failed);
            };
            let run = std::panic::AssertUnwindSafe(|| one(seed, &mut tally));
            if let Err(e) = std::panic::catch_unwind(run) {
                let why = e.downcast_ref::<String>().cloned();
                let why = why.or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                failed.push(format!("seed {seed}: {}", why.unwrap_or_default()));
            }
        }
    };
    let (mut tally, mut failed) = (Tally::default(), Vec::new());
    std::thread::scope(|s| {
        let threads: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        for t in threads {
            let (more, bad) = t.join().unwrap();
            tally.add(more);
            failed.extend(bad);
        }
    });
    for (k, n) in &tally.done {
        let all: usize = tally.refused.iter().filter(|r| r.0.0 == *k).map(|r| r.1.0).sum();
        println!("{k:16} {n:6} done {all:6} refused");
    }
    for ((k, why), (n, seed)) in &tally.refused {
        println!("{k:16} {why:14} {n:6}   first in seed {seed}");
    }
    println!("{:.2} s done in edits", tally.spent);
    failed.sort();
    failed.iter().take(40).for_each(|f| println!("FAIL {f}"));
    assert!(failed.is_empty(), "{} of {} parts failed", failed.len(), seeds.len());
    tally
}
