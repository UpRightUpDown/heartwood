//! Triangles of a face on a free-form surface.
//!
//! The boundary is laid out in surface parameters first. Each point is found
//! from the one before it, so there is no search over the whole surface. Then
//! rows of points fill the inside, see [`super::rows`], and what is left along
//! the boundary is triangulated in the plane of the parameters and improved.

use super::bend::{Bend, Bends, Map, Shape};
use super::cut::{Corner, Cutter, Loop, area2, cut, unroll, winding};
use super::face::{Part, Shared, Work, around, arr, arr32, heights, level, steady, vec};
use super::over::{Effort, Look, ODD, Spot, Stop, tilted};
use super::refine::{Net, Skin, TWIST, largest};
use super::rows::{Levels, Limits, NONE, Plan, Pt, Rows};
use super::triangulate::{Sweep, Tangled, orient2d};
use crate::geom::free::{Free, Pole};
use crate::geom::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3, angle_diff, sq};
use crate::topo::Face;
use std::f64::consts::TAU;

/// Where a boundary point lies on the surface.
#[derive(Clone, Copy)]
struct Foot {
    uv: Vec2,
    normal: Vec3,
    /// The derivatives of the surface by its parameters.
    slopes: [Vec3; 2],
    /// The point is a pole, whose number this is.
    pole: Option<u32>,
}

/// A face while it is being meshed.
struct Sheet<'a, 'b> {
    sh: &'a Shared<'a>,
    part: &'b mut Part,
    s: &'a Free,
    srf: &'a NurbsSurface,
    map: Map,
    closed: [bool; 2],
    /// The normals of this face in full precision with the derivatives by `x`
    /// and `y`, and where they start in the output.
    normals: Vec<[Vec3; 3]>,
    base: usize,
    /// Squared size of the surface, about.
    size2: f64,
    /// Places all over the surface with their parameters, made when needed.
    grid: Vec<(Point, Vec2)>,
    /// The largest distance of a point of the boundary from the surface.
    off: f64,
    /// Bound of the distance between the triangles and the surface, as if the
    /// points of the boundary were on it.
    high: f64,
}

/// What came out of meshing a face.
pub struct Done {
    /// Whether all triangles face the right way.
    pub upright: bool,
    /// Bound of the distance from the surface, without what comes from edges that
    /// are not on it.
    pub high: f64,
}

/// Triangulates a face. The rows of points inside follow the surface to `closer`
/// times the chord height.
pub fn mesh_free(
    sh: &Shared,
    face: &Face,
    s: &Free,
    shape: Shape,
    closer: f64,
    part: &mut Part,
    w: &mut Work,
) -> Result<Done, Tangled> {
    w.collect(sh, face);
    let srf = s.surface();
    if w.drop_flat() > 0 && w.ids.is_empty() {
        // On a surface without an end the face may be nearly nothing or nearly
        // everything, which only more points can tell.
        let ends = s.ends();
        let round = srf.closed_u() && srf.closed_v();
        let endless = round || ends.0.is_some() && ends.1.is_some();
        return if endless { Err(Tangled) } else { Ok(Done { upright: true, high: 0.0 }) };
    }
    let base = part.normals.len();
    let mut sheet = Sheet {
        sh,
        part,
        s,
        srf,
        map: Map {
            flip: if face.sense { 1.0 } else { -1.0 },
            turn: false,
        },
        closed: [srf.closed_u(), srf.closed_v()],
        normals: Vec::new(),
        base,
        size2: size2(srf),
        grid: Vec::new(),
        off: 0.0,
        high: 0.0,
    };
    let mut feet = Vec::with_capacity(w.ids.len());
    for l in w.loops() {
        sheet.feet(l, &mut feet);
    }
    let bends = sheet.choose_rows(w, &feet, shape)?;

    let mut loops: Vec<Loop> = Vec::with_capacity(w.ends.len());
    let mut from = 0;
    for l in w.loops() {
        let to = from + l.len();
        loops.push(sheet.lay_out(l, &feet[from..to]));
        from = to;
    }
    let size = |v: &[f64]| v[v.len() - 1] - v[0];
    let near = [&bends.xs, &bends.ys].map(|v| 1e-10 * size(v));
    level(&mut loops, sheet.closed, near);
    if !sheet.closed[0] {
        for l in &mut loops {
            unroll(l, false, sheet.closed[1]);
        }
    }
    let lim = sheet.limits(shape);
    let rows = Limits {
        height: lim.height * closer,
        reach2: lim.reach2 * closer,
        ..lim
    };
    let left = sheet.fill(&bends, &rows, loops)?;
    // No triangle next to the rim can be closer than the rim is.
    let lim = Limits { height: lim.height + 1.5 * sh.gap(face), ..lim };
    let upright = left.is_empty() || sheet.rest(&bends, &lim, left, &mut w.sweep)?;
    let high = sheet.high;
    sheet.part.high = sheet.part.high.max(high + sheet.aside() + sheet.room());
    Ok(Done { upright, high })
}

fn size2(srf: &NurbsSurface) -> f64 {
    let ((u0, u1), (v0, v1)) = srf.domain();
    let (a, b) = (srf.eval(u0, v0), srf.eval(u1, v1));
    let m = srf.eval(0.5 * (u0 + u1), 0.5 * (v0 + v1));
    a.dist2(m).max(b.dist2(m)).max(1e-300)
}

/// Places in the middle of even parts of each patch.
fn spread(breaks: &[f64], degree: usize) -> Vec<f64> {
    let n = (degree + 1).min((64 / (breaks.len() - 1)).max(1));
    let part = |w: &[f64], k: usize| w[0] + (w[1] - w[0]) * (k as f64 + 0.5) / n as f64;
    breaks
        .windows(2)
        .flat_map(|w| (0..n).map(move |k| part(w, k)))
        .collect()
}

