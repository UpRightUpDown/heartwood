//! Pairs of small solids, judged by formulas that share nothing with the kernel.
//!
//! Each case notices a fault that somebody put into the code on purpose and that no
//! other test saw. `docs/research/break-booleans.md` lists them. The numbers are the
//! smallest ones that show the fault, and most are whole, so faces lie flush, edges
//! meet and curved walls touch.
//!
//! The ignored tests below hold inputs that go wrong without any fault.

use heartwood::TOL;
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::convert::to_nurbs;
use heartwood::mass::volume;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains};
use heartwood::topo::{Body, check};
use std::f64::consts::PI;
use std::panic::{AssertUnwindSafe, catch_unwind};

const OPS: [Op; 3] = [Op::Union, Op::Subtract, Op::Intersect];

/// A simple solid by its numbers. Its formulas share nothing with the kernel.
#[derive(Clone, Debug)]
enum Shape {
    /// Corner and size.
    Block(Vec3, Vec3),
    /// Foot, axis, radius at the foot and at the top, height.
    Cone(Vec3, Vec3, f64, f64, f64),
    Ball(Vec3, f64),
    /// Centre, axis, radius of the centre circle and of the tube.
    Ring(Vec3, Vec3, f64, f64),
    /// Triangle in the plane across the axis, place of the foot on it, height.
    Prism(Vec3, [[f64; 2]; 3], f64, f64),
}
use Shape::*;

fn axis(o: Vec3, z: Vec3) -> Frame {
    // The same frame for every solid with this axis.
    let x = if z.x.abs() > 0.6 * z.norm() { Vec3::Y } else { Vec3::X };
    Frame::from_zx(o, z, x)
}

impl Shape {
    /// `block x y z sx sy sz`, `cone x y z ax ay az r q h`, `ball x y z r`,
    /// `ring x y z ax ay az major minor`, `prism ax ay az u v u v u v foot h`.
    fn read(text: &str) -> Shape {
        let mut words = text.split_whitespace();
        let name = words.next().unwrap();
        let n: Vec<f64> = words.map(|w| w.parse().unwrap()).collect();
        let at = |i: usize| vec3(n[i], n[i + 1], n[i + 2]);
        match name {
            "block" => Block(at(0), at(3)),
            "cone" => Cone(at(0), at(3), n[6], n[7], n[8]),
            "ball" => Ball(at(0), n[3]),
            "ring" => Ring(at(0), at(3), n[6], n[7]),
            "prism" => Prism(at(0), [[n[3], n[4]], [n[5], n[6]], [n[7], n[8]]], n[9], n[10]),
            _ => panic!("no solid is called {name}"),
        }
    }

    fn numbers(&self) -> Vec<f64> {
        let list = |v: &[Vec3], n: &[f64]| {
            v.iter().flat_map(|v| [v.x, v.y, v.z]).chain(n.iter().copied()).collect()
        };
        match *self {
            Block(o, s) => list(&[o, s], &[]),
            Cone(o, z, r, q, h) => list(&[o, z], &[r, q, h]),
            Ball(o, r) => list(&[o], &[r]),
            Ring(o, z, major, minor) => list(&[o, z], &[major, minor]),
            Prism(z, t, foot, h) => {
                let mut n = t.concat();
                n.extend([foot, h]);
                list(&[z], &n)
            }
        }
    }

    fn body(&self) -> Body {
        match *self {
            Block(o, s) => block(&Frame::WORLD.at(o), s),
            Cone(o, z, r, q, h) if r == q => cylinder(&axis(o, z), r, h),
            Cone(o, z, r, q, h) => cone(&axis(o, z), r, q, h),
            Ball(o, r) => sphere(&Frame::WORLD.at(o), r),
            Ring(o, z, major, minor) => torus(&axis(o, z), major, minor),
            Prism(z, t, foot, h) => {
                let f = axis(Vec3::ZERO, z);
                prism(&f.at(f.z * foot), &t.map(|p| vec2(p[0], p[1])), h)
            }
        }
    }

