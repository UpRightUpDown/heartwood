//! Profiles moved along a path.

use super::path::{Path, PathError, Piece};
use super::profile::{EXACT, Profile, Segment, Shape, Wire, perp, reverse};
use super::section::{Cut, Rim, arc, corners, fin, line};
use super::{SweepError, carrier, contact, revolve, section};
use crate::TOL;
use crate::geom::Surface;
use crate::math::vec::vec2;
use crate::math::{Frame, Point, Transform, Vec2, Vec3};
use crate::topo::{Body, EdgeGeom, EdgeId, Fin};
use smallvec::SmallVec;
use std::f64::consts::PI;
use std::sync::Arc;

/// Moves a profile along a path that starts in its plane and square to it. The
/// profile stays where it was drawn and moves with the path like a rigid body,
/// without turning about it.
///
/// Lines sweep like extrusions and arcs like turns. Where two lines meet at an
/// angle, both are cut on the plane halfway between them. A closed path gives a
/// ring without ends.
///
/// The sweep is refused when the profile reaches across the axis of a bend, or
/// when the sweep would run into itself further along. Coming closer than about
/// a five thousandth of the size of the profile counts as well.
pub fn pipe(p: &Profile, path: &Path) -> Result<Body, SweepError> {
    let (pieces, closed) = path.pieces()?;
    let (names, pieces): (Vec<u32>, Vec<Piece>) = pieces.into_iter().map(|(p, i)| (i, p)).unzip();
    let first = &pieces[0];
    let along = first.directions().0;
    let mut f = p.frame;
    let o = f.to_local(first.a);
    let mut segs: Vec<Segment> = p.segs.clone();
    let mut o = vec2(o.x, o.y);
    if along.dot(f.z) < 0.0 {
        // The path leaves at the back, from where the drawing looks mirrored.
        segs.iter_mut().for_each(|s| *s = s.mirrored());
        p.wires.iter().for_each(|w| reverse(&mut segs[w.range()]));
        f = f.flipped();
        o.y = -o.y;
    }
    // From here on the path runs through the origin of the profile.
    segs.iter_mut().for_each(|s| *s = s.seen_from(o, vec2(1.0, 0.0), vec2(0.0, 1.0)));
    let reach = reach(&segs);
    if along.cross(f.z).norm() * reach.max(1.0) > EXACT || (first.a - f.o).dot(f.z).abs() > TOL {
        return Err(PathError::NotSquare.into());
    }
    let run = Run::new(&segs, pieces, closed, f.x, reach).map_err(|e| rename(e, &names))?;
    if closed && run.pieces.len() == 1 {
        let (turned, axis) = run.about_axis(&segs, 0);
        return revolve::full(&turned, &p.wires, &axis);
    }
    let b = run.assemble(&segs, &p.wires)?;
    match run.runs_into_itself(&segs, &p.wires, reach) {
        Some((i, j)) => Err(PathError::Contact(names[i], names[j]).into()),
        None => Ok(b),
    }
}

/// Puts the number of a piece as it was drawn into an error.
fn rename(e: PathError, names: &[u32]) -> PathError {
    let name = |i: u32| names[i as usize];
    match e {
        PathError::Kink(i) => PathError::Kink(name(i)),
        PathError::TurnsBack(i) => PathError::TurnsBack(name(i)),
        PathError::TooTight(i) => PathError::TooTight(name(i)),
        PathError::TooShort(i) => PathError::TooShort(name(i)),
        e => e,
    }
}

/// How far a profile reaches along `d`, times the length of `d`.
fn support(segs: &[Segment], d: Vec2) -> f64 {
    if d == Vec2::default() {
        return 0.0;
    }
    segs.iter().map(|s| s.farthest(d).dot(d)).fold(f64::NEG_INFINITY, f64::max)
}

/// Radius of a circle about the origin that holds the profile.
fn reach(segs: &[Segment]) -> f64 {
    let far = |s: &Segment| match s.shape {
        super::Shape::Line => s.a.norm(),
        super::Shape::Arc { c, r, .. } if s.is_ring() || s.spans(c) => c.norm() + r,
        super::Shape::Arc { .. } => s.a.norm().max(s.b.norm()),
        super::Shape::Ellipse { c, a, b, .. } => c.norm() + a.max(b),
    };
    segs.iter().map(far).fold(0.0, f64::max)
}

