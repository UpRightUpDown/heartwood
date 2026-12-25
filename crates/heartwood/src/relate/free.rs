//! Least distances from free-form surfaces.
//!
//! The way between two closest places inside smooth shapes is square to both. The
//! tree of a surface knows a box and a cone of normals for each of its cells, so most
//! cells are ruled out by their distance or because none of their normals points
//! towards the other shape. What is left are a few cells that are nearly flat. Over
//! each of them the distance is a smooth function of the parameters, and the module
//! `smooth` finds where it can be least.

use super::smooth::{self, Gap, Grid, M, N, Settled, Value, settle};
use crate::geom::free::Cell;
use crate::geom::{Free, Surface};
use crate::math::poly::{Params as Turns, turning_points_of};
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, angle_diff, asin, sin, sq, vec::vec2};
use crate::topo::EdgeGeom;
use smallvec::{SmallVec, smallvec};
use std::cell::Cell as Limit;
use std::f64::consts::PI;

/// Ranges of the two parameters.
pub(crate) type Ranges = ((f64, f64), (f64, f64));

/// The part of a surface that holds a face.
#[derive(Clone, Copy)]
pub(crate) struct Part<'a> {
    pub s: &'a Free,
    pub range: Ranges,
}

type Cells<'a> = SmallVec<[(f64, &'a Cell); 16]>;

/// A piece of an edge.
struct Piece {
    bb: Aabb,
    ends: [Point; 2],
    /// All its tangents are this close to one direction.
    turn: f64,
}

impl Piece {
    fn new(g: &EdgeGeom, t0: f64, t1: f64) -> Piece {
        let turn = g.curve.tangent_cone(t0, t1).map_or(0.5 * PI, |c| c.1);
        Piece { bb: g.curve.bbox(t0, t1), ends: [t0, t1].map(|t| g.curve.eval(t)), turn }
    }

    /// How far it reaches along a direction, at most.
    fn reach(&self, w: Vec3) -> (f64, f64) {
        let (m, h) = (self.bb.center().dot(w), 0.5 * self.bb.size().dot(w.abs()));
        let [p, q] = self.ends;
        // A curve that keeps to its direction is as close as this to the line between its
        // ends.
        let bulge = if self.turn < 1.0 { p.dist(q) * 2.0 * self.turn } else { f64::INFINITY };
        let (x, y) = (p.dot(w), q.dot(w));
        ((m - h).max(x.min(y) - bulge), (m + h).min(x.max(y) + bulge))
    }
}

/// An edge is cut into pieces that turn less than this, as the cells of a surface are.
const BENT: f64 = 0.4;

/// Differences in direction that are left over from rounding.
const SLACK: f64 = 1e-6;

/// The angle between two lines.
fn between_lines(a: Vec3, b: Vec3) -> f64 {
    let x = a.angle(b);
    x.min(PI - x)
}

fn middle(c: &Cell) -> Vec2 {
    vec2(0.5 * (c.u.0 + c.u.1), 0.5 * (c.v.0 + c.v.1))
}

/// Whether a normal of the cell can point to or from a box.
fn points_at(c: &Cell, b: &Aabb) -> bool {
    let way = b.center() - c.bbox.center();
    let (l, r) = (way.norm(), 0.5 * (b.diagonal() + c.bbox.diagonal()));
    l <= r || between_lines(way, c.axis) <= c.spread + asin(r / l) + SLACK
}

impl<'a> Part<'a> {
    fn holds(&self, c: &Cell) -> bool {
        let (u, v) = self.range;
        c.u.0 <= u.1 && c.u.1 >= u.0 && c.v.0 <= v.1 && c.v.1 >= v.0
    }

    /// The place closest to a point, downhill from another place.
    pub fn near(&self, p: Point, from: Vec2) -> Vec2 {
        self.s.surface().project(p, Some(from))
    }

    /// Goes back and forth between this part and another shape, starting next to two
    /// places that are closest. `other` gives the point of that shape closest to one of
    /// this part. The place found on the polynomials is off by a little, and this
    /// brings it down to rounding.
    pub fn refine(&self, mut at: Vec2, mut other: impl FnMut(Point) -> Point) -> [Point; 2] {
        let mut p = self.s.eval(at);
        let mut q = other(p);
        for _ in 0..40 {
            let next = self.near(q, at);
            let (x, y) = (self.s.eval(next), other(self.s.eval(next)));
            let closer = x.dist2(y) < p.dist2(q) * (1.0 - 1e-15);
            if !closer {
                break;
            }
            (at, p, q) = (next, x, y);
        }
        [p, q]
    }

