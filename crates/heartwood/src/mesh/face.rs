//! Triangles of one face.

use super::Samples;
use super::bend::Shape;
use super::cut::{Corner, Cutter, Loop, area2, cut, unroll, winding};
use super::free::mesh_free;
use super::height;
use super::refine::{Net, Skin, largest};
use super::triangulate::{Sweep, Tangled, orient2d};
use crate::geom::curve::arc_step;
use crate::geom::{Curve, Surface};
use crate::math::vec::vec2;
use crate::math::{Frame, HALF_PI, Point, Vec2, Vec3, angle_diff, atan2, powi, sin_cos, sq};
use crate::topo::{Body, Face, FaceId};
use std::f64::consts::TAU;

const NONE: u32 = u32::MAX;

/// What all faces read: the body and its sampled edges.
pub struct Shared<'a> {
    pub body: &'a Body,
    pub edges: &'a [Samples],
    pub pos: &'a [[f64; 3]],
    /// What kind of surface the free-form faces are on, by face number.
    pub shapes: &'a [Shape],
    pub chord: f64,
    pub angle: f64,
}

impl Shared<'_> {
    /// How far the rim of a face may be from its surface.
    pub fn gap(&self, face: &Face) -> f64 {
        if self.body.loose > 0.0 { self.body.places(face).gap } else { 0.0 }
    }
}

/// Triangles of a run of faces. Points of edges have their final numbers,
/// points inside faces follow from `Shared::pos.len()` on.
#[derive(Default)]
pub struct Part {
    pub points: Vec<[f64; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub tri_normals: Vec<[u32; 3]>,
    pub faces: Vec<FaceId>,
    pub bad: Vec<FaceId>,
    /// Faces beside an edge whose steps are too long for them, and the bound
    /// there in parts of the chord height.
    pub wide: Vec<(FaceId, f64)>,
    /// Bound of the distance between the triangles and their surfaces, without
    /// the bad faces.
    pub high: f64,
    /// The most points that there may be here, and whether a face needs more.
    pub most: usize,
    pub full: bool,
    /// Whether the last face took all the work that it may.
    pub spent: bool,
}

/// How much there is of everything in a [`Part`].
#[derive(Clone, Copy)]
struct Mark {
    n: [usize; 4],
    high: f64,
}

impl Part {
    /// A state to go back to with [`Self::truncate`].
    fn mark(&self) -> Mark {
        let n = [
            self.points.len(),
            self.normals.len(),
            self.tris.len(),
            self.tri_normals.len(),
        ];
        Mark { n, high: self.high }
    }
    fn truncate(&mut self, mark: Mark) {
        self.points.truncate(mark.n[0]);
        self.normals.truncate(mark.n[1]);
        self.tris.truncate(mark.n[2]);
        self.tri_normals.truncate(mark.n[3]);
        self.high = mark.high;
    }
    /// Asks for room for `n` more points before they are made. When there is none the
    /// whole mesh is given up, so every later question gets the same answer.
    pub fn room(&mut self, n: usize) -> Result<(), Tangled> {
        if self.full || n > self.left() { Err(self.refuse()) } else { Ok(()) }
    }
    pub fn left(&self) -> usize {
        self.most.saturating_sub(self.points.len())
    }
    pub fn refuse(&mut self) -> Tangled {
        self.full = true;
        Tangled
    }
}

/// Memory that is reused from face to face, and from one call to the next.
#[derive(Default)]
pub struct Work {
    pub sweep: Sweep,
    pub ids: Vec<u32>,
    pub ends: Vec<usize>,
}

impl Work {
    /// Collects the points of the loops, in loop order.
    pub fn collect(&mut self, sh: &Shared, face: &Face) {
        self.ids.clear();
        self.ends.clear();
        for l in &face.loops {
            for fin in l.iter() {
                let s = &sh.edges[fin.edge.0 as usize];
                if fin.fwd {
                    self.ids.push(s.v[0]);
                    self.ids.extend(s.first..s.first + s.n);
                } else {
                    self.ids.push(s.v[1]);
                    self.ids.extend((s.first..s.first + s.n).rev());
                }
            }
            self.ends.push(self.ids.len());
        }
    }

    /// Leaves out loops that are one step there and back. The part they enclose
    /// is thinner than the chord height, and such a hole is closed by the faces
    /// beyond it. Returns how many there were.
    pub fn drop_flat(&mut self) -> usize {
        let (mut from, mut at, mut left) = (0, 0, 0);
        for i in 0..self.ends.len() {
            let to = self.ends[i];
            if to - from > 2 {
                self.ids.copy_within(from..to, at);
                at += to - from;
                self.ends[left] = at;
                left += 1;
            }
            from = to;
        }
        self.ids.truncate(at);
        let dropped = self.ends.len() - left;
        self.ends.truncate(left);
        dropped
    }

    pub fn loops(&self) -> impl Iterator<Item = &[u32]> {
        let mut from = 0;
        self.ends
            .iter()
            .map(move |&to| &self.ids[std::mem::replace(&mut from, to)..to])
    }
}

pub fn arr(p: Point) -> [f64; 3] {
    [p.x, p.y, p.z]
}
pub fn arr32(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}
pub fn vec(p: [f64; 3]) -> Point {
    Vec3::new(p[0], p[1], p[2])
}

/// Appends the triangles of a face. A face that cannot be laid out properly
/// still gets triangles that join its neighbours, and is noted in `part.bad`.
pub fn mesh_face(sh: &Shared, id: FaceId, face: &Face, part: &mut Part, w: &mut Work) {
    let mark = part.mark();
    let mut upright = true;
    let done = match &face.surface {
        Surface::Plane(f) => plane(sh, face, f, part, w),
        Surface::Nurbs(s) => match sh.shapes[id.0 as usize] {
            Shape::Flat => plane(sh, face, s.frame(), part, w),
            shape => {
                // Where a triangle comes out turned over, points inside the
                // face that are closer together almost always help.
                let mut done = Err(Tangled);
                for closer in [1.0, 0.4, 0.16] {
                    part.truncate(mark);
                    part.spent = false;
                    done = mesh_free(sh, face, s, shape, closer, part, w);
                    if done.as_ref().is_ok_and(|d| d.upright) || part.full || part.spent {
                        break;
                    }
                }
                done.map(|d| {
                    upright = d.upright;
                    if d.high > sh.chord * (1.0 + 1e-9) {
                        part.wide.push((id, d.high / sh.chord));
                    }
                })
            }
        },
        s => match walls(sh, face, s, part) {
            Some(()) => Ok(()),
            None => curved(sh, face, s, part, w).map(|ok| upright = ok),
        },
    };
    if done.is_ok() && !upright {
        part.bad.push(id);
        part.high = mark.high;
    }
    if done.is_err() {
        part.truncate(mark);
        fans(sh, face, part, w);
        part.bad.push(id);
    }
    part.faces.resize(part.tris.len(), id);
}

/// A fan over each loop on its own. The fans of holes cancel the part of the
/// outer fan that covers them, so the mesh stays closed and its volume right.
fn fans(sh: &Shared, face: &Face, part: &mut Part, w: &mut Work) {
    w.collect(sh, face);
    for l in w.loops() {
        let n0 = part.normals.len() as u32;
        part.normals.extend(
            l.iter()
                .map(|&i| arr32(face.normal(vec(sh.pos[i as usize])))),
        );
        for i in 1..l.len().saturating_sub(1) {
            let t = [l[0], l[i], l[i + 1]];
            if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                part.tris.push(t);
                part.tri_normals
                    .push([n0, n0 + i as u32, n0 + i as u32 + 1]);
            }
        }
    }
}

