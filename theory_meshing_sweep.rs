//! The plane triangulator on loops that cross, with and without a test that
//! compares the chains on both sides of every gap; and its time on hard shapes.
//! Run: t_meshing_sweep cross | time
use heartwood::math::Vec2;
use heartwood::mesh::triangulate::{Sweep, orient2d};
use std::time::Instant;

fn v(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}
fn less(p: Vec2, q: Vec2) -> bool {
    p.x < q.x || (p.x == q.x && p.y < q.y)
}

/// Whether any two of the boundary edges cross, by trying all pairs.
fn crosses(loops: &[Vec<Vec2>]) -> bool {
    let e: Vec<_> = loops
        .iter()
        .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
        .collect();
    let s = |a, b, c| orient2d(a, b, c);
    e.iter().enumerate().any(|(i, &(a, b))| {
        e[i + 1..].iter().any(|&(c, d)| {
            s(a, b, c) * s(a, b, d) < 0.0 && s(c, d, a) * s(c, d, b) < 0.0
        })
    })
}

/// The proposed test. Splits the loops into chains that run from left to right,
/// sweeps their ends, and compares every two chains that become neighbours:
/// chains whose points all lie on the right side of each other do not cross.
/// Linear in the points of the compared stretches, plus the sorting of the ends.
#[derive(Default)]
struct Order {
    pts: Vec<Vec2>,
    /// First and last place of a chain, from left to right.
    chains: Vec<(usize, usize)>,
    ends: Vec<(Vec2, bool, usize)>,
    status: Vec<usize>,
    looked: usize,
}
impl Order {
    fn at(&self, c: usize, k: usize) -> Vec2 {
        let (a, b) = self.chains[c];
        self.pts[if a <= b { a + k } else { a - k }]
    }
    fn len(&self, c: usize) -> usize {
        let (a, b) = self.chains[c];
        a.abs_diff(b)
    }
    /// Whether chain `a` stays below chain `b` over the whole range they share.
    fn below(&mut self, a: usize, b: usize) -> bool {
        let (na, nb) = (self.len(a), self.len(b));
        let find = |c: usize, n: usize, p: Vec2| {
            // Last point of the chain at or before p.
            let (mut lo, mut hi) = (0, n);
            while lo < hi {
                let m = (lo + hi + 1) / 2;
                if less(p, self.at(c, m)) { hi = m - 1 } else { lo = m }
            }
            lo
        };
        let (mut i, mut j) = (find(a, na, self.at(b, 0)), find(b, nb, self.at(a, 0)));
        while i < na && j < nb {
            self.looked += 1;
            let (p, q) = (self.at(a, i + 1), self.at(b, j + 1));
            if less(p, q) {
                if orient2d(self.at(b, j), q, p) > 0.0 { return false }
                i += 1;
            } else {
                if orient2d(self.at(a, i), p, q) < 0.0 { return false }
                j += 1;
            }
        }
        true
    }
    fn holds(&mut self, loops: &[Vec<Vec2>]) -> bool {
        self.pts.clear(); self.chains.clear(); self.ends.clear(); self.status.clear();
        self.looked = 0;
        for l in loops {
            let n = l.len();
            let m = (0..n).fold(0, |m, i| if less(l[i], l[m]) { i } else { m });
            let s = self.pts.len();
            self.pts.extend((0..=n).map(|i| l[(m + i) % n]));
            let mut i = s;
            while i < s + n {
                let a = i;
                let up = less(self.pts[i], self.pts[i + 1]);
                while i < s + n && less(self.pts[i], self.pts[i + 1]) == up { i += 1 }
                self.chains.push(if up { (a, i) } else { (i, a) });
            }
        }
        for c in 0..self.chains.len() {
            self.ends.push((self.at(c, 0), true, c));
            self.ends.push((self.at(c, self.len(c)), false, c));
        }
        let mut ends = std::mem::take(&mut self.ends);
        ends.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)).then(a.1.cmp(&b.1)));
        let mut good = true;
        for &(p, start, c) in &ends {
            if start {
                // Place of the new chain among those alive.
                let (mut lo, mut hi) = (0, self.status.len());
                while lo < hi {
                    let m = (lo + hi) / 2;
                    let o = self.status[m];
                    let n = self.len(o);
                    let (mut a, mut b) = (0, n - 1);
                    while a < b {
                        let k = (a + b + 1) / 2;
                        if less(p, self.at(o, k)) { b = k - 1 } else { a = k }
                    }
                    let (x, y) = (self.at(o, a), self.at(o, a + 1));
                    let mut s = orient2d(x, y, p);
                    if s == 0.0 { s = orient2d(x, y, self.at(c, 1)) }
                    if s > 0.0 { lo = m + 1 } else { hi = m }
                }
                self.status.insert(lo, c);
                if lo > 0 { good &= self.below(self.status[lo - 1], c) }
                if lo + 1 < self.status.len() { good &= self.below(c, self.status[lo + 1]) }
            } else {
                let Some(k) = self.status.iter().position(|&x| x == c) else { good = false; break };
                self.status.remove(k);
                if k > 0 && k < self.status.len() { good &= self.below(self.status[k - 1], self.status[k]) }
            }
            if !good { break }
        }
        self.ends = ends;
        good
    }
}

