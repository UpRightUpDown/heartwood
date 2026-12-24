//! Improves a triangulation of a curved face: turns edges until every triangle
//! follows the curvature, then adds points where the chord is still too large.

use super::triangulate::orient2d;
use crate::math::{Vec2, vec::vec2};

const NONE: u32 = u32::MAX;

/// The surface over the plane region.
pub trait Skin {
    /// Signed distance from the surface to the middle of some corners.
    fn gap(&self, corners: &[u32]) -> f64;
    /// Whether a triangle looks in quite another direction than the surface.
    fn tilted(&self, _: [u32; 3]) -> bool {
        false
    }
    /// Takes note of a new corner.
    fn made(&mut self, q: Vec2);
    /// How lengths are measured between four corners, whose mean `y` is given:
    /// the numbers `[a, b, c]` turn `(x, y)` into `(a x + b y, c y)`, after
    /// which the surface bends evenly in all directions.
    fn measure(&self, around: [u32; 4], y: f64) -> [f64; 3];
}

/// Triangles with their neighbours. Edge `3 t + k` runs from corner `k` of
/// triangle `t` to the next corner, and `adj` holds the same edge seen from the
/// other side, or `NONE` on the boundary.
pub struct Net<'a> {
    pub q: &'a mut Vec<Vec2>,
    pub tris: &'a mut Vec<[u32; 3]>,
    adj: Vec<u32>,
    todo: Vec<u32>,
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
        let mut adj = vec![NONE; keys.len()];
        for w in keys.windows(2) {
            if (w[0].0, w[0].1) == (w[1].0, w[1].1) {
                adj[w[0].2 as usize] = w[1].2;
                adj[w[1].2 as usize] = w[0].2;
            }
        }
        Net {
            q,
            tris,
            adj,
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
    fn link(&mut self, h: u32, o: u32) {
        self.adj[h as usize] = o;
        if o != NONE {
            self.adj[o as usize] = h;
        }
    }

    /// Turns edges until no point lies inside the circle through a
    /// neighbouring triangle, with lengths as the surface measures them.
    pub fn flip_all(&mut self, skin: &impl Skin) {
        self.todo = (0..self.adj.len() as u32)
            .filter(|&h| h < self.adj[h as usize])
            .collect();
        self.flip(skin);
    }

    fn flip(&mut self, skin: &impl Skin) {
        // The measure varies, so a limit stands in for the usual proof that
        // this ends.
        let mut left = 30 * self.adj.len() + 100;
        while let Some(h) = self.todo.pop() {
            let o = self.adj[h as usize];
            if o == NONE || left == 0 {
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
            left -= 1;
            let (bc, ca, ad, db) = (
                self.adj[next(h) as usize],
                self.adj[prev(h) as usize],
                self.adj[next(o) as usize],
                self.adj[prev(o) as usize],
            );
            let (t, u) = (h / 3, o / 3);
            self.tris[t as usize] = [a, d, c];
            self.tris[u as usize] = [d, b, c];
            self.link(3 * t, ad);
            self.link(3 * t + 1, 3 * u + 2);
            self.link(3 * t + 2, ca);
            self.link(3 * u, db);
            self.link(3 * u + 1, bc);
            self.todo.extend([3 * t, 3 * t + 2, 3 * u, 3 * u + 1]);
        }
    }

    fn add_tri(&mut self, t: [u32; 3]) -> u32 {
        self.tris.push(t);
        self.adj.extend([NONE; 3]);
        3 * (self.tris.len() as u32 - 1)
    }

    /// Splits the inner edge `h` at its middle. Returns false when rounding
    /// would turn a triangle over.
    fn split_edge(&mut self, h: u32) -> bool {
        let o = self.adj[h as usize];
        let (a, b, c, d) = (
            self.at(h),
            self.at(next(h)),
            self.at(prev(h)),
            self.at(prev(o)),
        );
        let m = self.q.len() as u32;
        self.q.push((self.p(a) + self.p(b)) * 0.5);
        if !(self.left(a, m, c) && self.left(m, b, c) && self.left(b, m, d) && self.left(m, a, d)) {
            self.q.pop();
            return false;
        }
        let (bc, ca) = (self.adj[next(h) as usize], self.adj[prev(h) as usize]);
        let (ad, db) = (self.adj[next(o) as usize], self.adj[prev(o) as usize]);
        let (t, u) = (h / 3 * 3, o / 3 * 3);
        self.tris[t as usize / 3] = [a, m, c];
        self.tris[u as usize / 3] = [b, m, d];
        let v = self.add_tri([m, b, c]);
        let w = self.add_tri([m, a, d]);
        self.link(t, w);
        self.link(t + 1, v + 2);
        self.link(t + 2, ca);
        self.link(u, v);
        self.link(u + 1, w + 2);
        self.link(u + 2, db);
        self.link(v + 1, bc);
        self.link(w + 1, ad);
        self.todo.extend([t + 2, u + 2, v + 1, w + 1, t + 1, u + 1]);
        true
    }

    fn split_tri(&mut self, t: u32) -> bool {
        let [a, b, c] = self.tris[t as usize];
        let m = self.q.len() as u32;
        self.q
            .push((self.p(a) + self.p(b) + self.p(c)) * (1.0 / 3.0));
        if !(self.left(a, b, m) && self.left(b, c, m) && self.left(c, a, m)) {
            self.q.pop();
            return false;
        }
        let t = 3 * t;
        let (bc, ca) = (self.adj[t as usize + 1], self.adj[t as usize + 2]);
        self.tris[t as usize / 3] = [a, b, m];
        let u = self.add_tri([b, c, m]);
        let v = self.add_tri([c, a, m]);
        self.link(t + 1, u + 2);
        self.link(u + 1, v + 2);
        self.link(v + 1, t + 2);
        self.link(u, bc);
        self.link(v, ca);
        self.todo.extend([t, u, v]);
        true
    }

    /// Adds points until the gap is at most `limit` for every inner edge and
    /// triangle. Returns false when it had to give up.
    pub fn refine(&mut self, limit: f64, skin: &mut impl Skin) -> bool {
        let mut budget = 40 * self.tris.len() + 4000;
        // A boundary with long steps can force triangles to tilt, whatever is
        // done inside.
        let mut tilts = 2 * self.tris.len() + 100;
        for _ in 0..40 {
            let mut clean = true;
            let mut t = 0;
            while t < self.tris.len() {
                let mut worst = (limit, NONE);
                let mut g = [0.0; 3];
                for k in 0..3 {
                    let h = (3 * t + k) as u32;
                    g[k] = skin.gap(&[self.at(h), self.at(next(h))]);
                    if self.adj[h as usize] != NONE && g[k].abs() > worst.0 {
                        worst = (g[k].abs(), h);
                    }
                }
                let split = if worst.1 != NONE {
                    self.split_edge(worst.1)
                } else if peak(g) > limit || skin.gap(&self.tris[t]).abs() > limit {
                    self.split_tri(t as u32)
                } else if tilts > 0 && skin.tilted(self.tris[t]) {
                    tilts -= 1;
                    // The highest edge, however low it is.
                    let inner = (0..3).filter(|&k| self.adj[3 * t + k] != NONE);
                    match inner.max_by(|&i, &j| g[i].abs().total_cmp(&g[j].abs())) {
                        Some(k) => self.split_edge((3 * t + k) as u32),
                        None => self.split_tri(t as u32),
                    }
                } else {
                    t += 1;
                    continue;
                };
                if split {
                    if budget == 0 {
                        return false;
                    }
                    budget -= 1;
                    clean = false;
                    skin.made(self.q[self.q.len() - 1]);
                    self.flip(skin);
                }
                t += 1;
            }
            if clean {
                return true;
            }
        }
        false
    }
}

/// Largest size inside a triangle of a quadratic function that is zero at the
/// corners and has the values `g` in the middle of the edges. Zero when the
/// largest value lies on an edge.
pub fn peak(g: [f64; 3]) -> f64 {
    let [a, b, c] = g;
    let den = 2.0 * (a * b + b * c + c * a) - (a * a + b * b + c * c);
    let inside = [a * (b + c - a), b * (c + a - b), c * (a + b - c)];
    if den > 1e-6 * (a * a + b * b + c * c) && inside.iter().all(|&w| w > 0.0) {
        (4.0 * a * b * c / den).abs()
    } else {
        0.0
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
