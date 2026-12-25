//! Holds the booleans against the laws of the algebra of solids.
//!
//! Three random solids are combined in the two ways that a law calls equal, such as
//! `A - (B + C)` and `(A - B) - C`. Sizes and places are small whole numbers, so many
//! faces coincide and many solids only touch. Each result is judged by the formulas of
//! the solids it was made from, at random points, and the two sides by each other.
//! `docs/research` has the proof that these laws have no exception.
//!
//! `HEARTWOOD_LAWS` is the number of triples and `HEARTWOOD_LAWS_SEED` the first one, so
//! that a failure can be run alone: its message gives the seed.

use heartwood::TOL;
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::mass::mass;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains};
use heartwood::topo::{Body, check};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A simple solid. The number is its axis: 0, 1 and 2 are x, y and z.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// Corner and size.
    Block([f64; 3], [f64; 3]),
    /// Foot, radius at the foot and at the top, height.
    Cone(usize, [f64; 3], f64, f64, f64),
    Ball([f64; 3], f64),
    Ring(usize, [f64; 3], f64, f64),
    /// Triangle across the axis, place of the foot on the axis, height.
    Prism(usize, [[f64; 2]; 3], f64, f64),
}
use Shape::*;

fn at(p: [f64; 3]) -> Vec3 {
    vec3(p[0], p[1], p[2])
}
fn along(axis: usize, o: Vec3) -> Frame {
    let e = [Vec3::X, Vec3::Y, Vec3::Z];
    Frame::from_zx(o, e[axis], e[(axis + 1) % 3])
}

impl Shape {
    fn random(rng: &mut Rng) -> Shape {
        let mut n = |k: u64| (rng.next_u64() % k) as f64;
        let (o, axis) = ([n(5), n(5), n(5)], n(3) as usize);
        match n(12) as u32 {
            0..=4 => Block(o, [1.0 + n(3), 1.0 + n(3), 1.0 + n(3)]),
            5 | 6 => {
                let r = 1.0 + n(2);
                Cone(axis, o, r, r, 1.0 + n(4))
            }
            7 => {
                let radii =
                    [(1.0, 0.0), (0.0, 1.0), (2.0, 1.0), (1.0, 2.0), (2.0, 0.0), (0.0, 2.0)];
                let (foot, top) = radii[n(6) as usize];
                Cone(axis, o, foot, top, 1.0 + n(3))
            }
            8 => Ball(o, 1.0 + n(2)),
            9 => Ring(axis, o, 2.0 + n(2), 1.0),
            _ => loop {
                let t = [[n(5), n(5)], [n(5), n(5)], [n(5), n(5)]];
                let (u, v) = (vec2(t[1][0], t[1][1]), vec2(t[2][0], t[2][1]));
                let o = vec2(t[0][0], t[0][1]);
                if (u - o).cross(v - o) > 0.5 {
                    break Prism(axis, t, n(4), 1.0 + n(3));
                }
            },
        }
    }

    fn body(&self) -> Body {
        match *self {
            Block(o, s) => block(&Frame::WORLD.at(at(o)), at(s)),
            Cone(a, o, r, q, h) if r == q => cylinder(&along(a, at(o)), r, h),
            Cone(a, o, r, q, h) => cone(&along(a, at(o)), r, q, h),
            Ball(o, r) => sphere(&Frame::WORLD.at(at(o)), r),
            Ring(a, o, major, minor) => torus(&along(a, at(o)), major, minor),
            Prism(a, t, z, h) => {
                let f = along(a, Vec3::ZERO);
                prism(&f.at(f.to_world(Vec3::Z * z)), &t.map(|p| vec2(p[0], p[1])), h)
            }
        }
    }

    /// Negative inside and positive outside. Near the surface it is about the distance.
    fn height(&self, p: Point) -> f64 {
        match *self {
            Block(o, s) => {
                let q = p - at(o);
                (0..3).map(|i| (-q[i]).max(q[i] - s[i])).fold(f64::NEG_INFINITY, f64::max)
            }
            Cone(a, o, r, q, h) => {
                let l = along(a, at(o)).to_local(p);
                (-l.z).max(l.z - h).max(l.x.hypot(l.y) - (r + (q - r) * l.z / h))
            }
            Ball(o, r) => p.dist(at(o)) - r,
            Ring(a, o, major, minor) => {
                let l = along(a, at(o)).to_local(p);
                (l.x.hypot(l.y) - major).hypot(l.z) - minor
            }
            Prism(a, t, z, h) => {
                let l = along(a, Vec3::ZERO).to_local(p);
                let wall = |i: usize| {
                    let (s, e) = (t[i], t[(i + 1) % 3]);
                    let (s, d) = (vec2(s[0], s[1]), vec2(e[0] - s[0], e[1] - s[1]));
                    -d.cross(vec2(l.x, l.y) - s) / d.x.hypot(d.y)
                };
                (0..3).map(wall).fold((z - l.z).max(l.z - z - h), f64::max)
            }
        }
    }
}