    /// The distance of a point from a place, positive on the side of the normal. It
    /// does not jump where the closest place gets to the border of the surface.
    fn gap(&self, p: Point, at: Vec2) -> f64 {
        let (q, du, dv) = self.s.surface().d1(at.x, at.y);
        let (w, mut n) = (p - q, du.cross(dv));
        if self.in_pole(q) {
            // The normals of all columns meet here. At the tip of a cone they differ, and
            // only their middle tells the two sides apart.
            let (u, _) = self.s.surface().domain();
            let normal =
                |k: i32| self.s.surface().normal(u.0 + (u.1 - u.0) * (k as f64 + 0.5) / 4.0, at.y);
            n = (0..4).map(normal).fold(Vec3::ZERO, |a, b| a + b);
        }
        w.norm().copysign(w.dot(n))
    }

    /// Whether a point of the surface is in a pole, up to where the search for a closest
    /// place stops.
    fn in_pole(&self, q: Point) -> bool {
        self.s.poles().iter().any(|x| x.p.dist2(q) < 1e-12)
    }

    /// The part of a cell that holds some of the face, and a little more on each side,
    /// as its middle and half its size.
    fn window(&self, c: &Cell) -> [(f64, f64); 2] {
        let (u, v) = self.clip(c);
        let around = |r: (f64, f64), cell: (f64, f64)| {
            (0.5 * (r.0 + r.1), 0.5 * (r.1 - r.0) + 0.02 * (cell.1 - cell.0))
        };
        [around(u, c.u), around(v, c.v)]
    }

    /// Whether all of some places are beyond one side of a window, or in a pole. Poles
    /// are looked at apart.
    fn beyond(&self, at: &[Vec2], [u, v]: [(f64, f64); 2]) -> bool {
        let s = self.s.surface();
        let off = |x: f64, w: (f64, f64), closed: bool| {
            // The short way round where the surface closes.
            let d = if closed { angle_diff(x, w.0) } else { x - w.0 };
            if d > w.1 {
                1
            } else if d < -w.1 {
                -1
            } else {
                0
            }
        };
        let side = |a: &Vec2| (off(a.x, u, s.closed_u()), off(a.y, v, s.closed_v()));
        let first = side(&at[0]);
        (first.0 != 0 && at.iter().all(|a| side(a).0 == first.0))
            || (first.1 != 0 && at.iter().all(|a| side(a).1 == first.1))
            || (!self.s.poles().is_empty() && at.iter().all(|&a| self.in_pole(self.s.eval(a))))
    }

    /// Whether no normal of a cell reaches from the cell to another shape, within a
    /// distance whose square is `limit`. `reach` tells how far the shape goes along a
    /// direction, at most.
    ///
    /// The normals are within the spread of the cell from its axis, so along them the way
    /// to the side is a part of the distance.
    fn aside(&self, c: &Cell, reach: impl Fn(Vec3) -> (f64, f64), limit: f64) -> bool {
        let at = middle(c);
        let (_, du, dv) = self.s.surface().d1(at.x, at.y);
        // Away from the borders of the cell, which run along its parameters.
        let ways = [du, dv].map(|d| c.axis.cross(d).try_unit());
        let [Some(a), Some(b)] = ways else { return false };
        let slack = SLACK * c.bbox.diagonal() + sin(c.spread.min(0.5 * PI)) * limit.max(0.0).sqrt();
        let apart = |x: (f64, f64), y: (f64, f64)| x.0 > y.1 + slack || x.1 < y.0 - slack;
        let mine = [a, b].map(reach);
        let ruled_out = |cell: [(f64, f64); 2]| apart(mine[0], cell[0]) || apart(mine[1], cell[1]);
        ruled_out([a, b].map(|w| c.slab_along(w))) || ruled_out(self.s.reach(c, [a, b]))
    }

