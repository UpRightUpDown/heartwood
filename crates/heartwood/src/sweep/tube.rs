//! The walls of a sweep along a path or a helix, from station to station.

use super::apart::{self, Lid, Open, Patch, Sheet, Tag};
use super::carrier::{self, Wall};
use super::grid::{End, Grid, Shape};
use super::motion::{Stand, Stretch, stand};
use super::onward;
use super::path::PathError;
use super::profile::{Segment, Wire, perp};
use super::section::{Cut, arc, line};
use super::{SweepError, limits, spline};
use crate::geom::Curve;
use crate::geom::nurbs::{Hom, NurbsCurve};
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Point, Vec2, Vec3};
use crate::topo::{Body, EdgeGeom};
use std::borrow::Cow;
use std::sync::Arc;

/// How the profile gets from one stop to the next.
pub(super) enum Course {
    /// Straight ahead along `f.z`. The sections at both ends may be slanted, with
    /// these slopes.
    Line { f: Frame, long: f64, slopes: [Vec2; 2] },
    /// A turn about an axis square to the path.
    Bend { axle: Axle, axis: (Point, Vec3), angle: f64 },
    /// Anything else, as pieces of one degree that follow each other smoothly.
    Free(Vec<Stretch>),
}

/// The axis of a bend, seen from the profile.
#[derive(Clone, Copy)]
pub(super) struct Axle {
    /// The frame that [`carrier::revolved`] asks for.
    pub f: Frame,
    /// The way from the axis to the path, and the unit vectors along it and along
    /// the axis.
    out: Vec2,
    x: Vec2,
    y: Vec2,
}

impl Axle {
    /// For a path that comes through the origin of `f`, about the centre `c`.
    pub fn new(f: &Frame, c: Point) -> Axle {
        let away = f.o - c;
        let out = vec2(away.dot(f.x), away.dot(f.y));
        let x = out / out.norm();
        let y = perp(x);
        let dir = |d: Vec2| f.x * d.x + f.y * d.y;
        Axle { f: Frame { o: f.o - dir(out), x: dir(x), y: dir(y), z: f.z }, out, x, y }
    }
    /// The segment with the axis at `x = 0`.
    pub fn segment(&self, s: &Segment) -> Segment {
        s.seen_from(-self.out, self.x, self.y)
    }
    fn at(&self, p: Vec2) -> Vec2 {
        let p = p + self.out;
        vec2(p.dot(self.x), p.dot(self.y))
    }
}

/// Where one layer of walls ends and the next one begins.
pub(super) struct Stop<'a> {
    pub cut: Cut,
    /// The profile, as large as it is there.
    pub segs: Cow<'a, [Segment]>,
    pub size: f64,
}

impl<'a> Stop<'a> {
    pub fn new(cut: Cut, segs: &'a [Segment], size: f64) -> Stop<'a> {
        let segs = if size == 1.0 {
            Cow::Borrowed(segs)
        } else {
            Cow::Owned(segs.iter().map(|s| s.scaled(size)).collect())
        };
        Stop { cut, segs, size }
    }
}

/// A profile swept from stop to stop. A closed sweep has as many stops as
/// layers, an open one ends with one more.
pub(super) struct Tube<'a> {
    pub segs: &'a [Segment],
    pub wires: &'a [Wire],
    pub stops: Vec<Stop<'a>>,
    /// Each with the number of the piece of the path that it belongs to.
    pub layers: Vec<(Course, u32)>,
    pub closed: bool,
}

/// The rows of a wall or of an edge along a course, with their knots.
pub(super) fn rows(course: &[Stretch], flat: &[[f64; 3]]) -> (usize, Vec<f64>, Vec<Vec<Hom>>) {
    let n = course[0].degree();
    let mut knots = vec![0.0; n + 1];
    let mut rows: Vec<Vec<Hom>> = Vec::with_capacity(n * course.len() + 1);
    let mut t = 0.0;
    for (i, s) in course.iter().enumerate() {
        rows.extend(s.rows(flat).skip(usize::from(i > 0)));
        t += s.long;
        knots.extend(std::iter::repeat_n(t, n));
    }
    knots.push(t);
    (n, knots, rows)
}

