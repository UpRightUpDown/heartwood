//! Blends on prisms, against a formula that holds for every corner.
//!
//! At each depth below the top the section of the result is the outline with
//! every side moved in by the inset of its blend there. A blend of an upright
//! edge cuts off or fills a corner of that. So the volume is an integral over
//! the depth, whatever the angles are, whether the corner points out or in, and
//! whichever edges are blended.
//!
//! Each case also runs on a block with the prism as a hollow inside. There all
//! edges turn the other way, and the two volumes have to add up to the block.

use super::*;
use heartwood::audit::Rng;
use heartwood::mass::volume;
use heartwood::math::{Vec2, atan2, sin_cos};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    Round(f64),
    /// Setbacks: on the top face and down the side for an edge of the top, on
    /// the side before and the side after for an upright edge.
    Flat(f64, f64),
}
use Size::{Flat, Round};

impl Size {
    fn times(self, k: f64) -> Size {
        match self {
            Round(r) => Round(r * k),
            Flat(a, b) => Flat(a * k, b * k),
        }
    }
    fn depth(self) -> f64 {
        match self {
            Round(r) => r,
            Flat(_, b) => b,
        }
    }
    /// How far the side has moved in at a depth.
    fn inset(self, y: f64) -> f64 {
        match self {
            _ if y >= self.depth() => 0.0,
            Round(r) => r - (y * (2.0 * r - y)).max(0.0).sqrt(),
            Flat(a, b) => a * (1.0 - y / b),
        }
    }
}

#[derive(Clone, Debug)]
struct Case {
    /// Corners, counter-clockwise. Side `j` runs from corner `j` to the next.
    p: Vec<Vec2>,
    h: f64,
    /// What to do with the top edge of each side, and with the upright edge at
    /// each corner.
    top: Vec<Option<Size>>,
    side: Vec<Option<Size>>,
}

fn unit(v: Vec2) -> Vec2 {
    v * (1.0 / v.norm())
}

/// Where the line through `a` along `d` meets the one through `b` along `e`.
fn meet(a: Vec2, d: Vec2, b: Vec2, e: Vec2) -> Vec2 {
    a + d * ((b - a).cross(e) / d.cross(e))
}

impl Case {
    fn new(p: &[(f64, f64)], h: f64) -> Case {
        let n = p.len();
        let p = p.iter().map(|&(x, y)| vec2(x, y)).collect();
        Case { p, h, top: vec![None; n], side: vec![None; n] }
    }
    fn top(mut self, js: &[usize], s: Size) -> Case {
        js.iter().for_each(|&j| self.top[j] = Some(s));
        self
    }
    fn side(mut self, js: &[usize], s: Size) -> Case {
        js.iter().for_each(|&j| self.side[j] = Some(s));
        self
    }
    fn all_top(self, s: Size) -> Case {
        let js: Vec<usize> = (0..self.p.len()).collect();
        self.top(&js, s)
    }
    fn all_sides(self, s: Size) -> Case {
        let js: Vec<usize> = (0..self.p.len()).collect();
        self.side(&js, s)
    }

    fn len(&self) -> usize {
        self.p.len()
    }
    /// Unit direction of a side.
    fn way(&self, j: usize) -> Vec2 {
        let n = self.len();
        unit(self.p[(j + 1) % n] - self.p[j % n])
    }
    fn before(&self, j: usize) -> usize {
        (j + self.len() - 1) % self.len()
    }
    /// The turn of the outline at a corner, positive where it points out.
    fn turn(&self, j: usize) -> f64 {
        let (d, e) = (self.way(self.before(j)), self.way(j));
        atan2(d.cross(e), d.dot(e))
    }

