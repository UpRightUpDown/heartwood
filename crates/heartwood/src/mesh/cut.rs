//! Lays the boundary of a face on a periodic surface out in the plane.
//!
//! The face is cut along a line of constant parameter. Wherever the line runs
//! through the face, new points on it join the two boundary pieces at its ends.
//! Both sides of the cut keep the same points, so the seam closes again by
//! itself once the plane region is triangulated.

use super::triangulate::{Tangled, orient2d};
use crate::math::vec::vec2;
use crate::math::{Vec2, angle_diff, atan2};
use std::f64::consts::TAU;

/// A corner of a boundary polygon: point, normal, and surface parameters.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub id: u32,
    pub normal: u32,
    pub q: Vec2,
}

pub type Loop = Vec<Corner>;

/// How often a loop runs around in `x` or `y`.
pub fn winding(l: &[Corner], axis: usize) -> i32 {
    let mut sum = 0.0;
    for (i, c) in l.iter().enumerate() {
        let d = l[(i + 1) % l.len()].q;
        sum += if axis == 0 {
            angle_diff(d.x, c.q.x)
        } else {
            angle_diff(d.y, c.q.y)
        };
    }
    (sum / TAU).round() as i32
}

/// `x` moved by whole turns to the copy closest to `near`. Equal angles stay
/// exactly equal on every turn.
fn closest_turn(x: f64, near: f64) -> f64 {
    x + ((near - x) / TAU).round() * TAU
}

/// Makes the parameters of a loop follow each other without jumps.
pub fn unroll(l: &mut [Corner], x: bool, y: bool) {
    for i in 1..l.len() {
        let p = l[i - 1].q;
        let q = &mut l[i].q;
        if x {
            q.x = closest_turn(q.x, p.x);
        }
        if y {
            q.y = closest_turn(q.y, p.y);
        }
    }
}

/// Twice the area to the left of a loop in the plane.
pub fn area2(l: &[Corner]) -> f64 {
    let o = l[0].q;
    (0..l.len())
        .map(|i| (l[i].q - o).cross(l[(i + 1) % l.len()].q - o))
        .sum()
}

struct Hit {
    b: f64,
    /// Loop, corner before the crossing, corner after it.
    lp: usize,
    seg: usize,
    /// The face continues towards larger `b`.
    opens: bool,
}

struct Path {
    /// Loop and corner at the end with small `b` and the one with large `b`.
    ends: [(usize, usize); 2],
    mid: Vec<Corner>,
}

/// What a cut needs to know about the surface.
pub trait Cutter {
    /// A new point.
    fn make(&mut self, q: Vec2) -> Corner;
    /// Asks for room for more points.
    fn room(&mut self, n: usize) -> Result<(), Tangled>;
    /// Whether a step between two corners is too far from the surface.
    fn long(&self, _: &Corner, _: &Corner) -> bool {
        false
    }

    /// Appends the corners between two others, for steps that are not too long.
    fn walk(&mut self, a: &Corner, b: &Corner, depth: u32, out: &mut Vec<Corner>) {
        if depth < 8 && self.long(a, b) {
            let m = self.make((a.q + b.q) * 0.5);
            self.walk(a, &m, depth + 1, out);
            out.push(m);
            self.walk(&m, b, depth + 1, out);
        }
    }
}

