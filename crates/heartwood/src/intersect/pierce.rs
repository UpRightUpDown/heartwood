//! A curve against a free-form surface.
//!
//! The tree of the surface and boxes around pieces of the curve show where the
//! two can come close. Nearly everywhere the cones of the normals and tangents
//! show that a piece meets a cell at an angle, so once at most, and Newton's
//! method finds that place. For lines, conics and NURBS curves the cones are
//! bounds. For section curves they rest on the tangents at the nodes, which are
//! set close enough together that the curve turns evenly between them.
//!
//! What is left are pieces that run along the surface. They are grouped by
//! sheets, so that a curve next to two walls of one surface is followed for each
//! wall apart. Within a group the distance is a smooth function along the curve,
//! and its turning points tell crossings, touches and coincidence apart.

use crate::geom::Curve;
use crate::geom::free::{Cell, Free};
use crate::math::poly::{Params, Zero, Zeros, turning_points_of, zeros};
use crate::math::vec::{Vec2, vec2};
use crate::math::{Aabb, Point, Vec3, asin};
use smallvec::SmallVec;

/// A piece of the curve next to a cell of the surface.
struct Near<'a> {
    t0: f64,
    t1: f64,
    cell: &'a Cell,
    /// See [`Piece::steady`].
    steady: bool,
    group: u32,
}

/// A piece of the curve with a box around it and a cone around its tangents.
#[derive(Clone, Copy)]
struct Piece {
    t0: f64,
    t1: f64,
    bbox: Aabb,
    axis: Vec3,
    spread: f64,
    ends: [Point; 2],
}

impl Piece {
    fn new(c: &Curve, t0: f64, t1: f64) -> Piece {
        let none = (Vec3::X, std::f64::consts::PI);
        let dir = |t: f64| c.d1(t).1.try_unit();
        let (axis, spread) = match c {
            Curve::Line { d, .. } => (*d, 0.0),
            Curve::Nurbs(n) => n.tangent_cone(t0, t1).unwrap_or(none),
            // The tangent of a conic turns one way in a plane, and that of a
            // section curve little between two nodes. The factor covers uneven
            // turning.
            _ => match (dir(t0), dir(0.5 * (t0 + t1)), dir(t1)) {
                (Some(a), Some(b), Some(d)) => (b, 1.5 * a.angle(b).max(d.angle(b)) + 1e-9),
                _ => none,
            },
        };
        let ends = [c.eval(t0), c.eval(t1)];
        Piece { t0, t1, bbox: c.bbox(t0, t1), axis, spread, ends }
    }

    /// Whether the distance from the cell can only rise or only fall along the piece.
    fn steady(&self, cell: &Cell) -> bool {
        self.steep(cell) > cell.spread + self.spread + 1e-6
    }

    /// The same for the piece and the cell with as much again around them, which is as
    /// far as [`crossing`] goes. Over three times the length the normals and tangents
    /// spread about three times as far.
    fn steady_beyond(&self, cell: &Cell) -> bool {
        self.steep(cell) > 3.0 * (cell.spread + self.spread) + 1e-6
    }

    /// The angle between the piece and the tangent plane in the middle of the cones.
    fn steep(&self, cell: &Cell) -> f64 {
        asin(self.axis.dot(cell.axis).abs().min(1.0))
    }

    /// Whether the piece lies above or below everything in a cell, seen along
    /// the middle of the cell's normals.
    fn clear_of(&self, cell: &Cell, tol: f64) -> bool {
        self.outside(cell.axis, cell.slab, tol)
    }

    /// Whether the piece passes beside a cell, seen along the curve and the surface.
    fn beside(&self, cell: &Cell, free: &Free, tol: f64) -> bool {
        let side = self.axis.cross(cell.axis).try_unit();
        side.is_some_and(|d| self.outside(d, free.extent(cell, d), tol))
    }

    /// Whether the piece is more than `tol` away from a range along a direction.
    fn outside(&self, along: Vec3, range: (f64, f64), tol: f64) -> bool {
        let [x, y] = self.ends.map(|p| p.dot(along));
        let pad = tol + self.ends[0].dist(self.ends[1]) * self.spread;
        self.spread < 1.0 && (x.min(y) - pad > range.1 || x.max(y) + pad < range.0)
    }
}