/// The pieces of a path with the place of the profile on each.
struct Run {
    pieces: Vec<Piece>,
    /// The moving frame at the start of each piece, with `z` along the path.
    frames: Vec<Frame>,
    /// The sections between the pieces. A closed path has as many of them as
    /// pieces, an open one ends with one more.
    cuts: Vec<Cut>,
    closed: bool,
}

impl Run {
    fn new(
        segs: &[Segment],
        pieces: Vec<Piece>,
        closed: bool,
        x: Vec3,
        reach: f64,
    ) -> Result<Run, PathError> {
        let m = pieces.len();
        let mut frames: Vec<Frame> = Vec::with_capacity(m);
        let mut cuts = Vec::with_capacity(m + 1);
        // Slope of the last cut of each piece, seen from that piece.
        let mut ends = vec![Vec2::default(); m];
        let mut x = x;
        for i in 0..=m {
            let last = i == m;
            let after = if last && closed { 0 } else { i };
            let before = if i > 0 { Some(i - 1) } else { (closed && m > 1).then(|| m - 1) };
            if last && !closed {
                let p = &pieces[m - 1];
                cuts.push(Cut::square(Frame::from_zx(p.b, p.directions().1, x)));
                break;
            }
            let p = &pieces[after];
            let t = p.directions().0;
            let mut slope = Vec2::default();
            if let Some(j) = before {
                let s = pieces[j].directions().1;
                let k = s.dot(t);
                let smooth = k > 0.0 && s.cross(t).norm() * reach.max(1.0) <= EXACT;
                if !smooth {
                    if p.bend.is_some() || pieces[j].bend.is_some() {
                        return Err(PathError::Kink(after as u32));
                    }
                    if 1.0 + k < 1e-6 {
                        return Err(PathError::TurnsBack(after as u32));
                    }
                    let n = s + t;
                    let slant =
                        |f: &Frame, t: Vec3| vec2(f.x.dot(n), f.y.dot(n)) * (-1.0 / t.dot(n));
                    if i > 0 {
                        let old = Frame::from_zx(p.a, s, x);
                        ends[j] = slant(&old, s);
                        // The smallest rotation that takes one direction to the
                        // other.
                        x = x - n * (x.dot(t) / (1.0 + k));
                    }
                    slope = slant(&Frame::from_zx(p.a, t, x), t);
                }
            }
            let f = Frame::from_zx(p.a, t, x);
            if last {
                // Back at the start. Only round profiles may come back turned.
                let round = |s: &Segment| match s.shape {
                    super::Shape::Arc { c, .. } => s.is_ring() && c.norm() <= EXACT,
                    _ => false,
                };
                if (f.x - frames[0].x).norm() * reach > EXACT && !segs.iter().all(round) {
                    return Err(PathError::Twisted);
                }
                break;
            }
            cuts.push(Cut { f, g: slope });
            frames.push(f);
            if let Some(b) = &p.bend {
                let toward = f.dir_to_local(b.c - p.a).unit();
                if support(segs, vec2(toward.x, toward.y)) >= p.a.dist(b.c) - TOL {
                    return Err(PathError::TooTight(i as u32));
                }
                x = Transform::rotate(Point::ZERO, b.axis, b.angle).dir(f.x);
            } else {
                x = f.x;
            }
        }
        for (i, p) in pieces.iter().enumerate().filter(|(_, p)| p.bend.is_none()) {
            if p.length() - support(segs, cuts[i].g - ends[i]) <= TOL {
                return Err(PathError::TooShort(i as u32));
            }
        }
        Ok(Run { pieces, frames, cuts, closed })
    }

    fn cut_after(&self, i: usize) -> usize {
        if i + 1 == self.cuts.len() { 0 } else { i + 1 }
    }