    /// The part of a cell in the ranges that hold the face. What is beyond them can be
    /// closer than any place of the face, and there is no point in looking at it.
    fn clip(&self, c: &Cell) -> Ranges {
        let cut = |r: (f64, f64), to: (f64, f64)| (r.0.max(to.0), r.1.min(to.1).max(r.0.max(to.0)));
        (cut(c.u, self.range.0), cut(c.v, self.range.1))
    }

    /// The smallest cells for which all cells around them pass a test, with a key to
    /// order them by.
    fn cells(&self, test: impl Fn(&Cell) -> Option<f64>) -> Cells<'a> {
        let mut out = Cells::new();
        let mut todo: SmallVec<[&'a Cell; 32]> = smallvec![self.s.cells()];
        while let Some(c) = todo.pop() {
            let Some(key) = test(c).filter(|_| self.holds(c)) else { continue };
            match self.s.halves(c) {
                Some(two) => todo.extend(two),
                None => out.push((key, c)),
            }
        }
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
        out
    }

    /// Finds the places on this part where its distance from a point can be least.
    pub fn near_point(&self, p: Point, limit: &Limit<f64>, emit: &mut dyn FnMut(Vec2)) -> bool {
        let near = Aabb { min: p, max: p };
        let cells = self.cells(|c| {
            let d = c.bbox.dist2(p);
            (d <= limit.get() && points_at(c, &near)).then_some(d)
        });
        let mut good = true;
        for (d, c) in cells {
            if d > limit.get() {
                break;
            }
            let grid = |us: &[f64; M], vs: &[f64; M]| {
                Some(self.points(us, vs).map(|r| r.map(|q| q.dist2(p))))
            };
            let at = |u: f64, v: f64| self.s.eval(vec2(u, v)).dist2(p);
            let gap = Gap { grid: &grid, at: &at, value: Value::Square(0.0) };
            good &= settle(&gap, self.clip(c), limit, &mut |u, v| emit(vec2(u, v))) != Settled::Not;
        }
        good
    }

    /// Finds the places on this part where its distance from a surface with a formula
    /// can be least.
    pub(super) fn near_surface(
        &self,
        o: &Surface,
        limit: &Limit<f64>,
        emit: &mut dyn FnMut(Vec2),
    ) -> Settled {
        let cells = self.cells(|c| {
            // The distance changes no faster than the point moves.
            let d = o.dist(c.bbox.center()).abs() - 0.5 * c.bbox.diagonal();
            let d = d.max(0.0) * d.max(0.0);
            (d <= limit.get()).then_some(d)
        });
        // The distance from an axis or a centre has a kink there, and its square has
        // none. Away from it the distance is as smooth, and loses less to rounding when
        // the shape is large.
        let round = match o {
            Surface::Cylinder { f, r } => Some((f.o, Some(f.z), *r)),
            Surface::Sphere { f, r } => Some((f.o, None, *r)),
            _ => None,
        };
        let from = |q: Point, (o, z): (Point, Option<Vec3>)| {
            let w = q - o;
            z.map_or(w, |z| w.reject(z)).norm2()
        };
        let mut out = Settled::Clear;
        for (d, c) in cells {
            if d > limit.get() {
                break;
            }
            let mid = c.bbox.center();
            let round = round.filter(|(p, z, _)| from(mid, (*p, *z)) < 4.0 * sq(c.bbox.diagonal()));
            let f = |q: Point| match round {
                Some((p, z, _)) => from(q, (p, z)),
                None => o.dist(q),
            };
            let grid = |us: &[f64; M], vs: &[f64; M]| Some(self.points(us, vs).map(|r| r.map(f)));
            let at = |u: f64, v: f64| f(self.s.eval(vec2(u, v)));
            let value = round.map_or(Value::Signed, |(_, _, r)| Value::Square(r));
            let gap = Gap { grid: &grid, at: &at, value };
            out = out.and(settle(&gap, self.clip(c), limit, &mut |u, v| emit(vec2(u, v))));
        }
        out
    }

    /// The points for a row of each of the parameters.
    fn points(&self, us: &[f64; M], vs: &[f64; M]) -> [[Point; M]; M] {
        let mut p = [Vec3::ZERO; M * M];
        self.s.surface().eval_grid(us, vs, &mut p);
        std::array::from_fn(|i| std::array::from_fn(|j| p[i + j * M]))
    }