/// See [`curve_surface`](super::curve_surface).
pub(super) fn curve_free(c: &Curve, t0: f64, t1: f64, free: &Free, tol: f64) -> Zeros {
    let mut near = close_pieces(c, t0, t1, free, tol);
    // Every place with the parameters on the surface, to tell when two pieces
    // found the same one.
    let mut found: SmallVec<[(Zero, Vec2); 8]> = SmallVec::new();
    near.retain(|n| {
        let Some(hits) = meet(c, n, (t0, t1), free, tol) else { return true };
        for (t, uv, slope) in hits {
            // At an end of the range it counts when the end is on the surface within
            // tolerance.
            let side = if slope > 0.0 { 1 } else { -1 };
            let pad = tol / slope.abs();
            let z = if t <= t0 + pad {
                Zero { t: t0, before: 0, after: side }
            } else if t >= t1 - pad {
                Zero { t: t1, before: -side, after: 0 }
            } else {
                Zero { t, before: -side, after: side }
            };
            if t >= t0 - pad && t <= t1 + pad {
                found.push((z, uv));
            }
        }
        false
    });
    group(&mut near, free);
    let groups = near.iter().map(|n| n.group + 1).max().unwrap_or(0);
    for g in 0..groups {
        let mine: SmallVec<[&Near; 16]> = near.iter().filter(|n| n.group == g).collect();
        let Some(a) = mine.iter().map(|n| n.t0).min_by(f64::total_cmp) else { continue };
        let b = mine.iter().map(|n| n.t1).max_by(f64::total_cmp).unwrap();
        match follow(c, (a, b), (t0, t1), free, &mine, tol) {
            Zeros::Everywhere if a <= t0 && b >= t1 => return Zeros::Everywhere,
            // Runs along the surface and leaves it over the border.
            Zeros::Everywhere => {
                let t = 0.5 * (a + b);
                found.push((Zero { t, before: 0, after: 0 }, free.foot(c.eval(t), None)));
            }
            Zeros::At(z) => found.extend(z.into_iter().map(|z| (z, free.foot(c.eval(z.t), None)))),
        }
    }
    found.sort_by(|x, y| x.0.t.total_cmp(&y.0.t));
    let mut out: SmallVec<[Zero; 4]> = SmallVec::new();
    for (i, &(z, uv)) in found.iter().enumerate() {
        // Neighbouring cells find a place on their common border twice.
        let p = c.eval(z.t);
        let known = found[..i].iter().rev().take(8).any(|(y, at)| {
            c.eval(y.t).dist2(p) < 1e-2 * tol * tol
                && free.eval(*at).dist2(free.eval(uv)) < tol * tol
        });
        if !known {
            out.push(z);
        }
    }
    Zeros::At(out)
}

/// A place where a curve crosses the surface: the parameter, the place on the surface,
/// and how fast the curve rises over the surface there.
type Hit = (f64, Vec2, f64);

/// What Newton's method says.
enum Meet {
    At(Hit),
    Not,
    Unclear,
}

