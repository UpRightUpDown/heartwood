//! Improves a triangulation of a curved face: turns edges until every triangle
//! follows the curvature, then adds points where the chord is still too large.

use super::triangulate::orient2d;
use crate::math::{Vec2, vec::vec2};

const NONE: u32 = u32::MAX;

/// Distance of the unit normals at the ends of an edge along which the surface
/// turns too far for a triangle, about a right angle.
pub const TWIST: f64 = 1.4;

/// The surface over the plane region.
pub trait Skin {
    /// Bound of the distance from the surface over an edge. The sign may tell
    /// the side.
    fn gap(&self, a: u32, b: u32) -> f64;
    /// Bound of the distance from the surface inside a triangle, given the ones
    /// over its edges. May be anything smaller where an edge is the highest, and
    /// anything larger than the limit and those where it is more than that.
    fn inside(&self, t: [u32; 3], gaps: [f64; 3]) -> f64;
    /// Whether a triangle looks in quite another direction than the surface.
    fn tilted(&self, _: [u32; 3]) -> bool {
        false
    }
    /// How far the surface turns from one corner to another.
    fn turn(&self, _: u32, _: u32) -> f64 {
        0.0
    }
    /// The place for a new point in the middle of the edge between two corners
    /// with the parameters `q`. That is not in the middle of these where they
    /// run unevenly: a triangle beside the edge that is thin enough would come
    /// out turned over.
    fn between(&self, _: [u32; 2], q: [Vec2; 2]) -> Vec2 {
        (q[0] + q[1]) * 0.5
    }
    /// The same for the middle of a triangle.
    fn middle(&self, _: [u32; 3], q: [Vec2; 3]) -> Vec2 {
        (q[0] + q[1] + q[2]) * (1.0 / 3.0)
    }
    /// Whether there may be one more point.
    fn room(&mut self) -> bool;
    /// Takes note of a new corner.
    fn made(&mut self, q: Vec2);
    /// How lengths are measured between four corners, whose mean `y` is given:
    /// the numbers `[a, b, c]` turn `(x, y)` into `(a x + b y, c y)`, after
    /// which the surface bends evenly in all directions.
    fn measure(&self, around: [u32; 4], y: f64) -> [f64; 3];
}

/// Triangles with their neighbours. Edge `3 t + k` runs from corner `k` of
/// triangle `t` to the next corner.
pub struct Net<'a> {
    pub q: &'a mut Vec<Vec2>,
    pub tris: &'a mut Vec<[u32; 3]>,
    sides: Vec<Side>,
    /// Triangles that need no more points, unless something about them changes.
    fine: Vec<bool>,
    todo: Vec<u32>,
    /// How many edges may still be turned. The measure varies, so this stands in for
    /// the usual proof that turning them ends.
    turns: usize,
}

/// What is known about an edge of a triangle.
#[derive(Clone, Copy)]
struct Side {
    /// The same edge seen from the other side, or `NONE` on the boundary.
    twin: u32,
    /// Bound of the distance from the surface, or no number when that has not
    /// been worked out.
    gap: f64,
}

impl Side {
    fn new(twin: u32) -> Side {
        Side {
            twin,
            gap: f64::NAN,
        }
    }
}

fn next(h: u32) -> u32 {
    if h % 3 == 2 { h - 2 } else { h + 1 }
}
fn prev(h: u32) -> u32 {
    if h.is_multiple_of(3) { h + 2 } else { h - 1 }
}

