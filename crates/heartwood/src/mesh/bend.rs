//! How strongly a free-form surface bends, as a table over the parameters of a
//! face. The mesher takes all its step sizes from here.
//!
//! Over a small piece of surface the height above the tangent plane is a
//! quadratic form of the way gone in the parameters. A triangle inscribed in a
//! circle of radius `r`, as measured by the size of that form, is at most
//! `r^2 / 2` away from the surface. So the form is the right measure of length
//! for meshing: it does not care how fast or how skewed the parameters run.

use crate::geom::free::{Free, Pole};
use crate::math::vec::vec2;
use crate::math::{Vec2, Vec3};
use std::f64::consts::TAU;

/// The plane in which a face is laid out. Its outside is on the left-handed
/// side whatever the sense of the face: `x` is `u`, or `-u` when the outward
/// normal is not the natural one, and `y` is `v`. When `turn` is set `x` is `v`
/// and `y` is minus that.
#[derive(Clone, Copy, Debug)]
pub struct Map {
    pub flip: f64,
    pub turn: bool,
}

impl Map {
    #[inline]
    pub fn uv(&self, q: Vec2) -> Vec2 {
        if self.turn {
            vec2(-self.flip * q.y, q.x)
        } else {
            vec2(self.flip * q.x, q.y)
        }
    }
    #[inline]
    pub fn q(&self, uv: Vec2) -> Vec2 {
        if self.turn {
            vec2(uv.y, -self.flip * uv.x)
        } else {
            vec2(self.flip * uv.x, uv.y)
        }
    }
}

/// The surface around one place.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bend {
    /// The size of the second fundamental form: the form itself where the
    /// surface bends to one side only, and with both principal curvatures made
    /// positive elsewhere.
    pub xx: f64,
    pub xy: f64,
    pub yy: f64,
    /// Squared turn of the normal per unit of `x` and of `y`.
    pub turn_x: f64,
    pub turn_y: f64,
}

impl Bend {
    fn mix(&self, o: &Bend, k: f64) -> Bend {
        let mix = |a: f64, b: f64| a + (b - a) * k;
        Bend {
            xx: mix(self.xx, o.xx),
            xy: mix(self.xy, o.xy),
            yy: mix(self.yy, o.yy),
            turn_x: mix(self.turn_x, o.turn_x),
            turn_y: mix(self.turn_y, o.turn_y),
        }
    }

    /// Squared length of a way in the parameters. Eight times the largest
    /// height of the surface over a chord along it.
    #[inline]
    pub fn length2(&self, d: Vec2) -> f64 {
        self.xx * d.x * d.x + 2.0 * self.xy * d.x * d.y + self.yy * d.y * d.y
    }

    /// The part of `yy` that is left when points in neighbouring rows are
    /// joined along the direction in which that costs least. They are joined
    /// about one step to the side at most, so not all of it can be saved.
    pub fn across(&self) -> f64 {
        if self.xx <= 0.0 {
            return self.yy;
        }
        let skew = self.xy * self.xy / self.xx;
        (self.yy - skew).max(0.36 * skew)
    }
}

/// Values at the crossings of lines of constant `x` and constant `y`, linear in
/// between.
pub struct Bends {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    at: Vec<Bend>,
    closed: [bool; 2],
}