    /// The profile seen from the axis of a bend, with the frame that
    /// [`carrier::revolved`] asks for.
    fn about_axis(&self, segs: &[Segment], i: usize) -> (Vec<Segment>, Frame) {
        let (p, f) = (&self.pieces[i], &self.frames[i]);
        let b = p.bend.as_ref().expect("the piece is a bend");
        let out = p.a - b.c;
        let e = vec2(out.dot(f.x), out.dot(f.y));
        let r = e.norm();
        let (x, y) = (e / r, perp(e) / r);
        let dir = |d: Vec2| f.x * d.x + f.y * d.y;
        let axis = Frame { o: p.a - dir(e), x: dir(x), y: dir(y), z: f.z };
        (segs.iter().map(|s| s.seen_from(-e, x, y)).collect(), axis)
    }

    fn assemble(&self, segs: &[Segment], wires: &[Wire]) -> Result<Body, SweepError> {
        let (m, n) = (self.pieces.len(), segs.len());
        let mut b = Body::new();
        let mut rims: Vec<Rim> = Vec::with_capacity(self.cuts.len());
        for cut in &self.cuts {
            let verts = corners(&mut b, segs, cut, None);
            rims.push(Rim { verts, edges: vec![EdgeId::NONE; n] });
        }
        // Walls and long edges, piece after piece.
        let mut walls: Vec<carrier::Wall> = Vec::with_capacity(m * n);
        let mut posts: Vec<EdgeId> = Vec::with_capacity(m * n);
        for (i, p) in self.pieces.iter().enumerate() {
            let turned = p.bend.as_ref().map(|b| (self.about_axis(segs, i), b.angle));
            for (k, s) in segs.iter().enumerate() {
                let wall = match &turned {
                    None => carrier::extruded(s, &self.frames[i], self.frames[i].z),
                    Some(((segs, axis), _)) => carrier::revolved(&segs[k], axis),
                };
                walls.push(wall.map_err(|e| SweepError::Unsupported(e, s.id))?);
                if s.is_ring() {
                    posts.push(EdgeId::NONE);
                    continue;
                }
                let v = [rims[i].verts[k], rims[self.cut_after(i)].verts[k]];
                let (from, to) = (b.vertex(v[0]).p, b.vertex(v[1]).p);
                let g = match &turned {
                    None => line(from, to),
                    Some(((segs, axis), angle)) => {
                        let q = segs[k].a;
                        let o = axis.o + axis.y * q.y;
                        // From the axis outwards, then on along the path.
                        let f = Frame { o, x: axis.x, y: axis.z, z: axis.x.cross(axis.z) };
                        arc(f, q.x, *angle, from, to)
                    }
                };
                posts.push(b.add_edge(Arc::new(g), v));
            }
        }
        // Sections where a wall goes on in another surface, and at the ends.
        let size = self.pieces.iter().map(|p| p.length()).sum::<f64>() + reach(segs);
        for j in 0..self.cuts.len() {
            let inner = self.closed || (j > 0 && j < m);
            let before = if j > 0 { j - 1 } else { m - 1 };
            for w in wires {
                for k in w.range() {
                    if inner && one_plane(&walls[before * n + k], &walls[j * n + k], size) {
                        continue;
                    }
                    let (u, v) = (rims[j].verts[k], rims[j].verts[w.next(k)]);
                    let g: EdgeGeom = if segs[k].is_ring() {
                        self.cuts[j].edge(&segs[k], Point::ZERO, Point::ZERO)
                    } else {
                        self.cuts[j].edge(&segs[k], b.vertex(u).p, b.vertex(v).p)
                    };
                    rims[j].edges[k] = b.add_edge(Arc::new(g), [u, v]);
                }
            }
        }
        for w in wires {
            for k in w.range() {
                self.wall_faces(&mut b, &rims, &posts, &walls, n, k, w.next(k));
            }
        }
        if !self.closed {
            rims[0].cap(&mut b, wires, self.cuts[0].plane().flipped(), false);
            rims[m].cap(&mut b, wires, self.cuts[m].plane(), true);
        }
        Ok(b)
    }