/// How a solid was made.
#[derive(Clone)]
enum Tree {
    One(Shape),
    Two(Op, Rc<Tree>, Rc<Tree>),
}

impl Tree {
    /// Whether a point is inside. `None` close to a surface, where a tolerance decides.
    fn has(&self, p: Point) -> Option<bool> {
        match self {
            Tree::One(s) => Some(s.height(p)).filter(|h| h.abs() > 1e-4).map(|h| h < 0.0),
            Tree::Two(op, a, b) => Some(op.keeps(a.has(p)?, b.has(p)?)),
        }
    }
}

impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Tree::One(s) => write!(f, "{s:?}"),
            Tree::Two(op, a, b) => {
                let sign = match op {
                    Op::Union => '+',
                    Op::Subtract => '-',
                    Op::Intersect => '&',
                };
                write!(f, "({a} {sign} {b})")
            }
        }
    }
}

/// A solid with its formula, or why there is none.
#[derive(Clone)]
struct Solid {
    tree: Rc<Tree>,
    body: Result<Rc<Body>, String>,
}

impl Solid {
    fn one(s: Shape, turn: &Transform) -> Solid {
        Solid { tree: Rc::new(Tree::One(s)), body: Ok(Rc::new(s.body().transformed(turn))) }
    }
    fn with(&self, other: &Solid, op: Op) -> Solid {
        let tree = Rc::new(Tree::Two(op, self.tree.clone(), other.tree.clone()));
        let body = match (&self.body, &other.body) {
            (Ok(a), Ok(b)) => match catch_unwind(AssertUnwindSafe(|| boolean(a, b, op))) {
                Ok(done) => done.map(Rc::new).map_err(|e| name(&e)),
                Err(_) => Err(PANIC.into()),
            },
            (Err(e), _) | (_, Err(e)) => Err(e.clone()),
        };
        Solid { tree, body }
    }
    fn or(&self, other: &Solid) -> Solid {
        self.with(other, Op::Union)
    }
    fn and(&self, other: &Solid) -> Solid {
        self.with(other, Op::Intersect)
    }
    fn less(&self, other: &Solid) -> Solid {
        self.with(other, Op::Subtract)
    }
}

const PANIC: &str = "a panic";

/// The kind of an error, without its numbers.
fn name(e: &impl fmt::Debug) -> String {
    let text = format!("{e:?}");
    text.split(['(', ' ', '{']).next().unwrap().to_string()
}

/// What each law says about three solids. `w` holds all of them.
fn laws(a: &Solid, b: &Solid, c: &Solid, w: &Solid) -> Vec<(&'static str, Solid, Solid)> {
    let none = Solid {
        tree: Rc::new(Tree::Two(Op::Subtract, w.tree.clone(), w.tree.clone())),
        body: Ok(Rc::new(Body::new())),
    };
    let (ab, bc, ac) = (a.or(b), b.or(c), a.or(c));
    let (aib, bic, aic) = (a.and(b), b.and(c), a.and(c));
    let (diff, na, nb) = (a.less(b), w.less(a), w.less(b));
    vec![
        ("A+B = B+A", ab.clone(), b.or(a)),
        ("A&B = B&A", aib.clone(), b.and(a)),
        ("(A+B)+C = A+(B+C)", ab.or(c), a.or(&bc)),
        ("(A&B)&C = A&(B&C)", aib.and(c), a.and(&bic)),
        ("A+A = A", a.or(a), a.clone()),
        ("A&A = A", a.and(a), a.clone()),
        ("A-A = 0", a.less(a), none.clone()),
        ("A+(A&B) = A", a.or(&aib), a.clone()),
        ("A&(A+B) = A", a.and(&ab), a.clone()),
        ("A&(B+C) = (A&B)+(A&C)", a.and(&bc), aib.or(&aic)),
        ("A+(B&C) = (A+B)&(A+C)", a.or(&bic), ab.and(&ac)),
        ("A-B = A&(W-B)", diff.clone(), a.and(&nb)),
        ("W-(W-A) = A", w.less(&na), a.clone()),
        ("W-(A+B) = (W-A)&(W-B)", w.less(&ab), na.and(&nb)),
        ("W-(A&B) = (W-A)+(W-B)", w.less(&aib), na.or(&nb)),
        ("W-(A+B) = (W-A)-B", w.less(&ab), na.less(b)),
        ("(A-B)-C = A-(B+C)", diff.less(c), a.less(&bc)),
        ("(A-B)-C = (A-C)-B", diff.less(c), a.less(c).less(b)),
        ("A-(A-B) = A&B", a.less(&diff), aib.clone()),
        ("(A-B)+(A&B) = A", diff.or(&aib), a.clone()),
        ("(A-B)&B = 0", diff.and(b), none),
        ("(A-B)+B = A+B", diff.or(b), ab.clone()),
        ("(A+B)-B = A-B", ab.less(b), diff),
    ]
}