    fn volume(&self) -> f64 {
        match *self {
            Block(_, s) => s.x * s.y * s.z,
            Cone(_, _, r, q, h) => PI * h * (r * r + r * q + q * q) / 3.0,
            Ball(_, r) => 4.0 / 3.0 * PI * r * r * r,
            Ring(_, _, major, minor) => 2.0 * PI * PI * major * minor * minor,
            Prism(_, t, _, h) => 0.5 * h * double_area(&t),
        }
    }

    /// Negative inside and positive outside, near the surface about the distance.
    fn height(&self, p: Point) -> f64 {
        match *self {
            Block(o, s) => {
                let q = p - o;
                (0..3).map(|i| (-q[i]).max(q[i] - s[i])).fold(f64::NEG_INFINITY, f64::max)
            }
            Cone(o, z, r, q, h) => {
                let l = axis(o, z).to_local(p);
                (-l.z).max(l.z - h).max(l.x.hypot(l.y) - (r + (q - r) * l.z / h))
            }
            Ball(o, r) => p.dist(o) - r,
            Ring(o, z, major, minor) => {
                let l = axis(o, z).to_local(p);
                (l.x.hypot(l.y) - major).hypot(l.z) - minor
            }
            Prism(z, t, foot, h) => {
                let l = axis(Vec3::ZERO, z).to_local(p);
                let wall = |i: usize| {
                    let (s, e) = (t[i], t[(i + 1) % 3]);
                    let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
                    (dy * (l.x - s[0]) - dx * (l.y - s[1])) / dx.hypot(dy)
                };
                (0..3).map(wall).fold((foot - l.z).max(l.z - foot - h), f64::max)
            }
        }
    }
}

fn double_area(t: &[[f64; 2]; 3]) -> f64 {
    (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])
}

/// A solid made step by step from simple ones, the first added to nothing.
#[derive(Clone, Debug)]
struct Part(Vec<(Op, Shape)>);

impl Part {
    /// Simple solids with `+`, `-` or `&` between them, worked out from the left.
    fn read(text: &str) -> Part {
        let mut steps = Vec::new();
        let mut rest = text.trim();
        let mut op = Op::Union;
        loop {
            let end = rest.find([',']).unwrap_or(rest.len());
            steps.push((op, Shape::read(&rest[..end])));
            if end == rest.len() {
                return Part(steps);
            }
            rest = rest[end + 1..].trim();
            op = match rest.as_bytes()[0] {
                b'+' => Op::Union,
                b'-' => Op::Subtract,
                _ => Op::Intersect,
            };
            rest = &rest[1..];
        }
    }

    fn body(&self, t: &Transform) -> Result<Body, String> {
        self.0.iter().try_fold(Body::new(), |b, (op, s)| {
            let s = s.body().transformed(t);
            if b.is_empty() && *op == Op::Union {
                return Ok(s);
            }
            boolean(&b, &s, *op).map_err(|e| format!("a part is refused: {e}"))
        })
    }

    /// How far the numbers are from round ones.
    fn off(&self) -> f64 {
        let of = |x: f64| Some((4.0 * x - (4.0 * x).round()).abs() / 4.0).filter(|d| *d < 1e-3);
        let all = self.0.iter().flat_map(|(_, s)| s.numbers());
        all.filter_map(of).filter(|d| *d > 1e-12).fold(0.0, f64::max)
    }

    /// Whether a point is inside. `None` close to a surface, where a tolerance
    /// decides.
    fn has(&self, p: Point) -> Option<bool> {
        self.0.iter().try_fold(false, |inside, (op, s)| {
            let h = s.height(p);
            (h.abs() > 1e-3).then(|| op.keeps(inside, h < 0.0))
        })
    }
}

/// Two parts, where they stand and in what form.
///
/// `place | part | part`, and after that maybe `by x y z` for a small move of the
/// second part, and `nurbs 1`, `nurbs 2` or `nurbs 12` for those with free-form faces.
/// `volumes aside` leaves the volumes out, for a solid that `mass::volume` gets wrong.
#[derive(Clone, Debug)]
struct Case {
    place: usize,
    parts: [Part; 2],
    by: Vec3,
    nurbs: [bool; 2],
    weigh: bool,
}