impl<'a> Sheet<'a, '_> {
    /// How much further from the surface a triangle may be because the points of
    /// the boundary are not on it. In terms of [`super::over`] `F` is not zero at
    /// the corners then. The straight part that this adds is no larger than it is
    /// there, and the slopes along the edges change by the differences, which
    /// come to at most twice that.
    fn aside(&self) -> f64 {
        (1.0 + 2.0 * ODD) * self.off
    }

    /// Whether the edges are nearly on the surface, so that the mesh can make up
    /// for what is missing.
    fn good(&self) -> bool {
        self.aside() <= 0.01 * self.sh.chord
    }

    /// How much more is allowed for a triangle with a point of the boundary, when
    /// that is far off the surface. A side that leads there is tilted against the
    /// normals, which looks like height, and more points do not change that.
    fn room(&self) -> f64 {
        if self.good() { 0.0 } else { 2.0 * self.off }
    }

    fn limits(&self, shape: Shape) -> Limits {
        let straight = shape == Shape::Straight;
        let chord = self.sh.chord;
        let aside = if self.good() { self.aside() } else { 0.0 };
        Limits {
            // Points are off by rounding in any case.
            height: chord - aside + 1e-15 * self.size2.sqrt(),
            reach2: 8.0 * chord * 0.96,
            angle: self.sh.angle,
            straight,
        }
    }

    fn pos(&self, id: u32) -> Point {
        let n = self.sh.pos.len();
        vec(if (id as usize) < n {
            self.sh.pos[id as usize]
        } else {
            self.part.points[id as usize - n]
        })
    }
    fn add_normal(&mut self, n: Vec3, slopes: (Vec3, Vec3)) -> u32 {
        self.part.normals.push(arr32(n));
        self.normals.push([n, slopes.0, slopes.1]);
        self.part.normals.len() as u32 - 1
    }
    fn add_point(&mut self, p: Point) -> u32 {
        self.part.points.push(arr(p));
        (self.sh.pos.len() + self.part.points.len()) as u32 - 1
    }
    fn spot(&self, c: &Corner) -> Spot {
        let [n, dx, dy] = self.normals[c.normal as usize - self.base];
        Spot {
            p: self.pos(c.id),
            n,
            dx,
            dy,
        }
    }
    /// The surface at the parameters `q`.
    fn look(&self, q: Vec2) -> Spot {
        let uv = self.map.uv(q);
        Spot::new(self.srf, self.map, q, self.srf.d1(uv.x, uv.y))
    }
    /// The same at a pole.
    fn end(&self, q: Vec2) -> Spot {
        let uv = self.map.uv(q);
        Spot {
            n: self.srf.normal(uv.x, uv.y) * self.map.flip,
            ..self.look(q)
        }
    }
    fn make(&mut self, q: Vec2) -> Corner {
        let s = self.look(q);
        Corner {
            id: self.add_point(s.p),
            normal: self.add_normal(s.n, (s.dx, s.dy)),
            q,
        }
    }
    fn emit(&mut self, t: [&Corner; 3]) {
        let [a, b, c] = t.map(|c| c.id);
        // Copies of one point collapse to an edge that needs no triangle.
        if a != b && b != c && c != a {
            self.part.tris.push([a, b, c]);
            self.part.tri_normals.push(t.map(|c| c.normal));
        }
    }

    /// Finds the parameters and normals of the points of a loop.
    fn feet(&mut self, ids: &[u32], out: &mut Vec<Foot>) {
        let from = out.len();
        let n = ids.len();
        let mut off = self.off;
        out.extend(ids.iter().map(|&i| {
            let p = self.pos(i);
            let poles = self.s.poles();
            let pole = poles.iter().position(|x| x.p.dist2(p) < 1e-14);
            if let Some(k) = pole {
                off = off.max(poles[k].p.dist(p));
            }
            Foot {
                uv: vec2(0.0, 0.0),
                normal: Vec3::ZERO,
                slopes: [Vec3::ZERO; 2],
                pole: pole.map(|x| x as u32),
            }
        }));
        self.off = off;
        let out = &mut out[from..];
        let Some(first) = out.iter().position(|f| f.pole.is_none()) else {
            return;
        };
        // The last point: its place, the way there from the one before, and the
        // length of that.
        let mut last: Option<(Point, Vec2, Vec2, f64)> = None;
        for k in 0..n {
            let i = (first + k) % n;
            if out[i].pole.is_some() {
                last = None;
                continue;
            }
            let p = self.pos(ids[i]);
            let found = last.and_then(|(q, uv, way, len)| {
                let k = if len > 0.0 {
                    (p.dist(q) / len).min(4.0)
                } else {
                    0.0
                };
                self.foot(p, uv + way * k).or_else(|| self.foot(p, uv))
            });
            let (uv, normal) = found.unwrap_or_else(|| self.find(p));
            out[i].uv = uv;
            out[i].normal = normal * self.map.flip;
            let (q, du, dv) = self.srf.d1(uv.x, uv.y);
            out[i].slopes = [du, dv];
            self.off = self.off.max(p.dist(q));
            last = Some(match last {
                Some((q, old, ..)) => (p, uv, self.way(uv, old), p.dist(q)),
                None => (p, uv, vec2(0.0, 0.0), 0.0),
            });
        }
    }

    /// The way from one place to another, the short way round.
    fn way(&self, to: Vec2, from: Vec2) -> Vec2 {
        let d = |closed: bool, a: f64, b: f64| if closed { angle_diff(a, b) } else { a - b };
        vec2(
            d(self.srf.closed_u(), to.x, from.x),
            d(self.srf.closed_v(), to.y, from.y),
        )
    }

    /// The parameters of a point on the surface and the natural normal there,
    /// found from parameters close by. `None` when that leads somewhere else.
    fn foot(&self, p: Point, start: Vec2) -> Option<(Vec2, Vec3)> {
        let size2 = self.size2;
        let mut uv = self.srf.confine(start);
        let mut last = f64::INFINITY;
        for _ in 0..12 {
            let (q, du, dv) = self.srf.d1(uv.x, uv.y);
            let w = p - q;
            let d2 = w.norm2();
            let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
            let det = e * g - f * f;
            if !(det > 1e-14 * e * g) || d2 >= last {
                return None;
            }
            last = d2;
            let (a, b) = (w.dot(du), w.dot(dv));
            let step = vec2((a * g - b * f) / det, (b * e - a * f) / det);
            let flat = du * step.x + dv * step.y;
            let next = self.srf.confine(uv + step);
            // Every step doubles the number of right digits, so after one this
            // small there is nothing left to gain.
            if flat.norm2() <= 1e-17 * size2 {
                let off = (w - flat).norm2();
                let most = sq((0.01 * self.sh.chord).max(1e-6));
                return (off <= most).then(|| (next, du.cross(dv) / det.sqrt()));
            }
            uv = next;
        }
        None
    }

    /// The parameters of a point on the surface with nothing to start from.
    fn find(&mut self, p: Point) -> (Vec2, Vec3) {
        if self.grid.is_empty() {
            let (bu, bv) = self.srf.breaks();
            let (pu, pv) = self.srf.degrees();
            let (us, vs) = (spread(bu, pu), spread(bv, pv));
            let mut out = vec![Vec3::ZERO; us.len() * vs.len()];
            self.srf.eval_grid(&us, &vs, &mut out);
            let at = |k: usize| vec2(us[k % us.len()], vs[k / us.len()]);
            self.grid = out.iter().enumerate().map(|(k, &p)| (p, at(k))).collect();
        }
        // The surface may come close to the point more than once.
        let mut near = [(f64::INFINITY, vec2(0.0, 0.0)); 6];
        for &(q, uv) in &self.grid {
            let d = q.dist2(p);
            if d < near[5].0 {
                let at = near.partition_point(|n| n.0 <= d);
                near[at..].rotate_right(1);
                near[at] = (d, uv);
            }
        }
        for (d, uv) in near {
            if d.is_finite()
                && let Some(found) = self.foot(p, uv)
            {
                return found;
            }
        }
        let uv = self.s.foot(p, None);
        self.foot(p, uv)
            .unwrap_or_else(|| (uv, self.srf.normal(uv.x, uv.y)))
    }

    /// Decides whether rows run along `u` or along `v`, and measures how the
    /// surface bends over the part of it that the face covers.
    fn choose_rows(&mut self, w: &Work, feet: &[Foot], shape: Shape) -> Result<Bends, Tangled> {
        let [cu, cv] = self.closed;
        let used = |sideways: bool| {
            let poles = self.s.poles();
            feet.iter().any(|f| {
                f.pole
                    .is_some_and(|k| poles[k as usize].sideways == sideways)
            })
        };
        // The range of parameters that the face covers.
        let ((u0, u1), (v0, v1)) = self.srf.domain();
        let mut lo = vec2(f64::INFINITY, f64::INFINITY);
        let mut hi = vec2(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for f in feet {
            let mut uv = [f.uv; 2];
            if let Some(k) = f.pole {
                let pole = self.s.poles()[k as usize];
                uv = if pole.sideways {
                    [
                        vec2(pole.at, f64::INFINITY),
                        vec2(pole.at, f64::NEG_INFINITY),
                    ]
                } else {
                    [
                        vec2(f64::INFINITY, pole.at),
                        vec2(f64::NEG_INFINITY, pole.at),
                    ]
                };
            }
            lo = vec2(lo.x.min(uv[0].x), lo.y.min(uv[0].y));
            hi = vec2(hi.x.max(uv[1].x), hi.y.max(uv[1].y));
        }
        let ends = self.s.ends();
        if feet.is_empty() {
            (lo, hi) = (vec2(u0, v0), vec2(u1, v1));
        } else if cu && !cv {
            // The face may go on to the poles.
            lo.y = if ends.0.is_some() { v0 } else { lo.y };
            hi.y = if ends.1.is_some() { v1 } else { hi.y };
        }
        if !((cu || hi.x > lo.x) && (cv || hi.y > lo.y)) {
            return Err(Tangled);
        }
        let size2 = self.size2;
        let floor = 8.0 * self.sh.chord * 4e-4 / (4.0 * size2);
        let bends = |map: Map| {
            let (a, b) = (map.q(lo), map.q(hi));
            let x = [a.x.min(b.x), a.x.max(b.x)];
            let y = [a.y.min(b.y), a.y.max(b.y)];
            Bends::new(self.s, map, x, y, floor)
        };
        let turned = Map {
            turn: true,
            ..self.map
        };
        let turn = if used(false) || (cu && !cv) {
            false
        } else if used(true) {
            true
        } else if cu && cv && !feet.is_empty() {
            // Loops that run around the surface should run along the rows.
            let winds = |axis: usize| {
                let mut from = 0;
                w.ends.iter().any(|&to| {
                    let l = &feet[std::mem::replace(&mut from, to)..to];
                    let sum: f64 = (0..l.len())
                        .map(|i| {
                            let d = self.way(l[(i + 1) % l.len()].uv, l[i].uv);
                            if axis == 0 { d.x } else { d.y }
                        })
                        .sum();
                    sum.abs() > 3.0
                })
            };
            !winds(0) && winds(1)
        } else if shape == Shape::Straight {
            false
        } else {
            let lim = self.limits(shape);
            let a = bends(self.map);
            let b = a.turned();
            let turn = Levels::new(&b, &lim, cu).points < 0.9 * Levels::new(&a, &lim, cv).points;
            if turn {
                self.map = turned;
                self.closed = [cv, cu];
            }
            return Ok(if turn { b } else { a });
        };
        if turn {
            self.map = turned;
            self.closed = [cv, cu];
        }
        Ok(bends(self.map))
    }

    /// Corners of a loop. A loop through a pole gets copies of it from the
    /// direction in which the loop arrives to the one in which it leaves, which
    /// is a stretch of boundary in the plane of the parameters.
    fn lay_out(&mut self, ids: &[u32], feet: &[Foot]) -> Loop {
        let n = ids.len();
        let mut out = Vec::with_capacity(n + 8);
        for i in 0..n {
            let Some(k) = feet[i].pole else {
                let [du, dv] = feet[i].slopes;
                out.push(Corner {
                    id: ids[i],
                    normal: self.add_normal(feet[i].normal, self.map.slopes(du, dv)),
                    q: self.map.q(feet[i].uv),
                });
                continue;
            };
            let pole = self.s.poles()[k as usize];
            let other = |step: usize| {
                let mut j = (i + step) % n;
                while j != i && feet[j].pole.is_some() {
                    j = (j + step) % n;
                }
                self.map.q(feet[j].uv)
            };
            let (prev, next) = (other(n - 1), other(1));
            let at = self.map.q(vec2(pole.at, pole.at));
            // The pole is a line of constant `y`, or of constant `x`.
            let level = pole.sideways == self.map.turn;
            let (from, to) = if level {
                (prev.x, next.x)
            } else {
                (prev.y, next.y)
            };
            let mut way = to - from;
            let mut n = 1.0;
            if level && self.closed[0] {
                // The face is above a low end and below a high one.
                let dir = if at.y < prev.y { 1.0 } else { -1.0 };
                way = around(way * dir) * dir;
                n = (way.abs() / 0.5).ceil();
            } else if way != 0.0 {
                let ((u0, u1), (v0, v1)) = self.srf.domain();
                let all = if pole.sideways { v1 - v0 } else { u1 - u0 };
                n = (8.0 * way.abs() / all).ceil();
            }
            let steps = n.max(1.0) as usize;
            for j in 0..=steps {
                if j > 0 && way == 0.0 {
                    break;
                }
                let x = from + way * j as f64 / steps as f64;
                let q = if level { vec2(x, at.y) } else { vec2(at.x, x) };
                let s = self.end(q);
                out.push(Corner {
                    id: ids[i],
                    normal: self.add_normal(s.n, (s.dx, s.dy)),
                    q,
                });
            }
        }
        out
    }

    /// Fills the face with rows of points and joins them. Returns the loops
    /// around everything that is left.
    fn fill(
        &mut self,
        bends: &Bends,
        lim: &Limits,
        loops: Vec<Loop>,
    ) -> Result<Vec<Loop>, Tangled> {
        let [cx, cy] = self.closed;
        // Heights and direction of the loops that run around, and whether one
        // of the others has the face inside it.
        let mut rings: Vec<(f64, f64, i32)> = Vec::new();
        let mut outer = false;
        for l in &loops {
            let w = if cx { winding(l, 0) } else { 0 };
            if w != 0 {
                let (a, b) = heights(l);
                rings.push((a, b, w));
            } else {
                let mut l = l.clone();
                unroll(&mut l, cx, cy);
                outer |= area2(&l) > 0.0;
            }
        }
        let inside = |y: f64| {
            if !cx {
                return false;
            }
            if cy {
                let off = |r: &&(f64, f64, i32)| around(y - 0.5 * (r.0 + r.1));
                let r = rings.iter().min_by(|a, b| off(a).total_cmp(&off(b)));
                return r.map_or(!outer, |r| r.2 > 0);
            }
            let below = rings.iter().filter(|r| r.1 <= y);
            let above = rings.iter().filter(|r| r.0 >= y);
            match below.max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some(r) => r.2 > 0,
                None => match above.min_by(|a, b| a.0.total_cmp(&b.0)) {
                    Some(r) => r.2 < 0,
                    None => !outer,
                },
            }
        };

        // Poles inside the face.
        let mut poles = [None; 2];
        if cx && !cy {
            let (a, b) = self.s.ends();
            for (k, at) in [a, b].into_iter().enumerate() {
                let used = |y: f64| loops.iter().flatten().any(|c| c.q.y == y);
                poles[k] = at.filter(|&y| !used(y) && inside(y));
            }
        }

        // Loops that run around the surface at about the same height serve as
        // rows themselves.
        let levels = Levels::new(bends, lim, cy);
        if !lim.straight {
            // There is a point at least on every row.
            self.part.room(levels.rows())?;
        }
        let mut used: [Option<usize>; 2] = [None; 2];
        if cx {
            for (i, l) in loops.iter().enumerate() {
                let w = winding(l, 0);
                let k = if w == 1 { 0 } else { 1 };
                if w.abs() != 1 || (cy && winding(l, 1) != 0) || !steady(l, w == 1) {
                    continue;
                }
                let (a, b) = heights(l);
                let flat = 0.2 * levels.gap(bends, cy, 0.5 * (a + b));
                if (lim.straight || b - a <= flat) && used[k].is_none() {
                    used[k] = Some(i);
                }
            }
            if cy && (used[0].is_none() || used[1].is_none()) {
                used = [None; 2];
            }
        }
        let round = cy && used[0].is_none();

        let mut loops: Vec<Option<Loop>> = loops.into_iter().map(Some).collect();
        let mut base = bends.ys[0];
        let mut edge = used.map(|i| i.and_then(|i| loops[i].take()));
        if cy && let [Some(low), Some(high)] = &mut edge {
            // Bring the upper row above the lower one.
            unroll(low, false, true);
            unroll(high, false, true);
            base = heights(low).0;
            let up = base + around(heights(high).0 - base) - heights(high).0;
            high.iter_mut().for_each(|c| c.q.y += up);
        }
        let others: Vec<Loop> = loops.into_iter().flatten().collect();

        let span = others
            .iter()
            .map(|l| heights(l))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |a, b| {
                (a.0.min(b.0), a.1.max(b.1))
            });
        let y0 = poles[0].unwrap_or_else(|| edge[0].as_ref().map_or(span.0, |l| heights(l).1));
        let y1 = poles[1].unwrap_or_else(|| edge[1].as_ref().map_or(span.1, |l| heights(l).0));
        let mut ys = if round {
            levels.round(bends)
        } else if lim.straight {
            Vec::new()
        } else if y1 > y0 {
            let least = 1 + (poles[0].is_some() && poles[1].is_some()) as usize;
            levels.between(bends, cy, y0, y1, least)
        } else {
            Vec::new()
        };
        // The row next to a pole must be clear of the boundary.
        if let Some(y) = poles[0] {
            let near = span
                .0
                .min(edge[1].as_ref().map_or(f64::INFINITY, |l| heights(l).0));
            let alone = ys.is_empty() && others.is_empty();
            if !alone && ys.first().is_none_or(|&a| a >= near) {
                ys.insert(0, 0.5 * (y + near));
            }
        }
        if let Some(y) = poles[1] {
            let near = span
                .1
                .max(edge[0].as_ref().map_or(f64::NEG_INFINITY, |l| heights(l).1));
            let alone = ys.is_empty() && others.is_empty();
            if !alone && ys.last().is_none_or(|&a| a <= near) {
                ys.push(0.5 * (y + near));
            }
        }

        let swapped = self.map.turn.then(|| self.srf.swapped());
        let effort = Effort::new(0);
        let plan = Plan {
            look: Look {
                srf: self.srf,
                map: self.map,
                bends,
                effort: &effort,
            },
            along: swapped.as_ref().unwrap_or(self.srf),
            lim: *lim,
            closed: self.closed,
            round,
            poles: poles.map(|p| p.is_some()),
            base,
            most: self.part.left(),
        };
        let spots = |l: &Option<Loop>| -> Vec<Spot> {
            let l = l.as_ref().map_or(&[][..], |l| &l[..]);
            l.iter().map(|c| self.spot(c)).collect()
        };
        let edge_spots = [spots(&edge[0]), spots(&edge[1])];
        let pair = |k: usize| edge[k].as_ref().map(|l| (l, &edge_spots[k][..]));
        let make = |ys: &[f64]| Rows::new(&plan, ys, pair(0), pair(1), &others, inside);
        let mut rows = make(&ys).ok_or_else(|| self.part.refuse())?;
        // The row next to a pole has to be closer when the triangles between
        // them do not follow the surface.
        let mut tips = [0.0; 2];
        for _ in 0..4 {
            let mut more = false;
            tips = [0.0; 2];
            for k in 0..2 {
                if let (Some(y), Some(range)) = (poles[k], rows.end(k == 1)) {
                    let row = &rows.pts[range];
                    tips[k] = self.blunt(&plan, row, y);
                    // The point of the row that is closest to the pole.
                    let to = row.iter().map(|p| p.q.y - y);
                    let near = to.fold(f64::INFINITY, |a, b| if b.abs() < a.abs() { b } else { a });
                    if tips[k] > lim.height && near.is_finite() && near != 0.0 {
                        ys.insert(if k == 0 { 0 } else { ys.len() }, y + 0.5 * near);
                        more = true;
                    }
                }
            }
            if !more {
                break;
            }
            rows = make(&ys).ok_or_else(|| self.part.refuse())?;
        }

        // The number of each point in the output.
        let mut known: Vec<Option<Corner>> = Vec::new();
        for r in rows.edges() {
            let l = edge[r.high as usize].as_ref().unwrap();
            known.resize(r.points.start, None);
            known.extend(rows.pts[r.points].iter().map(|p| {
                Some(Corner {
                    q: p.q,
                    ..l[p.corner as usize]
                })
            }));
        }
        known.resize(rows.pts.len(), None);
        let mut ends = [false; 2];
        for k in 0..2 {
            if let Some(y) = poles[k] {
                let range = rows.end(k == 1).ok_or(Tangled)?;
                self.tip(&rows, range, &mut known, y, k == 1);
                ends[k] = true;
            }
        }
        let outline = rows.outline(&plan, ends);
        self.part.tris.reserve(rows.tris.len());
        self.part.tri_normals.reserve(rows.tris.len());
        let mut high = tips[0].max(tips[1]);
        for t in &rows.tris {
            if t.keep {
                high = high.max(t.high);
                let c = t.v.map(|v| self.known(&rows, &mut known, v));
                self.emit([&c[0], &c[1], &c[2]]);
            }
        }
        self.high = self.high.max(high);
        let mut left = others;
        for l in outline {
            left.push(
                l.iter()
                    .map(|&v| self.known(&rows, &mut known, v))
                    .collect(),
            );
        }
        Ok(left)
    }

    /// The corner that belongs to a point of a row.
    fn known(&mut self, rows: &Rows, known: &mut [Option<Corner>], v: u32) -> Corner {
        if let Some(c) = known[v as usize] {
            return c;
        }
        let p = &rows.pts[v as usize];
        debug_assert_eq!(p.corner, NONE);
        let c = Corner {
            id: self.add_point(p.spot.p),
            normal: self.add_normal(p.spot.n, (p.spot.dx, p.spot.dy)),
            q: p.q,
        };
        known[v as usize] = Some(c);
        c
    }

    /// The height over the triangles between a row that goes all the way round and
    /// the pole at the height `y`.
    fn blunt(&self, plan: &Plan, row: &[Pt], y: f64) -> f64 {
        if row.is_empty() {
            return 0.0;
        }
        let (look, limit) = (&plan.look, plan.lim.height);
        let p = self.look(vec2(row[0].q.x, y)).p;
        // The pole as seen from another place.
        let pole = |x: f64| {
            let q = vec2(x, y);
            Stop {
                spot: Spot { p, ..self.end(q) },
                q,
                cell: look.bends.cell_of(q),
            }
        };
        let mut most = 0f64;
        for i in 0..row.len() {
            let (a, b) = (&row[i], &row[(i + 1) % row.len()]);
            let to = a.q.x + around(b.q.x - a.q.x);
            let (s, t) = (a.stop(a.q), b.stop(vec2(to, b.q.y)));
            let end = pole(0.5 * (a.q.x + to));
            most = most.max(look.inside([&s, &t, &end], limit));
        }
        most
    }

    /// Triangles between a row that goes all the way round and the pole beyond
    /// it.
    fn tip(
        &mut self,
        rows: &Rows,
        range: std::ops::Range<usize>,
        known: &mut [Option<Corner>],
        y: f64,
        above: bool,
    ) {
        let x0 = rows.pts[range.start].q.x;
        let first = self.end(vec2(x0, y));
        let normal = |s: &Self, x: f64| s.end(vec2(x, y)).n;
        let smooth = [1.0, 2.6, 4.4].map(|x| normal(self, x0 + x).dist(first.n) < 1e-6);
        let mut end = Corner {
            id: self.add_point(first.p),
            normal: self.add_normal(first.n, (first.dx, first.dy)),
            q: vec2(x0, y),
        };
        for i in range.clone() {
            let j = if i + 1 < range.end {
                i + 1
            } else {
                range.start
            };
            let a = self.known(rows, known, i as u32);
            let b = self.known(rows, known, j as u32);
            if smooth != [true; 3] {
                // The normal in the middle of the triangle.
                let n = normal(self, a.q.x + 0.5 * angle_diff(b.q.x, a.q.x));
                end.normal = self.add_normal(n, (first.dx, first.dy));
            }
            self.emit(if above {
                [&a, &b, &end]
            } else {
                [&b, &a, &end]
            });
        }
    }

    /// Triangulates what the rows have left.
    fn rest(
        &mut self,
        bends: &Bends,
        lim: &Limits,
        loops: Vec<Loop>,
        sweep: &mut Sweep,
    ) -> Result<bool, Tangled> {
        let [cx, cy] = self.closed;
        let (mut regions, round) = regions(loops, self.closed);
        if !round.is_empty() {
            regions.push(if cx || cy {
                self.cut_open(bends, lim, round)?
            } else {
                round
            });
        }
        let mut upright = true;
        for r in regions {
            upright &= self.region(bends, lim, &r, sweep)?;
        }
        Ok(upright)
    }

    /// Lays a region that goes round the surface out in the plane.
    fn cut_open(
        &mut self,
        bends: &Bends,
        lim: &Limits,
        mut loops: Vec<Loop>,
    ) -> Result<Vec<Loop>, Tangled> {
        let [cx, cy] = self.closed;
        // Steps along the cuts, for the place that needs the shortest.
        let step = |axis: usize| {
            let (nx, ny) = (bends.xs.len(), bends.ys.len());
            let most = (0..nx * ny)
                .map(|k| bends.node(k % nx, k / nx))
                .map(|b| if axis == 0 { b.yy } else { b.xx })
                .fold(0.0, f64::max);
            (0.5 * lim.reach2 / most.max(1e-300)).sqrt()
        };
        if cx {
            loops = cut(&loops, 0, cy, step(0), &mut Seam { sheet: self, bends, lim })?;
        } else if cy {
            loops.iter_mut().for_each(|l| unroll(l, false, true));
        }
        if cy {
            loops = cut(&loops, 1, false, step(1), &mut Seam { sheet: self, bends, lim })?;
        }
        Ok(loops)
    }

    /// Triangulates a region in the plane.
    fn region(
        &mut self,
        bends: &Bends,
        lim: &Limits,
        loops: &[Loop],
        sweep: &mut Sweep,
    ) -> Result<bool, Tangled> {
        let mut corners: Vec<Corner> = Vec::new();
        let mut q: Vec<Vec2> = Vec::new();
        sweep.clear();
        for l in loops {
            let from = corners.len() as u32;
            corners.extend_from_slice(l);
            q.extend(l.iter().map(|c| c.q));
            sweep.add_loop(l.iter().enumerate().map(|(i, c)| (c.q, from + i as u32)));
        }
        let mut tris = Vec::new();
        sweep.triangulate(&mut tris)?;
        let places = corners.iter().map(|c| self.place(c, bends)).collect();
        let room = self.room();
        let effort = Effort::new(tris.len());
        let mut skin = FreeSkin {
            look: Look {
                srf: self.srf,
                map: self.map,
                bends,
                effort: &effort,
            },
            sheet: self,
            corners,
            places,
            limit: lim.height,
            room,
            straight: lim.straight,
        };
        let mut net = Net::new(&mut q, &mut tris);
        net.flip_all(&skin);
        let high = net.refine(lim.height, &mut skin).ok_or(Tangled)?;
        let FreeSkin {
            corners, places, ..
        } = skin;
        self.high = self.high.max(high);
        // Edges along which the surface twists too far need more points.
        let mut upright = loops.iter().all(|l| {
            let ends = (0..l.len()).map(|i| [&l[i], &l[(i + 1) % l.len()]]);
            ends.into_iter().all(|[a, b]| {
                let (n, m) = (self.spot(a).n, self.spot(b).n);
                n.dist(m) <= TWIST || self.pole_at(a.q).is_some() || self.pole_at(b.q).is_some()
            })
        });
        for t in &tris {
            let c = t.map(|i| &places[i as usize].spot);
            let n = (c[1].p - c[0].p).cross(c[2].p - c[0].p);
            let long = c[0].p.dist2(c[1].p).max(c[1].p.dist2(c[2].p));
            let long = long.max(c[2].p.dist2(c[0].p));
            upright &= n.norm() <= 1e-10 * long || n.dot(c[0].n + c[1].n + c[2].n) > 0.0;
            self.emit(t.map(|i| &corners[i as usize]));
        }
        Ok(upright)
    }

    /// The pole that is at these parameters.
    fn pole_at(&self, q: Vec2) -> Option<&Pole> {
        let uv = self.map.uv(q);
        self.s
            .poles()
            .iter()
            .find(|p| if p.sideways { uv.x } else { uv.y } == p.at)
    }

    fn place(&self, c: &Corner, bends: &Bends) -> Place {
        let (bend, cell) = bends.at(c.q);
        Place {
            spot: self.spot(c),
            bend,
            cell,
            pole: self.pole_at(c.q).map(|p| p.sideways == self.map.turn),
        }
    }
}