    /// Finds the parameters of an edge, and the places on this part, where the
    /// distance between the two can be least.
    pub fn near_edge(&self, g: &EdgeGeom, limit: &Limit<f64>, emit: &mut dyn FnMut(f64, Vec2)) {
        let mut todo: Vec<(f64, f64)> =
            smooth::pieces(g).windows(2).rev().map(|w| (w[0], w[1])).collect();
        while let Some((t0, t1)) = todo.pop() {
            let bb = g.curve.bbox(t0, t1);
            let m = 0.5 * (t0 + t1);
            let (way, turn) = g.curve.tangent_cone(t0, t1).unwrap_or((Vec3::X, 0.5 * PI));
            let cells = self.cells(|c| {
                let d = c.bbox.gap2(&bb);
                // Square to the normal, up to how far both of them turn.
                let square = between_lines(way, c.axis) + turn + c.spread + SLACK >= 0.5 * PI;
                (d <= limit.get() && square && points_at(c, &bb)).then_some(d)
            });
            // A long piece passes many cells, and says little about where it does. The same
            // holds for one that turns far.
            let size = cells.iter().map(|c| c.1.bbox.diagonal()).fold(0.0, f64::max);
            let long = bb.diagonal() > 2.0 * size || turn > BENT;
            if !cells.is_empty() && long && t1 - t0 > 1e-3 * (g.t1 - g.t0) {
                todo.extend([(m, t1), (t0, m)]);
                continue;
            }
            let whole = Piece { bb, ends: [t0, t1].map(|t| g.curve.eval(t)), turn };
            for (d, c) in cells {
                if d > limit.get() {
                    break;
                }
                // Each cell is asked only for the places in it, so the search starts close
                // to them.
                let foot = |t: f64| self.near(g.curve.eval(t), middle(c));
                let gap = |t: f64| self.gap(g.curve.eval(t), foot(t));
                let mut near = |piece: &Piece, a: f64, b: f64| {
                    let m = 0.5 * (a + b);
                    if self.aside(c, |w| piece.reach(w), limit.get()) {
                        return None;
                    }
                    // The other cells can be larger than this one.
                    let size = piece.bb.diagonal();
                    if size > 2.0 * c.bbox.diagonal() && b - a > 1e-6 * (g.t1 - g.t0) {
                        return Some(m);
                    }
                    let least = gap(m).abs() - size;
                    if least > 0.0 && sq(least) > limit.get() {
                        return None;
                    }
                    let mut turns = Turns::new();
                    turning_points_of(&gap, a, b, 0.1 * smooth::SAME, &mut turns);
                    turns.extend([a, b]);
                    turns.into_iter().for_each(|t| emit(t, foot(t)));
                    None
                };
                let Some(m) = near(&whole, t0, t1) else { continue };
                let mut parts: SmallVec<[(f64, f64); 16]> = smallvec![(m, t1), (t0, m)];
                while let Some((a, b)) = parts.pop() {
                    let piece = Piece::new(g, a, b);
                    if piece.bb.gap2(&c.bbox) > limit.get() {
                        continue;
                    }
                    if let Some(m) = near(&piece, a, b) {
                        parts.extend([(m, b), (a, m)]);
                    }
                }
            }
        }
    }

    /// Whether a cell of this part and one of another part can hold two places with the
    /// least distance between them.
    fn faces(&self, c: &Cell, o: &Part, d: &Cell, limit: f64) -> bool {
        c.bbox.gap2(&d.bbox) <= limit
            && o.holds(d)
            && between_lines(c.axis, d.axis) <= c.spread + d.spread + SLACK
            && points_at(c, &d.bbox)
            && points_at(d, &c.bbox)
    }