/// Where a piece meets its cell, or nothing when that is not decided.
///
/// In a steady pair Newton's method finds the place in a few steps, and there is no
/// other one. When it finds nothing, or a place outside, that alone proves nothing.
/// Next to a pole the parameters run away from it, and a curve that passes below a tip
/// leaves through one cell at the pole and comes in through another, so the place
/// outside can be the other of the two. A pair at a pole is cut towards the pole then,
/// until the curve is clear of the part at the tip. The parts beside it have no pole
/// and are looked at one by one. They are halved until there is one place at most, or
/// none because the curve is clear of the box or passes above, below or beside all of
/// the part.
///
/// What is left at the size of the tolerance, or after too many halvings, is not
/// decided here. Most pieces run out of halvings next to a tip, where the curve is
/// nearly square to the axis, and the search along one sheet that follows can lose a
/// place there. A piece that is left at the size of the tolerance touches
/// the surface, or an end of the curve is next to it.
///
/// A place just outside of a cell away from a pole is taken at its word. Such a cell
/// is flat, and the sheet goes on beside it without a turn. A part of a cell at a pole
/// need not be flat, so there the curve has to be steeper than the normals beside the
/// part can spread.
fn meet(
    c: &Curve,
    n: &Near,
    range: (f64, f64),
    free: &Free,
    tol: f64,
) -> Option<SmallVec<[Hit; 2]>> {
    let mut out = SmallVec::new();
    let pole = free.at_pole(n.cell);
    let all = (n.t0, n.t1);
    if n.steady {
        match crossing(c, (all, n.cell), (all, n.cell), range, free, tol) {
            Meet::At(hit) => {
                out.push(hit);
                return Some(out);
            }
            Meet::Not if !pole => return Some(out),
            _ => {}
        }
    } else if !pole {
        return None;
    }
    // Measured on rays that pass four tips within 1e-6 to 0.5, a pair takes 14 halvings
    // on average. This bounds the time of the few that would take far more.
    let mut left = 2000;
    let mut todo = vec![(Piece::new(c, n.t0, n.t1), n.cell.clone())];
    while let Some((p, cell)) = todo.pop() {
        let steady = n.steady || p.steady(&cell);
        // A steady pair either has its place in here or next door. A hundredth of the
        // tolerance is more than rounding does to a box. The ends of the curve may lie
        // off the surface, and a pair that is not steady may touch it.
        let inner = p.t0 != range.0 && p.t1 != range.1;
        let room = if steady && inner { 1e-2 * tol } else { tol };
        if !p.bbox.grow(room).overlaps(&cell.bbox) || p.clear_of(&cell, room) {
            continue;
        }
        let part = ((p.t0, p.t1), &cell);
        if steady && !free.at_pole(&cell) {
            // In a steady pair any place in all of it is the only one.
            let within = if n.steady { (all, n.cell) } else { part };
            match crossing(c, part, within, range, free, tol) {
                Meet::At(hit) => {
                    out.push(hit);
                    if n.steady {
                        return Some(out);
                    }
                    continue;
                }
                Meet::Not if p.steady_beyond(&cell) => continue,
                _ => {}
            }
        }
        // The boxes around a line and a thin cell that lie askew are much too large.
        if p.beside(&cell, free, room) {
            continue;
        }
        let (long, wide) = (p.bbox.diagonal(), cell.bbox.diagonal());
        if left == 0 || long.max(wide) <= room {
            return None;
        }
        left -= 1;
        if long > wide {
            let m = 0.5 * (p.t0 + p.t1);
            todo.extend([(p.t0, m), (m, p.t1)].map(|(a, b)| (Piece::new(c, a, b), cell.clone())));
        } else {
            todo.extend(free.finer(&cell, !p.steady_beyond(&cell))?.map(|x| (p, x)));
        }
    }
    Some(out)
}

/// Solves `surface(u, v) = curve(t)`, starting in the middle of a part of the curve and
/// of a cell. A place `within` another part and cell counts, which hold the first ones.
/// `Not` says that there is a place outside of these, and nothing about the inside.
fn crossing(
    c: &Curve,
    ((t0, t1), cell): ((f64, f64), &Cell),
    ((w0, w1), whole): ((f64, f64), &Cell),
    range: (f64, f64),
    free: &Free,
    tol: f64,
) -> Meet {
    let s = free.surface();
    let (hu, hv, ht) = (cell.u.1 - cell.u.0, cell.v.1 - cell.v.0, t1 - t0);
    let mut t = 0.5 * (t0 + t1);
    let mut at = vec2(0.5 * (cell.u.0 + cell.u.1), 0.5 * (cell.v.0 + cell.v.1));
    let holds = |r: (f64, f64), x: f64, pad: f64| x >= r.0 - pad && x <= r.1 + pad;
    let mut held = 0;
    for _ in 0..16 {
        let (p, d) = c.d1(t);
        let (q, du, dv) = s.d1(at.x, at.y);
        let normal = du.cross(dv);
        let (w, det) = (p - q, d.dot(normal));
        if det == 0.0 {
            return Meet::Unclear;
        }
        // The curve meets the tangent plane after a step of `st`.
        let st = -w.dot(normal) / det;
        let r = w + d * st;
        let l2 = normal.norm2();
        let (su, sv) = (r.cross(dv).dot(normal) / l2, du.cross(r).dot(normal) / l2);
        if !(st.is_finite() && su.is_finite() && sv.is_finite()) {
            return Meet::Unclear;
        }
        let to = vec2(at.x + su, at.y + sv);
        let next = vec2(
            to.x.clamp(cell.u.0 - 0.5 * hu, cell.u.1 + 0.5 * hu),
            to.y.clamp(cell.v.0 - 0.5 * hv, cell.v.1 + 0.5 * hv),
        );
        // Most places outside the cell do not come back. That is no proof, only a
        // reason to try something else.
        held = if next == to { 0 } else { held + 1 };
        if held > 2 {
            return Meet::Unclear;
        }
        // Beside a pole a parameter is only as good as rounding leaves it, so a step that
        // is short in space counts as well.
        let short = 1e-4 * tol;
        let small = |step: f64, all: f64, slope: Vec3| {
            step.abs() <= 1e-9 * all || step.abs() * slope.norm() <= short
        };
        let small = small(su, hu, du) && small(sv, hv, dv) && small(st, ht, d);
        t = (t + st).clamp(t0 - 0.5 * ht, t1 + 0.5 * ht);
        at = next;
        if small {
            // The last step may have gone past a pole, where the derivatives point the
            // other way. The place that is handed out is on the surface itself.
            let on = s.confine(at);
            let slope = d.dot(free.normal_from(on, &s.d1(on.x, on.y)));
            // An end of the curve may lie a little off the surface.
            let end = w0 == range.0 && t < w0 || w1 == range.1 && t > w1;
            let slack = if end { tol / slope.abs() } else { 0.0 };
            // On a border rounding must not put the place outside of both cells.
            let reach = slack * d.norm() + short;
            let inside = holds(whole.u, at.x, 1e-7 * hu + 2.0 * reach / du.norm())
                && holds(whole.v, at.y, 1e-7 * hv + 2.0 * reach / dv.norm())
                && holds((w0, w1), t, 1e-7 * ht + reach / d.norm());
            return if inside { Meet::At((t, on, slope)) } else { Meet::Not };
        }
    }
    Meet::Unclear
}