/// Sorts loops into the regions that they bound: one for each loop with a
/// region inside it, together with the holes there. Each region is laid out
/// without jumps. The second list holds the loops of what is left, which goes
/// round the surface.
fn regions(loops: Vec<Loop>, closed: [bool; 2]) -> (Vec<Vec<Loop>>, Vec<Loop>) {
    struct Outer {
        area: f64,
        lo: Vec2,
        hi: Vec2,
        loops: Vec<Loop>,
    }
    let (mut outer, mut holes, mut round) = (Vec::new(), Vec::new(), Vec::new());
    for mut l in loops {
        if (0..2).any(|k| closed[k] && winding(&l, k) != 0) {
            round.push(l);
            continue;
        }
        unroll(&mut l, closed[0], closed[1]);
        let area = area2(&l);
        if area > 0.0 {
            let (mut lo, mut hi) = (l[0].q, l[0].q);
            for c in &l {
                lo = vec2(lo.x.min(c.q.x), lo.y.min(c.q.y));
                hi = vec2(hi.x.max(c.q.x), hi.y.max(c.q.y));
            }
            outer.push(Outer {
                area,
                lo,
                hi,
                loops: vec![l],
            });
        } else {
            holes.push(l);
        }
    }
    for mut h in holes {
        // The smallest loop that has the hole inside it, on some turn.
        let mut best: Option<(f64, usize, Vec2)> = None;
        for (i, o) in outer.iter().enumerate() {
            if best.is_some_and(|b| b.0 <= o.area) {
                continue;
            }
            let q = h[0].q;
            let first = |k: bool, x: f64, lo: f64| {
                if k {
                    ((lo - x) / TAU).ceil() * TAU
                } else {
                    0.0
                }
            };
            let from = vec2(first(closed[0], q.x, o.lo.x), first(closed[1], q.y, o.lo.y));
            for k in 0..4 {
                let turn = from + vec2((k % 2) as f64, (k / 2) as f64) * TAU;
                if (k % 2 == 1 && !closed[0]) || (k / 2 == 1 && !closed[1]) {
                    continue;
                }
                let p = q + turn;
                let near = p.x >= o.lo.x && p.y >= o.lo.y && p.x <= o.hi.x && p.y <= o.hi.y;
                if near && surrounds(&o.loops[0], p) {
                    best = Some((o.area, i, turn));
                    break;
                }
            }
        }
        match best {
            Some((_, i, turn)) => {
                h.iter_mut().for_each(|c| c.q += turn);
                outer[i].loops.push(h);
            }
            None => round.push(h),
        }
    }
    (outer.into_iter().map(|o| o.loops).collect(), round)
}