fn plane(
    sh: &Shared,
    face: &Face,
    f: &Frame,
    part: &mut Part,
    w: &mut Work,
) -> Result<(), Tangled> {
    w.collect(sh, face);
    // A mirrored first axis makes loops run anticlockwise on either side.
    let (x, z) = if face.sense { (f.x, f.z) } else { (-f.x, -f.z) };
    let flat = |i: u32| {
        let d = vec(sh.pos[i as usize]) - f.o;
        vec2(d.dot(x), d.dot(f.y))
    };
    let normal = part.normals.len() as u32;
    let mut quad = false;
    if let ([a, b, c, d], 1) = (&w.ids[..], w.ends.len()) {
        let q = [a, b, c, d].map(|&i| flat(i));
        let left = |i: usize, j: usize, k: usize| orient2d(q[i], q[j], q[k]) > 0.0;
        if left(0, 1, 2) && left(0, 2, 3) {
            part.tris.extend([[*a, *b, *c], [*a, *c, *d]]);
            quad = true;
        } else if left(0, 1, 3) && left(1, 2, 3) {
            part.tris.extend([[*a, *b, *d], [*b, *c, *d]]);
            quad = true;
        }
    }
    if !quad {
        w.sweep.clear();
        let mut from = 0;
        for &to in &w.ends {
            w.sweep
                .add_loop(w.ids[from..to].iter().map(|&i| (flat(i), i)));
            from = to;
        }
        if w.ends.is_empty() {
            return Err(Tangled);
        }
        w.sweep.triangulate(&mut part.tris)?;
    }
    part.normals.push(arr32(z));
    part.tri_normals.resize(part.tris.len(), [normal; 3]);
    Ok(())
}

/// The side of a round hole or shaft: a cylinder or cone between two circles
/// square to its axis with the same number of points.
fn walls(sh: &Shared, face: &Face, s: &Surface, part: &mut Part) -> Option<()> {
    let (f, sin, cos) = match s {
        Surface::Cylinder { f, .. } => (f, 0.0, 1.0),
        Surface::Cone { f, sin, cos, .. } => (f, *sin, *cos),
        _ => return None,
    };
    let [l0, l1] = &face.loops[..] else {
        return None;
    };
    let ([f0], [f1]) = (&l0[..], &l1[..]) else {
        return None;
    };
    let flip = if face.sense { 1.0 } else { -1.0 };
    let ring = |fin: &crate::topo::Fin| {
        let s = &sh.edges[fin.edge.0 as usize];
        let (o, z, r) = s.circle?;
        if z.cross(f.z).norm2() > 1e-18 {
            return None;
        }
        // Direction in which the points run around the axis, and the loop.
        let turn = z.dot(f.z).signum() * flip;
        let ahead = (turn > 0.0) == fin.fwd;
        let q = vec(sh.pos[s.v[0] as usize]) - f.o;
        let u = flip * atan2(q.dot(f.y), q.dot(f.x));
        Some((s.v[0], s.n + 1, turn > 0.0, ahead, u, o, r))
    };
    let (mut a, mut b) = (ring(f0)?, ring(f1)?);
    if !a.3 {
        std::mem::swap(&mut a, &mut b);
    }
    if !a.3 || b.3 || a.1 != b.1 {
        return None;
    }
    let n = a.1;
    // `b` starts `shift` whole steps and the fraction `rest` ahead of `a`.
    let ahead = (b.4 - a.4) / TAU * n as f64;
    let shift = ahead.round();
    let rest = ahead - shift;
    let shared = rest.abs() < 1e-7;
    let start = (-shift).rem_euclid(n as f64) as u32;
    let index = |k: u32, up: bool| if up || k == 0 { k } else { n - k };

    let na = part.normals.len() as u32;
    for c in &[a, b][..if shared { 1 } else { 2 }] {
        let (k, tilt) = (cos * flip / c.6, f.z * (-sin * flip));
        for i in 0..n {
            let e = vec(sh.pos[(c.0 + i) as usize]) - c.5;
            part.normals.push(arr32(e * k + tilt));
        }
    }
    let step = |k: u32| if k + 1 == n { 0 } else { k + 1 };
    let from = part.tris.len();
    part.tris.resize(from + 2 * n as usize, [0; 3]);
    part.tri_normals.resize(from + 2 * n as usize, [0; 3]);
    let out = part.tris[from..].as_chunks_mut::<2>().0.iter_mut();
    let out = out.zip(part.tri_normals[from..].as_chunks_mut::<2>().0);
    // Corners of the two triangles among the four points of a step, split
    // along the shorter diagonal.
    let k = if rest > 0.0 {
        [[0, 1, 2], [1, 3, 2]]
    } else {
        [[0, 1, 3], [0, 3, 2]]
    };
    let (mut p, mut q, mut j) = (index(0, a.2), index(start, b.2), start);
    for (i, (t, m)) in out.enumerate() {
        j = step(j);
        let (p2, q2) = (index(step(i as u32), a.2), index(j, b.2));
        let v = [a.0 + p, a.0 + p2, b.0 + q, b.0 + q2];
        let w = if shared {
            [p, p2, p, p2]
        } else {
            [p, p2, n + q, n + q2]
        };
        for h in 0..2 {
            t[h] = k[h].map(|c: usize| v[c]);
            m[h] = k[h].map(|c| na + w[c]);
        }
        (p, q) = (p2, q2);
    }
    // An edge turns by one step at most, wherever it leads. Along it the radius
    // of the surface is a mean of the ones at its ends, and with the angle `t`
    // between ends at the radii `p` and `q` the gap grows with both of them. So
    // none is higher than the edges of the wider circle.
    let c = if a.6 >= b.6 { a.0 } else { b.0 };
    let gap = height::edge(s, vec(sh.pos[c as usize]), vec(sh.pos[c as usize + 1]));
    part.high = part.high.max(gap);
    Some(())
}