/// The zeros along one sheet, between `at.0` and `at.1`.
fn follow(
    c: &Curve,
    at: (f64, f64),
    range: (f64, f64),
    free: &Free,
    near: &[&Near],
    tol: f64,
) -> Zeros {
    let middle = |c: &Cell| vec2(0.5 * (c.u.0 + c.u.1), 0.5 * (c.v.0 + c.v.1));
    let last = std::cell::Cell::new(None::<(f64, Vec2)>);
    let foot = |t: f64| {
        // Start from the foot found last, or from a cell next to this place.
        let gap = |n: &Near| (n.t0 - t).max(t - n.t1).max(0.0);
        let from = match last.get() {
            Some((x, uv)) if near.iter().any(|n| n.t0 <= x.min(t) && n.t1 >= x.max(t)) => uv,
            _ => {
                let p = c.eval(t);
                let best = near.iter().min_by(|a, b| {
                    let d = |n: &Near| n.cell.bbox.dist2(p);
                    gap(a).total_cmp(&gap(b)).then(d(a).total_cmp(&d(b)))
                });
                middle(best.unwrap().cell)
            }
        };
        let uv = free.surface().project(c.eval(t), Some(from));
        last.set(Some((t, uv)));
        uv
    };
    let g = |t: f64| free.near_at(c.eval(t), foot(t)).0;
    // Step back a little, to where the curve is clear of the surface.
    let step = 0.05 * near.iter().map(|n| n.t1 - n.t0).fold(f64::INFINITY, f64::min);
    let (mut a, mut b) = at;
    for (x, end, way) in [(&mut a, range.0, -1.0), (&mut b, range.1, 1.0)] {
        for k in 0..4 {
            if *x == end || g(*x).abs() > tol {
                break;
            }
            *x += way * step * (1 << k) as f64;
            *x = if way < 0.0 { x.max(end) } else { x.min(end) };
        }
    }
    let mut turning = Params::new();
    let mut rest: SmallVec<[(f64, f64); 8]> = near.iter().map(|n| (n.t0, n.t1)).collect();
    rest.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    let mut done = f64::NEG_INFINITY;
    for (x, y) in rest {
        let x = x.max(done);
        if y > x {
            turning.push(x);
            turning_points_of(&g, x, y, tol * 1e-2, &mut turning);
            turning.push(y);
            done = y;
        }
    }
    match zeros(g, a, b, &turning, tol) {
        Zeros::Everywhere => Zeros::Everywhere,
        Zeros::At(mut z) => {
            // Next to the border the distance can jump from one side to the
            // other. That is no zero. And where the search slid over to another
            // part of the surface, that part has a group of its own.
            let ((u0, u1), (v0, v1)) = free.surface().domain();
            let (pu, pv, pt) = (1e-6 * (u1 - u0), 1e-6 * (v1 - v0), 1e-6 * (range.1 - range.0));
            z.retain(|z| {
                let uv = foot(z.t);
                g(z.t).abs() <= 4.0 * tol
                    && near.iter().any(|n| {
                        let c = n.cell;
                        let holds =
                            |r: (f64, f64), x: f64, pad: f64| x >= r.0 - pad && x <= r.1 + pad;
                        holds((n.t0, n.t1), z.t, pt) && holds(c.u, uv.x, pu) && holds(c.v, uv.y, pv)
                    })
            });
            for z in &mut z {
                // The stretch ends where the curve is far from the surface.
                if z.before == 0 && z.t > range.0 {
                    z.before = if g(a) > 0.0 { 1 } else { -1 };
                }
                if z.after == 0 && z.t < range.1 {
                    z.after = if g(b) > 0.0 { 1 } else { -1 };
                }
            }
            Zeros::At(z)
        }
    }
}