fn sweep(s: &mut Sweep, loops: &[Vec<Vec2>], out: &mut Vec<[u32; 3]>) -> bool {
    s.clear();
    out.clear();
    let mut n = 0;
    for l in loops {
        s.add_loop(l.iter().map(|&p| { n += 1; (p, n - 1) }));
    }
    s.triangulate(out).is_ok()
}

fn area(loops: &[Vec<Vec2>]) -> f64 {
    loops.iter().map(|l| (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a.x * b.y - a.y * b.x }).sum::<f64>()).sum::<f64>() / 2.0
}
fn covered(loops: &[Vec<Vec2>], t: &[[u32; 3]]) -> f64 {
    let p: Vec<Vec2> = loops.iter().flatten().copied().collect();
    t.iter().map(|t| { let [a, b, c] = t.map(|i| p[i as usize]); ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() }).sum::<f64>() / 2.0
}

fn random(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*seed >> 33) as f64 / (1u64 << 31) as f64
}

fn ring(x: f64, y: f64, r: f64, n: usize, hole: bool, turn: f64) -> Vec<Vec2> {
    (0..n).map(|i| {
        let a = turn + std::f64::consts::TAU * i as f64 / n as f64 * if hole { -1.0 } else { 1.0 };
        v(x + r * a.cos(), y + r * a.sin())
    }).collect()
}

