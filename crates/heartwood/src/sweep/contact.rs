//! Whether segments run into each other, and which wire lies within which.
//!
//! The kernel takes points closer than [`TOL`] for one point, so two segments
//! may not come closer than that, except at a corner that they share.

use super::clash::{Clash, Joint, Pieces, room};
use super::profile::{EXACT, ProfileError, Segment, Shape, Wire, dist, norm2, perp};
use super::section::Cut;
use super::spline;
use crate::TOL;
use crate::bvh::Bvh;
use crate::math::poly::{Zeros, zeros};
use crate::math::vec::{vec2, vec3};
use crate::math::{Aabb, Frame, Vec2, atan2, sq};
use smallvec::SmallVec;
use std::cell::Cell;

/// Up to this many segments, trying all pairs beats building a tree.
const FEW: usize = 24;

/// Checks counter-clockwise wires against themselves and each other. Gives the
/// outer boundary around each hole, and `None` for an outer boundary.
pub(super) fn check(segs: &[Segment], wires: &[Wire]) -> Result<Vec<Option<u32>>, ProfileError> {
    let mut free = Free::new(segs);
    for i in 0..segs.len() {
        free.alone(i)?;
    }
    let boxes: Vec<Aabb> = segs.iter().map(|s| s.bounds().grow(0.5 * TOL)).collect();
    let tree = (segs.len() > FEW)
        .then(|| Bvh::new(boxes.iter().enumerate().map(|(i, b)| (*b, i as u32)).collect()));
    // The first pair that is not clear, and whether that is sure.
    let mut bad: Option<(usize, usize, bool)> = None;
    for w in wires {
        for i in w.range() {
            let mut meet = |j: usize| {
                if j <= i || bad.is_some_and(|b| (b.0, b.1) <= (i, j)) {
                    return;
                }
                let mut joints = [Vec2::default(); 2];
                let mut n = 0;
                if w.range().contains(&j) {
                    if w.next(i) == j {
                        joints[n] = segs[i].b;
                        n += 1;
                    }
                    if w.next(j) == i {
                        joints[n] = segs[i].a;
                        n += 1;
                    }
                }
                let joints = &joints[..n];
                let free_form = segs[i].is_spline() || segs[j].is_spline();
                let hit = ends_touch(&segs[i], &segs[j], joints)
                    || !free_form && touch(&segs[i], &segs[j], joints);
                let clash = if !hit && free_form { free.touch(i, j) } else { None };
                if hit || clash.is_some() {
                    bad = Some((i, j, clash != Some(Clash::GaveUp)));
                }
            };
            match &tree {
                Some(t) => t.visit(|b| b.overlaps(&boxes[i]), |j| meet(j as usize)),
                None => {
                    for j in i + 1..segs.len() {
                        if boxes[i].overlaps(&boxes[j]) {
                            meet(j);
                        }
                    }
                }
            }
        }
    }
    match bad {
        Some((i, j, sure)) => {
            let kind = if sure { ProfileError::Contact } else { ProfileError::NotProved };
            let (a, b) = (segs[i].id, segs[j].id);
            let in_order = (a.wire, a.segment) <= (b.wire, b.segment);
            Err(if in_order { kind(a, b) } else { kind(b, a) })
        }
        None => Ok(nest(segs, wires, &boxes, tree.as_ref())),
    }
}

/// Segments cut into pieces, for all that has to do with free-form ones.
struct Free<'a> {
    segs: &'a [Segment],
    pieces: Pieces,
    /// The pieces of each segment, once something asked for them.
    whole: Vec<Option<u32>>,
}