/// A curved face while it is being meshed. Parameters `q` keep the outside of
/// the face on their left-handed side whatever its sense: `x` is `u`, or `-u`
/// when the outward normal is not the natural one, and `y` is `v`. When `turn`
/// is set `x` is `v` and `y` is minus that.
struct Sheet<'a, 'b> {
    sh: &'a Shared<'a>,
    part: &'b mut Part,
    s: Surface,
    flip: f64,
    turn: bool,
    /// Largest gap that a triangle may have: the chord height, the rounding of the
    /// points, and half as much again as the points on the rim may be off.
    limit: f64,
    /// The part of the chord height that a step may use up on its own, where the
    /// surface bends both ways.
    share: f64,
    /// How far the points on its rim may be from the surface. No triangle next to
    /// them can do better.
    gap: f64,
}

/// Each direction may use up nearly half the chord height. What is left is for
/// the curvature that changes on the way.
const SHARE: f64 = 0.48;

/// A row of points around the surface: between which heights it runs, and its
/// longest step.
#[derive(Clone, Copy)]
struct Span {
    y: [f64; 2],
    step: f64,
}

impl Span {
    fn of(row: &[Corner]) -> Span {
        let (a, b) = heights(row);
        let step = |i: usize| angle_diff(row[(i + 1) % row.len()].q.x, row[i].q.x).abs();
        Span {
            y: [a, b],
            step: (0..row.len()).map(step).fold(0.0, f64::max),
        }
    }
    /// A level row of `n` even steps.
    fn even(y: f64, n: usize) -> Span {
        Span { y: [y; 2], step: TAU / n as f64 }
    }
    /// Whether all points are at one height but for rounding.
    fn level(&self) -> bool {
        self.y[1] - self.y[0] <= 1e-12
    }
}

impl Sheet<'_, '_> {
    /// Bound of the distance between the surface and a triangle.
    fn height(&self, t: [&Corner; 3]) -> f64 {
        let t = t.map(|c| self.pos(c.id));
        let e = [0, 1, 2].map(|k| height::edge(&self.s, t[k], t[(k + 1) % 3]));
        let e = largest(e);
        e.max(height::inside(&self.s, t, self.limit.max(e)))
    }
    /// Notes how high a triangle may be. The bounds take its corners to be on the
    /// surface, so what they can be off comes on top.
    fn note(&mut self, high: f64) {
        self.part.high = self.part.high.max(high + self.gap);
    }

    /// Distance from the axis and height along it.
    fn place(&self, y: f64) -> Vec2 {
        let (s, c) = sin_cos(y);
        match &self.s {
            Surface::Sphere { r, .. } => vec2(r * c, r * s),
            Surface::Torus { major, minor, .. } => vec2(major + minor * c, minor * s),
            Surface::Cone { r, sin, .. } => vec2(r + sin * y, 0.0),
            _ => unreachable!("only for surfaces with a radius that changes"),
        }
    }

    /// Bound for all triangles with corners between two values of `y` and within
    /// the step `turn` of `x`.
    fn window(&self, y: [f64; 2], turn: f64) -> f64 {
        if let (true, Surface::Torus { major, minor, .. }) = (self.turn, &self.s) {
            let along = 2.0 * minor * sin_cos(0.5 * turn.min(2.0 * HALF_PI)).0;
            return height::window(&self.s, [major - minor, major + minor], along, y[1] - y[0]);
        }
        let (a, b) = (self.place(y[0]), self.place(y[1]));
        let mut rho = [a.x.min(b.x), a.x.max(b.x)];
        // The widest and the narrowest place, where they lie between.
        let has = |at: f64| ((y[1] - at) / TAU).floor() > ((y[0] - at) / TAU).floor();
        if has(0.0) {
            rho[1] = self.place(0.0).x;
        }
        if has(2.0 * HALF_PI) {
            rho[0] = self.place(2.0 * HALF_PI).x;
        }
        let along = if y[1] - y[0] > 2.0 * HALF_PI { f64::INFINITY } else { (a - b).norm() };
        height::window(&self.s, rho, along, turn)
    }

    /// Bound for all triangles that [`Self::strip`] makes between two rows, if
    /// there is a quick one. It always goes on with the row that is behind, so
    /// the two corners it joins are never further apart than half a step of each
    /// row together.
    fn between(&self, a: &Span, b: &Span) -> f64 {
        if let Surface::Cylinder { r, .. } = &self.s {
            return 2.0 * r * sq(sin_cos(0.25 * a.step.max(b.step)).0);
        }
        if matches!(self.s, Surface::Cone { .. }) && !(a.level() && b.level()) {
            return f64::INFINITY;
        }
        if self.turn || !(a.level() && b.level()) {
            let y = [a.y[0].min(b.y[0]), a.y[1].max(b.y[1])];
            return self.window(y, a.step.max(b.step));
        }
        let (p, q) = (self.place(a.y[0]), self.place(b.y[0]));
        let (apart, lean) = ((p - q).norm(), 0.5 * (a.step + b.step));
        height::level(&self.s, [p.x, q.x], apart, a.step, lean)
            .max(height::level(&self.s, [q.x, p.x], apart, b.step, lean))
    }