/// Cuts along `axis` (0 for `x`, 1 for `y`), which has period 2π. The other
/// parameter is periodic as well when `wraps`. Returns loops whose `axis`
/// parameter has no jumps. `step` is the largest distance between new points,
/// which `skin` creates, and which come closer together where it says so.
pub fn cut(
    loops: &[Loop],
    axis: usize,
    wraps: bool,
    step: f64,
    skin: &mut impl Cutter,
) -> Result<Vec<Loop>, Tangled> {
    let a = |q: Vec2| if axis == 0 { q.x } else { q.y };
    let b = |q: Vec2| if axis == 0 { q.y } else { q.x };
    let at = |a: f64, b: f64| if axis == 0 { vec2(a, b) } else { vec2(b, a) };
    let db = |to: Vec2, from: Vec2| {
        if wraps {
            angle_diff(b(to), b(from))
        } else {
            b(to) - b(from)
        }
    };
    let line = quiet_line(loops, a);
    let off = |c: &Corner| angle_diff(a(c.q), line);

    let mut hits = Vec::new();
    for (lp, l) in loops.iter().enumerate() {
        for seg in 0..l.len() {
            let (p, q) = (&l[seg], &l[(seg + 1) % l.len()]);
            let (x, y) = (off(p), off(q));
            if (x < 0.0) == (y < 0.0) || (x - y).abs() > TAU * 0.5 {
                continue;
            }
            let mut h = b(p.q) + db(q.q, p.q) * (x / (x - y));
            if wraps {
                h -= (h / TAU).floor() * TAU;
            }
            hits.push(Hit {
                b: h,
                lp,
                seg,
                opens: (y > x) == (axis == 0),
            });
        }
    }
    hits.sort_by(|x, y| x.b.total_cmp(&y.b));

    let mut out = Vec::new();
    let mut paths = Vec::new();
    if hits.is_empty() && wraps && ring_inside(loops, axis, line) {
        // The whole line lies in the face and becomes a loop on either side.
        let n = (TAU / step).ceil().max(3.0) as usize;
        skin.room(n)?;
        let even: Loop = (0..n)
            .map(|i| skin.make(at(line, TAU * i as f64 / n as f64)))
            .collect();
        let mut ring = Vec::with_capacity(n);
        for (i, c) in even.iter().enumerate() {
            let mut next = even[(i + 1) % n];
            if i + 1 == n {
                next.q = at(line, TAU);
            }
            ring.push(*c);
            skin.walk(c, &next, 0, &mut ring);
        }
        let far = ring
            .iter()
            .map(|c| Corner {
                q: at(line + TAU, b(c.q)),
                ..*c
            })
            .collect();
        // Seen along growing `b`, the face lies towards smaller `x` but
        // towards larger `y`.
        let (mut back, front): (Loop, Loop) = if axis == 0 { (ring, far) } else { (far, ring) };
        back.reverse();
        out.extend([back, front]);
    }
    for k in 0..hits.len() {
        if !hits[k].opens {
            continue;
        }
        let j = (k + 1) % hits.len();
        if hits[j].opens || (j == 0 && !wraps) {
            return Err(Tangled);
        }
        let mut gap = hits[j].b - hits[k].b;
        if gap <= 0.0 && wraps {
            gap += TAU;
        }
        let n = (gap / step).ceil().max(2.0) as usize;
        skin.room(n)?;
        let first = gap / n as f64;
        let lo = attach(loops, &hits[k], first, &off, &db)?;
        let hi = attach(loops, &hits[j], -first, &off, &db)?;
        let low = hits[k].b;
        // The corners at both ends, as seen from the line.
        let end = |h: &Hit, c: usize, from: f64| {
            let c = loops[h.lp][c];
            let q = at(line + off(&c), from + db(c.q, at(line, h.b)));
            Corner { q, ..c }
        };
        let mut even = vec![end(&hits[k], lo.0, low)];
        if lo.1 < first {
            even.push(skin.make(at(line, low + lo.1)));
        }
        even.extend((1..n).map(|i| skin.make(at(line, low + gap * i as f64 / n as f64))));
        if -hi.1 < first {
            even.push(skin.make(at(line, low + gap + hi.1)));
        }
        even.push(end(&hits[j], hi.0, low + gap));
        let mut mid = Vec::with_capacity(even.len());
        for (i, w) in even.windows(2).enumerate() {
            if i > 0 {
                mid.push(w[0]);
            }
            skin.walk(&w[0], &w[1], 0, &mut mid);
        }
        paths.push(Path {
            ends: [(hits[k].lp, lo.0), (hits[j].lp, hi.0)],
            mid,
        });
    }

    // Paths that leave from the same corner, in the order in which someone
    // walking the boundary with the face on the left comes across them.
    let mut doors: Vec<(usize, usize, f64, usize, usize)> = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        for (e, &(lp, c)) in p.ends.iter().enumerate() {
            let l = &loops[lp];
            let from = l[c].q;
            let away = |to: Vec2| at(angle_diff(a(to), a(from)), db(to, from));
            let back = away(l[(c + l.len() - 1) % l.len()].q);
            let go = away(if e == 0 {
                p.mid[0].q
            } else {
                p.mid[p.mid.len() - 1].q
            });
            let mut t = atan2(go.cross(back), go.dot(back));
            if t < 0.0 {
                t += TAU;
            }
            doors.push((lp, c, t, i, e));
        }
    }
    doors.sort_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)).then(x.2.total_cmp(&y.2)));
    let door_at = |lp: usize, c: usize| {
        let i = doors.partition_point(|d| (d.0, d.1) < (lp, c));
        (i < doors.len() && (doors[i].0, doors[i].1) == (lp, c)).then_some(i)
    };

    let mut used = vec![[false; 2]; paths.len()];
    let mut touched = vec![false; loops.len()];
    let limit = 4 * (loops.iter().map(Vec::len).sum::<usize>() + 4 * paths.len() + 4);
    for start in 0..2 * paths.len() {
        let (first, dir) = (start / 2, start % 2);
        if used[first][dir] {
            continue;
        }
        let mut l: Loop = Vec::new();
        // `dir` 0 leaves from the lower end. Walking up along `x = line` the
        // face lies towards smaller `x`, so this is the far copy of the line.
        let base = if (dir == 0) == (axis == 0) {
            line + TAU
        } else {
            line
        };
        let mut push = |c: &Corner| {
            let x = closest_turn(a(c.q), l.last().map_or(base + off(c), |p| a(p.q)));
            l.push(Corner {
                q: at(x, b(c.q)),
                ..*c
            });
        };
        let (mut i, mut e) = (first, dir);
        let mut steps = 0;
        loop {
            // Leave the boundary through a door and arrive at the other end.
            used[i][e] = true;
            let (lp, c) = paths[i].ends[e];
            touched[lp] = true;
            push(&loops[lp][c]);
            if e == 0 {
                paths[i].mid.iter().for_each(&mut push);
            } else {
                paths[i].mid.iter().rev().for_each(&mut push);
            }
            let (lp, mut c) = paths[i].ends[1 - e];
            touched[lp] = true;
            let here = doors.iter().position(|d| (d.3, d.4) == (i, 1 - e)).unwrap();
            let mut door = here + 1;
            if door >= doors.len() || (doors[door].0, doors[door].1) != (lp, c) {
                // Walk along the loop to the next door.
                loop {
                    push(&loops[lp][c]);
                    c = (c + 1) % loops[lp].len();
                    steps += 1;
                    if steps > limit {
                        return Err(Tangled);
                    }
                    if let Some(d) = door_at(lp, c) {
                        door = d;
                        break;
                    }
                }
            }
            (i, e) = (doors[door].3, doors[door].4);
            if (i, e) == (first, dir) {
                break;
            }
            steps += 1;
            if steps > limit || used[i][e] {
                return Err(Tangled);
            }
        }
        out.push(l);
    }
    for (lp, l) in loops.iter().enumerate() {
        if touched[lp] {
            continue;
        }
        let mut l = l.clone();
        let x = a(l[0].q);
        l[0].q = at(x - ((x - line) / TAU).floor() * TAU, b(l[0].q));
        unroll(&mut l, axis == 0, axis == 1);
        out.push(l);
    }
    Ok(out)
}