impl<'a> Net<'a> {
    pub fn new(q: &'a mut Vec<Vec2>, tris: &'a mut Vec<[u32; 3]>) -> Net<'a> {
        let mut keys: Vec<(u32, u32, u32)> = Vec::with_capacity(tris.len() * 3);
        for (t, v) in tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                keys.push((a.min(b), a.max(b), (3 * t + k) as u32));
            }
        }
        keys.sort_unstable();
        let mut sides = vec![Side::new(NONE); keys.len()];
        for w in keys.windows(2) {
            if (w[0].0, w[0].1) == (w[1].0, w[1].1) {
                sides[w[0].2 as usize].twin = w[1].2;
                sides[w[1].2 as usize].twin = w[0].2;
            }
        }
        Net {
            q,
            fine: vec![false; tris.len()],
            tris,
            turns: 30 * sides.len() + 100,
            sides,
            todo: Vec::new(),
        }
    }

    fn at(&self, h: u32) -> u32 {
        self.tris[h as usize / 3][h as usize % 3]
    }
    fn p(&self, v: u32) -> Vec2 {
        self.q[v as usize]
    }
    fn left(&self, a: u32, b: u32, c: u32) -> bool {
        orient2d(self.p(a), self.p(b), self.p(c)) > 0.0
    }
    fn twin(&self, h: u32) -> u32 {
        self.sides[h as usize].twin
    }
    /// Notes what is on the other side of the edge `h`.
    fn link(&mut self, h: u32, side: Side) {
        self.sides[h as usize] = side;
        if side.twin != NONE {
            self.sides[side.twin as usize] = Side { twin: h, ..side };
        }
    }
    /// The gap at an edge, worked out when asked for the first time.
    fn gap(&mut self, h: u32, skin: &impl Skin) -> f64 {
        let side = self.sides[h as usize];
        if !side.gap.is_nan() {
            return side.gap;
        }
        let gap = skin.gap(self.at(h), self.at(next(h)));
        self.link(h, Side { gap, ..side });
        gap
    }

    /// Turns edges until no point lies inside the circle through a
    /// neighbouring triangle, with lengths as the surface measures them.
    pub fn flip_all(&mut self, skin: &impl Skin) {
        self.todo = (0..self.sides.len() as u32)
            .filter(|&h| h < self.twin(h) && self.twin(h) != NONE)
            .collect();
        self.flip(skin);
    }

    fn flip(&mut self, skin: &impl Skin) {
        while let Some(h) = self.todo.pop() {
            let o = self.twin(h);
            if o == NONE || self.turns == 0 {
                continue;
            }
            let (a, b, c, d) = (
                self.at(h),
                self.at(next(h)),
                self.at(prev(h)),
                self.at(prev(o)),
            );
            let y = 0.25 * (self.p(a).y + self.p(b).y + self.p(c).y + self.p(d).y);
            let m = skin.measure([a, b, c, d], y);
            let rel = |v: u32| {
                let e = self.p(v) - self.p(d);
                vec2(e.x * m[0] + e.y * m[1], e.y * m[2])
            };
            if !in_circle(rel(a), rel(b), rel(c)) || !self.left(a, d, c) || !self.left(d, b, c) {
                continue;
            }
            self.turns -= 1;
            self.turn(h);
            let (t, u) = (h / 3, o / 3);
            self.todo.extend([3 * t, 3 * t + 2, 3 * u, 3 * u + 1]);
        }
    }

    /// Turns an edge of a tilted triangle if that leaves two that are not.
    fn straighten(&mut self, t: u32, limit: f64, skin: &impl Skin) -> bool {
        let low = |v: [u32; 3]| {
            let g = [0, 1, 2].map(|k| skin.gap(v[k], v[(k + 1) % 3]));
            skin.inside(v, g) <= limit.max(largest(g))
        };
        for h in 3 * t..3 * t + 3 {
            let o = self.twin(h);
            if o == NONE {
                continue;
            }
            let (a, b) = (self.at(h), self.at(next(h)));
            let (c, d) = (self.at(prev(h)), self.at(prev(o)));
            if self.left(a, d, c)
                && self.left(d, b, c)
                && !skin.tilted([a, d, c])
                && !skin.tilted([d, b, c])
                && skin.gap(c, d).abs() <= limit
                && low([a, d, c])
                && low([d, b, c])
            {
                self.turn(h);
                return true;
            }
        }
        false
    }

    /// Whether the surface turns so far along a boundary edge of a triangle
    /// that no triangle there can follow it.
    fn twisted(&self, t: u32, skin: &impl Skin) -> bool {
        (3 * t..3 * t + 3)
            .any(|h| self.twin(h) == NONE && skin.turn(self.at(h), self.at(next(h))) > TWIST)
    }

    /// The inner edge of a triangle over which the surface turns most, if that
    /// is enough for a point on it to be of use.
    fn sharpest(&self, t: u32, skin: &impl Skin) -> Option<u32> {
        let turn = |h: u32| skin.turn(self.at(h), self.at(next(h)));
        (3 * t..3 * t + 3)
            .filter(|&h| self.twin(h) != NONE)
            .map(|h| (h, turn(h)))
            .filter(|x| x.1 > 0.15)
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|x| x.0)
    }

    /// Replaces the edge between two triangles by the one between their other
    /// corners.
    fn turn(&mut self, h: u32) {
        let o = self.twin(h);
        let (a, b, c, d) = (
            self.at(h),
            self.at(next(h)),
            self.at(prev(h)),
            self.at(prev(o)),
        );
        let (bc, ca, ad, db) = (
            self.sides[next(h) as usize],
            self.sides[prev(h) as usize],
            self.sides[next(o) as usize],
            self.sides[prev(o) as usize],
        );
        let (t, u) = (h / 3, o / 3);
        self.set_tri(t, [a, d, c]);
        self.set_tri(u, [d, b, c]);
        self.link(3 * t, ad);
        self.link(3 * t + 1, Side::new(3 * u + 2));
        self.link(3 * t + 2, ca);
        self.link(3 * u, db);
        self.link(3 * u + 1, bc);
    }

    fn set_tri(&mut self, t: u32, v: [u32; 3]) {
        self.tris[t as usize] = v;
        self.fine[t as usize] = false;
    }

    fn add_tri(&mut self, v: [u32; 3]) -> u32 {
        self.tris.push(v);
        self.fine.push(false);
        self.sides.extend([Side::new(NONE); 3]);
        3 * (self.tris.len() as u32 - 1)
    }

    /// Splits the inner edge `h` in the middle. Returns false when rounding
    /// would turn a triangle over.
    fn split_edge(&mut self, h: u32, skin: &impl Skin) -> bool {
        let (a, b) = (self.at(h), self.at(next(h)));
        let q = [self.p(a), self.p(b)];
        self.split_edge_at(h, skin.between([a, b], q)) || self.split_edge_at(h, (q[0] + q[1]) * 0.5)
    }

    fn split_edge_at(&mut self, h: u32, at: Vec2) -> bool {
        let o = self.twin(h);
        let (a, b, c, d) = (
            self.at(h),
            self.at(next(h)),
            self.at(prev(h)),
            self.at(prev(o)),
        );
        let m = self.q.len() as u32;
        self.q.push(at);
        if !(self.left(a, m, c) && self.left(m, b, c) && self.left(b, m, d) && self.left(m, a, d)) {
            self.q.pop();
            return false;
        }
        let side = |h: u32| self.sides[h as usize];
        let (bc, ca) = (side(next(h)), side(prev(h)));
        let (ad, db) = (side(next(o)), side(prev(o)));
        let (t, u) = (h / 3 * 3, o / 3 * 3);
        self.set_tri(t / 3, [a, m, c]);
        self.set_tri(u / 3, [b, m, d]);
        let v = self.add_tri([m, b, c]);
        let w = self.add_tri([m, a, d]);
        self.link(t, Side::new(w));
        self.link(t + 1, Side::new(v + 2));
        self.link(t + 2, ca);
        self.link(u, Side::new(v));
        self.link(u + 1, Side::new(w + 2));
        self.link(u + 2, db);
        self.link(v + 1, bc);
        self.link(w + 1, ad);
        self.todo.extend([t + 2, u + 2, v + 1, w + 1, t + 1, u + 1]);
        true
    }

    /// Finds a better place than the middle of the edge `h` where that is close
    /// to a boundary edge but not to the middle of it. Halving would go on
    /// between the same two places on the boundary edge there, closer to it
    /// each time.
    fn aside(&self, h: u32, skin: &impl Skin) -> Option<(u32, Vec2)> {
        for t in [h / 3, self.twin(h) / 3] {
            for f in 3 * t..3 * t + 3 {
                if self.twin(f) != NONE {
                    continue;
                }
                let v = [self.at(f), self.at(next(f)), self.at(prev(f))];
                let [a, b, c] = v.map(|v| self.p(v));
                let m = skin.measure([v[0], v[1], v[2], v[2]], (a.y + b.y + c.y) / 3.0);
                let even = |e: Vec2| vec2(e.x * m[0] + e.y * m[1], e.y * m[2]);
                let (e, w) = (even(b - a), even(c - a));
                let along = w.dot(e) / e.dot(e);
                if e.cross(w) < 0.25 * e.dot(e) && !(0.4..=0.6).contains(&along) {
                    return Some((t, (a + b) * 0.3 + c * 0.4));
                }
            }
        }
        None
    }

    /// Splits a triangle at a place inside it.
    fn split_tri(&mut self, t: u32, at: Vec2) -> bool {
        let [a, b, c] = self.tris[t as usize];
        let m = self.q.len() as u32;
        self.q.push(at);
        if !(self.left(a, b, m) && self.left(b, c, m) && self.left(c, a, m)) {
            self.q.pop();
            return false;
        }
        let t = 3 * t;
        let (bc, ca) = (self.sides[t as usize + 1], self.sides[t as usize + 2]);
        self.set_tri(t / 3, [a, b, m]);
        let u = self.add_tri([b, c, m]);
        let v = self.add_tri([c, a, m]);
        self.link(t + 1, Side::new(u + 2));
        self.link(u + 1, Side::new(v + 2));
        self.link(v + 1, Side::new(t + 2));
        self.link(u, bc);
        self.link(v, ca);
        self.todo.extend([t, u, v]);
        true
    }

    /// Adds points until the gap is at most `limit` for every inner edge and
    /// triangle. Returns the largest gap, also of the boundary edges, which stay
    /// as they are. Returns nothing when it had to give up, also where the
    /// corners of a triangle lie on one line and leave no room for a point
    /// although the surface is far from it.
    pub fn refine(&mut self, limit: f64, skin: &mut impl Skin) -> Option<f64> {
        // Faces that end well need up to a fifth of these points.
        let mut budget = 4 * self.tris.len() + 4000;
        // Never smaller than the gap of a triangle that stays. It may come from
        // one that is replaced later, and is within the limit then too.
        let mut high = 0.0f64;
        for _ in 0..40 {
            let mut clean = true;
            let mut stuck = false;
            let mut t = 0;
            while t < self.tris.len() {
                if self.fine[t] {
                    t += 1;
                    continue;
                }
                let mut worst = (limit, NONE);
                // More points do not help next to a boundary edge that is
                // further off than allowed.
                let mut most = limit;
                let mut g = [0.0; 3];
                for k in 0..3 {
                    let h = (3 * t + k) as u32;
                    g[k] = self.gap(h, skin);
                    if self.twin(h) == NONE {
                        most = most.max(g[k].abs());
                    } else if g[k].abs() > worst.0 {
                        worst = (g[k].abs(), h);
                    }
                }
                // How far the surface is away, also when a split is refused.
                let far = if worst.1 == NONE {
                    skin.inside(self.tris[t], g)
                } else {
                    worst.0
                };
                let split = if worst.1 != NONE {
                    match self.aside(worst.1, skin) {
                        Some((t, at)) => self.split_tri(t, at),
                        None => self.split_edge(worst.1, skin),
                    }
                } else if far > most {
                    let q = self.tris[t].map(|v| self.p(v));
                    let at = skin.middle(self.tris[t], q);
                    self.split_tri(t as u32, at)
                        || self.split_tri(t as u32, (q[0] + q[1] + q[2]) * (1.0 / 3.0))
                } else if !skin.tilted(self.tris[t]) {
                    high = high.max(far).max(largest(g));
                    self.fine[t] = true;
                    t += 1;
                    continue;
                } else if !self.straighten(t as u32, limit, skin)
                    && !self.twisted(t as u32, skin)
                    && let Some(h) = self.sharpest(t as u32, skin)
                {
                    self.split_edge(h, skin)
                } else {
                    high = high.max(far).max(largest(g));
                    t += 1;
                    continue;
                };
                if split {
                    if budget == 0 || !skin.room() {
                        return None;
                    }
                    budget -= 1;
                    self.turns += 100;
                    clean = false;
                    skin.made(self.q[self.q.len() - 1]);
                    self.flip(skin);
                } else {
                    high = high.max(far).max(largest(g));
                }
                stuck |= !split && far > most;
                t += 1;
            }
            if clean {
                return (!stuck).then_some(high);
            }
        }
        None
    }
}