fn place(k: usize) -> Transform {
    let turn = Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8).unit(), 0.777);
    match k {
        0 => Transform::IDENTITY,
        1 => turn,
        2 => Transform::translate(vec3(2e4, -3e4, 1e4)).after(&turn),
        3 => turn.after(&Transform::scale(Vec3::ZERO, 200.0)),
        _ => turn.after(&Transform::scale(Vec3::ZERO, 0.01)),
    }
}

/// How much larger a place makes everything.
fn size(k: usize) -> f64 {
    [1.0, 1.0, 1.0, 200.0, 0.01][k]
}

impl Case {
    fn read(text: &str) -> Case {
        let p: Vec<&str> = text.split('|').map(str::trim).collect();
        let mut c = Case {
            place: p[0].parse().unwrap(),
            parts: [Part::read(p[1]), Part::read(p[2])],
            by: Vec3::ZERO,
            nurbs: [false; 2],
            weigh: true,
        };
        for more in &p[3..] {
            if let Some(by) = more.strip_prefix("by ") {
                let n: Vec<f64> = by.split_whitespace().map(|w| w.parse().unwrap()).collect();
                c.by = vec3(n[0], n[1], n[2]);
            } else if *more == "volumes aside" {
                c.weigh = false;
            } else {
                c.nurbs = ['1', '2'].map(|k| more.contains(k));
            }
        }
        c
    }

    /// Works out all three operations in both orders, and says what is wrong.
    fn judge(&self) -> Result<(), String> {
        let t = place(self.place);
        let moved = t.after(&Transform::translate(self.by));
        let mut bodies = [self.parts[0].body(&t)?, self.parts[1].body(&moved)?];
        for (b, _) in bodies.iter_mut().zip(self.nurbs).filter(|x| x.1) {
            *b = to_nurbs(b).map_err(|e| format!("no free-form faces: {e}"))?;
        }
        let [a, b] = &bodies;
        let mut r = Rng::new(11);
        let mut any = || 11.0 * r.unit() - 3.0;
        let points: Vec<Point> = (0..60).map(|_| vec3(any(), any(), any())).collect();
        let mut v = Vec::new();
        // Solids that agree almost count as the same where they do.
        let near = self.by.norm().max(self.parts.iter().map(Part::off).fold(0.0, f64::max));
        for op in OPS {
            let mut counts = Vec::new();
            for swap in [false, true] {
                let (x, y) = if swap { (b, a) } else { (a, b) };
                let what = format!("{op:?}{}", if swap { ", swapped" } else { "" });
                let c = boolean(x, y, op).map_err(|e| format!("{what} is refused: {e}"))?;
                check(&c, 1e-6).map_err(|e| format!("{what}: {e}"))?;
                for &p in &points {
                    let has = [self.parts[0].has(p), self.parts[1].has(p - self.by)];
                    let [Some(i), Some(j)] = has else { continue };
                    let want = if swap { op.keeps(j, i) } else { op.keeps(i, j) };
                    let got = match contains(&c, t.point(p), TOL) {
                        Side::In => true,
                        Side::Out => false,
                        Side::On(_) => continue,
                    };
                    if got != want {
                        return Err(format!("{what}: {p:?} is inside: {got}"));
                    }
                }
                counts.push([c.face_count(), c.edge_count(), c.vertex_count(), c.shells().len()]);
                v.push(volume(&c));
            }
            if op != Op::Subtract && counts[0] != counts[1] {
                return Err(format!("{op:?} has {:?} or, swapped, {:?}", counts[0], counts[1]));
            }
        }
        if !self.weigh {
            return Ok(());
        }
        // Volumes of simple solids are known. Those of others have to add up.
        let own = [0, 1].map(|k| match &self.parts[k].0[..] {
            [(_, s)] => s.volume() * size(self.place).powi(3),
            _ => volume(&bodies[k]),
        });
        let [union, union_swapped, less, less_swapped, both, both_swapped] = v[..] else {
            unreachable!()
        };
        let k = size(self.place);
        let most = (1e-6 + 200.0 * near) * k * k * k + 1e-5 * k * k;
        for (what, off) in [
            ("the unions differ", union - union_swapped),
            ("the common parts differ", both - both_swapped),
            ("the union and the common part do not add up", union + both - own[0] - own[1]),
            ("the first part and what is left of it do not", less + both - own[0]),
            ("the second part and what is left of it do not", less_swapped + both - own[1]),
        ] {
            if !(off.abs() <= most) {
                return Err(format!("{what}, by {off:e}"));
            }
        }
        Ok(())
    }
}