fn main() {
    let mut s = Sweep::default();
    let mut o = Order::default();
    let mut out = Vec::new();
    let what = std::env::args().nth(1).unwrap_or_default();
    if what == "cross" {
        // A block with one hole whose upper side dips under its lower side.
        let loops = vec![
            vec![v(0.0, 0.0), v(6.0, 0.0), v(6.0, 4.0), v(0.0, 4.0)],
            vec![v(1.0, 2.0), v(2.0, 2.5), v(3.0, 1.8), v(4.0, 2.5), v(5.0, 2.0), v(4.0, 1.5), v(3.0, 2.2), v(2.0, 1.5)],
        ];
        let ok = sweep(&mut s, &loops, &mut out);
        println!("hole that crosses itself: sweep says {}, {} triangles, area between the loops {:.3}, area covered {:.3}, crosses {}, new test says {}",
            if ok { "ok" } else { "tangled" }, out.len(), area(&loops), covered(&loops, &out), crosses(&loops), if o.holds(&loops) { "ok" } else { "tangled" });
        // Many random thin crescents in a square: the shape of a thin wall.
        let mut seed = 7;
        for (name, bump) in [("smooth crescents", 0.0), ("rough crescents", 1.0)] {
            let (mut all, mut cross, mut missed, mut false_alarm, mut new_missed) = (0, 0, 0, 0, 0);
            let mut noticed = 0;
            for _ in 0..200_000 {
                let (n, m) = (2 + (random(&mut seed) * 8.0) as usize, 2 + (random(&mut seed) * 8.0) as usize);
                let (h, w) = (random(&mut seed) * 1.5, 10f64.powf(-random(&mut seed) * 3.0));
                let turn = random(&mut seed) * 6.3;
                let at = |t: f64, up: f64, jitter: f64| {
                    let (x, y) = (4.0 * t - 2.0, (h + up * w) * 4.0 * t * (1.0 - t) + jitter * w * bump);
                    v(x * turn.cos() - y * turn.sin(), x * turn.sin() + y * turn.cos())
                };
                let mut l: Vec<Vec2> = (0..=n).map(|i| at(i as f64 / n as f64, 1.0, if i == 0 || i == n { 0.0 } else { random(&mut seed) - 0.5 })).collect();
                l.extend((1..m).rev().map(|i| at(i as f64 / m as f64, 0.0, random(&mut seed) - 0.5)));
                let loops = vec![vec![v(-5.0, -5.0), v(5.0, -5.0), v(5.0, 5.0), v(-5.0, 5.0)], l];
                all += 1;
                let (ok, bad) = (sweep(&mut s, &loops, &mut out), crosses(&loops));
                let new = o.holds(&loops);
                cross += bad as usize;
                noticed += (bad && !ok) as usize;
                missed += (bad && ok) as usize;
                new_missed += (bad && ok && new) as usize;
                false_alarm += (!bad && !new) as usize;
            }
            println!("{name}: {all} holes, {cross} cross themselves, sweep notices {noticed} and accepts {missed}; with the new test {new_missed} are accepted, false alarms {false_alarm}");
        }
    } else {
        let mut time = |name: &str, loops: Vec<Vec<Vec2>>| {
            let n: usize = loops.iter().map(Vec::len).sum();
            let runs = (2_000_000 / n).max(3);
            let mut best = [f64::MAX; 2];
            let (mut ok, mut good) = (false, false);
            for _ in 0..5 {
                let t = Instant::now();
                for _ in 0..runs { ok = sweep(&mut s, &loops, &mut out) }
                best[0] = best[0].min(t.elapsed().as_secs_f64() / runs as f64);
                let t = Instant::now();
                for _ in 0..runs { good = o.holds(&loops) }
                best[1] = best[1].min(t.elapsed().as_secs_f64() / runs as f64);
            }
            println!("{name:<34} {n:>8} points {:>8} triangles, ok {ok}: {:>9.1} us, {:>6.1} ns per triangle; test alone {:>9.1} us, ok {good}, {} steps",
                out.len(), best[0] * 1e6, best[0] * 1e9 / out.len() as f64, best[1] * 1e6, o.looked);
        };
        let square = |s: f64| vec![v(0.0, 0.0), v(s, 0.0), v(s, s), v(0.0, s)];
        for (k, n) in [(3, 32), (32, 32), (32, 12), (100, 12), (100, 32)] {
            let mut l = vec![square(k as f64)];
            for i in 0..k { for j in 0..k { l.push(ring(i as f64 + 0.5, j as f64 + 0.5, 0.3, n, true, 0.1)) } }
            time(&format!("plate, {} holes of {n}", k * k), l);
        }
        for n in [1000, 10_000, 100_000] {
            time(&format!("disc of {n}"), vec![ring(0.0, 0.0, 1.0, n, false, 0.0)]);
        }
        // Teeth along x: all of them are open at the same time.
        for n in [100, 1000, 10_000, 30_000] {
            let mut l = vec![v(-1.0, -1.0), v(10.0, -1.0)];
            for i in 0..n { let y = i as f64; l.push(v(10.0 + 1e-5 * ((i * 7919) % n) as f64, y + 0.25)); l.push(v(1e-5 * ((i * 104729) % n) as f64, y + 0.6)); }
            l.push(v(10.0, n as f64)); l.push(v(-1.0, n as f64));
            time(&format!("comb with {n} teeth"), vec![l]);
        }
    }
}