    /// Area of the section at a depth, and how far the corner of the moved
    /// sides lies beyond the flat of each upright edge.
    fn section(&self, y: f64) -> (f64, Vec<f64>) {
        let n = self.len();
        let inset = |j: usize| self.top[j].map_or(0.0, |s| s.inset(y));
        let start = |j: usize| {
            let d = self.way(j);
            self.p[j] + vec2(-d.y, d.x) * inset(j)
        };
        let mut area = 0.0;
        let mut beyond = Vec::new();
        let corner = |j: usize| {
            let i = self.before(j);
            meet(start(i), self.way(i), start(j), self.way(j))
        };
        for j in 0..n {
            let (i, q) = (self.before(j), corner(j));
            area += 0.5 * q.cross(corner((j + 1) % n));
            let turn = self.turn(j);
            match self.side[j] {
                None => {}
                Some(Round(r)) => {
                    assert_eq!(self.top[i], self.top[j], "no formula for this corner");
                    // Between two tangents and the arc that touches both.
                    let half = 0.5 * turn.abs();
                    let (s, c) = sin_cos(half);
                    let r = r - inset(j) * turn.signum();
                    area -= (s / c - half) * r * r * turn.signum();
                }
                Some(Flat(a, b)) => {
                    let (d, e) = (self.way(i), self.way(j));
                    let u = self.p[j] - d * a;
                    let w = unit(self.p[j] + e * b - u);
                    if let Some((s, first)) = self.through(j) {
                        // The flat of the top runs through. The fill and the
                        // other flat of the top end on it, also where its plane
                        // goes on beyond the corner.
                        let Flat(x, z) = s else { unreachable!("one kind at a time") };
                        let past = (y - z).max(0.0) * (x / z);
                        let sin = d.cross(e).abs();
                        let (near, far, other) =
                            if first { (a, b * sin, j) } else { (b, a * sin, i) };
                        let left = (1.0 - past / far).max(0.0);
                        area += 0.5 * near * far * (1.0 - left * left);
                        area += past * inset(other) / sin;
                        beyond.push(far - (y - z) * (x / z));
                        continue;
                    }
                    // Between two equal blends of the top the same blend goes on
                    // along the edge of a flat that fills a corner.
                    let rim = self.top[j].filter(|&s| turn < 0.0 && self.top[i] == Some(s));
                    let u = u + vec2(-w.y, w.x) * rim.map_or(0.0, |s| s.inset(y));
                    let far = w.cross(q - u) * -turn.signum();
                    beyond.push(far);
                    let (v0, v1) = (meet(u, w, q, d), meet(u, w, q, e));
                    let tip = 0.5 * (v0 - q).cross(v1 - q).abs();
                    if turn < 0.0 {
                        area += tip * far.signum();
                    } else if far > 0.0 {
                        area -= tip;
                    }
                }
            }
        }
        (area, beyond)
    }

    /// The flat of the top that goes before the fill of a corner that points in,
    /// and whether it is the one before the corner.
    fn through(&self, j: usize) -> Option<(Size, bool)> {
        let (a, b) = (self.top[self.before(j)], self.top[j]);
        let Some(Flat(u, w)) = self.side[j].filter(|_| self.turn(j) < 0.0 && a != b) else {
            return None;
        };
        if let (Some(a), Some(b)) = (a, b) {
            // The fill goes first while the two sides at the top meet inside.
            let (d, e, p) = (self.way(self.before(j)), self.way(j), self.p[j]);
            let (x, y) = (vec2(-d.y, d.x) * a.inset(0.0), vec2(-e.y, e.x) * b.inset(0.0));
            let (u, v) = (p - d * u, p + e * w);
            if (v - u).cross(meet(p + x, d, p + y, e) - u) > 0.0 {
                return None;
            }
        }
        // The other flat has to end above the fill, where both meet the flat
        // that goes first.
        let sin = sin_cos(self.turn(j)).0.abs();
        let works = |s: Size, other: Option<Size>, far: f64| {
            let Flat(x, z) = s else { return false };
            (other.map_or(0.0, |o| o.depth()) - z) * (x / z) < far * sin
        };
        let reach = |s: Size| if let Flat(a, b) = s { a.max(b) } else { 0.0 };
        [(a, b, w, true), (b, a, u, false)]
            .into_iter()
            .filter_map(|(s, o, far, first)| s.filter(|s| works(*s, o, far)).map(|s| (s, first)))
            .max_by(|a, b| reach(a.0).total_cmp(&reach(b.0)))
    }