/// Whether a point is inside a loop in the plane.
fn surrounds(l: &[Corner], p: Vec2) -> bool {
    let mut inside = false;
    for (i, c) in l.iter().enumerate() {
        let (a, b) = (c.q, l[(i + 1) % l.len()].q);
        if (a.y > p.y) != (b.y > p.y) {
            let left = orient2d(a, b, p) > 0.0;
            inside ^= left == (b.y > a.y);
        }
    }
    inside
}

/// A face while it is cut open.
struct Seam<'a, 'b, 'c> {
    sheet: &'c mut Sheet<'a, 'b>,
    bends: &'c Bends,
    lim: &'c Limits,
}

impl Cutter for Seam<'_, '_, '_> {
    fn make(&mut self, q: Vec2) -> Corner {
        self.sheet.make(q)
    }
    fn room(&mut self, n: usize) -> Result<(), Tangled> {
        self.sheet.part.room(n)
    }

    /// The points along a cut stay as they are when the triangles beside it are
    /// improved, so it needs some room below the limit. A triangle with two equal
    /// corners is as far from the surface as its long side.
    fn long(&self, a: &Corner, b: &Corner) -> bool {
        let look = Look {
            srf: self.sheet.srf,
            map: self.sheet.map,
            bends: self.bends,
            effort: &Effort::new(0),
        };
        let [a, b] = [a, b].map(|c| Stop {
            spot: self.sheet.spot(c),
            q: c.q,
            cell: self.bends.cell_of(c.q),
        });
        let most = 0.75 * self.lim.height;
        look.inside([&a, &b, &b], most) > most
    }
}