/// What is wrong with a case, if anything. A panic is wrong, too.
fn fault(text: &str) -> Option<String> {
    let judged = catch_unwind(AssertUnwindSafe(|| Case::read(text).judge()));
    judged.unwrap_or_else(|_| Err("a panic".into())).err()
}

/// One case in each line, as [`Case::read`] takes it.
const CASES: &str = "
0 | ball 0 0 1 1.5 | block 1 1 0 1 1 2
1 | ball 0 3 0 2 | cone 1 0 0 1 0 0 2 0 1
0 | ball 0 0 0 1 | cone 1 0 2 0 0 -1 0 1 3
0 | block 0 0 0 1 3 1 | ring 1 3 1 0 1 0 2 1
0 | block 0 0 0 3 2 3 | ring 0 2 0 0 1 0 2 1
1 | block 3 3 2 1 3 1 | ring 4 4 2 0 0 -1 2 0.5
0 | ring 0 2 0 1 1 0 3 1 | cone 0 0 3 0 1 0 1 1 3
1 | prism 1 0 0 0 -2 1 0 -1.5 0 0 1 | ball 0 0 0 2
1 | cone 1 0 2 1 0 0 2 2 1 | cone 0 0 0 1 1 0 0 2 2
0 | cone 0 1 0 1 0 1 0 2 1 | cone 1 0 0 1 0 0 0 1 1
0 | cone 0 0 0 1 0 0 2 0 1 | cone 0 0 0 1 0 0 0 1 1
0 | cone 0 0 0 0 0 1 2 2 2 | cone 0 0 1 0 0 1 2 2 2
0 | cone 0 0 0 1 0 1 0 1 2 | cone 0 0 1 0 0 -1 0 1 1
3 | ring 0 0 -0.9999997 0 0 1 2 1 | block 0 0 0 2 1 1
0 | cone 0 0 0 0 0 1 1.5 1.5 2 | ring 1 3 0 1 0 0 3 0.5
0 | ring 0 0 0 0 1 0 3 1 | prism 0 0 1 1 1 0 -1 4 0 1 2
1 | cone 0 0 0 1 0 1.99999999 1 0 2 | block 0 0 0 1 1 1
1 | prism 0 0 1 0 3 0 2 4 1 0 1 | cone 3 0 1 0 1 0 0 1 1
0 | ring 1 0 -1 0 0 1 2 1 | prism 1 0 0 1 0 0 0 2 -2 0 2
2 | block 1 1 1.99999985 2 1.5 1 | cone 1 2 0 1 0 0 2 2 1
4 | ring 0 3 2 0 0 1 3 0.5 | ring 0 0 0 1 0 0 2 0.49999991
1 | cone 2 0 2 0 -1 1 1 1 2 | ring 4 0 0 1 0 0 3 1.00000001
1 | cone 1 0 -1 0 0 -1 1 0 3 | prism 1 0 0 1 0 0 0 0 -4 0 2
0 | cone 0 1 3 1 0 0 2 2 3 | prism 0 1 0 0 0 3 -1.00000015 1 0 0 2
1 | cone 0 0 0 1 1 0 0 2 2, - ball 0 0 2 2 | block 0 0 0 1 2 2
0 | block 0 0 0 2 1 2, & cone 0 -1 0 0 0 1 0 2 2 | ring 0 0 1 0 0 1 2 1
0 | block 0 1 0 2 1 1, + prism 0 0 1 0 0 1 0 1 1 0 1 | block 0 0 0 2 1 1
4 | ball 0 0 0 1, - ring 3 0 0 0 0 1 3 0.5 | block 0 -1 -2 1 1.00000015 2
0 | ring 1 0 1 0 0 -1 2 1, + cone 0 2 0 1 0 0 2 2 1 | cone 0 0 0 0 0 1 1 0 1
0 | block 0 0 0 4 4 1, + prism 0 1 0 -1 0 0 1 -1 -1 1 1 | block 1 1 0.5 1 1 1
0 | block 0 0 0 1 1 1, - cone 0 0 0 1 0 0 1 1 1 | prism 0 0 1 1 0 0 2 0 0 0 1
0 | cone 0 0 0 0 0 1 3 3 1, - cone 0 0 0 0 0 1 1 1 1 | cone 0 0 1 0 0 1 2 2 1
0 | ring 0 0 1 0 0 1 2 1, - prism 0 0 1 0 0 0 -1 4 0 -1 3 | block 2 -1 1 1 1 1
0 | cone 0 0 0 0 0 1 0.5 1 1, - cone 0 0 0 0 0 -1 0.5 0 1 | cone 0 0 0 0 1 0 1 0 1
2 | cone 0 1 0 1 0 0 0.5 0.5 2, - cone 1 0 0 0 0 1 1.5 1.5 2 | prism 1 0 0 -1 0 0 0 1 3 1 2
0 | block 5e-7 0 1 1 2 2 | ring 0 1 0 0 1 0 3 1
0 | ball 1 0 2 1 | block 0 0 0 1 1 1 | by 0 0 1e-8
0 | cone 1 1 1 0 1 0 0 1.25e-8 1 | block 0 0 0 2 1 2
0 | cone 0 0 1 2e-5 0 1 2 0 1 | ring 0 1 0 0 0 1 2 1
0 | cone 0 0 2 0 1 1 0 1 2 | ball 0 0 0 2 | by 0 0 1e-9
3 | cone 0 0 2.5e-9 1 0 0 2 2 1 | cone 0 0 0 0 1 0 2 2 1
0 | block 0 -1.95313e-9 0 1 1 1 | cone 0 0 2 1 0 0 1 1 1
0 | block 0 0 0 1 1 1 | block 0 0 0 1 1 2 | by 0 1.5e-7 0
0 | block 0 9e-8 0 2 1 1 | block 2.00000009 -9e-8 0 1 1 2
0 | block 0 1 0 1 1 1 | cone 5e-7 0 3 0 0 -1 1.999999 2 2
0 | cone 1 0 0 0 1 0 1 1 1 | block 0 0 0 1 1 1 | by 1e-5 0 0
0 | block 0 0 0 1 1 1 | cone 0 0 0 0 1 0 1 1 1 | by 5e-8 0 0
0 | block 0 1 0 1 1 1 | cone 1.25e-7 0 3 0 0 -1 1.999999 2 2
0 | prism 0 1 6.25e-9 1 0 0 1 0 0 0 2 | cone 0 1 1 0 1 0 1 1 1
0 | block 0 0 0 1 1 1 | cone 0 0 0 0 1 0 1 0 1 | by 0.0001 0 0
0 | prism 0 0 1 0 0 1 0 0 1 0 1 | cone 0 0 0 1 0 3e-7 0.5 0.5000003 1
0 | ring 2 0 0 1 0 0 2 1 | prism 1 0 0 0 0 0 2 -1 0 0 1 | by 0.0001 0 0
0 | prism 0 0 1 2 0 1 0 0 -1 0 1 | prism 1 0 0 -2 1 0 0 0 2 -1 1 | by 3e-7 0 0
0 | cone 3 0 2.99999991 -9e-8 0 1 0 1 1, + ball 3 0 1 2 | ring 0 2 2 1 1 0 3 1
0 | ball 0 0 0 1 | ball 0 2 1 2 | nurbs 12 | volumes aside
2 | ball 2 2 0 2 | block 0 0 -2 3 2 1 | nurbs 1
2 | ball 0 1 2 2 | block 0 0 0 0.5 1 1 | nurbs 1
1 | block 0 0 0 1 1 1 | cone 0 0 0 0 0 1 0 1 1 | nurbs 2
2 | cone 1 0 3 0 1 0 0 2 2 | block 0 2 0 1 1 2 | nurbs 2
0 | cone 0 0 0 1 0 0 0 1 1 | ring 0 0 0 0 1 0 2 1 | nurbs 2
0 | prism 0 0 1 1 1 1 0 4 4 0 2 | block 2 2 0 1 1 1 | nurbs 1
0 | cone 1 1 0 1 2 0 1 0 1 | cone 0 0 0 1 1 0 1 0 2 | nurbs 1
0 | cone 0 1 1 1 0 0 2 0 1 | cone 0 0 1 1 0 0 0.5 0.5 1 | nurbs 1
2 | prism 0 0 1 4 3 0 4 0 3 0 3 | cone 2 4 4 0 0 1 1 1 1 | nurbs 12
0 | block 0 0 2 1 1 1 | ring 0 1 0 3 4 -1e-8 3 0.99999999 | nurbs 1
";

