//! How far a free-form surface is from the edges and triangles of its mesh.

use super::bend::{Bends, Map};
use crate::geom::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3};

/// A place on the surface with its outward normal.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: Point,
    pub n: Vec3,
}

/// Heights of the surface over the chord between two places.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arch {
    /// In the middle. Positive when the surface bends away from its outside.
    pub mid: f64,
    /// The largest size anywhere, which is not in the middle when the surface
    /// passes from one side of the chord to the other.
    pub most: f64,
}

/// Heights over a chord, seen from the normals at its ends. Exact for circles,
/// and right to fourth order in the length of the chord for all other shapes.
#[inline]
pub fn arch(a: &Spot, b: &Spot) -> Arch {
    let e = b.p - a.p;
    let (s, t) = (e.dot(a.n), e.dot(b.n));
    let k = 0.25 * (t - s);
    // Squared sine of the angle between the chord and the surface.
    let s2 = 4.0 * k * k / e.norm2().max(1e-300);
    let mid = if s2 < 1e-6 {
        0.5 * k
    } else {
        k / (1.0 + (1.0 - s2).max(0.0).sqrt())
    };
    // The cubic with these slopes, at one and at three quarters.
    let side = (3.0 * t - 9.0 * s).abs().max((9.0 * t - 3.0 * s).abs()) / 64.0;
    Arch {
        mid,
        most: mid.abs().max(side),
    }
}

/// Whether a triangle looks in quite another direction than the surface at one
/// of its corners.
pub fn tilted(c: [&Spot; 3]) -> bool {
    let n = (c[1].p - c[0].p).cross(c[2].p - c[0].p);
    let least = 0.25 * n.norm2();
    c.iter().any(|c| {
        let up = n.dot(c.n);
        up <= 0.0 || up * up < least
    })
}

/// The outward normal at a place with the given derivatives.
#[inline]
pub fn outward(srf: &NurbsSurface, map: Map, q: Vec2, du: Vec3, dv: Vec3) -> Vec3 {
    let n = du.cross(dv);
    let l2 = n.norm2();
    if l2 > 1e-14 * du.norm2() * dv.norm2() && l2 > 0.0 {
        n * (map.flip / l2.sqrt())
    } else {
        let uv = map.uv(q);
        srf.normal(uv.x, uv.y) * map.flip
    }
}

/// A surface and the table of how it bends.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub srf: &'a NurbsSurface,
    pub map: Map,
    pub bends: &'a Bends,
}

impl Look<'_> {
    /// Distance from the surface of a point that is about at the parameters
    /// `q`, positive on the inside.
    pub fn gap(&self, p: Point, q: Vec2) -> f64 {
        let mut uv = self.map.uv(q);
        for _ in 0..4 {
            let (s, du, dv) = self.srf.d1(uv.x, uv.y);
            let w = p - s;
            let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
            let det = e * g - f * f;
            if !(det > 1e-12 * e * g) {
                return w.norm();
            }
            let n = du.cross(dv) / det.sqrt();
            let up = w.dot(n);
            // The foot is right below. A small way to the side matters little:
            // the surface bends by the square of it.
            if w.norm2() - up * up <= 0.04 * up * up {
                return -up * self.map.flip;
            }
            let (a, b) = (w.dot(du), w.dot(dv));
            uv = self
                .srf
                .confine(uv + vec2((a * g - b * f) / det, (b * e - a * f) / det));
        }
        let (s, du, dv) = self.srf.d1(uv.x, uv.y);
        (s - p).dot(du.cross(dv).unit()) * self.map.flip
    }

    /// Number of places at which the height over an edge between two cells of
    /// the table has to be looked up, because the normals at its ends do not
    /// tell all about it. They do where the surface bends the same way
    /// everywhere.
    #[inline]
    pub fn unsure(&self, a: [u16; 2], b: [u16; 2]) -> usize {
        if self.bends.even {
            return 0;
        }
        match self.bends.apart(a, b) {
            0 | 1 => 0,
            n => (2 * n + 1).min(15),
        }
    }

    /// How much more than the normals tell there may be over an edge between
    /// two cells that goes `d` in the parameters, and inside a triangle at it.
    #[inline]
    pub fn doubt(&self, a: [u16; 2], b: [u16; 2], d: Vec2) -> (f64, f64) {
        if self.bends.even {
            return (0.0, 0.0);
        }
        let x = self.bends.doubt(a, d);
        if a == b {
            return x;
        }
        let y = self.bends.doubt(b, d);
        (x.0.max(y.0), x.1.max(y.1))
    }

    /// Heights over the edge between two places with the parameters `q` and
    /// `r`, looked up at `n` places. Even with none the edge is looked up where
    /// the height may be off by `doubt` and that decides whether it is within
    /// `limit`.
    pub fn over(
        &self,
        (a, q): (&Spot, Vec2),
        (b, r): (&Spot, Vec2),
        mut n: usize,
        doubt: f64,
        limit: f64,
    ) -> Arch {
        let mut out = arch(a, b);
        let at = |t: f64| self.gap(a.p.lerp(b.p, t), q.lerp(r, t));
        if n == 0 {
            if out.most > limit || out.most + doubt <= limit {
                return out;
            }
            // The middle shows how far off the normals are.
            let mid = at(0.5);
            out.most = out.most.max(mid.abs()) + (mid - out.mid).abs();
            out.mid = mid;
            if out.most <= limit {
                return out;
            }
            n = 3;
        }
        out.most = 0.0;
        for k in 1..=n {
            let g = at(k as f64 / (n + 1) as f64);
            // The highest place may lie between two of these.
            out.most = out.most.max(1.05 * g.abs());
            if 2 * k == n + 1 {
                out.mid = g;
            }
        }
        out
    }

    /// Largest height found inside the triangle between three points. `at`
    /// tells the parameters of a mix of the corners. The middle is enough when
    /// the height there is at least half of `doubt` below `limit`.
    pub fn inside(
        &self,
        p: [Point; 3],
        at: impl Fn([f64; 3]) -> Vec2,
        doubt: f64,
        limit: f64,
    ) -> f64 {
        const S: f64 = 1.0 / 6.0;
        const L: f64 = 2.0 / 3.0;
        const M: f64 = 1.0 / 3.0;
        let height = |w: [f64; 3]| {
            let p = p[0] * w[0] + p[1] * w[1] + p[2] * w[2];
            self.gap(p, at(w)).abs()
        };
        let mid = height([M, M, M]);
        if mid + 0.5 * doubt <= limit {
            return mid;
        }
        let corners = [[L, S, S], [S, L, S], [S, S, L]];
        corners.into_iter().map(height).fold(mid, f64::max)
    }
}