/// What is known about a corner.
struct Place {
    spot: Spot,
    bend: Bend,
    cell: [u16; 2],
    /// Set at a pole, where the parameter along the row says nothing. True when
    /// that is `x`, false when it is `y`.
    pole: Option<bool>,
}

struct FreeSkin<'a, 'b, 'c> {
    sheet: &'c mut Sheet<'a, 'b>,
    look: Look<'c>,
    corners: Vec<Corner>,
    places: Vec<Place>,
    limit: f64,
    /// See [`Sheet::room`]. What is told about heights leaves it out.
    room: f64,
    straight: bool,
}

impl FreeSkin<'_, '_, '_> {
    /// How much more is allowed for these corners.
    fn room(&self, c: &[u32]) -> f64 {
        let rim = |i: &u32| (self.corners[*i as usize].id as usize) < self.sheet.sh.pos.len();
        if self.room > 0.0 && c.iter().any(rim) { self.room } else { 0.0 }
    }

    /// The parameters of a corner as seen from others. A pole lies in the
    /// direction of whatever it is joined to.
    fn seen(&self, a: u32, from: Vec2) -> Vec2 {
        let q = self.corners[a as usize].q;
        match self.places[a as usize].pole {
            None => q,
            Some(true) => vec2(from.x, q.y),
            Some(false) => vec2(q.x, from.y),
        }
    }

    /// A corner as seen from a place with the parameters `from`.
    fn stop(&self, a: u32, from: Vec2) -> Stop {
        let place = &self.places[a as usize];
        let q = self.seen(a, from);
        let mut spot = place.spot;
        let mut cell = place.cell;
        if place.pole.is_some() {
            spot = Spot {
                p: spot.p,
                ..self.sheet.end(q)
            };
            cell = self.look.bends.cell_of(q);
        }
        Stop { spot, q, cell }
    }
}