/// The largest size among three numbers.
pub fn largest(g: [f64; 3]) -> f64 {
    g[0].abs().max(g[1].abs()).max(g[2].abs())
}

/// Largest size inside a triangle of a quadratic function that is zero at the
/// corners and has the values `g` in the middle of the edges. Zero when the
/// largest value lies on an edge.
pub fn peak(g: [f64; 3]) -> f64 {
    let [a, b, c] = g;
    let den = 2.0 * (a * b + b * c + c * a) - (a * a + b * b + c * c);
    let inside = [a * (b + c - a), b * (c + a - b), c * (a + b - c)];
    if inside.iter().any(|&w| w <= 0.0) {
        0.0
    } else if den > 1e-6 * (a * a + b * b + c * c) {
        (4.0 * a * b * c / den).abs()
    } else {
        // One of the numbers is so small that the largest value inside is next
        // to an edge, and hardly larger than there.
        largest(g) * (1.0 + 1e-6)
    }
}

/// Whether the origin lies clearly inside the circle through `a b c`, which
/// turn to the left.
fn in_circle(a: Vec2, b: Vec2, c: Vec2) -> bool {
    let (x, y, z) = (
        a.dot(a) * b.cross(c),
        b.dot(b) * c.cross(a),
        c.dot(c) * a.cross(b),
    );
    x + y + z > 1e-9 * (x.abs() + y.abs() + z.abs())
}