    fn to_uv(&self, q: Vec2) -> Vec2 {
        if self.turn {
            vec2(-self.flip * q.y, q.x)
        } else {
            vec2(self.flip * q.x, q.y)
        }
    }
    fn of_uv(&self, uv: Vec2) -> Vec2 {
        if self.turn {
            vec2(uv.y, -self.flip * uv.x)
        } else {
            vec2(self.flip * uv.x, uv.y)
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
    fn normal(&mut self, n: Vec3) -> u32 {
        self.part.normals.push(arr32(n * self.flip));
        self.part.normals.len() as u32 - 1
    }
    fn corner(&mut self, id: u32) -> Corner {
        let p = self.pos(id);
        let normal = self.normal(self.s.normal(p));
        Corner {
            id,
            normal,
            q: self.of_uv(self.s.invert(p)),
        }
    }
    fn make(&mut self, q: Vec2) -> Corner {
        let p = self.s.eval(self.to_uv(q));
        let id = (self.sh.pos.len() + self.part.points.len()) as u32;
        self.part.points.push(arr(p));
        let normal = self.normal(self.s.normal(p));
        Corner { id, normal, q }
    }
    fn emit(&mut self, t: [&Corner; 3]) {
        let [a, b, c] = t.map(|c| c.id);
        // Copies of one point collapse to an edge that needs no triangle.
        if a != b && b != c && c != a {
            self.part.tris.push([a, b, c]);
            self.part.tri_normals.push(t.map(|c| c.normal));
        }
    }

    /// Whether a triangle faces the same way as the surface. One next to an
    /// edge may not when the face is thinner there than the chord height.
    fn upright(&self, t: [&Corner; 3]) -> bool {
        let [a, b, c] = t.map(|c| self.pos(c.id));
        let n = (b - a).cross(c - a);
        let long = a.dist2(b).max(b.dist2(c)).max(c.dist2(a));
        n.norm() <= 1e-10 * long || n.dot(self.s.normal((a + b + c) / 3.0)) * self.flip > 0.0
    }

    /// Triangles between two rows of points that run around the surface, both
    /// towards growing `x`, with `lo` on the side of smaller `y`. With `checked`
    /// each one has to face the right way. Without it the caller also has a
    /// bound for all of them.
    fn strip(&mut self, lo: &[Corner], hi: &[Corner], checked: bool) -> Result<(), Tangled> {
        let (n, m) = (lo.len(), hi.len());
        let mut most = 0.0f64;
        let mut each = false;
        if checked {
            most = self.between(&Span::of(lo), &Span::of(hi));
            if most > self.limit {
                (each, most) = (true, 0.0);
            }
        }
        let x0 = lo[0].q.x;
        let gap = |c: &Corner| angle_diff(c.q.x, x0);
        let first = (0..m)
            .min_by(|&i, &j| gap(&hi[i]).abs().total_cmp(&gap(&hi[j]).abs()))
            .unwrap();
        // The same rows as endless rows in the plane.
        let turns = |i: usize, n: usize| (i / n) as f64 * TAU;
        let base = x0 + gap(&hi[first]);
        let low = |i: usize| vec2(x0 + around(lo[i % n].q.x - x0) + turns(i, n), lo[i % n].q.y);
        let high = |j: usize| {
            let q = hi[(first + j) % m].q;
            vec2(base + around(q.x - hi[first].q.x) + turns(j, m), q.y)
        };
        let (mut i, mut j) = (0, 0);
        let (mut a, mut b) = (low(0), high(0));
        while i < n || j < m {
            let (a2, b2) = (low(i + 1), high(j + 1));
            let (p, q) = (&lo[i % n], &hi[(first + j) % m]);
            if j == m || (i < n && a.x + a2.x <= b.x + b2.x) {
                let t = [p, &lo[(i + 1) % n], q];
                if checked && !(orient2d(a, a2, b) > 0.0 && self.upright(t)) {
                    return Err(Tangled);
                }
                if each {
                    most = most.max(self.height(t));
                }
                self.emit(t);
                (i, a) = (i + 1, a2);
            } else {
                let t = [p, &hi[(first + j + 1) % m], q];
                if checked && !(orient2d(a, b2, b) > 0.0 && self.upright(t)) {
                    return Err(Tangled);
                }
                if each {
                    most = most.max(self.height(t));
                }
                self.emit(t);
                (j, b) = (j + 1, b2);
            }
        }
        if most > self.limit {
            return Err(Tangled);
        }
        self.note(most);
        Ok(())
    }

    /// Triangles between a row and a single point beyond it, which is a pole or
    /// the tip of a cone.
    fn tip(&mut self, row: &[Corner], point: Vec2, above: bool) -> Result<(), Tangled> {
        let end = self.make(vec2(row[0].q.x, point.y));
        // On a cone the edges to the tip lie in the surface. On a sphere all
        // triangles are the same if the row is level and its steps are even.
        let span = Span::of(row);
        let gap = |sheet: &Self, i: usize| sheet.height([&row[i], &row[(i + 1) % row.len()], &end]);
        let mut most = f64::INFINITY;
        if span.level() {
            let p = self.place(span.y[0]);
            most = match &self.s {
                Surface::Sphere { r, .. } => {
                    let apart = (p - vec2(0.0, r.copysign(point.y))).norm();
                    height::level(&self.s, [p.x, 0.0], apart, span.step, span.step)
                }
                s => height::level(s, [p.x; 2], 0.0, span.step, 0.0),
            };
        }
        if most > self.limit {
            most = (0..row.len()).map(|i| gap(self, i)).fold(0.0, f64::max);
        }
        if most > self.limit {
            return Err(Tangled);
        }
        self.note(most);
        let cone = matches!(self.s, Surface::Cone { .. });
        for i in 0..row.len() {
            let (a, b) = (&row[i], &row[(i + 1) % row.len()]);
            let mut end = end;
            if cone {
                // The normal of the ruling in the middle of the triangle.
                let x = a.q.x + 0.5 * angle_diff(b.q.x, a.q.x);
                let p = self.s.eval(self.to_uv(vec2(x, point.y + 1.0)));
                end.normal = self.normal(self.s.normal(p));
            }
            self.emit(if above { [a, b, &end] } else { [b, a, &end] });
        }
        Ok(())
    }

    /// A row of new points around the surface.
    fn row(&mut self, x0: f64, y: f64, n: usize) -> Result<Vec<Corner>, Tangled> {
        self.part.room(n)?;
        Ok((0..n)
            .map(|i| self.make(vec2(x0 + TAU * i as f64 / n as f64, y)))
            .collect())
    }

    /// Largest steps in `x` at height `y`, and in `y`, for points inside a
    /// doubly curved face.
    fn steps(&self, y: f64) -> (f64, f64) {
        let arc = |r: f64| arc_step(r, self.share * self.sh.chord, self.sh.angle);
        match &self.s {
            Surface::Sphere { r, .. } => {
                let a = arc(*r);
                (a / sin_cos(y).1.abs().max(0.05), a)
            }
            Surface::Torus { major, minor, .. } => {
                if self.turn {
                    (arc(*minor), arc(major + minor))
                } else {
                    (arc(major + minor), arc(*minor))
                }
            }
            _ => unreachable!("only doubly curved surfaces need points inside"),
        }
    }

    fn doubly_curved(&self) -> bool {
        matches!(self.s, Surface::Sphere { .. } | Surface::Torus { .. })
    }

    /// Calls `make` with a smaller share of the chord height for each direction
    /// until its triangles are close enough to the surface. The first share
    /// nearly always is small enough. Where the curvature changes much from one
    /// point to the next it is not, on a coarse mesh of a tight ring.
    fn closer(
        &mut self,
        mut make: impl FnMut(&mut Self) -> Result<(), Tangled>,
    ) -> Result<(), Tangled> {
        let mark = self.part.mark();
        for k in 0..4 {
            self.share = SHARE * powi(0.8, k);
            if make(self).is_ok() {
                return Ok(());
            }
            self.part.truncate(mark);
        }
        self.share = SHARE;
        Err(Tangled)
    }

    /// Fills the space from row `lo` up to `hi` or, without `hi`, up to the
    /// pole. Without `lo` it starts at the other pole.
    fn rows(&mut self, lo: Option<&[Corner]>, hi: Option<&[Corner]>) -> Result<(), Tangled> {
        self.closer(|sheet| sheet.fill(lo, hi))
    }

    fn fill(&mut self, lo: Option<&[Corner]>, hi: Option<&[Corner]>) -> Result<(), Tangled> {
        let edge = |r: &[Corner], max: bool| {
            r.iter()
                .map(|c| c.q.y)
                .fold(f64::NAN, |a, b| if max { a.max(b) } else { a.min(b) })
        };
        let y0 = lo.map_or(-HALF_PI, |r| edge(r, true));
        let mut y1 = hi.map_or(HALF_PI, |r| edge(r, false));
        let torus = matches!(self.s, Surface::Torus { .. });
        let mut above: Option<Vec<Corner>> = None;
        if torus {
            let up = y0 + around(y1 - y0) - y1;
            y1 += up;
            // The upper row has to be above the lower one in numbers too, for
            // the case that the two are joined directly.
            if up.abs() > 1.0
                && let Some(h) = hi
            {
                let mut h = h.to_vec();
                h.iter_mut().for_each(|c| c.q.y += up);
                above = Some(h);
            }
        }
        let hi = above.as_deref().or(hi);
        let x0 = lo.or(hi).map_or(0.0, |r| r[0].q.x);
        let (_, dy) = self.steps(0.0);
        let n = ((y1 - y0) / dy - 1e-9).ceil().max(1.0) as usize;
        let mut last: Option<Vec<Corner>> = lo.map(<[_]>::to_vec);
        let mut span = lo.map(Span::of);
        for i in 1..n {
            let y = y0 + (y1 - y0) * i as f64 / n as f64;
            let count = (TAU / self.steps(y).0 - 1e-9).ceil().max(3.0) as usize;
            let row = self.row(x0, y, count)?;
            let next = Span::even(y, count);
            match (&last, span) {
                (Some(l), Some(s)) => self.join(l, &row, [s, next], i == 1)?,
                _ => self.tip(&row, vec2(x0, y0), false)?,
            }
            (last, span) = (Some(row), Some(next));
        }
        match (&last, span, hi) {
            (Some(l), _, Some(h)) if n == 1 => self.strip(l, h, true),
            (Some(l), Some(s), Some(h)) => self.join(l, h, [s, Span::of(h)], true),
            (Some(l), _, None) => self.tip(l, vec2(x0, y1), true),
            (None, _, Some(h)) => self.tip(h, vec2(x0, y0), false),
            _ => Err(Tangled),
        }
    }

    /// Triangles between two rows of which at least one is made for the other.
    /// One that comes from the `rim` of the face may be uneven, so that the
    /// bound for all triangles is too large. Then each is looked at.
    fn join(
        &mut self,
        lo: &[Corner],
        hi: &[Corner],
        [a, b]: [Span; 2],
        rim: bool,
    ) -> Result<(), Tangled> {
        let gap = self.between(&a, &b);
        if gap <= self.limit {
            self.note(gap);
            self.strip(lo, hi, false)
        } else if rim {
            self.strip(lo, hi, true)
        } else {
            Err(Tangled)
        }
    }
}

/// `x` moved by whole turns into `[0, 2π)`.
pub fn around(x: f64) -> f64 {
    let r = x - (x / TAU).floor() * TAU;
    if r >= TAU - 1e-12 { 0.0 } else { r }
}

/// Whether a loop runs around the surface without ever turning back.
pub fn steady(l: &[Corner], forward: bool) -> bool {
    (0..l.len()).all(|i| {
        let d = angle_diff(l[(i + 1) % l.len()].q.x, l[i].q.x);
        if forward { d > 0.0 } else { d < 0.0 }
    })
}

pub fn heights(l: &[Corner]) -> (f64, f64) {
    l.iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| {
            (a.min(c.q.y), b.max(c.q.y))
        })
}

/// For a sphere, an axis that keeps the poles away from the boundary, and that
/// is square to the boundary circles where they allow it.
fn sphere_axis(sh: &Shared, face: &Face, f: &Frame, r: f64, w: &Work) -> Frame {
    let mut axis: Option<Vec3> = None;
    let level = face.loops.len() <= 2
        && face.fins().all(|fin| {
            let Curve::Circle { f: c, .. } = &sh.body.edge(fin.edge).geom.curve else {
                return false;
            };
            let first = *axis.get_or_insert(c.z);
            sh.body.edge(fin.edge).is_ring() && first.cross(c.z).norm2() < 1e-18
        });
    if let (true, Some(z)) = (level, axis) {
        return Frame::from_zx(f.o, z, f.x);
    }
    let dir = |i: &u32| (vec(sh.pos[*i as usize]) - f.o) / r;
    let mean = w.ids.iter().fold(Vec3::ZERO, |a, i| a + dir(i));
    let mut tries = vec![f.z, f.x, f.y];
    if let Some(m) = mean.try_unit() {
        let p = m.any_perp();
        let q = m.cross(p);
        tries.extend([p, q, (p + q).unit(), (p - q).unit(), m]);
    }
    for (a, b, c) in [
        (1.0, 0.7, 0.4),
        (0.5, -1.0, 0.6),
        (-0.3, 0.5, 1.0),
        (0.9, -0.8, -0.35),
    ] {
        tries.push((f.x * a + f.y * b + f.z * c).unit());
    }
    let reach = |z: &Vec3| {
        w.ids
            .iter()
            .map(|i| dir(i).dot(*z).abs())
            .fold(0.0, f64::max)
    };
    let best = tries
        .iter()
        .map(|z| (reach(z), z))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    Frame::from_zx(f.o, *best.1, f.x)
}

impl Cutter for Sheet<'_, '_> {
    fn make(&mut self, q: Vec2) -> Corner {
        Sheet::make(self, q)
    }
    fn room(&mut self, n: usize) -> Result<(), Tangled> {
        self.part.room(n)
    }
    /// The points along a cut stay as they are when the triangles beside it are
    /// improved, so it needs some room below the limit. Its steps are short enough for
    /// that, except where it goes to a corner of the boundary.
    fn long(&self, a: &Corner, b: &Corner) -> bool {
        height::edge(&self.s, self.pos(a.id), self.pos(b.id)).abs() > 0.75 * self.limit
    }
}

/// Returns whether all triangles face the right way.
fn curved(
    sh: &Shared,
    face: &Face,
    s: &Surface,
    part: &mut Part,
    w: &mut Work,
) -> Result<bool, Tangled> {
    w.collect(sh, face);
    let dropped = w.drop_flat();
    if w.ids.is_empty() {
        match s {
            // Such a surface has no end, so nearly nothing is left of the face.
            Surface::Cylinder { .. } | Surface::Cone { .. } => return Ok(true),
            // The face may be nearly nothing or nearly everything, which only
            // more points can tell.
            _ if dropped == 1 => return Err(Tangled),
            _ => {}
        }
    }
    let s = match s {
        Surface::Sphere { f, r } if !w.ids.is_empty() => Surface::Sphere {
            f: sphere_axis(sh, face, f, *r, w),
            r: *r,
        },
        s => s.clone(),
    };
    let flip = if face.sense { 1.0 } else { -1.0 };
    let mut sheet = Sheet {
        sh,
        part,
        s,
        flip,
        turn: false,
        limit: 0.0,
        share: SHARE,
        gap: sh.gap(face),
    };
    // Positions are rounded, and heights are differences of positions.
    let far = w.ids.first().map_or(0.0, |&i| sheet.pos(i).norm());
    sheet.limit = sh.chord + 1e-15 * (far + sheet.s.frame().o.norm()) + 1.5 * sheet.gap;
    if w.ids.is_empty() {
        match sheet.s {
            Surface::Sphere { .. } => sheet.rows(None, None)?,
            Surface::Torus { .. } => sheet.closer(ring)?,
            _ => return Err(Tangled),
        }
        return Ok(true);
    }
    if let (Surface::Torus { .. }, true) = (&sheet.s, w.ends.len() == 2) {
        // Rings around the tube: run the rows around the tube as well.
        let l: Loop = w
            .loops()
            .next()
            .unwrap()
            .iter()
            .map(|&i| corner_at(&sheet, i))
            .collect();
        sheet.turn = winding(&l, 1) != 0 && winding(&l, 0) == 0;
    }
    let mut loops: Vec<Loop> = Vec::with_capacity(w.ends.len());
    for l in w.loops() {
        loops.push(lay_out(&mut sheet, l));
    }
    if band(&mut sheet, &loops)? {
        return Ok(true);
    }
    if sheet.turn {
        for c in loops.iter_mut().flatten() {
            let uv = sheet.to_uv(c.q);
            c.q = vec2(flip * uv.x, uv.y);
        }
        sheet.turn = false;
    }
    general(sheet, loops, &mut w.sweep)
}

/// Rows around the axis over a whole torus.
fn ring(sheet: &mut Sheet) -> Result<(), Tangled> {
    let (dx, dy) = sheet.steps(0.0);
    let (n, m) = (
        (TAU / dx).ceil().max(3.0) as usize,
        (TAU / dy).ceil().max(3.0) as usize,
    );
    let y = |j: usize| TAU * j as f64 / m as f64;
    let rows = (0..m).map(|j| sheet.row(0.0, y(j), n)).collect::<Result<Vec<_>, _>>()?;
    for j in 0..m {
        let [a, b] = [j, j + 1].map(|j| Span::even(y(j), n));
        sheet.join(&rows[j], &rows[(j + 1) % m], [a, b], false)?;
    }
    Ok(())
}

fn corner_at(sheet: &Sheet, id: u32) -> Corner {
    let q = sheet.of_uv(sheet.s.invert(sheet.pos(id)));
    Corner {
        id,
        normal: NONE,
        q,
    }
}

/// Corners of a loop. A loop through the apex of a cone gets one copy of the
/// apex for each direction in which the face leaves it.
fn lay_out(sheet: &mut Sheet, ids: &[u32]) -> Loop {
    let Some(apex) = sheet.s.apex() else {
        return ids.iter().map(|&i| sheet.corner(i)).collect();
    };
    let n = ids.len();
    let at_apex = |sheet: &Sheet, i: usize| sheet.pos(ids[i % n]).dist2(apex) < 1e-14;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if !at_apex(sheet, i) || n < 3 {
            out.push(sheet.corner(ids[i]));
            continue;
        }
        let from = corner_at(sheet, ids[(i + n - 1) % n]).q.x;
        let to = corner_at(sheet, ids[(i + 1) % n]).q.x;
        let y = corner_at(sheet, ids[i]).q.y;
        let turn = around(to - from);
        let k = (turn / sheet.sh.angle.min(0.5)).ceil().max(1.0) as usize;
        for j in 0..=k {
            let q = vec2(from + turn * j as f64 / k as f64, y);
            let p = sheet.s.eval(sheet.to_uv(vec2(q.x, y + 1.0)));
            let normal = sheet.normal(sheet.s.normal(p));
            out.push(Corner {
                id: ids[i],
                normal,
                q,
            });
        }
    }
    out
}