    /// The faces over segment `k`, one for each run of pieces without a section
    /// between them. `next` is the segment after it.
    fn wall_faces(
        &self,
        b: &mut Body,
        rims: &[Rim],
        posts: &[EdgeId],
        walls: &[carrier::Wall],
        n: usize,
        k: usize,
        next: usize,
    ) {
        let m = self.pieces.len();
        let post = |i: usize, k: usize| posts[(i % m) * n + k];
        let up = |from: usize, to: usize| (from..to).map(move |i| fin(post(i, next), true));
        let down = |from: usize, to: usize| (from..to).rev().map(move |i| fin(post(i, k), false));
        let Some(first) = (0..m).find(|&i| rims[i].edges[k].is_some()) else {
            // One plane all the way around.
            let loops: [Vec<Fin>; 2] = [up(0, m).collect(), down(0, m).collect()];
            section::wall(b, walls[k].clone(), &[&loops[0], &loops[1]]);
            return;
        };
        let mut from = first;
        while from < first + m {
            let end = |i: usize| rims[if self.closed { i % m } else { i }].edges[k];
            let mut to = from + 1;
            while end(to).is_none() {
                to += 1;
            }
            let over = walls[(from % m) * n + k].clone();
            let (e0, e1) = (fin(end(from), true), fin(end(to), false));
            if posts[k].is_none() {
                section::wall(b, over, &[&[e0], &[e1]]);
            } else {
                let mut around: SmallVec<[Fin; 8]> = SmallVec::new();
                around.push(e0);
                around.extend(up(from, to));
                around.push(e1);
                around.extend(down(from, to));
                section::wall(b, over, &[&around]);
            }
            from = to;
        }
    }

    /// Two pieces whose sweeps overlap or almost touch, if there are any.
    ///
    /// Neighbours cannot overlap where they turn by half a turn at most, since
    /// the section between them separates them. All others must stay clear of
    /// each other. Simple bounds show that for most pairs, and for the rest the
    /// surface of each is searched for points in the other.
    fn runs_into_itself(
        &self,
        segs: &[Segment],
        wires: &[Wire],
        reach: f64,
    ) -> Option<(usize, usize)> {
        let mut parts: Vec<Part> = Vec::with_capacity(self.pieces.len() + 2);
        for (i, p) in self.pieces.iter().enumerate() {
            let (c0, c1) = (&self.cuts[i], &self.cuts[self.cut_after(i)]);
            let (start, end) = ((p.a, c0.plane().z), (p.b, c1.plane().z));
            let f = self.frames[i];
            match &p.bend {
                Some(b) if b.angle > PI => {
                    let (l, r) = (p.part(0.0, 0.5), p.part(0.5, 1.0));
                    let mid = (l.b, l.directions().1);
                    let turn = Transform::rotate(b.c, b.axis, 0.5 * b.angle);
                    let g = Frame { o: r.a, x: turn.dir(f.x), y: turn.dir(f.y), z: mid.1 };
                    parts.push(Part { of: i, piece: l, f, start, end: mid });
                    parts.push(Part { of: i, piece: r, f: g, start: mid, end });
                }
                Some(_) => parts.push(Part { of: i, piece: *p, f, start, end }),
                None => {
                    // Slanted ends reach further than the path.
                    let t = p.directions().0;
                    let piece = Piece {
                        a: p.a - t * (c0.g.norm() * reach),
                        b: p.b + t * (c1.g.norm() * reach),
                        bend: None,
                    };
                    parts.push(Part { of: i, piece, f, start, end });
                }
            }
        }
        let n = parts.len();
        for i in 0..n {
            for j in i + 2..n {
                if self.closed && i == 0 && j == n - 1 {
                    continue;
                }
                let (p, q) = (&parts[i], &parts[j]);
                let clear = apart(&p.piece, &q.piece, 2.0 * reach + TOL)
                    || beyond(&q.piece, p.end, 1.0, reach)
                    || beyond(&p.piece, q.start, -1.0, reach)
                    || p.beside(q, segs)
                    || !(p.enters(q, segs, wires, reach) || q.enters(p, segs, wires, reach));
                if !clear {
                    return Some((p.of, q.of));
                }
            }
        }
        None
    }
}