/// These were right before parts with loose edges were allowed in booleans.
#[test]
#[ignore = "all three are refused"]
fn pairs_that_are_refused() {
    right("0 | cone 2 2 2 0 0 -1 2 1 2, & cone 0 2 0 0 1 0 2 2 1 | prism 0 0 1 0 -1 1 0 0 0 0 1");
    right("0 | block 0 0 0 1 1 1.5 | cone 0 0 1 0 1 5e-7 1 1 1");
    right("0 | ring 0 1 0 1 1 0 2 1 | block 0 0 0 2 1 1 | by 0 0 1.5e-7");
}

#[test]
fn pairs_give_what_the_formulas_say() {
    let bad: Vec<String> = CASES
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| Some(format!("{l}\n    {}", fault(l)?)))
        .collect();
    assert!(bad.is_empty(), "{} wrong\n{}", bad.len(), bad.join("\n"));
}

#[track_caller]
fn right(text: &str) {
    if let Some(e) = fault(text) {
        panic!("{text}\n    {e}");
    }
}

/// `Chart::side_on_ring` takes the boundaries of these faces for those of a narrow band
/// all round the ring, and says "outside" for three in ten points inside. The wall of
/// the block touches the ring at its inner equator.
#[test]
#[ignore = "points on the ring get the wrong side"]
fn a_block_that_touches_the_inside_of_a_ring() {
    right("0 | ring 1 1 1 0 1 0 2 1 | block 0 0 0 1 1 2");
}
#[test]
#[ignore = "points on the ring get the wrong side"]
fn a_block_whose_side_touches_the_inside_of_a_ring() {
    right("0 | block 0 0 0 2 2 1 | ring 1 1 0 0 0 1 2 1");
}