/// A value of the cut parameter that meets as little of the boundary as
/// possible, from the middle of the widest such stretch.
fn quiet_line(loops: &[Loop], a: impl Fn(Vec2) -> f64) -> f64 {
    const N: usize = 256;
    let mut count = [0i32; N + 1];
    let bin = |x: f64| (x - (x / TAU).floor() * TAU) / TAU * N as f64;
    for l in loops {
        for i in 0..l.len() {
            let (p, q) = (a(l[i].q), a(l[(i + 1) % l.len()].q));
            let d = angle_diff(q, p);
            let lo = bin(if d < 0.0 { p + d } else { p });
            let from = (lo as usize).min(N - 1);
            let to = (lo + d.abs() / TAU * N as f64) as usize;
            count[from] += 1;
            if to < N {
                count[to + 1] -= 1;
            } else {
                count[N] -= 1;
                count[0] += 1;
                count[(to - N + 1).min(N)] -= 1;
            }
        }
    }
    for i in 1..N {
        count[i] += count[i - 1];
    }
    let least = *count[..N].iter().min().unwrap();
    // Longest run of bins with that count, around the end if need be.
    let start = (0..N).find(|&i| count[i] != least).unwrap_or(0);
    let (mut best, mut run) = ((0, start), 0);
    for k in 0..N {
        let i = (start + k) % N;
        run = if count[i] == least { run + 1 } else { 0 };
        if run > best.0 {
            best = (run, i);
        }
    }
    // Slightly off the middle, to stay clear of points at round angles.
    (best.1 as f64 + 1.0 - best.0 as f64 * 0.5 + 0.0137) / N as f64 * TAU
}