/// Pieces of the curve that come within `tol` of a cell, with a number for the
/// sheet each belongs to.
fn close_pieces<'a>(c: &Curve, t0: f64, t1: f64, free: &'a Free, tol: f64) -> Vec<Near<'a>> {
    let mut near: Vec<Near> = Vec::new();
    let whole = free.cells();
    let root = whole.bbox.grow(tol);
    let mut cuts: SmallVec<[f64; 32]> = SmallVec::new();
    c.smooth_cuts(t0, t1, &mut cuts);
    let mut todo: Vec<(Piece, &Cell)> = Vec::new();
    for w in cuts.windows(2) {
        let (mut a, mut b) = (w[0], w[1]);
        if let Curve::Line { o, d } = c {
            match root.clip_line(*o, *d, a, b) {
                Some((x, y)) => (a, b) = (x.max(a), y.min(b)),
                None => continue,
            }
        }
        todo.push((Piece::new(c, a, b), whole));
    }
    // Pieces shorter than this are left as they are.
    let short = 1e-6 * (t1 - t0);
    while let Some((p, cell)) = todo.pop() {
        if !p.bbox.grow(tol).overlaps(&cell.bbox) || p.clear_of(cell, tol) {
            continue;
        }
        let halves = free.halves(cell);
        let bend = p.spread > 0.2 && p.t1 - p.t0 > short;
        let wide = p.t1 - p.t0 > short && p.bbox.diagonal() > 1.5 * cell.bbox.diagonal();
        if wide || (bend && halves.is_none()) {
            let m = 0.5 * (p.t0 + p.t1);
            todo.push((Piece::new(c, p.t0, m), cell));
            todo.push((Piece::new(c, m, p.t1), cell));
        } else if let Some(two) = halves {
            todo.extend(two.iter().map(|c| (p, c)));
        } else {
            let steady = p.steady(cell);
            let group = near.len() as u32;
            near.push(Near { t0: p.t0, t1: p.t1, cell, steady, group });
        }
    }
    near
}

/// Gives pieces the same group number when they follow each other along the
/// curve and their cells are neighbours on the surface.
fn group(near: &mut [Near], free: &Free) {
    let whole = free.cells();
    let closed = (free.surface().closed_u(), free.surface().closed_v());
    let next = |a: (f64, f64), b: (f64, f64), all: (f64, f64), closed: bool| {
        a.0 <= b.1 && b.0 <= a.1
            || closed && (a.0 == all.0 && b.1 == all.1 || b.0 == all.0 && a.1 == all.1)
    };
    near.sort_by(|x, y| x.t0.total_cmp(&y.t0));
    let mut up: Vec<u32> = (0..near.len() as u32).collect();
    fn top(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    // Pieces that reach as far as the current one.
    let mut open: Vec<usize> = Vec::new();
    for i in 0..near.len() {
        open.retain(|&j| near[j].t1 >= near[i].t0);
        for &j in &open {
            let (a, b) = (near[i].cell, near[j].cell);
            if next(a.u, b.u, whole.u, closed.0) && next(a.v, b.v, whole.v, closed.1) {
                let (x, y) = (top(&mut up, i as u32), top(&mut up, j as u32));
                up[x.max(y) as usize] = x.min(y);
            }
        }
        open.push(i);
    }
    // Number the groups from zero.
    let mut names: Vec<u32> = Vec::new();
    for i in 0..near.len() {
        let x = top(&mut up, i as u32);
        near[i].group = names.iter().position(|&n| n == x).unwrap_or_else(|| {
            names.push(x);
            names.len() - 1
        }) as u32;
    }
}