impl Tube<'_> {
    fn stop_after(&self, i: usize) -> &Stop<'_> {
        &self.stops[(i + 1) % self.stops.len()]
    }

    /// Puts the end of a closed sweep where it began, from where it is only
    /// rounding away.
    pub fn join(&mut self) {
        let first = &self.stops[0];
        let s = stand(&first.cut.f, first.size);
        if let Some((Course::Free(all), _)) = self.layers.last_mut()
            && let Some(last) = all.last_mut()
        {
            let i = last.degree();
            let w = last.w[i];
            (last.o.0[i], last.a.0[i], last.b.0[i]) = (s.o * w, s.a * w, s.b * w);
        }
    }

    /// The surfaces, layer after layer.
    pub fn walls(&self) -> Result<Vec<Wall>, SweepError> {
        let mut out: Vec<Wall> = Vec::with_capacity(self.layers.len() * self.segs.len());
        for (i, (course, _)) in self.layers.iter().enumerate() {
            for (k, s) in self.segs.iter().enumerate() {
                out.push(match course {
                    Course::Line { f, long, slopes: [g0, g1] } => {
                        // Slanted ends reach beyond the path.
                        let far = |g: Vec2, side: f64| s.farthest(g * side).dot(g);
                        let along = (far(*g0, -1.0), long + far(*g1, 1.0));
                        carrier::extruded(s, f, f.z, along)?
                    }
                    Course::Bend { axle, .. } => carrier::revolved(&axle.segment(s), &axle.f)?,
                    Course::Free(all) => {
                        let ends = [&self.stops[i], self.stop_after(i)];
                        self.free_wall(k, ends, all)?
                    }
                });
            }
        }
        Ok(out)
    }

    fn free_wall(&self, k: usize, ends: [&Stop; 2], all: &[Stretch]) -> Result<Wall, SweepError> {
        let like = spline::lifted(&self.segs[k], &Cut::square(Frame::WORLD));
        let flat: Vec<[f64; 3]> =
            like.control_points().iter().map(|h| [h[0], h[1], h[3]]).collect();
        let (degree, knots, rows) = rows(all, &flat);
        if let [low, high] = &rows[..] {
            let ends = ends.map(|e| Some((&e.cut, &e.segs[k])));
            if let Some(w) = carrier::between(ends, [None; 2], [low, high]) {
                return w;
            }
        }
        match carrier::flat(&rows) {
            Some(w) => Ok(w),
            None => carrier::free(&like, (degree, knots), &rows),
        }
    }

    /// The edge along the start of segment `k` through layer `i`.
    fn post(&self, i: usize, k: usize, p: Point, q: Point) -> EdgeGeom {
        let a = self.segs[k].a;
        match &self.layers[i].0 {
            Course::Line { .. } => line(p, q),
            Course::Bend { axle, angle, .. } => {
                let (at, f) = (axle.at(a), &axle.f);
                // From the axis outwards, then on along the path.
                let g = Frame { o: f.o + f.y * at.y, x: f.x, y: f.z, z: f.x.cross(f.z) };
                arc(g, at.x, *angle, p, q)
            }
            Course::Free(all) => {
                let (degree, knots, rows) = rows(all, &[[a.x, a.y, 1.0]]);
                if degree == 1 && rows.len() == 2 {
                    return line(p, q);
                }
                let c = NurbsCurve::from_homogeneous(degree, knots, rows.concat())
                    .expect("the edge of a surface is a curve");
                let (t0, t1) = c.domain();
                EdgeGeom::new(Curve::Nurbs(Arc::new(c)), t0, t1)
            }
        }
    }

    pub fn assemble(&self, walls: Vec<Wall>, size: f64) -> Body {
        let rings: Vec<bool> = self.segs.iter().map(|s| s.is_ring()).collect();
        let ends = if self.closed {
            [End::Joined; 2]
        } else {
            [0, self.layers.len()].map(|j| End::Cap(self.stops[j].cut.plane()))
        };
        let grid = Grid { wires: self.wires, walls, ends, size };
        let curves = Shape {
            corner: |j: usize, k: usize| self.stops[j].cut.at(self.stops[j].segs[k].a),
            rim: |j: usize, k: usize, p, q| self.stops[j].cut.edge(&self.stops[j].segs[k], p, q),
            post: |i: usize, k: usize, p, q| self.post(i, k, p, q),
        };
        grid.assemble(&rings, &curves)
    }

    /// All layers from `first` on as polynomial motions, with their numbers. The
    /// ones of a closed sweep go on from the start again.
    fn courses(&self, first: usize) -> Vec<(usize, Cow<'_, [Stretch]>)> {
        let m = self.layers.len();
        (first..first + m)
            .map(|i| {
                let i = i % m;
                let whole = match &self.layers[i].0 {
                    Course::Free(all) => Cow::Borrowed(&all[..]),
                    Course::Line { long, .. } => {
                        let ends = [&self.stops[i], self.stop_after(i)].map(|s| {
                            let along = |x, y| s.cut.dir(vec2(x, y));
                            Stand { o: s.cut.f.o, a: along(1.0, 0.0), b: along(0.0, 1.0) }
                        });
                        Cow::Owned(vec![Stretch::straight(&ends[0], &ends[1], *long)])
                    }
                    Course::Bend { axis, angle, .. } => {
                        let n = (angle / 0.5).ceil().max(1.0) as usize;
                        let mut s = stand(&self.stops[i].cut.f, 1.0);
                        let part = |_| {
                            let t = Stretch::turn(&s, *axis, angle / n as f64);
                            s = Stand { o: t.o.0[2], a: t.a.0[2], b: t.b.0[2] };
                            t
                        };
                        Cow::Owned((0..n).map(part).collect())
                    }
                };
                (i, whole)
            })
            .collect()
    }

    /// Proves that the walls meet only at their borders. The error names the pieces of
    /// the path whose walls may meet.
    pub fn prove(&self) -> Result<(), PathError> {
        let nets: Vec<_> = self.segs.iter().map(spline::nets_of).collect();
        let m = self.layers.len();
        // The proof begins where the section is square to the sweep.
        let square = |j: &usize| self.stops[*j].cut.is_square();
        let first = if self.closed { (0..m).find(square).unwrap_or(0) } else { 0 };
        let courses = self.courses(first);
        // Which layer each stretch belongs to.
        let all: Vec<(usize, &Stretch)> =
            courses.iter().flat_map(|(i, c)| c.iter().map(|s| (*i, s))).collect();
        let walls = |(i, s): (usize, &Stretch), w: &Wire| -> Vec<Patch> {
            let patch = |k: usize, net: &[[f64; 3]]| Patch {
                tag: Tag { column: k as u32, layer: i as u32 },
                degree: [net.len() - 1, s.degree()],
                net: s.rows(net).flatten().collect(),
            };
            w.range().flat_map(|k| nets[k].iter().map(move |net| patch(k, net))).collect()
        };
        let named = |e: Open| {
            let [a, b] = [e.walls.0, e.walls.1].map(|t| self.layers[t.layer as usize].1);
            let kind = if e.gave_up { PathError::NotProved } else { PathError::Contact };
            kind(a.min(b), a.max(b))
        };
        let lid = |j: usize, touch: [bool; 2]| {
            let s = &self.stops[j];
            Lid { plane: s.cut.f, segs: &s.segs, wires: self.wires, touch }
        };
        let mut flat = Aabb::EMPTY;
        self.segs.iter().for_each(|s| flat = flat.union(s.bounds()));
        let (p, q) = (flat.min, flat.max);
        let corners = [vec2(p.x, p.y), vec2(q.x, p.y), vec2(p.x, q.y), vec2(q.x, q.y)];
        let ways: Vec<&Stretch> = all.iter().map(|s| s.1).collect();
        // Sections that leave each other at a slant settle a pair of walls only when the
        // walls are far enough from each other across that slant.
        let size = self.stops.iter().map(|s| s.size).fold(f64::INFINITY, f64::min);
        let slim: Vec<Segment> =
            self.segs.iter().map(|s| s.scaled(size * onward::STEEPEST)).collect();
        let open = match limits::still_a_profile(&slim, self.wires) {
            Ok(()) => onward::unsettled(&ways, &corners, self.closed),
            Err(_) => None,
        };
        if let Some(open) = open {
            if open.is_empty() {
                return Ok(());
            }
            let mut used: Vec<usize> = open.iter().flatten().copied().collect();
            used.sort_unstable();
            used.dedup();
            let at = |i: usize| used.partition_point(|&u| u < i);
            let pairs: Vec<[usize; 2]> = open.iter().map(|p| p.map(at)).collect();
            let group = |&i: &usize| self.wires.iter().flat_map(|w| walls(all[i], w)).collect();
            let ends = [(0, 0), (all.len() - 1, m)].into_iter();
            let lids: Vec<(usize, Lid)> = ends
                .filter(|(i, _)| !self.closed && used.contains(i))
                .map(|(i, j)| (at(i), lid(j, [false; 2])))
                .collect();
            return apart::clear_pairs(used.iter().map(group).collect(), &pairs, &lids)
                .map_err(named);
        }
        let sheet = |w: &Wire| Sheet {
            around: w.range().map(|k| nets[k].len()).sum(),
            closed: self.closed,
            apex: [false; 2],
            patches: all.iter().flat_map(|&s| walls(s, w)).collect(),
        };
        let sheets: Vec<Sheet> = self.wires.iter().map(sheet).collect();
        let lids = if self.closed {
            vec![lid(first, [true, true])]
        } else {
            vec![lid(0, [true, false]), lid(m, [false, true])]
        };
        apart::clear(sheets, &lids).map_err(named)
    }
}
