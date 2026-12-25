//! Chains of booleans and offsets of profiles, against a judge that shares no code with
//! the kernel.
//!
//! The judge knows lines and arcs only. A shape is a list of pieces with the inside on
//! their left. Whether a point is inside follows from the angles that the pieces turn
//! around it, and its distance from the distance to each piece. For the result of a step
//! it takes all curves that can bound it, cuts all of them with all others, and keeps the
//! parts that have the result on one side and not on the other. For the area the plane is
//! cut into slabs between all heights at which something happens. This takes the third
//! power of the number of curves, and needs no order around nodes and no nesting.
//!
//! Shapes lie on a grid, so that nearly everything touches or overlaps something, and are
//! then moved by nothing or by 1e-9 to 1e-4. The kernel gets them turned and far away.
//!
//! `HEARTWOOD_SKETCH_SECONDS=3600 cargo test --release -p heartwood --test sketch_judge`
//! runs for an hour on all cores and tells every seed that failed.

use heartwood::math::Frame;
use heartwood::sketch::{Combine, Corners, OffsetOptions, combine, offset_with};
use heartwood::sweep::{Profile, Segment, Shape, Turn};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

type P = (f64, f64);

/// How far beside a piece the judge looks. Thinner things do not count for it.
const SIDE: f64 = 3e-10;

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}
fn len(a: P) -> f64 {
    a.0.hypot(a.1)
}
fn cross(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
fn dot(a: P, b: P) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// A line, or an arc about `c` that turns by `turn`.
#[derive(Clone, Copy, Debug)]
struct Curve {
    a: P,
    b: P,
    round: Option<(P, f64, f64)>,
}

impl Curve {
    fn line(a: P, b: P) -> Curve {
        Curve { a, b, round: None }
    }
    /// The arc about `c` from one angle on.
    fn arc(c: P, r: f64, from: f64, turn: f64) -> Curve {
        let at = |t: f64| (c.0 + r * t.cos(), c.1 + r * t.sin());
        Curve { a: at(from), b: at(from + turn), round: Some((c, r, turn)) }
    }
    fn at(&self, k: f64) -> P {
        match self.round {
            None => (self.a.0 + (self.b.0 - self.a.0) * k, self.a.1 + (self.b.1 - self.a.1) * k),
            Some((c, _, turn)) => {
                let (d, (s, k)) = (sub(self.a, c), (turn * k).sin_cos());
                (c.0 + d.0 * k - d.1 * s, c.1 + d.0 * s + d.1 * k)
            }
        }
    }
    fn length(&self) -> f64 {
        self.round.map_or(len(sub(self.b, self.a)), |(_, r, turn)| r * turn.abs())
    }
    /// The unit normal to the left.
    fn left(&self, k: f64) -> P {
        match self.round {
            None => {
                let d = sub(self.b, self.a);
                (-d.1 / len(d), d.0 / len(d))
            }
            Some((c, _, turn)) => {
                let d = sub(c, self.at(k));
                let l = len(d).max(1e-300) * turn.signum();
                (d.0 / l, d.1 / l)
            }
        }
    }
    /// The share of the closest point.
    fn closest(&self, p: P) -> f64 {
        match self.round {
            None => {
                let d = sub(self.b, self.a);
                (dot(sub(p, self.a), d) / dot(d, d)).clamp(0.0, 1.0)
            }
            Some((c, _, turn)) => {
                let (d, e) = (sub(self.a, c), sub(p, c));
                let t = (cross(d, e) * turn.signum()).atan2(dot(d, e)).rem_euclid(TAU);
                let k = t / turn.abs();
                if k <= 1.0 { k } else { (len(sub(p, self.b)) < len(sub(p, self.a))) as u8 as f64 }
            }
        }
    }
    fn distance(&self, p: P) -> f64 {
        len(sub(self.at(self.closest(p)), p))
    }
    /// The part between two shares.
    fn part(&self, k: f64, l: f64) -> Curve {
        let round = self.round.map(|(c, r, turn)| (c, r, turn * (l - k)));
        Curve { a: self.at(k), b: self.at(l), round }
    }
    /// The angle by which it turns around `p`.
    fn angle(&self, p: P) -> f64 {
        let (d, e) = (sub(self.a, p), sub(self.b, p));
        let t = cross(d, e).atan2(dot(d, e));
        match self.round {
            Some((c, r, turn)) if len(sub(p, c)) < r => {
                if t * turn < 0.0 || turn.abs() > 1.999_999 * PI {
                    // A whole circle, or an arc that goes the long way around.
                    let near = if turn > 0.0 { t.rem_euclid(TAU) } else { -(-t).rem_euclid(TAU) };
                    if near.abs() < 1e-6 && turn.abs() > PI { TAU.copysign(turn) } else { near }
                } else {
                    t
                }
            }
            _ => t,
        }
    }
    /// The integral of (x dy - y dx) / 2.
    fn swept(&self) -> f64 {
        let flat = 0.5 * cross(self.a, self.b);
        flat + self.round.map_or(0.0, |(_, r, turn)| 0.5 * r * r * (turn - turn.sin()))
    }
    /// Shares at which the curve meets another one, or its ends, or is as far from it as
    /// the judge looks. Between two of them one place speaks for all.
    fn cuts(&self, o: &Curve, out: &mut Vec<f64>) {
        self.meets(o, out);
        for d in [SIDE, -SIDE] {
            let (n, m) = (o.left(0.0), o.left(1.0));
            let by = |p: P, n: P| (p.0 + n.0 * d, p.1 + n.1 * d);
            let round = o.round.map(|(c, r, t)| (c, r - d * t.signum(), t));
            if round.is_none_or(|x| x.1 > SIDE) {
                self.meets(&Curve { a: by(o.a, n), b: by(o.b, m), round }, out);
            }
        }
    }
    fn meets(&self, o: &Curve, out: &mut Vec<f64>) {
        let mut points: Vec<P> = vec![o.a, o.b];
        match (self.round, o.round) {
            (None, None) => {
                let (d, e) = (sub(self.b, self.a), sub(o.b, o.a));
                let den = cross(d, e);
                if den.abs() > 1e-12 * len(d) * len(e) {
                    points.push(self.at(cross(sub(o.a, self.a), e) / den));
                }
            }
            (None, Some((c, r, _))) | (Some((c, r, _)), None) => {
                let l = if self.round.is_none() { self } else { o };
                let d = sub(l.b, l.a);
                let u = (d.0 / len(d), d.1 / len(d));
                let t = dot(sub(c, l.a), u);
                let h = r * r - cross(u, sub(c, l.a)).powi(2);
                for s in [-1.0, 0.0, 1.0] {
                    let k = t + s * h.max(0.0).sqrt();
                    points.push((l.a.0 + u.0 * k, l.a.1 + u.1 * k));
                }
            }
            (Some((c, r, _)), Some((o, s, _))) => {
                let d = sub(o, c);
                let l = len(d);
                if l > 1e-12 {
                    let u = (d.0 / l, d.1 / l);
                    let k = (l * l + r * r - s * s) / (2.0 * l);
                    let h = (r * r - k * k).max(0.0).sqrt();
                    for (k, h) in [(k, h), (k, -h), (r, 0.0), (-r, 0.0)] {
                        points.push((c.0 + u.0 * k - u.1 * h, c.1 + u.1 * k + u.0 * h));
                    }
                }
            }
        }
        for p in points {
            let k = self.closest(p);
            if len(sub(self.at(k), p)) < 1e-5 {
                out.push(k);
            }
        }
    }
}

/// A closed boundary with the inside on its left.
#[derive(Clone, Debug, Default)]
struct Loops(Vec<Curve>);

impl Loops {
    fn has(&self, p: P) -> bool {
        self.0.iter().map(|c| c.angle(p)).sum::<f64>() > PI
    }
    fn distance(&self, p: P) -> f64 {
        self.0.iter().map(|c| c.distance(p)).fold(f64::INFINITY, f64::min)
    }
    fn area(&self) -> f64 {
        self.0.iter().map(|c| c.swept()).sum()
    }
}

/// How a region is made. It says for every point whether it is inside.
#[derive(Debug)]
enum Made {
    Drawn(Loops),
    Both(Arc<Region>, Arc<Region>, Combine),
    Moved(Arc<Region>, f64),
}

/// A flat region: how it was made, and the curves that bound it, in no order.
#[derive(Debug)]
struct Region {
    made: Made,
    curves: Vec<Curve>,
}

impl Region {
    fn has(&self, p: P) -> bool {
        match &self.made {
            Made::Drawn(l) => l.has(p),
            Made::Both(a, b, Combine::Union) => a.has(p) || b.has(p),
            Made::Both(a, b, Combine::Subtract) => a.has(p) && !b.has(p),
            Made::Both(a, b, Combine::Intersect) => a.has(p) && b.has(p),
            Made::Moved(a, d) if *d > 0.0 => a.distance(p) < *d || a.has(p),
            Made::Moved(a, d) => a.has(p) && a.distance(p) > -d,
        }
    }
    fn distance(&self, p: P) -> f64 {
        self.curves.iter().map(|c| c.distance(p)).fold(f64::INFINITY, f64::min)
    }
    fn length(&self) -> f64 {
        self.curves.iter().map(|c| c.length()).sum()
    }
    /// Keeps the parts of some curves that have the region on one side only.
    fn new(made: Made, all: &[Curve]) -> Region {
        let mut new = Region { made, curves: Vec::new() };
        let mut out: Vec<Curve> = Vec::new();
        for (i, c) in all.iter().enumerate() {
            let mut cuts = vec![0.0, 1.0];
            for (j, o) in all.iter().enumerate() {
                if i != j {
                    c.cuts(o, &mut cuts);
                }
            }
            cuts.sort_by(f64::total_cmp);
            let long = c.length();
            // Parts that follow each other stay one.
            let mut from: Option<f64> = None;
            for w in cuts.windows(2) {
                if (w[1] - w[0]) * long < 1e-9 {
                    continue;
                }
                let k = 0.5 * (w[0] + w[1]);
                let (m, n) = (c.at(k), c.left(k));
                let side = |s: f64| new.has((m.0 + n.0 * s, m.1 + n.1 * s));
                if side(SIDE) == side(-SIDE) {
                    if let Some(f) = from.take() {
                        out.push(c.part(f, w[0]));
                    }
                } else {
                    from.get_or_insert(w[0]);
                }
            }
            if let Some(f) = from {
                out.push(c.part(f, 1.0));
            }
        }
        new.curves = out;
        new
    }
    fn with(a: Arc<Region>, b: Arc<Region>, how: Combine) -> Region {
        let all: Vec<Curve> = a.curves.iter().chain(&b.curves).copied().collect();
        Region::new(Made::Both(a, b, how), &all)
    }
    fn moved(a: Arc<Region>, d: f64) -> Region {
        let mut all: Vec<Curve> = Vec::new();
        for c in &a.curves {
            // Which side the inside is on does not matter.
            for d in [d, -d] {
                let n = [c.left(0.0), c.left(1.0)];
                let by = |p: P, n: P| (p.0 + n.0 * d, p.1 + n.1 * d);
                match c.round {
                    None => all.push(Curve::line(by(c.a, n[0]), by(c.b, n[1]))),
                    Some((o, r, turn)) => {
                        let new = r - d * turn.signum();
                        let e = sub(c.a, o);
                        all.push(Curve::arc(o, new.abs().max(1e-12), e.1.atan2(e.0), turn));
                    }
                }
            }
            all.push(Curve::arc(c.a, d.abs(), 0.0, TAU));
            all.push(Curve::arc(c.b, d.abs(), 0.0, TAU));
        }
        // Curves that are all but the same bring only work.
        let mut few: Vec<Curve> = Vec::new();
        for c in all {
            let same = |a: P, b: P| len(sub(a, b)) < 1e-12;
            let is = |o: &Curve| same(o.a, c.a) && same(o.b, c.b) && same(o.at(0.5), c.at(0.5));
            if !few.iter().any(is) {
                few.push(c);
            }
        }
        Region::new(Made::Moved(a, d), &few)
    }

    /// The area. The plane is cut at all heights at which a curve ends, turns back or
    /// meets another one. Between two of them the curves have an order from left to right,
    /// and a point between two neighbours speaks for all that is between them.
    fn area(&self) -> f64 {
        let mut heights: Vec<f64> = Vec::new();
        for (i, c) in self.curves.iter().enumerate() {
            heights.extend([c.a.1, c.b.1]);
            if let Some((o, r, _)) = c.round {
                heights.extend([o.1 - r, o.1 + r]);
            }
            let mut cuts = Vec::new();
            for o in &self.curves[i + 1..] {
                c.meets(o, &mut cuts);
            }
            heights.extend(cuts.iter().map(|&k| c.at(k).1));
        }
        heights.sort_by(f64::total_cmp);
        let mut sum = 0.0;
        for w in heights.windows(2).filter(|w| w[1] - w[0] > 1e-11) {
            let y = 0.5 * (w[0] + w[1]);
            // Where each curve is at that height, and its integral over the slab.
            let mut at: Vec<(f64, f64)> = Vec::new();
            for c in &self.curves {
                match c.round {
                    None => {
                        if (c.a.1 > y) != (c.b.1 > y) {
                            let d = sub(c.b, c.a);
                            let x = c.a.0 + d.0 * ((y - c.a.1) / d.1);
                            at.push((x, x * (w[1] - w[0])));
                        }
                    }
                    Some((o, r, _)) => {
                        let h = y - o.1;
                        if h.abs() >= r {
                            continue;
                        }
                        let half = (r * r - h * h).sqrt();
                        // The integral of the half chord.
                        let whole = |y: f64| {
                            let h = (y - o.1).clamp(-r, r);
                            0.5 * (h * (r * r - h * h).max(0.0).sqrt() + r * r * (h / r).asin())
                        };
                        let area = whole(w[1]) - whole(w[0]);
                        for s in [-1.0, 1.0] {
                            let x = (o.0 + s * half, y);
                            if c.distance(x) < 1e-9 {
                                at.push((x.0, o.0 * (w[1] - w[0]) + s * area));
                            }
                        }
                    }
                }
            }
            at.sort_by(|a, b| a.0.total_cmp(&b.0));
            for x in at.windows(2) {
                if x[1].0 - x[0].0 > SIDE && self.has((x[0].0 + 0.4837 * (x[1].0 - x[0].0), y)) {
                    sum += x[1].1 - x[0].1;
                }
            }
        }
        sum
    }

    /// Whether something in it or beside it is so thin that a tolerance decides about it. An
    /// offset can make a lot of that.
    fn thin(&self) -> bool {
        let scales = [3e-9, 3e-8, 1e-7, 3e-7, 2e-6, 2e-5, 2e-4];
        self.curves.iter().any(|c| {
            c.length() < 1e-3
                || (0..=16).any(|k| {
                    // Next to an end it tells a cusp, whose tip can be anywhere along
                    // some ten thousandths.
                    let end = (1e-3 / c.length()).min(0.5);
                    let k = (k as f64 / 16.0).clamp(end, 1.0 - end);
                    let (m, n) = (c.at(k), c.left(k));
                    let at = |s: f64| self.has((m.0 + n.0 * s, m.1 + n.1 * s));
                    let same = |s: f64| at(s) == at(SIDE) && at(-s) == at(-SIDE);
                    !scales.into_iter().all(same)
                })
        })
    }
}

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn half(&mut self, n: u64) -> f64 {
        self.below(n) as f64 * 0.5
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Nothing, or a little of any size.
    fn hair(&mut self) -> f64 {
        if self.below(2) == 0 {
            return 0.0;
        }
        let size = 10f64.powf(-9.0 + 5.0 * self.unit());
        if self.below(2) == 0 { size } else { -size }
    }
}

/// A closed way with corners. An arc from one corner to the next has its centre.
type Way = Vec<(P, Option<(P, bool)>)>;

/// The wires of a shape on the grid.
fn shape(dice: &mut Dice) -> Vec<Way> {
    let (x, y) = (dice.half(17) + dice.hair(), dice.half(17) + dice.hair());
    let (a, b) = (0.5 + dice.half(7) + dice.hair(), 0.5 + dice.half(7) + dice.hair());
    let ring = |r: f64| -> Way {
        // Two halves, which the kernel joins.
        vec![((x + r, y), Some(((x, y), true))), ((x - r, y), Some(((x, y), true)))]
    };
    let poly = |c: &[P]| -> Way { c.iter().map(|&p| (p, None)).collect() };
    match dice.below(8) {
        0 | 1 => vec![poly(&[(x - a, y - b), (x + a, y - b), (x + a, y + b), (x - a, y + b)])],
        2 => vec![ring(a)],
        3 => vec![ring(a), ring(0.5 * a)],
        4 => {
            // A slot, along one axis or the other.
            let way = [(-a, -b), (a, -b), (a, b), (-a, b)];
            let turn = dice.below(2) == 0;
            let at = |p: P| if turn { (x - p.1, y + p.0) } else { (x + p.0, y + p.1) };
            vec![vec![
                (at(way[0]), None),
                (at(way[1]), Some((at((a, 0.0)), true))),
                (at(way[2]), None),
                (at(way[3]), Some((at((-a, 0.0)), true))),
            ]]
        }
        5 => {
            // An L.
            let (c, d) = (0.5 * a, 0.5 * b);
            vec![poly(&[
                (x, y),
                (x + a, y),
                (x + a, y + d),
                (x + c, y + d),
                (x + c, y + b),
                (x, y + b),
            ])]
        }
        6 => {
            // A triangle with corners on the grid.
            let c = (x + a, y + dice.half(5));
            vec![poly(&[(x, y), c, (x + dice.half(5) - 1.0, y + b + 2.5)])]
        }
        _ => {
            // A block with a round notch or a round nose.
            let out = dice.below(2) == 0;
            vec![vec![
                ((x, y - b), None),
                ((x + a + b, y - b), None),
                ((x + a + b, y + b), None),
                ((x, y + b), Some(((x, y), out))),
            ]]
        }
    }
}

fn region(ways: &[Way]) -> Region {
    let mut all: Vec<Curve> = Vec::new();
    for (k, way) in ways.iter().enumerate() {
        for i in 0..way.len() {
            let ((a, round), b) = (way[i], way[(i + 1) % way.len()].0);
            let c = match round {
                None => Curve::line(a, b),
                Some((c, left)) => {
                    let (d, e) = (sub(a, c), sub(b, c));
                    let t = cross(d, e).atan2(dot(d, e));
                    let t = if left { t.rem_euclid(TAU) } else { t.rem_euclid(TAU) - TAU };
                    Curve::arc(c, len(d), d.1.atan2(d.0), t)
                }
            };
            all.push(c);
        }
        // Later ways are holes.
        let from = all.len() - way.len();
        if (Loops(all[from..].to_vec()).area() > 0.0) == (k > 0) {
            for c in &mut all[from..] {
                *c = Curve { a: c.b, b: c.a, round: c.round.map(|(c, r, t)| (c, r, -t)) };
            }
        }
    }
    Region { curves: all.clone(), made: Made::Drawn(Loops(all)) }
}

/// Where the kernel gets to see it.
#[derive(Clone, Copy)]
struct Place {
    x: P,
    o: P,
}

impl Place {
    fn to(&self, p: P) -> (f64, f64) {
        (self.o.0 + p.0 * self.x.0 - p.1 * self.x.1, self.o.1 + p.0 * self.x.1 + p.1 * self.x.0)
    }
    fn back(&self, p: P) -> P {
        let d = sub(p, self.o);
        (dot(d, self.x), cross(self.x, d))
    }
    fn profile(&self, ways: &[Way]) -> Option<Profile> {
        let mut d = Profile::on(Frame::WORLD);
        for way in ways {
            d.move_to(self.to(way[0].0));
            for i in 0..way.len() {
                let end = self.to(way[(i + 1) % way.len()].0);
                match way[i].1 {
                    None if i + 1 == way.len() => d.close(),
                    None => d.line_to(end),
                    Some((c, left)) => {
                        d.arc_to(self.to(c), end, if left { Turn::Left } else { Turn::Right })
                    }
                };
            }
            if way[way.len() - 1].1.is_some() {
                d.close();
            }
        }
        d.build().ok()
    }
    /// What the kernel made, as the judge sees it.
    fn loops(&self, p: &Profile) -> Loops {
        let one = |s: &Segment| match s.shape {
            Shape::Arc { c, r, sweep } => {
                let round = Some((self.back((c.x, c.y)), r, sweep));
                Curve { a: self.back((s.a.x, s.a.y)), b: self.back((s.b.x, s.b.y)), round }
            }
            _ => Curve::line(self.back((s.a.x, s.a.y)), self.back((s.b.x, s.b.y))),
        };
        Loops(p.wires().flat_map(|w| w.0).map(one).collect())
    }
}

#[derive(Default, Debug)]
struct Count {
    steps: usize,
    booleans: usize,
    offsets: usize,
    refused: Vec<(u64, String)>,
    wrong: Vec<(u64, String)>,
    tell: bool,
}

/// One chain of steps.
fn chain(seed: u64, count: &mut Count) {
    let mut dice = Dice(seed << 24);
    let place = match dice.below(5) {
        0 | 1 => Place { x: (1.0, 0.0), o: (0.0, 0.0) },
        2 => {
            let (s, c) = (TAU * dice.unit()).sin_cos();
            Place { x: (c, s), o: (0.0, 0.0) }
        }
        3 => Place { x: (1.0, 0.0), o: (1000.0, -3000.0) },
        _ => {
            let (s, c) = (TAU * dice.unit()).sin_cos();
            Place { x: (c, s), o: (4e5 * (dice.unit() - 0.5), 1e5) }
        }
    };
    let first = shape(&mut dice);
    let Some(mut p) = place.profile(&first) else { return };
    let mut want = Arc::new(region(&first));
    for step in 0..2 + dice.below(4) {
        let moves = dice.below(3) == 0;
        // An offset makes much of what is thinner than the judge can see.
        let (said, next) = if moves && !want.thin() && want.curves.len() < 40 {
            let d = [0.25, 0.5, 0.75, 1.0, 1.5][dice.below(5) as usize] + dice.hair();
            let d = if dice.below(2) == 0 { d } else { -d };
            count.offsets += 1;
            let options = OffsetOptions { corners: Corners::Round, ..OffsetOptions::default() };
            (offset_with(&p, d, &options), Region::moved(want.clone(), d))
        } else {
            let other = shape(&mut dice);
            let Some(q) = place.profile(&other) else { return };
            if count.tell {
                println!("with {:?}", region(&other).curves);
            }
            let how = [Combine::Union, Combine::Union, Combine::Subtract, Combine::Intersect]
                [dice.below(4) as usize];
            count.booleans += 1;
            (combine(&p, &q, how), {
                let other = Arc::new(region(&other));
                Region::with(want.clone(), other, how)
            })
        };
        count.steps += 1;
        if count.tell {
            println!("step {step} from {:?}", p.wires().map(|w| w.0.len()).collect::<Vec<_>>());
            want.curves.iter().for_each(|c| println!("  {c:?}"));
            println!("  to");
            next.curves.iter().for_each(|c| println!("  {c:?}"));
            if let Ok(Some(p)) = &said {
                println!("  and the kernel says");
                place.loops(p).0.iter().for_each(|c| println!("  {c:?}"));
            }
        }
        let got = match said {
            Err(e) => {
                count.refused.push((seed, format!("step {step}: {e}")));
                return;
            }
            Ok(got) => got,
        };
        let seen = got.as_ref().map(|p| place.loops(p)).unwrap_or_default();
        let (g, w) = (seen.area(), next.area());
        let slack = 2e-6 * (want.length() + next.length() + 10.0) * (step + 1) as f64;
        if (g - w).abs() > slack {
            count.wrong.push((seed, format!("step {step}: area {g} for {w}")));
            return;
        }
        if let Some(p) = &got
            && (p.area() - g).abs() > slack
        {
            count.wrong.push((seed, format!("step {step}: area says {} for {g}", p.area())));
            return;
        }
        for _ in 0..20 {
            let x = (12.0 * dice.unit() - 2.0, 12.0 * dice.unit() - 2.0);
            let near = seen.distance(x).min(next.distance(x)) < 1e-5;
            if !near && seen.has(x) != next.has(x) {
                count.wrong.push((seed, format!("step {step}: {x:?} is on the wrong side")));
                return;
            }
        }
        let Some(q) = got else { return };
        if w < 1e-4 {
            return;
        }
        (p, want) = (q, Arc::new(next));
    }
}

#[test]
fn chains_of_booleans_and_offsets_keep_to_the_judge() {
    if let Ok(s) = std::env::var("HEARTWOOD_SKETCH_SEED") {
        let mut count = Count { tell: true, ..Count::default() };
        chain(s.parse().unwrap(), &mut count);
        panic!("{count:?}");
    }
    let seconds: Option<u64> =
        std::env::var("HEARTWOOD_SKETCH_SECONDS").ok().and_then(|s| s.parse().ok());
    let from: u64 = std::env::var("HEARTWOOD_SKETCH_FROM").map_or(0, |s| s.parse().unwrap());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    let start = std::time::Instant::now();
    let counts: Vec<(u64, Count)> = std::thread::scope(|s| {
        let work = |t: u64| {
            let mut count = Count::default();
            let mut n = 0;
            let mut seed = from + t;
            loop {
                let done = match seconds {
                    Some(limit) => start.elapsed().as_secs() >= limit,
                    None => seed >= from + 3000,
                };
                if done {
                    return (n, count);
                }
                let (bad, refused) = (count.wrong.len(), count.refused.len());
                chain(seed, &mut count);
                if seconds.is_some() {
                    for (seed, x) in &count.wrong[bad..] {
                        println!("WRONG {seed} {x}");
                    }
                    for (seed, x) in &count.refused[refused..] {
                        println!("refused {seed} {x}");
                    }
                }
                n += 1;
                seed += threads;
            }
        };
        let all: Vec<_> = (0..threads).map(|t| s.spawn(move || work(t))).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let mut all = Count::default();
    let mut chains = 0;
    for (n, c) in counts {
        chains += n;
        all.steps += c.steps;
        all.booleans += c.booleans;
        all.offsets += c.offsets;
        all.refused.extend(c.refused);
        all.wrong.extend(c.wrong);
    }
    all.wrong.sort();
    println!(
        "{chains} chains, {} booleans, {} offsets, {} refused, {} wrong",
        all.booleans,
        all.offsets,
        all.refused.len(),
        all.wrong.len()
    );
    assert!(all.wrong.is_empty(), "{:?}", &all.wrong[..all.wrong.len().min(8)]);
    assert!(all.refused.len() * 500 <= all.steps, "{:?}", all.refused);
}