impl Free<'_> {
    fn new(segs: &[Segment]) -> Free<'_> {
        let whole =
            if segs.iter().any(|s| s.is_spline()) { vec![None; segs.len()] } else { Vec::new() };
        Free { segs, pieces: Pieces::default(), whole }
    }

    fn pieces(&mut self, i: usize) -> u32 {
        *self.whole[i].get_or_insert_with(|| self.pieces.add(&spline::nets_of(&self.segs[i])))
    }

    /// Looks for places where a free-form segment runs into itself.
    fn alone(&mut self, i: usize) -> Result<(), ProfileError> {
        let s = &self.segs[i];
        if !s.is_spline() {
            return Ok(());
        }
        let (whole, id) = (self.pieces(i), s.id);
        match self.pieces.folds(whole, s.is_ring().then_some(s.a)) {
            None => Ok(()),
            Some(Clash::Cusp) => Err(ProfileError::Cusp(id)),
            Some(Clash::Contact) => Err(ProfileError::Contact(id, id)),
            Some(Clash::GaveUp) => Err(ProfileError::NotProved(id, id)),
        }
    }

    fn touch(&mut self, i: usize, j: usize) -> Option<Clash> {
        let (p, q) = (self.pieces(i), self.pieces(j));
        let (s, o) = (&self.segs[i], &self.segs[j]);
        let mut joints: SmallVec<[Joint; 2]> = SmallVec::new();
        for (a, b) in [(1, 0), (0, 1), (0, 0), (1, 1)] {
            let end = |s: &Segment, e: usize| if e == 0 { s.a } else { s.b };
            let at = end(s, a);
            if at != end(o, b) || joints.iter().any(|j| j.at == at) || s.is_ring() || o.is_ring() {
                continue;
            }
            let ((d, k), (e, l)) = (s.leaving(a), o.leaving(b));
            let turn = crate::math::atan2(d.cross(e), d.dot(e)).abs();
            joints.push(Joint { at, ends: [a, b], room: room(turn, k + l) });
        }
        self.pieces.meet(p, q, &joints)
    }
}

/// Largest curvature of a segment.
fn curvature(s: &Segment) -> f64 {
    match s.shape {
        Shape::Line | Shape::Spline(_) => 0.0,
        Shape::Arc { r, .. } => 1.0 / r,
        Shape::Ellipse { a, b, .. } => a.max(b) / sq(a.min(b)),
    }
}

/// Whether an end of one segment, other than a corner that both share, comes
/// within `TOL` of the other.
fn ends_touch(p: &Segment, q: &Segment, joints: &[Vec2]) -> bool {
    let near = |s: &Segment, o: &Segment| {
        [s.a, s.b].iter().any(|&e| !joints.contains(&e) && dist(closest(o, e), e) <= TOL)
    };
    near(p, q) || near(q, p)
}

/// Whether two segments come within `TOL` of each other between their ends.
fn touch(p: &Segment, q: &Segment, joints: &[Vec2]) -> bool {
    // Curves that leave a corner in one direction seem to cross again nearby
    // when rounding turns them a little. The gap between them is not real then.
    let bend = curvature(p) + curvature(q);
    let at_joint = |x: Vec2| {
        joints.iter().any(|&v| {
            let d2 = norm2(x - v);
            d2 <= sq(2.0 * TOL) || d2 * bend <= 8.0 * EXACT
        })
    };
    let mut hit = false;
    approaches(p, q, &mut |x, y| hit |= dist(x, y) <= TOL && !at_joint(x));
    hit
}

/// The point of a segment closest to `p`.
fn closest(s: &Segment, p: Vec2) -> Vec2 {
    let end = || if norm2(p - s.a) <= norm2(p - s.b) { s.a } else { s.b };
    match s.shape {
        Shape::Spline(ref c) => {
            spline::flat(c.eval(c.project(vec3(p.x, p.y, 0.0), None, c.domain())))
        }
        Shape::Line => {
            let d = s.b - s.a;
            s.a.lerp(s.b, ((p - s.a).dot(d) / norm2(d)).clamp(0.0, 1.0))
        }
        Shape::Arc { c, r, .. } => {
            let d = p - c;
            let n = d.norm();
            if n > 1e-300 && s.spans(d) { c + d * (r / n) } else { end() }
        }
        Shape::Ellipse { c: middle, a, b, .. } => {
            let size = sq(dist(p, middle) + a.max(b));
            let (c, t0, t1) = Cut::square(Frame::WORLD).curve(s);
            let from = vec3(p.x, p.y, 0.0);
            let t = c.project(from, t0);
            if t <= t1 {
                return spline::flat(c.eval(t));
            }
            // The closest point of the whole ellipse is not on the arc. Inside of an
            // ellipse there may be a second place where the distance is smallest
            // nearby, and that one can be closer than both ends.
            let turning = c.turning_params(|x| x.dist2(from) / size, 2, t0, t1, 1e-15);
            let inner = turning.iter().map(|&t| spline::flat(c.eval(t)));
            inner.fold(end(), |x, y| if norm2(p - y) < norm2(p - x) { y } else { x })
        }
    }
}