    fn volume(&self) -> f64 {
        let mut cuts = vec![0.0, self.h];
        cuts.extend(self.top.iter().flatten().map(|s| s.depth()));
        cuts.sort_by(f64::total_cmp);
        // A flat can end where the sides beside it meet, or on another flat. The
        // way there is linear between two of the depths so far.
        for i in 1..cuts.len() {
            let (a, b) = (cuts[i - 1], cuts[i]);
            for (x, y) in self.section(a).1.into_iter().zip(self.section(b).1) {
                if x * y < 0.0 {
                    cuts.push(a + (b - a) * x / (x - y));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        // Simpson after y = a + (b - a) s^2, which tames the root at the top.
        const N: usize = 400;
        let piece = |a: f64, b: f64| {
            let f = |k: usize| {
                let s = k as f64 / N as f64;
                let w = [2.0, 4.0][k % 2] - if k == 0 || k == N { 1.0 } else { 0.0 };
                w * 2.0 * s * self.section(a + (b - a) * s * s).0
            };
            (0..=N).map(f).sum::<f64>() * (b - a) / (3 * N) as f64
        };
        cuts.windows(2).filter(|w| w[1] > w[0]).map(|w| piece(w[0], w[1])).sum()
    }

    /// Blends the edges of a body that has the prism in it, moved by `tr`.
    fn run(&self, b: &Body, tr: &Transform) -> Result<Body, BlendError> {
        let up = |v: Vec2, z: f64| vec3(v.x, v.y, z);
        let normal = |j: usize| {
            let d = self.way(j);
            tr.dir(vec3(d.y, -d.x, 0.0))
        };
        let (mut rounds, mut flats) = (Vec::new(), Vec::new());
        // `n` is the normal of the face that the first setback is for.
        let mut add = |p: Point, n: Vec3, s: Size| {
            let p = tr.point(p);
            let e = b.edges().find(|(_, e)| e.geom.nearest(p).1 < 1e-9).expect("an edge there").0;
            let [f, _] = edge_faces(b, e).unwrap();
            let first = b.face(f).normal(p).dot(n).abs() > 1.0 - 1e-9;
            match s {
                Round(r) => rounds.push((e, r)),
                Flat(x, y) if first => flats.push((e, Chamfer::Setbacks(x, y))),
                Flat(x, y) => flats.push((e, Chamfer::Setbacks(y, x))),
            }
        };
        for j in 0..self.len() {
            if let Some(s) = self.top[j] {
                let p = (self.p[j] + self.p[(j + 1) % self.len()]) * 0.5;
                add(up(p, self.h), tr.dir(Vec3::Z), s);
            }
            if let Some(s) = self.side[j] {
                add(up(self.p[j], 0.4 * self.h), normal(self.before(j)), s);
            }
        }
        assert!(rounds.is_empty() || flats.is_empty(), "one kind at a time");
        if flats.is_empty() { fillet(b, &rounds) } else { chamfer(b, &flats) }
    }

    /// Runs the case as it stands, hollow and moved. Returns the solid one.
    fn try_all(&self) -> Result<Body, BlendError> {
        let solid = prism(&Frame::WORLD, &self.p, self.h);
        let room = solid.bbox().grow(5.0);
        let around = block_between(room.min, room.max);
        let hollow = subtract(&around, &solid).unwrap();
        let turn = Transform::rotate(vec3(3.0, -7.0, 2.0), vec3(1.0, 0.4, -0.7).unit(), 1.1);
        let want = self.volume();
        let near = |b: &Body, want: f64| {
            if let Err(e) = check(b, 1e-9) {
                panic!("invalid result: {e} for {self:?}");
            }
            let v = volume(b);
            assert!((v - want).abs() < 1e-11 * want, "volume {v}, expected {want}: {self:?}");
        };
        let one = self.run(&solid, &Transform::IDENTITY)?;
        // One audit is enough, since the volumes of the others have to fit.
        sound(&one);
        near(&one, want);
        near(&self.run(&solid.transformed(&turn), &turn)?, want);
        let all = volume(&around);
        near(&self.run(&hollow, &Transform::IDENTITY)?, all - want);
        near(&self.run(&hollow.transformed(&turn), &turn)?, all - want);
        Ok(one)
    }

    #[track_caller]
    fn check(&self) {
        if let Err(e) = self.try_all() {
            panic!("{e:?} for {self:?}");
        }
    }
}

fn shapes() -> [Case; 5] {
    [
        Case::new(&[(0.0, 0.0), (20.0, 0.0), (20.0, 15.0), (0.0, 15.0)], 10.0),
        // Sharp corners.
        Case::new(&[(0.0, 0.0), (30.0, 2.0), (9.0, 21.0)], 9.0),
        // Blunt ones.
        Case::new(
            &[(9.0, 0.0), (21.0, 1.0), (30.0, 12.0), (24.0, 22.0), (9.0, 25.0), (0.0, 11.0)],
            8.0,
        ),
        // One and two corners that point in.
        Case::new(
            &[(0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (11.0, 10.0), (11.0, 28.0), (0.0, 28.0)],
            9.0,
        ),
        Case::new(
            &[
                (0.0, 0.0),
                (36.0, 0.0),
                (33.0, 25.0),
                (24.0, 26.0),
                (22.0, 12.0),
                (12.0, 11.0),
                (9.0, 27.0),
                (1.0, 24.0),
            ],
            11.0,
        ),
    ]
}

#[test]
fn rims() {
    for s in shapes() {
        s.clone().all_top(Round(2.0)).check();
        s.clone().all_top(Flat(2.0, 2.0)).check();
        s.clone().all_top(Flat(1.0, 2.5)).check();
    }
}

#[test]
fn upright_edges() {
    for s in shapes() {
        s.clone().all_sides(Round(2.0)).check();
        s.clone().all_sides(Flat(2.0, 2.0)).check();
        s.clone().all_sides(Flat(1.0, 2.5)).check();
    }
}

#[test]
fn rims_and_upright_edges() {
    for s in shapes() {
        for r in [1.5, 2.0, 2.7] {
            s.clone().all_top(Round(1.5)).all_sides(Round(r)).check();
        }
        for (a, b) in [(1.5, 1.5), (1.0, 1.0), (2.0, 2.0), (3.2, 3.2), (1.0, 2.2), (0.3, 2.5)] {
            s.clone().all_top(Flat(1.5, 1.5)).all_sides(Flat(a, b)).check();
            s.clone().all_top(Flat(1.0, 2.0)).all_sides(Flat(a, b)).check();
        }
    }
}

#[test]
fn some_edges_of_a_rim() {
    for s in shapes() {
        for bits in 1..(1usize << s.len()) - 1 {
            let js: Vec<usize> = (0..s.len()).filter(|j| bits >> j & 1 == 1).collect();
            s.clone().top(&js, Round(1.7)).check();
            s.clone().top(&js, Flat(1.0, 1.7)).check();
        }
    }
}

#[test]
fn unequal_sizes_side_by_side() {
    for s in shapes() {
        for j in 0..s.len() {
            s.clone().all_top(Round(1.3)).top(&[j], Round(2.1)).check();
            s.clone().all_top(Flat(1.3, 1.3)).top(&[j], Flat(1.3, 2.1)).check();
            s.clone().all_top(Flat(1.3, 1.3)).top(&[j], Flat(2.0, 0.8)).check();
        }
    }
}

/// A prism over a random star, with random blends that have just enough room.
fn random_case(r: &mut Rng) -> Option<Case> {
    let mut any = |lo: f64, hi: f64| lo + (hi - lo) * r.unit();
    let n = any(3.0, 9.0) as usize;
    let first = any(0.0, 6.0);
    let p: Vec<(f64, f64)> = (0..n)
        .map(|k| {
            let a = first + 2.0 * PI * (k as f64 + any(-0.3, 0.3)) / n as f64;
            let (s, c) = sin_cos(a);
            let l = any(6.0, 20.0);
            (l * c, l * s)
        })
        .collect();
    let mut c = Case::new(&p, any(5.0, 15.0));
    if (0..n).any(|j| !(0.3..2.7).contains(&c.turn(j).abs())) {
        return None;
    }
    let flat = any(0.0, 1.0) < 0.5;
    let mut size = |scale: f64| {
        let a = any(0.4, 1.0) * scale;
        if flat {
            Flat(a, if any(0.0, 1.0) < 0.5 { a } else { any(0.4, 1.0) * scale })
        } else {
            Round(a)
        }
    };
    let (two, mut one) = ([size(1.0), size(1.0)], [size(1.0), size(2.0)]);
    if let (false, Round(a), Round(b)) = (flat, two[0], one[0]) {
        one[0] = Round(a.max(b));
    }
    let kind = [any(0.0, 1.0), any(0.0, 1.0), any(0.0, 1.0)];
    for j in 0..n {
        if any(0.0, 1.0) < [1.0, 0.7, 0.0][(kind[0] * 2.5) as usize] {
            c.top[j] = Some(two[if kind[1] < 0.7 { 0 } else { (any(0.0, 2.0)) as usize }]);
        }
        if any(0.0, 1.0) < [1.0, 0.5, 0.0][(kind[2] * 3.0) as usize] {
            c.side[j] = Some(one[any(0.0, 2.0) as usize]);
        }
    }
    if !flat {
        // The formula needs equal sizes beside a round upright edge, and the
        // ball has to fit into the corner.
        for j in 0..n {
            let (a, b) = (c.top[c.before(j)], c.top[j]);
            let small =
                c.turn(j) > 0.0 && a.zip(c.side[j]).is_some_and(|(a, s)| s.depth() < a.depth());
            if a != b || small {
                c.side[j] = None;
            }
        }
    }
    if c.top.iter().chain(&c.side).all(|s| s.is_none()) {
        return None;
    }
    // How much of each side the blends at its two ends take, and how close the
    // sides come to each other elsewhere.
    let reach = |s: Option<Size>| s.map_or(0.0, |s| s.inset(0.0));
    let mut use_of = 0.0f64;
    let len = |j: usize| (c.p[(j + 1) % n] - c.p[j]).norm();
    let end = |j: usize| {
        let i = c.before(j);
        let t = c.turn(j).abs();
        let (s, k) = sin_cos(0.5 * t);
        let (s2, k2) = sin_cos(t);
        let side = match c.side[j] {
            None => 0.0,
            Some(Round(r)) => r * s / k,
            Some(Flat(a, b)) => a.max(b),
        };
        // A flat in an inner corner leaves two corners that are less sharp, and
        // an edge without a blend between them. The strips of the rim run on
        // until they meet that edge drawn on.
        let least = match c.side[j] {
            Some(Flat(a, b)) if c.turn(j) < 0.0 => {
                heartwood::math::atan2(a.min(b) * s2, a.max(b) + a.min(b) * k2)
            }
            _ => t,
        };
        side + (reach(c.top[i]) + reach(c.top[j])) / sin_cos(least).0
    };
    for j in 0..n {
        use_of = use_of.max((end(j) + end((j + 1) % n)) / len(j));
        use_of = use_of.max(c.top[j].map_or(0.0, |s| s.depth()) / (0.55 * c.h));
        // A flat in an inner corner stands out beyond the side before it. When only
        // one of the two rims has a strip, that strip runs on over the flat, and it
        // gets deeper the farther out it goes.
        let rims = (c.top[c.before(j)], c.top[j]);
        if let (Some(Flat(a, b)), true) = (c.side[j], c.turn(j) < 0.0)
            && let (Some(s), None, out) | (None, Some(s), out) =
                (rims.0, rims.1, if rims.0.is_some() { b } else { a })
        {
            let out = out * sin_cos(c.turn(j).abs()).0;
            use_of = use_of.max(s.depth() * (1.0 + out / s.inset(0.0)) / c.h);
        }
        for k in 0..n {
            if k != j && k != c.before(j) {
                let (a, d) = (c.p[k], c.way(k));
                let t = (c.p[j] - a).dot(d).clamp(0.0, len(k));
                let gap = (c.p[j] - a - d * t).norm();
                let near =
                    2.0 * reach(c.top[k]).max(reach(c.top[j])).max(reach(c.top[c.before(j)]));
                use_of = use_of.max((near + end(j)) / gap);
            }
        }
    }
    let k = any(0.2, 0.95) / use_of;
    c.top.iter_mut().chain(&mut c.side).flatten().for_each(|s| *s = s.times(k));
    Some(c)
}

/// `PRISM_FROM` and `PRISM_CASES` choose other seeds.
#[test]
fn random_prisms() {
    let env = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let (from, cases) = (env("PRISM_FROM", 0), env("PRISM_CASES", 300));
    let (mut good, mut bad) = (0, Vec::new());
    for seed in from..from + cases {
        let Some(c) = random_case(&mut Rng::new(seed)) else { continue };
        match c.try_all() {
            Ok(_) => good += 1,
            Err(e) => {
                println!("seed {seed}: {e:?} {c:?}");
                bad.push(seed);
            }
        }
    }
    println!("{good} good");
    assert!(bad.is_empty(), "refused: {bad:?}");
}

/// Two rounds of slightly different radius that meet at a corner end on a curve
/// with more than 5000 nodes. That is no reason to refuse them.
#[test]
fn a_mitre_with_thousands_of_nodes() {
    for seed in [3011029, 3066591, 3068187] {
        random_case(&mut Rng::new(seed)).unwrap().check();
    }
}