impl Bends {
    /// Measures the surface over a range of parameters. Closed directions are
    /// covered all round. `floor` is a curvature that is added everywhere, so
    /// that lengths have a meaning where the surface is flat.
    pub fn new(s: &Free, map: Map, x: [f64; 2], y: [f64; 2], floor: f64) -> Bends {
        let srf = s.surface();
        let (bu, bv) = srf.breaks();
        let (pu, pv) = srf.degrees();
        let (cu, cv) = (srf.closed_u(), srf.closed_v());
        let more = srf.is_rational() as usize;
        let sign = if map.turn { -map.flip } else { map.flip };
        let u = |r: [f64; 2]| places(bu, pu + more, cu, sign, r);
        let v = |r: [f64; 2]| places(bv, pv + more, cv, 1.0, r);
        let (xs, ys, closed) = if map.turn {
            (v(x), u(y), [cv, cu])
        } else {
            (u(x), v(y), [cu, cv])
        };
        let mut at = Vec::with_capacity(xs.len() * ys.len());
        let ends = |v: &[f64]| (v[0], v[v.len() - 1]);
        let ((x0, x1), (y0, y1)) = (ends(&xs), ends(&ys));
        for &y in &ys {
            for &x in &xs {
                let b = measure(s, map, vec2(x, y), floor).or_else(|| {
                    // At a pole the parameters say nothing. Take a place close
                    // by, towards the middle.
                    let mid = vec2(0.5 * (x0 + x1), 0.5 * (y0 + y1));
                    let near = vec2(x, y) + (mid - vec2(x, y)) * 1e-4;
                    measure(s, map, near, floor)
                });
                at.push(b.unwrap_or_default());
            }
        }
        Bends { xs, ys, at, closed }
    }

    #[inline]
    pub fn node(&self, i: usize, j: usize) -> &Bend {
        &self.at[j * self.xs.len() + i]
    }

    /// The cell that holds a value, and the position in it from 0 to 1.
    #[inline]
    fn cell(v: &[f64], closed: bool, x: f64) -> (usize, f64) {
        let mut x = x;
        if closed && !(x >= v[0] && x <= v[v.len() - 1]) {
            x -= ((x - v[0]) / TAU).floor() * TAU;
        }
        let i = v.partition_point(|&a| a <= x).clamp(1, v.len() - 1) - 1;
        (i, ((x - v[i]) / (v[i + 1] - v[i])).clamp(0.0, 1.0))
    }

    /// The row of values at the height `y`.
    pub fn row(&self, y: f64, mut out: impl FnMut(Bend)) {
        let (j, k) = Self::cell(&self.ys, self.closed[1], y);
        for i in 0..self.xs.len() {
            out(self.node(i, j).mix(self.node(i, j + 1), k));
        }
    }

    pub fn at(&self, q: Vec2) -> Bend {
        let (i, a) = Self::cell(&self.xs, self.closed[0], q.x);
        let (j, b) = Self::cell(&self.ys, self.closed[1], q.y);
        let low = self.node(i, j).mix(self.node(i + 1, j), a);
        let high = self.node(i, j + 1).mix(self.node(i + 1, j + 1), a);
        low.mix(&high, b)
    }

    /// How many cells a way passes through, about.
    pub fn crossed(&self, a: Vec2, b: Vec2) -> usize {
        let n = |v: &[f64], closed: bool, a: f64, b: f64| {
            let (i, j) = (Self::cell(v, closed, a).0, Self::cell(v, closed, b).0);
            let d = i.abs_diff(j);
            if closed { d.min(v.len() - 1 - d) } else { d }
        };
        n(&self.xs, self.closed[0], a.x, b.x).max(n(&self.ys, self.closed[1], a.y, b.y))
    }
}

/// Places at which to measure: the joints of the patches within the range and
/// evenly spaced ones in between, in rising order after the change of sign.
fn places(breaks: &[f64], per: usize, closed: bool, sign: f64, r: [f64; 2]) -> Vec<f64> {
    let last = breaks[breaks.len() - 1];
    // The range in terms of the parameter itself.
    let (lo, hi) = if closed {
        (breaks[0], last)
    } else {
        let (a, b) = (r[0] * sign, r[1] * sign);
        (a.min(b).max(breaks[0]), a.max(b).min(last))
    };
    let mut cuts = vec![lo];
    let tiny = 1e-9 * (hi - lo);
    cuts.extend(breaks.iter().filter(|&&b| b > lo + tiny && b < hi - tiny));
    cuts.push(hi.max(lo + 1e-300));
    let spans = cuts.len() - 1;
    let per = per.clamp(2, 4).min((96 / spans).max(1));
    let mut out = Vec::with_capacity(spans * per + 1);
    for w in cuts.windows(2) {
        out.extend((0..per).map(|k| w[0] + (w[1] - w[0]) * k as f64 / per as f64));
    }
    out.push(cuts[spans]);
    if sign < 0.0 {
        out.reverse();
        out.iter_mut().for_each(|x| *x = -*x);
    }
    out
}