/// Calls `emit` with every pair of points, one on each segment and away from
/// their ends, where the distance between the segments is smallest or zero.
fn approaches(p: &Segment, q: &Segment, emit: &mut dyn FnMut(Vec2, Vec2)) {
    match (&p.shape, &q.shape) {
        (Shape::Spline(_), _) | (_, Shape::Spline(_)) => unreachable!("cut into pieces"),
        (Shape::Line, Shape::Line) => {
            let (d, e) = (p.b - p.a, q.b - q.a);
            let (h0, h1) = (e.cross(p.a - q.a), e.cross(p.b - q.a));
            let (k0, k1) = (d.cross(q.a - p.a), d.cross(q.b - p.a));
            if h0 * h1 < 0.0 && k0 * k1 < 0.0 {
                let x = p.a + d * (h0 / (h0 - h1));
                emit(x, x);
            }
        }
        (Shape::Ellipse { .. }, _) => on_ellipse(q, p, emit),
        (_, Shape::Ellipse { .. }) => on_ellipse(p, q, emit),
        (Shape::Line, &Shape::Arc { c, r, .. }) => {
            let l = dist(p.a, p.b);
            let u = (p.b - p.a) / l;
            let foot = (c - p.a).dot(u);
            let h = u.cross(c - p.a);
            let mut at = |t: f64, off: f64| {
                let x = p.a + u * t;
                if t > 0.0 && t < l && q.spans(x - c) {
                    emit(x, x + (x - c) * off);
                }
            };
            if h.abs() <= r {
                let w = (r * r - h * h).sqrt();
                at(foot - w, 0.0);
                at(foot + w, 0.0);
            } else {
                at(foot, r / h.abs() - 1.0);
            }
        }
        (Shape::Arc { .. }, Shape::Line) => approaches(q, p, &mut |x, y| emit(y, x)),
        (&Shape::Arc { c, r, .. }, &Shape::Arc { c: c2, r: r2, .. }) => {
            let d = dist(c, c2);
            if d <= 1e-300 {
                return;
            }
            let e = (c2 - c) / d;
            let mut at = |x: Vec2, y: Vec2| {
                if p.spans(x - c) && q.spans(y - c2) {
                    emit(x, y);
                }
            };
            if d <= r + r2 && d >= (r - r2).abs() {
                let k = (d * d + r * r - r2 * r2) / (2.0 * d);
                let w = perp(e) * (r * r - k * k).max(0.0).sqrt();
                for x in [c + e * k + w, c + e * k - w] {
                    at(x, x);
                }
            }
            // Along the line through both centres.
            for (s, s2) in [(r, r2), (r, -r2), (-r, r2), (-r, -r2)] {
                at(c + e * s, c2 + e * s2);
            }
        }
    }
}

/// As `approaches`, for a segment `p` and an ellipse arc `q`.
fn on_ellipse(p: &Segment, q: &Segment, emit: &mut dyn FnMut(Vec2, Vec2)) {
    let Shape::Ellipse { c, u, a, b, .. } = q.shape else { unreachable!() };
    let (curve, t0, t1) = Cut::square(Frame::WORLD).curve(p);
    let form = |x: crate::math::Point| {
        let d = vec2(x.x, x.y) - c;
        sq(d.dot(u) / a) + sq(d.cross(u) / b) - 1.0
    };
    let turning = curve.turning_params(form, 2, t0, t1, 1e-15);
    // About the distance, near the curve.
    let g = |t: f64| ((form(curve.eval(t)) + 1.0).max(0.0).sqrt() - 1.0) * a.min(b);
    let mut at = |t: f64| {
        let x = curve.eval(t);
        let x = vec2(x.x, x.y);
        emit(x, closest(q, x));
    };
    match zeros(g, t0, t1, &turning, TOL) {
        Zeros::Everywhere => at(0.5 * (t0 + t1)),
        z => z.points().iter().for_each(|z| at(z.t)),
    }
}

/// Distance of a point from a profile, negative inside.
pub(super) fn distance(segs: &[Segment], wires: &[Wire], p: Vec2) -> f64 {
    let mut d = f64::INFINITY;
    let mut inside = false;
    for s in wires.iter().flat_map(|w| &segs[w.range()]) {
        d = d.min(dist(closest(s, p), p));
        cross(s, p, false, |_, _| inside = !inside);
    }
    if inside { -d } else { d }
}

/// Where a horizontal line meets a segment.
#[derive(Clone, Copy)]
struct Hit {
    /// Distance to the left of the point asked about.
    d: f64,
    wire: u32,
    /// The segment runs upwards here.
    up: bool,
}

