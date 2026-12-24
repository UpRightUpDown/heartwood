//! Where two curves of a sketch come together.
//!
//! Two curves are together wherever they are no farther apart than
//! [`TOL`](crate::TOL). Each connected stretch where they are is **one contact**.
//! If an end of either curve lies in the stretch, that end is the contact. If none
//! does, the contact is the place where the curves cross or, when they only touch,
//! where they are closest. So a line that cuts a circle twice within a hair of
//! itself has one contact with it, and a line that ends on another one has one,
//! whether it stops short of it or runs over by less than the tolerance.
//!
//! Lines and arcs have closed forms for the stretch. All else is cut into pieces,
//! in the module `free`.

use super::SketchError;
use super::curve::{closest, one_ellipse, share};
use super::free::{self, Pool};
use crate::TOL;
use crate::math::{Vec2, sq};
use crate::sweep::profile::{Segment, Shape, dist, norm2, perp};
use smallvec::SmallVec;

/// Which end of which curve a contact is.
pub(super) const NO_END: u8 = 2;

/// A contact of the curves `i` and `j`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub i: u32,
    pub j: u32,
    /// Shares of `i` and `j` at the contact.
    pub u: f64,
    pub v: f64,
    pub at: Vec2,
    /// Half the length of the stretch in which the curves are together.
    pub wide: f64,
    /// How far `at` may be from either curve.
    pub off: f64,
    /// The end of `i` that lies on `j`: 0 for the start, 1 for the end.
    /// [`NO_END`] when the contact is between the ends of both.
    pub end: u8,
}

/// An end that lies on the other curve, or an end of the other curve.
#[derive(Clone, Copy)]
pub(super) struct Touch {
    /// Shares of the two curves, in the order of the call.
    pub u: f64,
    pub v: f64,
    pub at: Vec2,
}
pub(super) type Touches = SmallVec<[Touch; 4]>;

/// Finds the contacts of the segments `i` and `j`, and passes them on.
pub(super) fn meet(
    segs: &[Segment],
    pool: &Pool,
    i: u32,
    j: u32,
    out: &mut Vec<Hit>,
) -> Result<(), SketchError> {
    let (p, q) = (&segs[i as usize], &segs[j as usize]);
    match (&p.shape, &q.shape) {
        (Shape::Line, Shape::Line) => lines(p, q, i, j, out),
        (Shape::Line | Shape::Arc { .. }, Shape::Arc { .. }) => round(p, q, i, j, out),
        (Shape::Arc { .. }, Shape::Line) => round(q, p, j, i, out),
        _ => {
            let touches = ends(p, q, i, j, out);
            if !one_ellipse(&p.shape, &q.shape) {
                free::meet(segs, pool, i, j, &touches, out)?;
            }
        }
    }
    Ok(())
}

fn lines(p: &Segment, q: &Segment, i: u32, j: u32, out: &mut Vec<Hit>) {
    let (d, e) = (p.b - p.a, q.b - q.a);
    let (tp, tq) = (sq(TOL) * norm2(d), sq(TOL) * norm2(e));
    let w = q.a - p.a;
    // Distances of the ends from the other line, times its length.
    let (h0, h1) = (d.cross(w), d.cross(q.b - p.a));
    let (k0, k1) = (-e.cross(w), e.cross(p.b - q.a));
    let far = |x: f64, t: f64| x * x > t;
    let clear = [far(h0, tp), far(h1, tp), far(k0, tq), far(k1, tq)];
    if clear[0] && clear[1] && h0 * h1 > 0.0 || clear[2] && clear[3] && k0 * k1 > 0.0 {
        return;
    }
    if clear != [true; 4] && !ends(p, q, i, j, out).is_empty() {
        return;
    }
    if h0 * h1 < 0.0 && k0 * k1 < 0.0 {
        let (u, v) = (k0 / (k0 - k1), h0 / (h0 - h1));
        let wide = TOL * (norm2(d) * norm2(e)).sqrt() / d.cross(e).abs();
        out.push(Hit { i, j, u, v, at: p.a + d * u, wide, off: 0.0, end: NO_END });
    }
}

/// Passes on the ends that lie on the other segment, and gives them together with
/// the ends that lie on an end.
fn ends(p: &Segment, q: &Segment, i: u32, j: u32, out: &mut Vec<Hit>) -> Touches {
    let mut found = Touches::new();
    let mut look = |s: &Segment, o: &Segment, i: u32, j: u32, first: bool| {
        for (end, e) in [(0u8, s.a), (1, s.b)] {
            // A closed curve starts and ends at one place.
            if end == 1 && s.is_ring() {
                break;
            }
            let u = end as f64;
            let at_end = |x: Vec2| norm2(e - x) <= sq(TOL);
            let mut tell = |v: f64| {
                let (u, v) = if first { (u, v) } else { (v, u) };
                found.push(Touch { u, v, at: e });
            };
            if at_end(o.a) {
                tell(0.0);
                if o.is_ring() {
                    tell(1.0);
                }
                continue;
            }
            if at_end(o.b) {
                tell(1.0);
                continue;
            }
            let (v, x) = closest(o, e);
            let off = dist(x, e);
            if off <= TOL {
                tell(v);
                out.push(Hit { i, j, u, v, at: e, wide: 0.0, off, end });
            }
        }
    };
    look(p, q, i, j, true);
    look(q, p, j, i, false);
    found
}