/// Whether a line that meets no boundary runs inside the face.
fn ring_inside(loops: &[Loop], axis: usize, line: f64) -> bool {
    let ahead = |c: &Corner| {
        let d = if axis == 0 { c.q.x } else { c.q.y } - line;
        d - (d / TAU).floor() * TAU
    };
    let nearest = |l: &Loop| l.iter().map(ahead).fold(f64::INFINITY, f64::min);
    let Some(l) = loops
        .iter()
        .min_by(|x, y| nearest(x).total_cmp(&nearest(y)))
    else {
        return true;
    };
    match winding(l, 1 - axis) {
        0 => {
            let mut l = l.clone();
            unroll(&mut l, true, true);
            area2(&l) < 0.0
        }
        w => (w > 0) == (axis == 0),
    }
}

/// Finds a corner next to a crossing that can be joined to a point on the line
/// at distance `d` or less from the crossing: no other corner may lie in the
/// triangle between them.
fn attach(
    loops: &[Loop],
    h: &Hit,
    mut d: f64,
    off: &impl Fn(&Corner) -> f64,
    db: &impl Fn(Vec2, Vec2) -> f64,
) -> Result<(usize, f64), Tangled> {
    let l = &loops[h.lp];
    let i = h.seg;
    let j = (i + 1) % l.len();
    let c = if off(&l[i]).abs() <= off(&l[j]).abs() {
        i
    } else {
        j
    };
    let e = &l[c];
    // Coordinates with the corner at height zero.
    let foot = {
        let (x, y) = (off(&l[i]), off(&l[j]));
        let p = db(l[i].q, e.q);
        p + db(l[j].q, l[i].q) * (x / (x - y))
    };
    let tip = vec2(off(e), 0.0);
    let foot = vec2(0.0, foot);
    for _ in 0..40 {
        let m = vec2(0.0, foot.y + d);
        let mut t = [foot, tip, m];
        if orient2d(t[0], t[1], t[2]) < 0.0 {
            t.swap(1, 2);
        }
        let (lo, hi) = (tip.x.min(0.0), tip.x.max(0.0));
        let blocked = loops.iter().flatten().any(|p| {
            let x = off(p);
            if x < lo || x > hi || p.id == e.id {
                return false;
            }
            let q = vec2(x, db(p.q, e.q));
            (0..3).all(|k| orient2d(t[k], t[(k + 1) % 3], q) >= 0.0)
        });
        if !blocked {
            return Ok((c, d));
        }
        d *= 0.5;
    }
    Err(Tangled)
}