impl Skin for FreeSkin<'_, '_, '_> {
    fn gap(&self, a: u32, b: u32) -> f64 {
        let (x, y) = (&self.places[a as usize], &self.places[b as usize]);
        let pole = [x, y].map(|x| x.pole.is_some());
        if pole != [false; 2] && self.straight || pole == [true; 2] && x.spot.p == y.spot.p {
            return 0.0;
        }
        let q = |i: u32| self.corners[i as usize].q;
        let (s, t) = (self.stop(a, q(b)), self.stop(b, q(a)));
        let g = self.look.over(&s, &t);
        let room = self.room(&[a, b]);
        let limit = self.limit + room;
        // The height in the middle says more about the triangles beside it, but
        // it is only right as long as the edge is within the limit.
        let high = if g.most > limit {
            // The surface may be closer than along its normal. A triangle with two
            // equal corners is as far from it as the edge.
            let bound = if g.most < 1.1 * limit { self.look.inside([&s, &t, &t], limit) } else { f64::INFINITY };
            // Over an edge of the boundary this is what the triangles beside it
            // have to keep to, and they are a little higher.
            if bound <= limit { bound } else { 1.02 * g.most }
        } else if self.straight {
            g.most
        } else {
            g.mid.abs()
        };
        (high - room).max(0.0).copysign(g.mid)
    }

    fn inside(&self, c: [u32; 3], g: [f64; 3]) -> f64 {
        // Two corners at the same pole leave only an edge of the triangle, and
        // the gap over that is known. As a triangle it would get points in its
        // middle, far from any that the surface needs.
        let at = |k: usize| &self.places[c[k % 3] as usize];
        if (0..3).any(|k| at(k).pole.is_some() && at(k + 1).pole.is_some() && at(k).spot.p == at(k + 1).spot.p) {
            return 0.0;
        }
        let q = |k: usize| self.corners[c[k] as usize].q;
        let s = [0, 1, 2].map(|k| self.stop(c[k], (q((k + 1) % 3) + q((k + 2) % 3)) * 0.5));
        let room = self.room(&c);
        let high = self.look.inside([&s[0], &s[1], &s[2]], self.limit.max(largest(g)) + room);
        (high - room).max(0.0)
    }

    fn tilted(&self, t: [u32; 3]) -> bool {
        if self.straight {
            return false;
        }
        let c = t.map(|i| &self.places[i as usize]);
        if c.iter().all(|c| c.pole.is_none()) {
            return tilted(c.map(|c| &c.spot));
        }
        if c[0].spot.p == c[1].spot.p || c[1].spot.p == c[2].spot.p || c[2].spot.p == c[0].spot.p {
            return false;
        }
        // The normal at a pole depends on where one comes from.
        let q = |k: usize| self.corners[t[k % 3] as usize].q;
        let c = [0, 1, 2].map(|k| match c[k].pole {
            None => c[k].spot,
            Some(_) => {
                let from = (q(k + 1) + q(k + 2)) * 0.5;
                Spot {
                    p: c[k].spot.p,
                    ..self.sheet.end(self.seen(t[k], from))
                }
            }
        });
        tilted([&c[0], &c[1], &c[2]])
    }

    fn turn(&self, a: u32, b: u32) -> f64 {
        let n = |i: u32| self.places[i as usize].spot.n;
        n(a).dist(n(b))
    }

    fn between(&self, e: [u32; 2], q: [Vec2; 2]) -> Vec2 {
        self.look.between(&self.stop(e[0], q[1]), &self.stop(e[1], q[0]))
    }

    fn middle(&self, t: [u32; 3], _: [Vec2; 3]) -> Vec2 {
        let q = |k: usize| self.corners[t[k] as usize].q;
        let s = [0, 1, 2].map(|k| self.stop(t[k], (q((k + 1) % 3) + q((k + 2) % 3)) * 0.5));
        self.look.centre([&s[0], &s[1], &s[2]])
    }

    fn room(&mut self) -> bool {
        self.sheet.part.spent = self.look.effort.spent();
        !self.sheet.part.spent && self.sheet.part.room(1).is_ok()
    }

    fn made(&mut self, q: Vec2) {
        let c = self.sheet.make(q);
        self.places.push(self.sheet.place(&c, self.look.bends));
        self.corners.push(c);
    }

    #[inline]
    fn measure(&self, around: [u32; 4], _: f64) -> [f64; 3] {
        let sum = around.iter().fold([0f64; 3], |s, &i| {
            let b = &self.places[i as usize].bend;
            [s[0] + b.xx, s[1] + b.xy, s[2] + b.yy]
        });
        let a = sum[0].max(1e-300).sqrt();
        let b = sum[1] / a;
        [a, b, (sum[2] - b * b).max(1e-300).sqrt()]
    }
}