/// The section curve passes the tip of the second cone at a distance of less than a
/// thousandth of the region. `ruled` moves its end into the tip all the same.
#[test]
#[ignore = "an edge lies 6e-3 off its face"]
fn a_curve_that_only_passes_a_tip() {
    right("0 | cone 0 0 0 3 4 0 2 2 1 | cone 0 0 2 0 1 0 0 1 3");
}

/// No boolean is needed for this one: `query::contains` is wrong for an eighth of the
/// points in and around the slender cone. `line_quadric` in intersect/surfaces.rs is the
/// reason, see `booleans_surfaces.rs`.
#[test]
#[ignore = "points in a slender cone count as outside"]
fn a_cone_that_is_almost_a_rod() {
    right("0 | cone 0 0 0 0 0 1 2 1.9999998 4 | block 5 5 5 1 1 1");
}

/// At the origin this comes out right. Turned and 40 metres away the difference and the
/// common part have a face whose loops do not go together, and there is no error.
#[test]
#[ignore = "the loops of a face do not bound one region"]
fn a_wedge_in_a_ring_far_away() {
    right("2 | prism 0 1 0 1 1 0 2 0 0 0 3 | ring 0 0 0 1 0 0 2 1");
}

/// Here all points are on the right side and the mesh has the right volume. What
/// `mass::volume` says about the solid is wrong.
#[test]
#[ignore = "the volume of the common part is 3e-5 too large"]
fn the_volume_of_a_rod_in_a_ring() {
    // The common part has 6.6867308, from an integral over slices.
    right("0 | ring 2 1 0 0 1 0 2 1 | cone 0 0 1 0 0 -1 2 2 2");
}
#[test]
#[ignore = "the volume of the common part is 0.39 and not 0.13"]
fn the_volume_of_a_quarter_of_a_free_form_ball() {
    right("1 | block 0 0 0 2 1 1 | ball 1 0 0 0.5 | nurbs 2");
}