/// For each counter-clockwise wire the outer boundary around it, if the wire is
/// a hole. The wires must be clear of each other.
fn nest(segs: &[Segment], wires: &[Wire], boxes: &[Aabb], tree: Option<&Bvh>) -> Vec<Option<u32>> {
    let mut hole_in = vec![None; wires.len()];
    if wires.len() == 1 {
        return hole_in;
    }
    let mut wire_of = vec![0u32; segs.len()];
    let left = vec2(-1.0, 0.0);
    let mut starts: Vec<(Vec2, u32)> = Vec::with_capacity(wires.len());
    for (w, wire) in wires.iter().enumerate() {
        wire_of[wire.range()].fill(w as u32);
        let k = wire.range().min_by(|&i, &j| boxes[i].min.x.total_cmp(&boxes[j].min.x)).unwrap();
        starts.push((segs[k].farthest(left), w as u32));
    }
    // From the leftmost point of a wire, the closest boundary further to the
    // left belongs to the wire around it or to a neighbour in the same wire.
    // Either way it has been dealt with before.
    starts.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.1.cmp(&b.1)));
    // The wire directly around each wire, and how many there are around it.
    let mut inside: Vec<(Option<u32>, u32)> = vec![(None, 0); wires.len()];
    let mut hits: Vec<Hit> = Vec::new();
    for &(p, w) in &starts {
        let limit = Cell::new(f64::INFINITY);
        let near = |b: &Aabb| {
            if b.min.y <= p.y && b.max.y >= p.y && b.min.x <= p.x {
                (p.x - b.max.x).max(0.0)
            } else {
                f64::INFINITY
            }
        };
        let gather = |hits: &mut Vec<Hit>| {
            let mut look = |i: usize| {
                if wire_of[i] == w {
                    return;
                }
                let old = hits.len();
                cross(&segs[i], p, true, |d, up| hits.push(Hit { d, wire: wire_of[i], up }));
                for h in &hits[old..] {
                    limit.set(limit.get().min(h.d + 2.0 * TOL));
                }
            };
            match tree {
                Some(t) => t.visit_nearest(near, &limit, |i| look(i as usize)),
                None => {
                    (0..segs.len()).filter(|&i| near(&boxes[i]) < f64::INFINITY).for_each(&mut look)
                }
            }
        };
        hits.clear();
        gather(&mut hits);
        let mut found = first_clear(&mut hits);
        if found.is_none() && !hits.is_empty() && tree.is_some() {
            // The line only grazed the closest boundary, so all count.
            hits.clear();
            for i in (0..segs.len()).filter(|&i| wire_of[i] != w) {
                cross(&segs[i], p, true, |d, up| hits.push(Hit { d, wire: wire_of[i], up }));
            }
            found = first_clear(&mut hits);
        }
        if let Some(h) = found {
            // The inside of a wire is to its left, so a boundary that runs
            // downwards has it on this side.
            let (around, depth) = if h.up {
                inside[h.wire as usize]
            } else {
                (Some(h.wire), inside[h.wire as usize].1 + 1)
            };
            inside[w as usize] = (around, depth);
            hole_in[w as usize] = around.filter(|_| depth % 2 == 1);
        }
    }
    hole_in
}

/// The closest hit that is not half of a pair. Where the line grazes a corner
/// it meets two segments of a wire at one place, one up and one down, and both
/// are taken out.
fn first_clear(hits: &mut Vec<Hit>) -> Option<Hit> {
    while let Some(i) = (0..hits.len()).min_by(|&i, &j| hits[i].d.total_cmp(&hits[j].d)) {
        let first = hits.swap_remove(i);
        // Nothing else comes this close, so the two must share a corner.
        let twin = |h: &Hit| h.wire == first.wire && h.up != first.up && h.d - first.d <= TOL;
        match hits.iter().position(twin) {
            Some(j) => hits.swap_remove(j),
            None => return Some(first),
        };
    }
    None
}