/// What the laws found for some triples.
#[derive(Default)]
struct Found {
    sides: usize,
    /// How often an operation was refused, for every kind of error.
    refused: BTreeMap<String, usize>,
    faults: Vec<(u64, String)>,
}

/// One triple. Every second one is turned, and every second pair has solids that are
/// made of two.
fn triple(seed: u64, found: &mut Found) {
    let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9).wrapping_add(17));
    let (turned, composed) = (seed & 1 == 1, seed & 2 == 2);
    let turn = if turned {
        Transform::rotate(Vec3::ZERO, vec3(0.3, -0.5, 0.8).unit(), 0.7 + rng.unit())
            .after(&Transform::translate(vec3(rng.unit(), rng.unit(), rng.unit())))
    } else {
        Transform::translate(Vec3::ZERO)
    };
    let mut operand = || loop {
        let one = |rng: &mut Rng| Solid::one(Shape::random(rng), &turn);
        if !composed || rng.next_u64() % 5 < 2 {
            return one(&mut rng);
        }
        let (x, y) = (one(&mut rng), one(&mut rng));
        let two =
            x.with(&y, [Op::Union, Op::Subtract, Op::Intersect][(rng.next_u64() % 3) as usize]);
        // The laws below judge pairs of two simple solids already.
        if two.body.as_ref().is_ok_and(|b| !b.is_empty() && check(b, 1e-6).is_ok()) {
            return two;
        }
    };
    let (a, b, c) = (operand(), operand(), operand());
    let w = Solid::one(Block([-6.0; 3], [20.0; 3]), &turn);
    let mut unit = || 10.0 * rng.unit() - 2.5;
    let points: Vec<Point> = (0..60).map(|_| vec3(unit(), unit(), unit())).collect();

    // Many laws share a side.
    let mut judged: HashMap<*const Body, Option<String>> = HashMap::new();
    let mut judge = |s: &Solid, b: &Rc<Body>| -> Option<String> {
        let fault = || {
            if let Err(e) = check(b, 1e-6) {
                return Some(format!("the check says: {e}"));
            }
            points.iter().find_map(|p| {
                let want = s.tree.has(*p)?;
                let got = match contains(b, turn.point(*p), 1e-9) {
                    Side::In => true,
                    Side::Out => false,
                    Side::On(_) => return None,
                };
                (got != want).then(|| format!("wrong at {p:?}, where inside is {want}"))
            })
        };
        judged.entry(Rc::as_ptr(b)).or_insert_with(fault).clone()
    };
    let all = laws(&a, &b, &c, &w);
    let mut told = Vec::new();
    for (law, left, right) in &all {
        for s in [left, right] {
            found.sides += 1;
            let fault = match &s.body {
                Ok(b) => judge(s, b),
                Err(e) if e == PANIC => Some(PANIC.into()),
                Err(e) => {
                    *found.refused.entry(e.clone()).or_default() += 1;
                    None
                }
            };
            told.extend(fault.map(|f| (law, f)));
        }
        let (Ok(x), Ok(y)) = (&left.body, &right.body) else { continue };
        let (m, n) = (mass(x), mass(y));
        // Faces closer than the tolerance count as one, so the volume of a side is only
        // known up to the tolerance times the area.
        let most = TOL * (m.area + n.area) + 1e-9;
        if (m.volume - n.volume).abs() > most {
            told.push((law, format!("volumes {} and {}", m.volume, n.volume)));
        }
    }
    if let Some((law, what)) = told.first() {
        let (a, b, c) = (&a.tree, &b.tree, &c.tree);
        let more = told.len() - 1;
        found.faults.push((
            seed,
            format!("{law}: {what}, and {more} more\n    A = {a}\n    B = {b}\n    C = {c}"),
        ));
    }
}

#[test]
#[ignore = "15 of 1,000 triples break a law until the repairs of the booleans are merged"]
fn booleans_obey_the_algebra_of_solids() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let first = number("HEARTWOOD_LAWS_SEED").unwrap_or(0);
    let count = number("HEARTWOOD_LAWS").unwrap_or(400);
    let (next, all) = (AtomicU64::new(0), Mutex::new(Found::default()));
    let work = || {
        let mut found = Found::default();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= count {
                break;
            }
            triple(first + i, &mut found);
        }
        let mut all = all.lock().unwrap();
        all.sides += found.sides;
        all.faults.extend(found.faults);
        for (e, n) in found.refused {
            *all.refused.entry(e).or_default() += n;
        }
    };
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(work);
        }
    });
    let mut all = all.into_inner().unwrap();
    all.faults.sort();
    let refused: usize = all.refused.values().sum();
    println!("{count} triples, {} sides, {refused} refused: {:?}", all.sides, all.refused);
    println!("{} triples break a law", all.faults.len());
    for (seed, text) in all.faults.iter().take(20) {
        println!("  seed {seed}, {text}");
    }
    assert!(all.faults.is_empty(), "{} triples break a law", all.faults.len());
    // Refusing is right where the answer is not certain, but it must stay rare.
    assert!(refused * 200 <= all.sides, "{refused} of {} sides are refused", all.sides);
}