/// The balls cross in a curve through the pole (0, 0, 1) of the small one. The solids
/// are right, and what `mass::volume` says about them is wrong: the small ball without
/// the large one gets a volume of -1.05.
#[test]
#[ignore = "the volume of a free-form face is wrong by up to the whole ball when a ring runs through a pole of it"]
fn the_volume_beside_a_ring_through_a_pole() {
    let ball = |p: Point, r: f64| to_nurbs(&sphere(&Frame::WORLD.at(p), r)).unwrap();
    let (r, big, d) = (1.0f64, 2.0f64, 5.0f64.sqrt());
    let (a, b) = (ball(Vec3::ZERO, r), ball(vec3(0.0, 2.0, 1.0), big));
    let gap = r + big - d;
    let want =
        PI * gap * gap * (d * d + 2.0 * d * (r + big) - 3.0 * (r - big) * (r - big)) / (12.0 * d);
    let v = volume(&boolean(&a, &b, Op::Intersect).unwrap());
    assert!((v - want).abs() < 1e-6, "{v} in place of {want}");
}

/// Refusals of plain inputs, each with what the kernel says.
#[test]
#[ignore = "two cones with crossing axes: could not work out where two surfaces meet"]
fn cones_whose_axes_cross() {
    right("0 | cone 0 0 0 1 0 0 2 0 1 | cone 0 0 0 0 0 1 1 0 2");
    right("0 | cone 0 0 0 0 0 1 2 0 2 | cone 0 0 0 1 0 0 2 1 1");
}
#[test]
#[ignore = "a tip on a ring: could not work out where two surfaces meet"]
fn a_cone_whose_tip_lies_on_a_ring() {
    right("0 | cone 0 0 1 1 0 0 0 1 2 | ring 0 0 0 1 0 0 2 1");
}
#[test]
#[ignore = "a tip on the edge of a block: contradictory evidence about the cone"]
fn a_cone_whose_wall_runs_along_a_corner() {
    right("0 | block 0 0 0 1 2 1 | cone 0 1 0 0 1 1 0 2 2");
}
#[test]
#[ignore = "a cone and a wall it touches: the cut boundary does not close"]
fn a_cone_that_touches_a_curved_wall() {
    right("0 | cone 2 0 0 0 1 0 0 2 3 | cone 0 1 0 0 0 1 2 2 1");
    right("0 | cone 0 2 0 1 0 2 0 2 1 | cone 1 0 0 0 0 1 2 0 1");
}
#[test]
#[ignore = "contradictory evidence about the ring"]
fn a_prism_in_the_hole_of_a_ring() {
    right("0 | ring 0 0 0 0 1 0 2 1 | prism 0 0 1 0 -1 0 -2 1 0 0 1");
    right("0 | ring 0 0 0 0 0 1 2 1 | block 0 0 0 1 2 1 | by 0 0.0001 0");
}
#[test]
#[ignore = "the result does not close along an edge"]
fn a_ball_that_touches_a_ring_with_a_hole() {
    right("0 | ring 0 0 0 0 0 1 2 0.5, - cone 0 0 0 0 1 0 1.5 1.5 3 | ball 0 0 0 2");
}

/// The solid is the same, but its flat top is one face or two.
#[test]
#[ignore = "the number of faces depends on the order"]
fn a_block_with_free_form_faces_inside_another() {
    right("0 | block 0 0 0 1 1 1 | block 0 0 0 1 1 2 | nurbs 1");
}