/// Faces that run around the surface between two rings, or between a ring and
/// a pole. Returns false for all others, without output.
fn band(sheet: &mut Sheet, loops: &[Loop]) -> Result<bool, Tangled> {
    let (mut lo, mut hi) = (None, None);
    for l in loops {
        match winding(l, 0) {
            1 if lo.is_none() && steady(l, true) => lo = Some(l.clone()),
            -1 if hi.is_none() && steady(l, false) => {
                let mut l = l.clone();
                l.reverse();
                hi = Some(l);
            }
            _ => return Ok(false),
        }
    }
    let mark = sheet.part.mark();
    match (&sheet.s, &lo, &hi) {
        (Surface::Cylinder { .. } | Surface::Cone { .. }, Some(a), Some(b)) => {
            if sheet.strip(a, b, true).is_err() {
                sheet.part.truncate(mark);
                return Ok(false);
            }
        }
        (Surface::Cone { r, sin, .. }, None, Some(b)) => {
            let y = -r / sin;
            if sheet.tip(b, vec2(0.0, y), false).is_err() {
                sheet.part.truncate(mark);
                return Ok(false);
            }
        }
        (Surface::Sphere { .. } | Surface::Torus { .. }, _, _) => {
            if matches!(sheet.s, Surface::Torus { .. }) && loops.len() != 2 {
                return Ok(false);
            }
            // Rows of points only fit between level rings.
            let level = sheet.steps(0.0).1 * 0.2;
            for l in [&lo, &hi].into_iter().flatten() {
                let l = {
                    let mut l = l.clone();
                    unroll(&mut l, false, true);
                    l
                };
                let (a, b) = heights(&l);
                if b - a > level {
                    return Ok(false);
                }
            }
            if let (Surface::Sphere { .. }, Some(a), Some(b)) = (&sheet.s, &lo, &hi)
                && heights(b).0 <= heights(a).1
            {
                return Ok(false);
            }
            if sheet.rows(lo.as_deref(), hi.as_deref()).is_err() {
                return Ok(false);
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Any other curved face: cut open, filled with a grid where it is doubly
/// curved, triangulated in the plane and improved.
fn general(mut sheet: Sheet, mut loops: Vec<Loop>, sweep: &mut Sweep) -> Result<bool, Tangled> {
    let doubly = sheet.doubly_curved();
    let torus = matches!(sheet.s, Surface::Torus { .. });
    let near = 1e-11 * (1.0 + if torus { 0.0 } else { sheet.sh.chord });
    level(&mut loops, [true, torus], [1e-11, near]);
    if !torus {
        close_ends(&mut sheet, &mut loops)?;
    }
    let simple = loops.len() == 1
        && winding(&loops[0], 0) == 0
        && (!torus || winding(&loops[0], 1) == 0)
        && {
            unroll(&mut loops[0], true, torus);
            area2(&loops[0]) > 0.0
        };
    let (lo, hi) = loops
        .iter()
        .map(|l| heights(l))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (c, d)| {
            (a.min(c), b.max(d))
        });
    // Steps that turn parameters into coordinates in which the surface bends
    // by the same amount in every direction.
    let flat = if lo * hi <= 0.0 {
        0.0
    } else {
        lo.abs().min(hi.abs())
    };
    let (dx, dy) = if doubly {
        let (dx, dy) = sheet.steps(flat);
        (dx.min(1.0), dy)
    } else {
        // Nothing bends along the rulings, so distances along them shrink.
        let r = match &sheet.s {
            Surface::Cylinder { r, .. } => *r,
            Surface::Cone { r, sin, .. } => (r + hi * sin).max(r + lo * sin),
            _ => unreachable!(),
        };
        (
            arc_step(r, sheet.sh.chord, sheet.sh.angle),
            (hi - lo).max(1e-300) * 50.0,
        )
    };
    if !simple {
        loops = cut(&loops, 0, torus, dy, &mut sheet)?;
        if torus {
            loops = cut(&loops, 1, false, dx, &mut sheet)?;
        }
    }
    let scale = |q: Vec2| vec2(q.x / dx, q.y / dy);

    let mut corners: Vec<Corner> = Vec::new();
    let mut q: Vec<Vec2> = Vec::new();
    let mut ends = Vec::new();
    for l in &loops {
        corners.extend_from_slice(l);
        q.extend(l.iter().map(|c| scale(c.q)));
        ends.push(q.len());
    }
    let cells = if doubly {
        grid(&mut sheet, vec2(dx, dy), &mut corners, &mut q, &ends)?
    } else {
        Cells::default()
    };
    sweep.clear();
    let mut from = 0;
    for &to in &ends {
        sweep.add_loop((from..to).map(|i| (q[i], i as u32)));
        from = to;
    }
    for l in &cells.loops {
        sweep.add_loop(l.iter().map(|&i| (q[i as usize], i)));
    }
    let mut tris = Vec::new();
    sweep.triangulate(&mut tris)?;

    let cos0 = matches!(sheet.s, Surface::Sphere { .. }).then(|| sin_cos(flat).1);
    let limit = sheet.limit;
    let mut skin = FaceSkin {
        sheet,
        corners,
        step: vec2(dx, dy),
        cos0,
    };
    let mut net = Net::new(&mut q, &mut tris);
    net.flip_all(&skin);
    let high = net.refine(limit, &mut skin).ok_or(Tangled)?;
    let FaceSkin {
        mut sheet, corners, ..
    } = skin;
    sheet.note(high);
    let mut upright = true;
    for t in &tris {
        let t = t.map(|i| &corners[i as usize]);
        upright &= sheet.upright(t);
        sheet.emit(t);
    }
    for t in &cells.tris {
        sheet.emit(t.map(|i| &corners[i as usize]));
    }
    Ok(upright)
}

/// Gives points whose parameters differ by rounding only the same parameters.
/// Otherwise the exact predicates would see tiny triangles between the points
/// of a level circle. `near` is the largest such difference for each parameter,
/// and `angle` says which ones have the period 2π.
pub fn level(loops: &mut [Loop], angle: [bool; 2], near: [f64; 2]) {
    let mut order: Vec<(f64, usize, usize)> = Vec::new();
    for axis in 0..2 {
        let (angle, near) = (angle[axis], near[axis]);
        order.clear();
        for (i, l) in loops.iter().enumerate() {
            for (j, c) in l.iter().enumerate() {
                let mut x = if axis == 0 { c.q.x } else { c.q.y };
                if angle {
                    x -= (x / TAU).floor() * TAU;
                    if x > TAU - near {
                        x -= TAU;
                    }
                }
                order.push((x, i, j));
            }
        }
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let mut last = (f64::NEG_INFINITY, 0.0);
        for &(x, i, j) in &order {
            if x - last.0 > near {
                last.1 = x;
            }
            last.0 = x;
            let q = &mut loops[i][j].q;
            *(if axis == 0 { &mut q.x } else { &mut q.y }) = last.1;
        }
    }
}

struct FaceSkin<'a, 'b> {
    sheet: Sheet<'a, 'b>,
    corners: Vec<Corner>,
    step: Vec2,
    /// On a sphere, the cosine of the height at which `step` was taken.
    cos0: Option<f64>,
}

impl Skin for FaceSkin<'_, '_> {
    fn gap(&self, a: u32, b: u32) -> f64 {
        let p = |i: u32| self.sheet.pos(self.corners[i as usize].id);
        height::edge(&self.sheet.s, p(a), p(b))
    }
    fn inside(&self, t: [u32; 3], g: [f64; 3]) -> f64 {
        let t = t.map(|i| self.sheet.pos(self.corners[i as usize].id));
        height::inside(&self.sheet.s, t, self.sheet.limit.max(largest(g)))
    }
    fn room(&mut self) -> bool {
        self.sheet.part.room(1).is_ok()
    }
    fn made(&mut self, q: Vec2) {
        let c = self.sheet.make(vec2(q.x * self.step.x, q.y * self.step.y));
        self.corners.push(c);
    }
    #[inline]
    fn measure(&self, _: [u32; 4], y: f64) -> [f64; 3] {
        let a = self.cos0.map_or(1.0, |c| sin_cos(y * self.step.y).1 / c);
        [a, 0.0, 1.0]
    }
}

/// Meshes the surroundings of a pole or apex inside the face and puts a loop
/// in its place.
///
/// Around the axis of a cone or sphere the loops of a region without its ends
/// wind zero times in total. A small circle around each end inside the face is
/// missing from that sum, so the sum tells which ends are. It is a whole number
/// that no thin or crossing hole can change.
fn close_ends(sheet: &mut Sheet, loops: &mut Vec<Loop>) -> Result<(), Tangled> {
    let (ends, dy): (&[(f64, bool)], f64) = match &sheet.s {
        Surface::Sphere { .. } => (&[(HALF_PI, true), (-HALF_PI, false)], sheet.steps(0.0).1),
        Surface::Cone { r, sin, .. } => (&[(-r / sin, false)], f64::INFINITY),
        _ => return Ok(()),
    };
    let mut made = Vec::new();
    let around: i32 = loops.iter().map(|l| winding(l, 0)).sum();
    for &(end, above) in ends {
        let height = |l: &Loop| if above { -heights(l).1 } else { heights(l).0 };
        let l = loops
            .iter()
            .min_by(|a, b| height(a).total_cmp(&height(b)))
            .ok_or(Tangled)?;
        let inside = match (winding(l, 0), around) {
            // Both poles of a sphere are inside, or none. The loop next to one
            // of them has it on its right if it is a hole.
            (0, 0) if ends.len() == 2 => {
                let mut l = l.clone();
                unroll(&mut l, true, false);
                area2(&l) < 0.0
            }
            (w, 0) => ends.len() == 2 && (w > 0) == above,
            (_, w) => ends.len() == 1 || (w > 0) == above,
        };
        let near = if above { heights(l).1 } else { heights(l).0 };
        if !inside {
            continue;
        }
        if (end - near).abs() < 1e-9 {
            return Err(Tangled);
        }
        let y = near + (end - near).signum() * dy.min(0.5 * (end - near).abs());
        let step = match &sheet.s {
            Surface::Cone { r, sin, .. } => {
                let top = loops.iter().map(|l| heights(l).1).fold(near, f64::max);
                arc_step(r + top * sin, sheet.sh.chord, sheet.sh.angle)
            }
            _ => sheet.steps(y).0,
        };
        let mut row = sheet.row(0.0, y, (TAU / step).ceil().max(3.0) as usize)?;
        if above {
            sheet.rows(Some(&row), None)?;
            row.reverse();
        } else if sheet.doubly_curved() {
            sheet.rows(None, Some(&row))?;
        } else {
            sheet.tip(&row, vec2(0.0, end), false)?;
        }
        made.push(row);
    }
    loops.extend(made);
    Ok(())
}

/// Grid cells that lie well inside the face, and the holes they leave in the
/// part that is still to be triangulated.
#[derive(Default)]
struct Cells {
    tris: Vec<[u32; 3]>,
    loops: Vec<Vec<u32>>,
}

fn grid(
    sheet: &mut Sheet,
    step: Vec2,
    corners: &mut Vec<Corner>,
    q: &mut Vec<Vec2>,
    ends: &[usize],
) -> Result<Cells, Tangled> {
    let (mut lo, mut hi) = (vec2(f64::MAX, f64::MAX), vec2(f64::MIN, f64::MIN));
    for p in q.iter() {
        lo = vec2(lo.x.min(p.x), lo.y.min(p.y));
        hi = vec2(hi.x.max(p.x), hi.y.max(p.y));
    }
    let size = hi - lo;
    if !(size.x > 0.0 && size.y > 0.0) {
        return Err(Tangled);
    }
    // Every cell takes memory, also those beside the face.
    if size.x * size.y >= 1e8 {
        return Err(sheet.part.refuse());
    }
    let (nx, ny) = (size.x.ceil() as usize, size.y.ceil() as usize);
    let cell = vec2(size.x / nx as f64, size.y / ny as f64);
    let mut keep = vec![true; nx * ny];
    // Change of the winding number from one cell to the next in its row.
    let mut wind = vec![0i32; (nx + 1) * ny];
    let mut from = 0;
    for &to in ends.iter() {
        for i in from..to {
            let j = if i + 1 == to { from } else { i + 1 };
            let at = |p: Vec2| vec2((p.x - lo.x) / cell.x, (p.y - lo.y) / cell.y);
            let (a, b) = (at(q[i]), at(q[j]));
            // Stay a little away from the boundary, for well shaped triangles.
            let span = |a: f64, b: f64, n: usize| {
                let l = (a.min(b) - 0.3).floor().max(0.0) as usize;
                l..((a.max(b) + 0.3).floor() + 1.0).clamp(0.0, n as f64) as usize
            };
            for y in span(a.y, b.y, ny) {
                for x in span(a.x, b.x, nx) {
                    keep[y * nx + x] = false;
                }
            }
            let (l, h) = (a.y.min(b.y), a.y.max(b.y));
            for y in (l - 0.5).ceil().max(0.0) as usize..ny {
                let m = y as f64 + 0.5;
                if m > h {
                    break;
                }
                if (a.y < m) != (b.y < m) {
                    let x = a.x + (b.x - a.x) * ((m - a.y) / (b.y - a.y));
                    let x = (x.floor() + 1.0).clamp(0.0, nx as f64) as usize;
                    wind[y * (nx + 1) + x] += if b.y < a.y { 1 } else { -1 };
                }
            }
        }
        from = to;
    }
    for y in 0..ny {
        let mut sum = 0;
        for x in 0..nx {
            sum += wind[y * (nx + 1) + x];
            keep[y * nx + x] &= sum == 1;
        }
    }
    // All cells of a row are the same. Where they are not close enough to the
    // surface, the room is left for the triangles that are refined.
    for y in 0..ny {
        let row = &mut keep[y * nx..(y + 1) * nx];
        if row.contains(&true) {
            let at = |y: usize| (lo.y + cell.y * y as f64) * step.y;
            let gap = sheet.window([at(y), at(y + 1)], cell.x * step.x);
            if gap <= sheet.limit {
                sheet.note(gap);
            } else {
                row.fill(false);
            }
        }
    }
    // Cells that touch at a corner only would pinch the hole.
    loop {
        let mut changed = false;
        for y in 1..ny {
            for x in 1..nx {
                let i = |dx: usize, dy: usize| (y - dy) * nx + x - dx;
                let (a, b, c, d) = (keep[i(1, 1)], keep[i(0, 1)], keep[i(0, 0)], keep[i(1, 0)]);
                if a && c && !b && !d {
                    keep[i(0, 0)] = false;
                    changed = true;
                } else if b && d && !a && !c {
                    keep[i(1, 0)] = false;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut vert = vec![NONE; (nx + 1) * (ny + 1)];
    let mut follow = vec![NONE; (nx + 1) * (ny + 1)];
    let mut out = Cells::default();
    for y in 0..ny {
        for x in 0..nx {
            if !keep[y * nx + x] {
                continue;
            }
            let node = |dx: usize, dy: usize| (y + dy) * (nx + 1) + x + dx;
            let ring = [node(0, 0), node(1, 0), node(1, 1), node(0, 1)];
            let v = ring.map(|n| {
                if vert[n] == NONE {
                    vert[n] = q.len() as u32;
                    let p = vec2(
                        lo.x + cell.x * (n % (nx + 1)) as f64,
                        lo.y + cell.y * (n / (nx + 1)) as f64,
                    );
                    q.push(p);
                    corners.push(sheet.make(vec2(p.x * step.x, p.y * step.y)));
                }
                vert[n]
            });
            if (x + y) % 2 == 0 {
                out.tris.extend([[v[0], v[1], v[2]], [v[0], v[2], v[3]]]);
            } else {
                out.tris.extend([[v[0], v[1], v[3]], [v[1], v[2], v[3]]]);
            }
            let open = [
                y == 0 || !keep[(y - 1) * nx + x],
                x + 1 == nx || !keep[y * nx + x + 1],
                y + 1 == ny || !keep[(y + 1) * nx + x],
                x == 0 || !keep[y * nx + x - 1],
            ];
            for k in 0..4 {
                if open[k] {
                    follow[ring[(k + 1) % 4]] = ring[k] as u32;
                }
            }
        }
    }
    for i in 0..follow.len() {
        let mut l = Vec::new();
        let mut n = i;
        while follow[n] != NONE {
            l.push(vert[n]);
            n = std::mem::replace(&mut follow[n], NONE) as usize;
        }
        if !l.is_empty() {
            out.loops.push(l);
        }
    }
    Ok(out)
}
