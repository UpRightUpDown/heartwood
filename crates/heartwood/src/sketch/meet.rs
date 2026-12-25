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

/// The contact is an end of both. It cuts nothing, and says only how far the curves
/// stay together. It is left out when that is not farther than [`FAR`].
pub(super) const BOTH: u8 = 3;

/// Stretches up to this length end next to their contact.
pub(super) const FAR: f64 = 100.0 * TOL;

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
    /// [`NO_END`] when the contact is between the ends of both, and [`BOTH`] when it is
    /// an end of both.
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
            let from = out.len();
            let touches = ends(p, q, i, j, out);
            if one_ellipse(&p.shape, &q.shape) {
                reach(out, from, &touches, (i, j), p.length().min(q.length()));
            } else {
                free::meet(segs, pool, i, j, &touches, out)?;
            }
        }
    }
    Ok(())
}

/// Tells the contacts at ends from the place `from` on how far their stretch goes.
///
/// The end of one curve lies on the other one, and both go on together from there. A
/// third curve may cut one of them before they part. What lies beyond the cut can still
/// come together with the first curve anew, and so it is looked at again.
fn reach(out: &mut Vec<Hit>, from: usize, touches: &Touches, (i, j): (u32, u32), wide: f64) {
    for h in &mut out[from..] {
        h.wide = wide;
    }
    if wide > FAR {
        let whole = |k: f64| k == 0.0 || k == 1.0;
        for t in touches.iter().filter(|t| whole(t.u) && whole(t.v)) {
            out.push(Hit { i, j, u: t.u, v: t.v, at: t.at, wide, off: 0.0, end: BOTH });
        }
    }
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
    let wide = TOL * (norm2(d) * norm2(e)).sqrt() / d.cross(e).abs().max(1e-300);
    if clear != [true; 4] {
        // Neighbours in a chain have one end in common, and mostly nothing else.
        let common = [p.a == q.a, p.a == q.b, p.b == q.a, p.b == q.b];
        let others = [(1, 3), (0, 3), (1, 2), (0, 2)];
        let apart = |k: usize| clear[others[k].0] && clear[others[k].1];
        if wide <= FAR && common.iter().position(|&c| c).is_some_and(apart) {
            return;
        }
        let from = out.len();
        let touches = ends(p, q, i, j, out);
        if !touches.is_empty() {
            reach(out, from, &touches, (i, j), wide.min(d.norm()).min(e.norm()));
            return;
        }
    }
    if h0 * h1 < 0.0 && k0 * k1 < 0.0 {
        let (u, v) = (k0 / (k0 - k1), h0 / (h0 - h1));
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
    // For one stretch around two crossings, those. The middle between them may lie
    // before the start of a segment, and one of the crossings after it.
    let mut apart: SmallVec<[(Vec2, f64, f64); 2]> = SmallVec::new();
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
                if h < r2 {
                    let s = half(r2);
                    apart.extend([(foot - u * s, hi, 0.0), (foot + u * s, hi, 0.0)]);
                }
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
                let from = out.len();
                let touches = ends(p, q, i, j, out);
                reach(out, from, &touches, (i, j), p.length().min(q.length()));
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
                let from = out.len();
                let touches = ends(p, q, i, j, out);
                reach(out, from, &touches, (i, j), p.length().min(q.length()));
                return;
            }
            if near || far {
                let k = if near { r1 } else { -r1 };
                let x = c1 + e * k;
                // The point of the other circle on the line of both centres.
                let y = if (x - c2).dot(e) > 0.0 { c2 + e * r2 } else { c2 - e * r2 };
                let wide = half(if near { lo } else { hi });
                found.push((x.lerp(y, 0.5), wide, 0.5 * dist(x, y)));
                let k = along(r2);
                if k.abs() < r1 {
                    let (x, w) = (c1 + e * k, perp(e) * half(k));
                    apart.extend([(x - w, wide, 0.0), (x + w, wide, 0.0)]);
                }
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
    let from = out.len();
    let touches = ends(p, q, i, j, out);
    if !touches.is_empty() {
        let wide = found.iter().map(|f| f.1).fold(0.0, f64::max);
        reach(out, from, &touches, (i, j), wide.min(p.length()).min(q.length()));
    }
    let on_both = |at: Vec2| {
        let on_p = match p.shape {
            Shape::Line => (at - p.a).dot(p.b - p.a) >= 0.0 && (at - p.b).dot(p.a - p.b) >= 0.0,
            Shape::Arc { c, .. } => p.spans(at - c),
            _ => false,
        };
        on_p && q.spans(at - c2)
    };
    // Where the middle of one stretch is not on both segments, the parts on its two
    // sides are not connected, and each has a crossing or none.
    let halved = zone.touch && !on_both(found[0].0);
    for &(at, wide, off) in if halved { &apart } else { &found } {
        if on_both(at) && !touches.iter().any(|t| zone.holds(t.at, at, zone.touch && !halved)) {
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
    /// Whether an end at `e` is in the stretch around the place `x`. With `one` the
    /// stretches on both sides are the same.
    fn holds(&self, e: Vec2, x: Vec2, one: bool) -> bool {
        let (d, f) = (e - self.o, x - self.o);
        let pad = 2.0 * TOL;
        let k = d.dot(self.along);
        // How far the end is on the side of `x`. Next to the middle it is on both.
        let (k, side) = if self.far {
            (k, self.along.cross(d) * self.along.cross(f).signum())
        } else {
            (k.abs(), k * f.dot(self.along).signum())
        };
        let same = side >= if self.touch { -pad } else { 0.0 };
        k >= self.lo - pad && k <= self.hi + pad && (same || one)
    }
}
