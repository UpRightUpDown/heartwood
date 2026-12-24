//! A curve against a free-form surface.
//!
//! The tree of the surface and boxes around pieces of the curve show where the
//! two can come close. Such places are grouped by sheets, so that a curve that
//! passes through two walls of one surface is followed for each wall apart.
//! Within a group the distance is a smooth function along the curve. The cones
//! of the normals and tangents prove it monotone nearly everywhere, and only
//! what is left has to be searched for turning points.

use crate::geom::free::{Cell, Free};
use crate::geom::Curve;
use crate::math::poly::{Params, Zero, Zeros, turning_points_of, zeros};
use crate::math::vec::{Vec2, vec2};
use crate::math::{Aabb, Point, Vec3, asin};
use smallvec::SmallVec;

/// A piece of the curve next to a cell of the surface.
struct Near {
    t0: f64,
    t1: f64,
    cell: u32,
    /// Whether the distance is known to rise or to fall all along the piece.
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
        let dir = |t: f64| c.d1(t).1.try_unit();
        let m = 0.5 * (t0 + t1);
        let (axis, spread) = match (dir(t0), dir(m), dir(t1)) {
            _ if matches!(c, Curve::Line { .. }) => (dir(m).unwrap_or(Vec3::X), 0.0),
            (Some(a), Some(b), Some(d)) => {
                // Pieces are smooth. The factor covers uneven turning.
                (b, 1.5 * a.angle(b).max(d.angle(b)) + 1e-9)
            }
            _ => (Vec3::X, std::f64::consts::PI),
        };
        let ends = [c.eval(t0), c.eval(t1)];
        Piece { t0, t1, bbox: c.bbox(t0, t1), axis, spread, ends }
    }

    /// Whether the piece lies above or below everything in a cell, seen along
    /// the middle of the cell's normals.
    fn clear_of(&self, cell: &Cell, tol: f64) -> bool {
        let [x, y] = self.ends.map(|p| p.dot(cell.axis));
        let pad = tol + self.ends[0].dist(self.ends[1]) * self.spread;
        self.spread < 1.0 && (x.min(y) - pad > cell.slab.1 || x.max(y) + pad < cell.slab.0)
    }
}

/// See [`curve_surface`](super::curve_surface).
pub(super) fn curve_free(c: &Curve, t0: f64, t1: f64, free: &Free, tol: f64) -> Zeros {
    let cells = free.cells();
    let mut near = close_pieces(c, t0, t1, cells, tol);
    group(&mut near, free);
    let mut out: SmallVec<[Zero; 4]> = SmallVec::new();
    let groups = near.iter().map(|n| n.group + 1).max().unwrap_or(0);
    for g in 0..groups {
        let mine: SmallVec<[&Near; 16]> = near.iter().filter(|n| n.group == g).collect();
        let Some(a) = mine.iter().map(|n| n.t0).min_by(f64::total_cmp) else { continue };
        let b = mine.iter().map(|n| n.t1).max_by(f64::total_cmp).unwrap();
        match follow(c, (a, b), (t0, t1), free, cells, &mine, tol) {
            Zeros::Everywhere if a <= t0 && b >= t1 => return Zeros::Everywhere,
            // Runs along the surface and leaves it over the border.
            Zeros::Everywhere => out.push(Zero { t: 0.5 * (a + b), before: 0, after: 0 }),
            Zeros::At(z) => out.extend(z),
        }
    }
    out.sort_by(|x, y| x.t.total_cmp(&y.t));
    Zeros::At(out)
}

/// The zeros along one sheet, between `at.0` and `at.1`.
fn follow(
    c: &Curve,
    at: (f64, f64),
    range: (f64, f64),
    free: &Free,
    cells: &[Cell],
    near: &[&Near],
    tol: f64,
) -> Zeros {
    let middle = |k: u32| {
        let c = &cells[k as usize];
        vec2(0.5 * (c.u.0 + c.u.1), 0.5 * (c.v.0 + c.v.1))
    };
    let last = std::cell::Cell::new(None::<(f64, Vec2)>);
    let foot = |t: f64| {
        // Start from the foot found last, or from a cell next to this place.
        let gap = |n: &Near| (n.t0 - t).max(t - n.t1).max(0.0);
        let from = match last.get() {
            Some((x, uv)) if near.iter().any(|n| n.t0 <= x.min(t) && n.t1 >= x.max(t)) => uv,
            _ => {
                let p = c.eval(t);
                let best = near.iter().min_by(|a, b| {
                    let d = |n: &Near| cells[n.cell as usize].bbox.dist2(p);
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
    let mut rest: SmallVec<[(f64, f64); 8]> =
        near.iter().filter(|n| !n.steady).map(|n| (n.t0, n.t1)).collect();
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
            // other. That is no zero.
            z.retain(|z| g(z.t).abs() <= 4.0 * tol);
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
fn close_pieces(c: &Curve, t0: f64, t1: f64, cells: &[Cell], tol: f64) -> Vec<Near> {
    let mut near: Vec<Near> = Vec::new();
    let root = cells[0].bbox.grow(tol);
    let mut cuts: SmallVec<[f64; 32]> = SmallVec::new();
    c.smooth_cuts(t0, t1, &mut cuts);
    let mut todo: Vec<(Piece, u32)> = Vec::new();
    for w in cuts.windows(2) {
        let (mut a, mut b) = (w[0], w[1]);
        if let Curve::Line { o, d } = c {
            match root.clip_line(*o, *d, a, b) {
                Some((x, y)) => (a, b) = (x.max(a), y.min(b)),
                None => continue,
            }
        }
        todo.push((Piece::new(c, a, b), 0));
    }
    // Pieces shorter than this are left as they are.
    let short = 1e-6 * (t1 - t0);
    while let Some((p, k)) = todo.pop() {
        let cell = &cells[k as usize];
        if !p.bbox.grow(tol).overlaps(&cell.bbox) || (cell.parts == 0 && p.clear_of(cell, tol)) {
            continue;
        }
        let bend = p.spread > 0.2 && p.t1 - p.t0 > short;
        let wide = p.t1 - p.t0 > short && p.bbox.diagonal() > 1.5 * cell.bbox.diagonal();
        if wide || (bend && cell.parts == 0) {
            let m = 0.5 * (p.t0 + p.t1);
            todo.push((Piece::new(c, p.t0, m), k));
            todo.push((Piece::new(c, m, p.t1), k));
        } else if cell.parts > 0 {
            todo.push((p, cell.parts));
            todo.push((p, cell.parts + 1));
        } else {
            let steep = asin(p.axis.dot(cell.axis).abs().min(1.0));
            let steady = steep > cell.spread + p.spread + 1e-6;
            let group = near.len() as u32;
            near.push(Near { t0: p.t0, t1: p.t1, cell: k, steady, group });
        }
    }
    near
}

/// Gives pieces the same group number when they follow each other along the
/// curve and their cells are neighbours on the surface.
fn group(near: &mut [Near], free: &Free) {
    let cells = free.cells();
    let whole = &cells[0];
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
            let (a, b) = (&cells[near[i].cell as usize], &cells[near[j].cell as usize]);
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