/// A piece of a sweep that turns by half a turn at most.
struct Part {
    of: usize,
    /// The path, with the overhang of slanted ends.
    piece: Piece,
    /// The moving frame at the start of the piece.
    f: Frame,
    /// Planes through both ends that hold the sweep between them.
    start: (Point, Vec3),
    end: (Point, Vec3),
}

impl Part {
    /// How far a point is outside the planes at the ends, negative between them.
    fn past_ends(&self, p: Point) -> f64 {
        (self.start.0 - p).dot(self.start.1).max((p - self.end.0).dot(self.end.1))
    }

    /// The point of the profile that comes past `p`.
    fn flat(&self, p: Point) -> Vec2 {
        let w = match &self.piece.bend {
            None => p - self.f.o,
            Some(b) => {
                let (out, w) = (self.piece.a - b.c, p - b.c);
                let h = b.axis * w.dot(b.axis);
                out * ((w - h).norm() / out.norm() - 1.0) + h
            }
        };
        vec2(w.dot(self.f.x), w.dot(self.f.y))
    }

    /// Whether a plane separates this part from another one, both straight or
    /// both bent about the same axis. Without this, long runs close to each other
    /// would have to be searched in very small steps.
    fn beside(&self, other: &Part, segs: &[Segment]) -> bool {
        let (p, mut q, mut g) = (&self.piece, other.piece, other.f);
        match (&p.bend, &q.bend) {
            (None, None) => {}
            (Some(b), Some(c))
                if b.axis.cross(c.axis).norm() <= 1e-12
                    && (c.c - b.c).reject(b.axis).norm() <= EXACT =>
            {
                // Seen in a half plane that ends at the axis, where turning
                // about it changes nothing.
                let out = |a: Point| (a - b.c).reject(b.axis).unit();
                let (e, d) = (out(p.a), out(q.a));
                let to = |v: Vec3| e * v.dot(d) + b.axis * v.dot(b.axis);
                q.a = b.c + to(q.a - b.c);
                (g.x, g.y) = (to(g.x), to(g.y));
            }
            _ => return false,
        }
        let straight = p.bend.is_none();
        // The way along `n` that a part takes up.
        let span = |p: &Piece, f: &Frame, n: Vec3| {
            let d = vec2(f.x.dot(n), f.y.dot(n));
            let end = |d: Vec2| {
                // Along a straight part no point of the profile is farther than
                // another.
                let far = segs.iter().filter(|_| d.norm() > 0.0).map(|s| s.farthest(d).dot(d));
                far.reduce(f64::max).unwrap_or(0.0)
            };
            let (a, b) = (p.a.dot(n), if straight { p.b.dot(n) } else { p.a.dot(n) });
            (a.min(b) - end(-d), a.max(b) + end(d))
        };
        let apart = |n: Vec3| {
            let Some(n) = n.try_unit() else { return false };
            let ((a, b), (c, d)) = (span(p, &self.f, n), span(&q, &g, n));
            c - b > TOL + EXACT || a - d > TOL + EXACT
        };
        // Two boxes in space are separated by a wall of one of them or by a plane
        // along both, and two round bars by the way between them.
        let walls = segs.iter().filter(|s| matches!(s.shape, Shape::Line)).map(|s| perp(s.b - s.a));
        let t = p.directions().0;
        apart((q.a - p.a).reject(t))
            || straight && apart(t.cross(q.directions().0))
            || walls.into_iter().any(|n| [&self.f, &g].iter().any(|f| apart(f.x * n.x + f.y * n.y)))
    }