/// `None` where the parameters do not span the tangent plane.
fn measure(s: &Free, map: Map, q: Vec2, floor: f64) -> Option<Bend> {
    let uv = map.uv(q);
    let at_pole = |p: &Pole| {
        let x = if p.sideways { uv.x } else { uv.y };
        (x - p.at).abs() < 1e-9
    };
    if s.poles().iter().any(at_pole) {
        return None;
    }
    let d = s.d2(uv);
    let f = map.flip;
    let (dx, dy, xx, xy, yy) = if map.turn {
        (d.dv, d.du * -f, d.dvv, d.duv * -f, d.duu)
    } else {
        (d.du * f, d.dv, d.duu, d.duv * f, d.dvv)
    };
    let (e, f, g) = (dx.norm2(), dx.dot(dy), dy.norm2());
    let det = e * g - f * f;
    if !(det > 1e-16 * e * g && det > 0.0) {
        return None;
    }
    let n: Vec3 = dx.cross(dy) / det.sqrt();
    let (l, m, k) = (xx.dot(n), xy.dot(n), yy.dot(n));
    let sum = (e * k - 2.0 * f * m + g * l) / det;
    let gauss = (l * k - m * m) / det;
    let (a, b) = if gauss >= 0.0 {
        (sum.signum(), 0.0)
    } else {
        let q = (sum * sum - 4.0 * gauss).sqrt();
        (sum / q, -2.0 * gauss / q)
    };
    let b = b + floor;
    let out = Bend {
        xx: a * l + b * e,
        xy: a * m + b * f,
        yy: a * k + b * g,
        turn_x: (sum * l - gauss * e).max(0.0),
        turn_y: (sum * k - gauss * g).max(0.0),
    };
    (out.xx.is_finite() && out.xy.is_finite() && out.yy.is_finite()).then_some(out)
}

/// What a face on a free-form surface is, as far as meshing goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// All of the surface is in the plane through the middle of it.
    Flat,
    /// Straight in one direction, along which the normal stays the same. No
    /// points are needed inside such a face.
    Straight,
    Curved,
}

/// Finds out what kind of surface this is. Most curved surfaces show it at the
/// first place looked at.
pub fn shape(s: &Free) -> Shape {
    let srf = s.surface();
    let f = s.frame();
    let ((u0, u1), (v0, v1)) = srf.domain();
    let size = srf.bbox((u0, u1), (v0, v1)).diagonal();
    let flat = srf.control_points().iter().all(|h| {
        let p = Vec3::new(h[0], h[1], h[2]) / h[3];
        (p - f.o).dot(f.z).abs() <= 1e-12 * (size + p.abs().max_elem())
    });
    if flat {
        return Shape::Flat;
    }
    let (bu, bv) = srf.breaks();
    let (lu, lv) = (u1 - u0, v1 - v0);
    let mut along = [true; 2];
    let small = 1e-9 * size;
    for v in bv.windows(2) {
        for u in bu.windows(2) {
            for (a, b) in [(0.5, 0.5), (0.09, 0.17), (0.87, 0.93), (0.21, 0.71)] {
                let uv = vec2(u[0] + (u[1] - u[0]) * a, v[0] + (v[1] - v[0]) * b);
                let d = s.d2(uv);
                let n = d.du.cross(d.dv).unit();
                // How far the surface leaves its tangent plane, were it to go
                // on like this from end to end.
                let twist = d.duv.dot(n).abs() * lu * lv;
                along[0] &= twist <= small && d.duu.dot(n).abs() * lu * lu <= small;
                along[1] &= twist <= small && d.dvv.dot(n).abs() * lv * lv <= small;
            }
            if along == [false; 2] {
                return Shape::Curved;
            }
        }
    }
    Shape::Straight
}