    /// Finds the places on this part, and on the part of another free-form surface,
    /// where the distance between the two can be least.
    pub(super) fn near_free(
        &self,
        o: &Part,
        limit: &Limit<f64>,
        emit: &mut dyn FnMut(Vec2, Vec2),
    ) -> Settled {
        // Cells of this part, each with those of the other one that it can face.
        let mut todo: Vec<(&Cell, SmallVec<[&Cell; 8]>)> =
            vec![(self.s.cells(), smallvec![o.s.cells()])];
        let mut found: Vec<(f64, &Cell, &Cell)> = Vec::new();
        while let Some((c, others)) = todo.pop() {
            if !self.holds(c) {
                continue;
            }
            let halves = self.s.halves(c);
            let mut near: SmallVec<[&Cell; 8]> = SmallVec::new();
            let mut more = others;
            while let Some(d) = more.pop() {
                if !self.faces(c, o, d, limit.get()) {
                    continue;
                }
                match o.s.halves(d) {
                    // Both get smaller together, down to the last cells.
                    Some(two) if halves.is_none() || d.bbox.diagonal() > c.bbox.diagonal() => {
                        more.extend(two)
                    }
                    _ => near.push(d),
                }
            }
            if near.is_empty() {
                continue;
            }
            match halves {
                Some([x, y]) => {
                    todo.push((x, near.clone()));
                    todo.push((y, near));
                }
                None => found.extend(near.into_iter().map(|d| (c.bbox.gap2(&d.bbox), c, d))),
            }
        }
        found.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut out = Settled::Clear;
        for (gap, c, d) in found {
            if gap > limit.get() {
                break;
            }
            // The closest places to a few points of a large cell say nothing about a small
            // one on the other surface.
            let large = |c: &Cell| c.bbox.diagonal() > 2.0 * d.bbox.diagonal();
            if !large(c) {
                out = out.and(self.near_cell(c, o, d, limit, emit));
                continue;
            }
            let mut todo: SmallVec<[Cell; 4]> = smallvec![c.clone()];
            while let Some(c) = todo.pop() {
                let beside = |c: &Cell| o.aside(d, |w| c.slab_along(w), limit.get());
                if !self.holds(&c) || !self.faces(&c, o, d, limit.get()) || beside(&c) {
                    continue;
                }
                match large(&c).then(|| self.s.cut_across(&c)).flatten() {
                    Some(two) => todo.extend(two),
                    None => out = out.and(self.near_cell(&c, o, d, limit, emit)),
                }
            }
        }
        out
    }

    /// The same for a cell of this part and one of the other part, which is not much
    /// smaller.
    fn near_cell(
        &self,
        c: &Cell,
        o: &Part,
        d: &Cell,
        limit: &Limit<f64>,
        emit: &mut dyn FnMut(Vec2, Vec2),
    ) -> Settled {
        // Only the places in this cell of the other surface. The others belong to the
        // other cells.
        let window = o.window(d);
        let foot = |p: Point| o.near(p, middle(d));
        let grid = |us: &[f64; M], vs: &[f64; M]| -> Option<Grid> {
            let p = self.points(us, vs);
            let at = p.map(|r| r.map(foot));
            if o.beyond(at.as_flattened(), window) {
                return None;
            }
            let gaps: Grid =
                std::array::from_fn(|i| std::array::from_fn(|j| o.gap(p[i][j], at[i][j])));
            // The search for a closest place can jump from one part of the surface to
            // another. In a small piece no sample matters whose closest place is well
            // outside of the cell, or that is too far away.
            let size = 1.2 * p[0][0].dist(p[N][N]).max(p[0][N].dist(p[N][0]));
            let far = limit.get().max(0.0).sqrt() + size;
            let wide = window.map(|w| (w.0, 1.5 * w.1));
            let idle = |i: usize, j: usize| gaps[i][j].abs() > far || o.beyond(&[at[i][j]], wide);
            let small = size <= 0.1 * d.bbox.diagonal();
            (!small || (0..M * M).any(|k| !idle(k / M, k % M))).then_some(gaps)
        };
        let at = |u: f64, v: f64| {
            let p = self.s.eval(vec2(u, v));
            o.gap(p, foot(p))
        };
        let gap = Gap { grid: &grid, at: &at, value: Value::Signed };
        settle(&gap, self.clip(c), limit, &mut |u, v| {
            let uv = vec2(u, v);
            emit(uv, foot(self.s.eval(uv)))
        })
    }
}

/// The plane that a free-form surface lies in, if it is flat. Solids from other
/// systems have many of these.
pub(super) fn plane_of(s: &Free) -> Option<Surface> {
    let f = s.frame();
    let mut net = s.surface().control_points().iter();
    let flat =
        net.all(|h| (Vec3 { x: h[0], y: h[1], z: h[2] } / h[3] - f.o).dot(f.z).abs() <= 1e-10);
    flat.then(|| Surface::Plane(Frame { ..*f }))
}