    /// Whether the wall of this part gets into another one, or so close to it
    /// that it is hard to tell.
    ///
    /// The distance from the other part changes no faster than the point it is
    /// measured from. So a patch of the wall is clear when its middle is farther
    /// away than the patch is large, and is cut in half otherwise.
    fn enters(&self, other: &Part, segs: &[Segment], wires: &[Wire], reach: f64) -> bool {
        let finest = 2e-4 * reach;
        let long = match &self.piece.bend {
            None => self.piece.length(),
            Some(b) => (self.piece.a.dist(b.c) + reach) * b.angle,
        };
        let mut todo: Vec<(usize, [f64; 2], [f64; 2])> =
            (0..segs.len()).map(|k| (k, [0.0, 1.0], [0.0, 1.0])).collect();
        while let Some((k, u, v)) = todo.pop() {
            let mid = |r: [f64; 2]| 0.5 * (r[0] + r[1]);
            let q = segs[k].point_at(mid(u));
            let at = self.f.x * q.x + self.f.y * q.y;
            let p = match &self.piece.bend {
                None => self.piece.part(0.0, mid(v)).b + at,
                Some(b) => {
                    let turn = Transform::rotate(b.c, b.axis, b.angle * mid(v));
                    turn.point(self.piece.a + at)
                }
            };
            let wide = 0.5 * (u[1] - u[0]) * segs[k].length();
            let deep = 0.5 * (v[1] - v[0]) * long;
            let size = wide + deep;
            let ends = self.past_ends(p).max(other.past_ends(p));
            if ends > size {
                continue;
            }
            let x = other.flat(p);
            if x.norm() - reach > size {
                continue;
            }
            let off = ends.max(contact::distance(segs, wires, x));
            if off > size + TOL {
                continue;
            }
            if off <= 0.0 || size <= finest {
                return true;
            }
            let halves = |r: [f64; 2]| [[r[0], mid(r)], [mid(r), r[1]]];
            if wide >= deep {
                todo.extend(halves(u).map(|u| (k, u, v)));
            } else {
                todo.extend(halves(v).map(|v| (k, u, v)));
            }
        }
        false
    }
}

/// Whether two walls lie in one plane with the solid on the same side.
fn one_plane(a: &carrier::Wall, b: &carrier::Wall, size: f64) -> bool {
    let ((Surface::Plane(f), _), (Surface::Plane(g), _)) = (a, b) else { return false };
    f.z.dot(g.z) > 0.0
        && f.z.cross(g.z).norm() * size <= EXACT
        && (g.o - f.o).dot(f.z).abs() <= EXACT
}

/// Whether two pieces are farther than `need` from each other everywhere.
fn apart(p: &Piece, q: &Piece, need: f64) -> bool {
    // Middle of a stretch, and a radius around it that holds the stretch.
    let ball = |p: &Piece, a: f64, b: f64| {
        let part = p.part(a, b);
        let mid = p.part(a, 0.5 * (a + b)).b;
        (mid, mid.dist(part.a).max(mid.dist(part.b)))
    };
    let mut todo = vec![((0.0, 1.0), (0.0, 1.0))];
    while let Some((s, t)) = todo.pop() {
        let ((m, r), (n, o)) = (ball(p, s.0, s.1), ball(q, t.0, t.1));
        let d = m.dist(n);
        if d - r - o > need {
            continue;
        }
        if d <= need || r + o <= 1e-3 * need {
            return false;
        }
        let halves = |x: (f64, f64)| {
            let m = 0.5 * (x.0 + x.1);
            [(x.0, m), (m, x.1)]
        };
        if r >= o {
            todo.extend(halves(s).map(|s| (s, t)));
        } else {
            todo.extend(halves(t).map(|t| (s, t)));
        }
    }
    true
}

/// Whether the sweep along a piece stays on one side of a plane: ahead of it for
/// `side = 1`, behind it for `side = -1`.
fn beyond(p: &Piece, (o, n): (Point, Vec3), side: f64, reach: f64) -> bool {
    // A section with direction `t` sticks out by `reach |n x t|`.
    let room = |x: Point, t: Vec3| (x - o).dot(n) * side - reach * n.cross(t).norm();
    let Some(b) = &p.bend else {
        let t = p.directions().0;
        return room(p.a, t) >= 0.0 && room(p.b, t) >= 0.0;
    };
    let steps = 32;
    let half = 0.5 * b.angle / steps as f64;
    let change = half * (p.a.dist(b.c) + reach);
    (0..steps).all(|i| {
        let part = p.part(0.0, (i as f64 + 0.5) / steps as f64);
        room(part.b, part.directions().1) >= change
    })
}