/// A line or an arc `p` with an arc `q`.
///
/// Along `p` the distance from the centre of `q` falls to one place and rises
/// after it, the same way on both sides. With `x` measured from there, a contact
/// is the stretch where that distance is the radius of `q` up to the tolerance.
fn round(p: &Segment, q: &Segment, i: u32, j: u32, out: &mut Vec<Hit>) {
    let &Shape::Arc { c: c2, r: r2, .. } = &q.shape else { unreachable!("an arc") };
    // Up to two places, each with the side it is on and its half width.
    let mut found: SmallVec<[(Vec2, f64, f64); 2]> = SmallVec::new();
    // Whether a point of `p` lies in the stretch of one of the places.
    let zone: Zone;
    match p.shape {
        Shape::Line => {
            let l = dist(p.a, p.b);
            let u = (p.b - p.a) / l;
            let foot = p.a + u * (c2 - p.a).dot(u);
            let h = u.cross(c2 - p.a).abs();
            // Half the chord that the line has in a circle.
            let half = |r: f64| ((r - h).max(0.0) * (r + h)).sqrt();
            let (lo, hi) = (half(r2 - TOL), half(r2 + TOL));
            if h > r2 + TOL {
                return;
            }
            zone = Zone { o: foot, along: u, lo, hi, touch: lo == 0.0, far: false };
            if lo == 0.0 {
                let near = if h > 0.0 { c2 + (foot - c2) * (r2 / h) } else { foot };
                found.push((foot.lerp(near, 0.5), hi, 0.5 * (h - r2).abs()));
            } else {
                let s = half(r2);
                let wide = 0.5 * (hi - lo);
                found.push((foot - u * s, wide, 0.0));
                found.push((foot + u * s, wide, 0.0));
            }
        }
        Shape::Arc { c: c1, r: r1, .. } => {
            let d = dist(c1, c2);
            if (r1 - r2).abs() > d + TOL || r1 + r2 < d - TOL {
                return;
            }
            if d + (r1 - r2).abs() <= TOL {
                // One circle. Only ends count.
                ends(p, q, i, j, out);
                return;
            }
            let e = (c2 - c1) / d;
            // How far towards the other centre the circle about it with the
            // radius `r` crosses `p`.
            let along = |r: f64| 0.5 * d + (r1 - r) * (r1 + r) / (2.0 * d);
            let half = |k: f64| ((r1 - k).max(0.0) * (r1 + k).max(0.0)).sqrt();
            let (hi, lo) = (along(r2 - TOL), along(r2 + TOL));
            let (near, far) = (hi >= r1, lo <= -r1);
            zone = Zone { o: c1, along: e, lo, hi, touch: near || far, far: true };
            if near && far {
                ends(p, q, i, j, out);
                return;
            }
            if near || far {
                let k = if near { r1 } else { -r1 };
                let x = c1 + e * k;
                // The point of the other circle on the line of both centres.
                let y = if (x - c2).dot(e) > 0.0 { c2 + e * r2 } else { c2 - e * r2 };
                let wide = half(if near { lo } else { hi });
                found.push((x.lerp(y, 0.5), wide, 0.5 * dist(x, y)));
            } else {
                let k = along(r2);
                let (x, w) = (c1 + e * k, perp(e) * half(k));
                let wide = TOL * r1 * r2 / (d * half(k)).max(1e-300);
                found.push((x - w, wide, 0.0));
                found.push((x + w, wide, 0.0));
            }
        }
        _ => unreachable!("a line or an arc"),
    }
    let touches = ends(p, q, i, j, out);
    for &(at, wide, off) in &found {
        if touches.iter().any(|t| zone.holds(t.at, at)) {
            continue;
        }
        let on_p = match p.shape {
            Shape::Line => (at - p.a).dot(p.b - p.a) >= 0.0 && (at - p.b).dot(p.a - p.b) >= 0.0,
            Shape::Arc { c, .. } => p.spans(at - c),
            _ => false,
        };
        if on_p && q.spans(at - c2) {
            out.push(Hit { i, j, u: share(p, at), v: share(q, at), at, wide, off, end: NO_END });
        }
    }
}

/// The stretch of a contact, measured along a line through `o`. For a line `p` it
/// is that line and the two stretches are mirrored in `o`. For an arc it is the
/// line of the two centres, and the stretches are mirrored in it.
struct Zone {
    o: Vec2,
    along: Vec2,
    lo: f64,
    hi: f64,
    /// Both stretches are one.
    touch: bool,
    far: bool,
}

impl Zone {
    /// Whether an end at `e` is in the stretch around the place `x`.
    fn holds(&self, e: Vec2, x: Vec2) -> bool {
        let (d, f) = (e - self.o, x - self.o);
        let k = d.dot(self.along);
        let (k, same) = if self.far {
            (k, self.along.cross(d) * self.along.cross(f) >= 0.0)
        } else {
            (k.abs(), k * f.dot(self.along) >= 0.0)
        };
        let pad = 2.0 * TOL;
        k >= self.lo - pad && k <= self.hi + pad && (same || self.touch)
    }
}