/// Where the half line from `p` to the left meets a segment: the distance, and
/// whether the segment runs upwards there. A corner at the height of `p` counts
/// as below it, for both segments that meet there. Without `exact` only the
/// number of places is right.
fn cross(s: &Segment, p: Vec2, exact: bool, mut emit: impl FnMut(f64, bool)) {
    if let Shape::Spline(c) = &s.shape {
        return spline::cross(c, [s.a, s.b], p, exact, emit);
    }
    let above = |q: Vec2| q.y > p.y;
    let mut hit = |x: f64, up: bool| {
        if x < p.x {
            emit(p.x - x, up)
        }
    };
    // The two places where a closed curve has the height of `p`, the one that
    // runs upwards on a counter-clockwise curve first, with which of them lie on
    // the segment.
    let mut both = |x: [Vec2; 2], mut on: [bool; 2], ccw: bool| {
        if (on[0] != on[1]) != (above(s.a) != above(s.b)) {
            // Rounding at an end decides wrongly for the place next to it.
            let near = |x: Vec2| norm2(x - s.a).min(norm2(x - s.b));
            let k = (near(x[1]) < near(x[0])) as usize;
            on[k] = !on[k];
        }
        for k in 0..2 {
            if on[k] {
                hit(x[k].x, (k == 0) == ccw);
            }
        }
    };
    match s.shape {
        Shape::Spline(_) => {}
        Shape::Line => {
            if above(s.a) != above(s.b) {
                let k = (p.y - s.a.y) / (s.b.y - s.a.y);
                hit(s.a.x + (s.b.x - s.a.x) * k, above(s.b));
            }
        }
        Shape::Arc { c, r, sweep } => {
            let h = p.y - c.y;
            if h.abs() < r || above(s.a) != above(s.b) {
                let w = (r * r - h * h).max(0.0).sqrt();
                let x = [c + vec2(w, h), c + vec2(-w, h)];
                both(x, x.map(|x| s.spans(x - c)), sweep > 0.0);
            }
        }
        Shape::Ellipse { c, u, a, b, sweep, .. } => {
            // Height over the centre: amp . cos(t - top).
            let (e, f) = (a * u.y, b * perp(u).y);
            let amp = (e * e + f * f).sqrt();
            let h = p.y - c.y;
            if h.abs() < amp || above(s.a) != above(s.b) {
                let top = atan2(f, e);
                let w = crate::math::acos(h / amp);
                let x = [top - w, top + w].map(|t| {
                    let (sn, cs) = crate::math::sin_cos(t);
                    (c + u * (a * cs) + perp(u) * (b * sn), s.spans_angle(t))
                });
                both(x.map(|x| x.0), x.map(|x| x.1), sweep > 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::Turn;
    use super::super::profile::Profile;
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::Vec2;

    fn arc(from: f64, to: f64, (a, b): (f64, f64)) -> Segment {
        let at = |t: f64| {
            let (s, c) = crate::math::sin_cos(t);
            vec2(a * c, b * s)
        };
        let mut d = Profile::on(Frame::WORLD);
        d.move_to(at(from)).ellipse_arc_to((0.0, 0.0), (a, b), 0.0, at(to), Turn::Left);
        d.segments()[0].clone()
    }

    #[test]
    fn the_closest_point_of_an_arc_of_an_ellipse() {
        // Just above the middle of the lower half.
        let lower = arc(std::f64::consts::PI, std::f64::consts::TAU, (5.0, 1.0));
        assert!(dist(closest(&lower, vec2(0.0, 0.01)), vec2(0.0, -1.0)) < 1e-12);
        let mut rng = Rng::new(81);
        let mut second = 0;
        for i in 0..400 {
            let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
            let radii = (r(1.0, 5.0), r(0.3, 3.0));
            let from = r(0.0, 6.0);
            let s = arc(from, from + r(0.3, 5.5), radii);
            let p: Vec2 = vec2(r(-6.0, 6.0), r(-4.0, 4.0)) * r(0.0, 1.0);
            let q = closest(&s, p);
            let on = sq(q.x / radii.0) + sq(q.y / radii.1) - 1.0;
            assert!(on.abs() < 1e-12, "{i}: {on:e}");
            let samples = (0..=2000).map(|k| dist(p, s.point_at(f64::from(k) / 2000.0)));
            let least = samples.fold(f64::INFINITY, f64::min);
            let got = dist(p, q);
            // The samples are at most 0.02 apart.
            assert!(got <= least + 1e-12 && got.hypot(0.01) > least, "{i}: {got} for {least}");
            let (c, t0, t1) = Cut::square(Frame::WORLD).curve(&s);
            let ends = dist(p, s.a).min(dist(p, s.b));
            second += usize::from(c.project(vec3(p.x, p.y, 0.0), t0) > t1 && got < ends - 1e-9);
        }
        assert!(second > 5, "{second}");
    }
}
