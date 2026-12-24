//! Rays, point classification and closest points.
//!
//! A ray against a face is solved exactly on the surface and then located in
//! the face. A hit on an edge, or one where the ray barely crosses the surface,
//! is never taken at face value: [`contains`] tries another direction, and
//! [`ray`] works out from points before and after such a hit whether the ray
//! really goes in or out there.

use crate::TOL;
use crate::bvh::Ray;
use crate::cells::{on_face, rounding};
use crate::geom::{Curve, Surface};
use crate::intersect::{curve_surface, surfaces::line_quadric};
use crate::math::{Aabb, Point, Vec3, sin_cos, vec::vec3};
use crate::topo::{Body, EdgeId, FaceId, Spot, VertId};
use smallvec::SmallVec;
use std::cell::Cell;

/// A place where a ray goes into or out of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// The hit is at `o + d t`.
    pub t: f64,
    pub face: FaceId,
    pub p: Point,
    /// True when the ray goes from outside to inside here.
    pub enters: bool,
}

/// Where a point lies relative to a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    In,
    Out,
    /// On the boundary. On an edge or vertex, the face with the lowest number.
    On(FaceId),
}

/// A face, edge or vertex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Entity {
    Face(FaceId),
    Edge(EdgeId),
    Vertex(VertId),
}

/// The point of a body's boundary closest to a given point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    pub p: Point,
    pub on: Entity,
    pub dist: f64,
}

/// A ray that crosses a surface at a smaller sine than this is tangent to it.
pub(crate) const GRAZE: f64 = 1e-6;

/// A hit on one face.
#[derive(Clone, Copy, Debug)]
struct Raw {
    t: f64,
    p: Point,
    face: FaceId,
    /// Cosine between the ray and the outward normal.
    k: f64,
    /// Inside the face and not tangent.
    clean: bool,
}

/// Finds where a ray meets one face, at `from` or later.
#[inline]
fn meet(body: &Body, id: FaceId, ray: &Ray, from: f64, mut emit: impl FnMut(Raw)) {
    let face = body.face(id);
    let bb = body.face_bbox(id);
    let near = bb.grow(TOL);
    let sense = if face.sense { 1.0 } else { -1.0 };
    // `k` is the cosine between the ray and the natural normal of the surface.
    let mut hit = |t: f64, k: f64, touch: bool| {
        let p = ray.o + ray.d * t;
        if t < from || !near.contains(p) {
            return;
        }
        let clean = match body.locate(id, p, TOL) {
            Spot::Out => return,
            Spot::In => !touch && k.abs() > GRAZE,
            Spot::On => false,
        };
        emit(Raw { t, p, face: id, k: k * sense, clean });
    };
    let normal = |t: f64| ray.d.dot(face.surface.normal(ray.o + ray.d * t));
    match &face.surface {
        Surface::Plane(f) => {
            let k = ray.d.dot(f.z);
            if k != 0.0 {
                hit((f.o - ray.o).dot(f.z) / k, k, false);
            }
        }
        Surface::Cylinder { f, r } => {
            // Square to the axis this is a line and a circle. The hits are the
            // same way before and after the point that is closest to the axis.
            let (w, z) = (ray.o - f.o, f.z);
            let (w, d) = (w - z * w.dot(z), ray.d - z * ray.d.dot(z));
            let a = d.norm2();
            let mid = -w.dot(d) / a;
            let h2 = (r * r - (w + d * mid).norm2()) * a;
            // Also false along the axis, where `mid` is not a number.
            if h2 >= 0.0 {
                let h = h2.sqrt();
                hit(mid - h / a, -h / r, false);
                hit(mid + h / a, h / r, false);
            }
        }
        Surface::Sphere { f, r } => {
            let w = ray.o - f.o;
            let mid = -w.dot(ray.d);
            let h2 = r * r - (w + ray.d * mid).norm2();
            if h2 >= 0.0 {
                let h = h2.sqrt();
                hit(mid - h, -h / r, false);
                hit(mid + h, h / r, false);
            }
        }
        s @ Surface::Nurbs(free) => {
            let (t0, t1) = ray.span(&near);
            let (t0, t1) = (t0.max(from), t1);
            if t0 <= t1 {
                // Within the tolerance of a pole the surface says little about
                // the side, so the sides are asked for.
                let mut skip: SmallVec<[f64; 2]> = SmallVec::new();
                for pole in free.poles() {
                    let by = (pole.p - ray.o).dot(ray.d);
                    if (ray.o + ray.d * by).dist2(pole.p) < TOL * TOL {
                        hit(by, normal(by), true);
                        skip.push(by);
                    }
                }
                let line = Curve::Line { o: ray.o, d: ray.d };
                for z in curve_surface(&line, t0, t1, s, 1e-10).points() {
                    if skip.iter().all(|by| (z.t - by).abs() > 100.0 * TOL) {
                        hit(z.t, normal(z.t), !z.crosses());
                    }
                }
            }
        }
        s @ Surface::Cone { .. } => {
            // The surface has no normal at its tip, and next to it rounding decides
            // how many places there are. All of them count as one that says nothing.
            let tip = s.apex().unwrap();
            let by = (tip - ray.o).dot(ray.d);
            let touches = (ray.o + ray.d * by).dist2(tip) < TOL * TOL;
            if touches {
                hit(by, normal(by), true);
            }
            for t in line_quadric(ray.o, ray.d, s) {
                if !(touches && (t - by).abs() < 100.0 * TOL) {
                    hit(t, normal(t), false);
                }
            }
        }
        s @ Surface::Torus { major, minor, .. } => {
            // Only the stretch in the box matters. The distance to the surface
            // changes no faster than the way along the ray, which rules out most
            // rays without solving for anything.
            let more = 1e-3 * (major + minor);
            let (t0, t1) = ray.span(&bb);
            let (mid, h) = (0.5 * (t0 + t1), 0.5 * (t1 - t0) + more);
            let line = Curve::Line { o: ray.o + ray.d * mid, d: ray.d };
            if t0 <= t1 && s.dist(ray.o + ray.d * mid).abs() <= h {
                for z in curve_surface(&line, -h, h, s, 1e-10).points() {
                    hit(mid + z.t, normal(mid + z.t), !z.crosses());
                }
            }
        }
    }
}

/// Every place where the half line from `o` along `d` goes into or out of the
/// body, in order. `d` can have any length. A face that `o` lies on counts as
/// hit at `t = 0`. Places where the ray only touches the body are left out.
pub fn ray(body: &Body, o: Point, d: Vec3) -> Vec<RayHit> {
    let Some(unit) = d.try_unit() else { return Vec::new() };
    let r = Ray::new(o, unit, TOL);
    let mut raw: SmallVec<[Raw; 16]> = SmallVec::new();
    body.index.along(body, &r, |id| meet(body, id, &r, -TOL, |h| raw.push(h)));
    let mut hits = Vec::with_capacity(raw.len());
    settle(body, &r, d.norm(), &mut raw, |h| hits.push(h));
    hits
}

/// The hits of many rays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RayHits {
    hits: Vec<RayHit>,
    /// Where the hits of each ray end.
    ends: Vec<usize>,
}

impl RayHits {
    /// Number of rays.
    pub fn len(&self) -> usize {
        self.ends.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }
    /// The hits of ray `i`, in order.
    pub fn get(&self, i: usize) -> &[RayHit] {
        let from = if i == 0 { 0 } else { self.ends[i - 1] };
        &self.hits[from..self.ends[i]]
    }
    /// The hits of each ray.
    pub fn iter(&self) -> impl Iterator<Item = &[RayHit]> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }
    /// The hits of all rays in one list.
    pub fn all(&self) -> &[RayHit] {
        &self.hits
    }
}

/// [`ray`] for many pairs of origin and direction. The answers are the same. The
/// rays share the way down the box tree, and large batches use all threads.
pub fn rays_many(body: &Body, rays: &[(Point, Vec3)]) -> RayHits {
    let mut blocks = in_blocks(rays, 1 << 9, |rays| {
        let mut out = RayHits::default();
        out.ends.reserve(rays.len());
        let units: Vec<Option<Vec3>> = rays.iter().map(|r| r.1.try_unit()).collect();
        let good = |i: &u32| units[*i as usize].is_some();
        let which: Vec<u32> = (0..rays.len() as u32).filter(good).collect();
        let lines: Vec<Ray> = rays
            .iter()
            .zip(&units)
            .map(|(r, u)| Ray::new(r.0, u.unwrap_or(Vec3::Z), TOL))
            .collect();
        // The hits come face by face, and are then sorted by ray.
        let mut found: Vec<(u32, Raw)> = Vec::with_capacity(2 * rays.len());
        body.index.along_many(body, &lines, &which, |id, some| {
            for &i in some {
                meet(body, id, &lines[i as usize], -TOL, |h| found.push((i, h)));
            }
        });
        let mut ends = vec![0u32; rays.len() + 1];
        found.iter().for_each(|f| ends[f.0 as usize + 1] += 1);
        for i in 0..rays.len() {
            ends[i + 1] += ends[i];
        }
        let mut raw = match found.first() {
            Some(f) => vec![f.1; found.len()],
            None => Vec::new(),
        };
        for (i, h) in found {
            let at = &mut ends[i as usize];
            raw[*at as usize] = h;
            *at += 1;
        }
        // Each end has moved to that of its own ray.
        out.hits.reserve(raw.len());
        let mut from = 0;
        for (i, line) in lines.iter().enumerate() {
            let to = ends[i] as usize;
            settle(body, line, rays[i].1.norm(), &mut raw[from..to], |h| out.hits.push(h));
            out.ends.push(out.hits.len());
            from = to;
        }
        out
    });
    if blocks.len() == 1 {
        return blocks.pop().unwrap();
    }
    let mut out = RayHits::default();
    out.ends.reserve(rays.len());
    out.hits.reserve(blocks.iter().map(|b| b.hits.len()).sum());
    for b in blocks {
        let before = out.hits.len();
        out.hits.extend(b.hits);
        out.ends.extend(b.ends.iter().map(|e| before + e));
    }
    out
}

/// Turns the places where a ray meets the faces, in any order, into the places
/// where it goes in or out.
fn settle(body: &Body, r: &Ray, len: f64, raw: &mut [Raw], mut emit: impl FnMut(RayHit)) {
    if raw.len() > 1 {
        raw.sort_unstable_by(|a, b| a.t.total_cmp(&b.t).then(a.face.cmp(&b.face)));
    }
    let mut out = |h: &Raw, enters: bool| {
        let t = h.t.max(0.0);
        emit(RayHit { t: t / len, face: h.face, p: h.p, enters })
    };
    if raw.iter().all(|h| h.clean) {
        return raw.iter().for_each(|h| out(h, h.k < 0.0));
    }
    // A place within the tolerance of a face says nothing about the gap it lies in,
    // so others in the gap are tried. `None` when the ray runs along a face.
    let inside = |a: f64, b: f64| {
        [0.5, 0.3, 0.7, 0.1, 0.9, 0.0].iter().find_map(|k| {
            match contains(body, r.o + r.d * (a + (b - a) * k), TOL) {
                Side::In => Some(true),
                Side::Out => Some(false),
                Side::On(_) => None,
            }
        })
    };
    // Whether the ray was inside where that was known last.
    let mut now = false;
    let mut i = 0;
    while i < raw.len() {
        // Hits closer together than the tolerance are one event.
        let mut j = i + 1;
        while j < raw.len() && raw[j].t - raw[j - 1].t <= 4.0 * TOL {
            j += 1;
        }
        let event = &raw[i..j];
        if event.iter().all(|h| h.clean) {
            event.iter().for_each(|h| out(h, h.k < 0.0));
            now = event[event.len() - 1].k < 0.0;
        } else {
            // A clean hit next to the event knows the side. Otherwise a point in
            // between has to tell.
            let first = event[0].t;
            let before = match i.checked_sub(1).map(|i| &raw[i]) {
                Some(h) if h.clean => h.k < 0.0,
                Some(h) => inside(h.t, first).unwrap_or(now),
                None if first > 100.0 * TOL => inside(0.0, first).unwrap_or(now),
                None => inside(-200.0 * TOL, 0.0).unwrap_or(now),
            };
            let after = match raw.get(j) {
                Some(h) if h.clean => h.k > 0.0,
                Some(h) => inside(raw[j - 1].t, h.t).unwrap_or(before),
                None => false,
            };
            now = after;
            if before != after {
                // The face that is crossed most squarely in that direction.
                let way = |h: &Raw| if after { -h.k } else { h.k };
                let h = event.iter().max_by(|a, b| way(a).total_cmp(&way(b))).unwrap();
                out(h, after);
            }
        }
        i = j;
    }
}

/// The first hit of [`ray`], without looking for the others.
pub fn first_hit(body: &Body, o: Point, d: Vec3) -> Option<RayHit> {
    let len = d.norm();
    let r = Ray::new(o, d.try_unit()?, TOL);
    let limit = Cell::new(f64::INFINITY);
    let mut best: Option<Raw> = None;
    // First hit that needs a closer look.
    let mut doubt = f64::INFINITY;
    let event = 20.0 * TOL;
    body.index.first_along(body, &r, &limit, |id| {
        meet(body, id, &r, -TOL, |h| {
            if !h.clean {
                doubt = doubt.min(h.t);
            }
            if best.is_none_or(|b| (h.t, h.face) < (b.t, b.face)) {
                limit.set(h.t + event);
                best = Some(h);
            }
        })
    });
    let h = best?;
    if doubt > h.t + event {
        return Some(RayHit { t: h.t.max(0.0) / len, face: h.face, p: h.p, enters: h.k < 0.0 });
    }
    ray(body, o, d).first().copied()
}

/// Whether a point is inside the body, outside, or within `tol` of a face. The
/// tolerance is measured across a face and across each edge apart, so beside an
/// edge or a corner a point can be on the body up to 1.41 times as far away.
///
/// A body that is not [closed](Body::is_closed) has no inside.
///
/// The first few points are answered with a ray each. After that the body keeps
/// a set of cells that makes the answer several times quicker.
pub fn contains(body: &Body, p: Point, tol: f64) -> Side {
    let Some(cells) = body.cells(1) else { return by_ray(body, p, tol) };
    let tol = if tol >= cells.least { tol } else { tol.max(rounding(p.norm(), &cells.bb)) };
    if !cells.bb.grow(tol).contains(p) {
        return Side::Out;
    }
    cells.side(body, p, tol).unwrap_or_else(|| by_ray(body, p, tol))
}

/// [`contains`] for many points. The answers are the same. The points share the
/// work of preparing the body and of loading its faces, and large batches use
/// all threads.
pub fn contains_many(body: &Body, points: &[Point], tol: f64) -> Vec<Side> {
    let cells = body.cells(points.len()).filter(|c| tol >= c.least);
    let mut out = vec![Side::Out; points.len()];
    fill(points, &mut out, 1 << 14, |points, out| {
        let Some(cells) = cells else {
            points.iter().zip(out).for_each(|(p, out)| *out = contains(body, *p, tol));
            return;
        };
        let near = cells.bb.grow(tol);
        let inside = points.iter().copied().enumerate().filter(|(_, p)| near.contains(*p));
        cells.sides(body, inside, tol, |i, side| {
            out[i] = side.unwrap_or_else(|| by_ray(body, points[i], tol));
        });
    });
    out
}

/// Cuts a batch into blocks of fixed size, and works on them on all threads when
/// there are several. The results come in the order of the blocks. As no answer
/// depends on another one, the number of threads makes no difference.
fn in_blocks<Q: Sync, R: Send>(all: &[Q], size: usize, work: impl Fn(&[Q]) -> R + Sync) -> Vec<R> {
    #[cfg(feature = "parallel")]
    if all.len() >= 2 * size {
        use rayon::prelude::*;
        return all.par_chunks(size).map(&work).collect();
    }
    all.chunks(size).map(work).collect()
}

/// The same for batches with one answer for each question.
fn fill<Q: Sync, A: Send>(
    all: &[Q],
    out: &mut [A],
    size: usize,
    work: impl Fn(&[Q], &mut [A]) + Sync,
) {
    #[cfg(feature = "parallel")]
    if all.len() >= 2 * size {
        use rayon::prelude::*;
        let blocks = all.par_chunks(size).zip(out.par_chunks_mut(size));
        return blocks.for_each(|(q, a)| work(q, a));
    }
    all.chunks(size).zip(out.chunks_mut(size)).for_each(|(q, a)| work(q, a));
}

/// [`contains`] with a ray through the whole body.
pub(crate) fn by_ray(body: &Body, p: Point, tol: f64) -> Side {
    let bb = body.bbox();
    let tol = tol.max(rounding(p.norm(), &bb));
    if !bb.grow(tol).contains(p) {
        return Side::Out;
    }
    let mut on = FaceId::NONE;
    for attempt in 0..24 {
        let r = Ray::new(p, direction(&bb, p, attempt), tol);
        // Times the boundary wraps around the point.
        let mut wraps = 0;
        let mut clean = true;
        body.index.along(body, &r, |id| {
            if attempt == 0 && id < on {
                let f = body.face(id);
                if f.surface.dist(p).abs() <= tol && on_face(body, id, f, p, tol) {
                    on = id;
                }
            }
            if clean && on.is_none() {
                meet(body, id, &r, 0.0, |h| {
                    clean &= h.clean;
                    wraps += if h.k > 0.0 { 1 } else { -1 };
                });
            }
        });
        if on.is_some() {
            return Side::On(on);
        }
        if !body.is_closed() {
            return Side::Out;
        }
        match wraps {
            0 if clean => return Side::Out,
            1 if clean => return Side::In,
            // No solid gives another number, so a hit was lost or came twice. Another
            // direction can do better.
            _ => {}
        }
    }
    // No direction gave an answer: ask the solid angle instead.
    if crate::audit::winding(body, p) > 0.5 { Side::In } else { Side::Out }
}

/// Directions to try. The first one leaves the box of the body by the shortest
/// way, a little tilted so that it does not run along the faces of parts that
/// are lined up with the axes.
fn direction(bb: &Aabb, p: Point, attempt: u32) -> Vec3 {
    if attempt == 0 {
        let (a, b) = (p - bb.min, bb.max - p);
        let mut best = (f64::INFINITY, 0, 1.0);
        for i in 0..3 {
            for (d, s) in [(b[i], 1.0), (a[i], -1.0)] {
                if d < best.0 {
                    best = (d, i, s);
                }
            }
        }
        let (e, f) = (0.0137, 0.0093);
        let d = [vec3(best.2, e, f), vec3(f, best.2, e), vec3(e, f, best.2)][best.1];
        return d.unit();
    }
    // Points spread evenly over the unit sphere.
    let k = attempt as f64;
    let z = 1.0 - 2.0 * (k * 0.754_877_666_246_69).fract();
    let (s, c) = sin_cos(std::f64::consts::TAU * (k * 0.569_840_290_998_05).fract());
    let q = (1.0 - z * z).sqrt();
    vec3(q * c, q * s, z)
}

/// The point of the boundary closest to `p`, or `None` for an empty body. When
/// several places are equally close, a face comes before an edge, an edge before
/// a vertex, and a lower number before a higher one. A distance below
/// [`TOL`](crate::TOL) is off by up to half of that next to an edge. A point that
/// is not a number is close to nothing.
pub fn closest_point(body: &Body, p: Point) -> Option<Closest> {
    closest_within(body, p, f64::INFINITY)
}

/// [`closest_point`] for many points. The answers are the same. Each point helps
/// the next one in its neighbourhood, and large batches use all threads.
pub fn closest_many(body: &Body, points: &[Point]) -> Vec<Option<Closest>> {
    let bb = points.iter().fold(Aabb::EMPTY, |mut b, p| {
        b.add(*p);
        b
    });
    let k = 1023.0 / bb.size().max_elem().max(1e-300);
    let place = |p: &Point| {
        let q = (*p - bb.min) * k;
        spread(q.x as u32) | spread(q.y as u32) << 1 | spread(q.z as u32) << 2
    };
    let mut out = vec![None; points.len()];
    fill(points, &mut out, 1 << 12, |points, out| {
        // In this order each point is close to the one before, which tells how far
        // to look at most.
        let mut order: Vec<(u32, u32)> =
            points.iter().enumerate().map(|(i, p)| (place(p), i as u32)).collect();
        order.sort_unstable();
        let mut last = (Vec3::ZERO, f64::INFINITY);
        for (_, i) in order {
            let p = points[i as usize];
            let c = closest_within(body, p, last.1 + last.0.dist(p) + 4.0 * TOL);
            let d = c.map_or(f64::INFINITY, |c| c.dist);
            if d.is_finite() {
                last = (p, d);
            }
            out[i as usize] = c;
        }
    });
    out
}

/// Puts two zero bits between the lowest ten bits of a number, so that three of
/// them can be woven into one.
fn spread(x: u32) -> u32 {
    let x = (x | x << 16) & 0x030000FF;
    let x = (x | x << 8) & 0x0300F00F;
    let x = (x | x << 4) & 0x030C30C3;
    (x | x << 2) & 0x09249249
}

/// [`closest_point`], for a caller who knows that it is not farther away than
/// `most`.
pub(crate) fn closest_within(body: &Body, p: Point, most: f64) -> Option<Closest> {
    if !p.is_finite() {
        return None;
    }
    // A little more than the best distance so far, squared. A point may be past
    // the end of its face by the tolerance. With this slack no such place is left
    // out, so the order in which the faces are looked at makes no difference.
    let reach = |d: f64| (d + 2.0 * TOL) * (d + 2.0 * TOL);
    let limit = Cell::new(reach(most));
    let mut best: Option<Closest> = None;
    let mut take = |c: Closest| {
        let rank = |c: &Closest| match c.on {
            Entity::Face(f) => (0, f.0),
            Entity::Edge(e) => (1, e.0),
            Entity::Vertex(v) => (2, v.0),
        };
        // Two faces can name the same edge with points that differ in rounding.
        let place = |c: &Closest| [c.p.x, c.p.y, c.p.z];
        let better = |b: &Closest| {
            c.dist < b.dist || (c.dist == b.dist && (rank(&c), place(&c)) < (rank(b), place(b)))
        };
        if best.as_ref().is_none_or(better) {
            limit.set(limit.get().min(reach(c.dist)));
            best = Some(c);
        }
    };
    body.index.near(body, p, &limit, |id| {
        let face = body.face(id);
        let (d, mut q) = match face.surface.free() {
            // Next to a tip and at the border the closest point is not straight below.
            Some(s) => {
                let q = s.eval(s.foot(p, None));
                (q.dist(p), q)
            }
            None => {
                let (d, n) = face.surface.near(p);
                (d, p - n * d)
            }
        };
        if d * d > limit.get() {
            return;
        }
        if let (Some(apex), Surface::Cone { f, .. }) = (face.surface.apex(), &face.surface)
            && (q - apex).dot(f.z) < 0.0
        {
            q = apex;
        }
        let places = body.places(face);
        match body.locate(id, q, TOL) {
            Spot::In => return take(Closest { p: q, on: Entity::Face(id), dist: q.dist(p) }),
            Spot::On => {
                let near = Cell::new(4.0 * TOL * TOL);
                let mut edge = (f64::INFINITY, EdgeId::NONE);
                places.edges_near(body, face, q, &near, |e| {
                    edge = min(edge, (nearest_on(body, e, q).dist, e));
                });
                if edge.1.is_some() {
                    return take(Closest { p: q, on: on_edge(body, edge.1, q), dist: q.dist(p) });
                }
            }
            Spot::Out => {}
        }
        // A free-form surface can come close in several places, and the closest of them
        // may be cut away.
        if let Some(part) = crate::relate::free_part(body, id) {
            part.near_point(p, &limit, &mut |uv| {
                let q = part.s.eval(uv);
                if body.locate(id, q, TOL) == Spot::In {
                    take(Closest { p: q, on: Entity::Face(id), dist: q.dist(p) });
                }
            });
        }
        // Any other closest point of the face is on its boundary.
        places.edges_near(body, face, p, &limit, |e| take(nearest_on(body, e, p)));
    });
    let mut best = best?;
    if let Entity::Edge(e) = best.on {
        best.on = on_edge(body, e, best.p);
    }
    Some(best)
}

fn min(a: (f64, EdgeId), b: (f64, EdgeId)) -> (f64, EdgeId) {
    if b.0 < a.0 || (b.0 == a.0 && b.1 < a.1) { b } else { a }
}

/// The edge, or the vertex at its end when `q` is there.
pub(crate) fn on_edge(body: &Body, e: EdgeId, q: Point) -> Entity {
    let edge = body.edge(e);
    let at = |v: &VertId| v.is_some() && body.vertex(*v).p.dist(q) <= TOL + body.vertex(*v).tol;
    edge.v.iter().find(|v| at(v)).map_or(Entity::Edge(e), |v| Entity::Vertex(*v))
}

/// The point of an edge closest to `p`. It names a vertex when that is an end of
/// the edge.
pub fn nearest_on(body: &Body, id: EdgeId, p: Point) -> Closest {
    let e = body.edge(id);
    let g = &e.geom;
    let inner = |q: Point| Closest { p: q, on: Entity::Edge(id), dist: q.dist(p) };
    let end = |i: usize| {
        let q = g.curve.eval([g.t0, g.t1][i]);
        Closest { p: q, on: Entity::Vertex(e.v[i]), dist: q.dist(p) }
    };
    match &g.curve {
        Curve::Line { o, d } => match (p - *o).dot(*d) {
            t if t <= g.t0 => end(0),
            t if t >= g.t1 => end(1),
            t => inner(*o + *d * t),
        },
        Curve::Circle { f, r } => {
            // On the axis all points are equally close.
            let q = f.o + f.radial(p - f.o).1 * *r;
            if e.is_ring() || e.v[0] == e.v[1] {
                return inner(q);
            }
            // The arc runs around its axis to the left, so it is to the right of
            // its chord.
            let (a, b) = (body.vertex(e.v[0]).p, body.vertex(e.v[1]).p);
            if (b - a).cross(q - a).dot(f.z) < 0.0 {
                return inner(q);
            }
            end((b.dist2(p) < a.dist2(p)) as usize)
        }
        _ => {
            let t = g.nearest_param(p);
            match e.is_ring() {
                false if t == g.t0 => end(0),
                false if t == g.t1 => end(1),
                _ => inner(g.curve.eval(t)),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::{Frame, Transform};
    use crate::primitives::*;
    use crate::topo::{Edge, EdgeGeom, Face, Fin, Loc};
    use std::f64::consts::{PI, TAU};
    use std::sync::Arc;

    /// Box (0,0,0) (10n,10n,5) with n x n round holes of radius 3, one in the
    /// middle of each 10 x 10 cell.
    pub(crate) fn plate(n: usize) -> Body {
        let w = 10.0 * n as f64;
        let mut b = block(&Frame::WORLD, vec3(w, w, 5.0));
        let (lo, hi) = (FaceId(0), FaceId(1));
        let mut caps = [lo, hi].map(|f| {
            let f = b.remove_face(f).unwrap();
            (f.surface.clone(), f.loops.iter().map(|l| l.to_vec()).collect::<Vec<_>>())
        });
        for i in 0..n {
            for j in 0..n {
                let c = vec3(10.0 * i as f64 + 5.0, 10.0 * j as f64 + 5.0, 0.0);
                let f = Frame::WORLD.at(c);
                let e = [0.0, 5.0].map(|z| {
                    let g = EdgeGeom::new(Curve::circle(f.at(c + Vec3::Z * z), 3.0), 0.0, TAU);
                    b.add_edge(Arc::new(g), [VertId::NONE; 2])
                });
                caps[0].1.push(vec![Fin { edge: e[0], fwd: true }]);
                caps[1].1.push(vec![Fin { edge: e[1], fwd: false }]);
                b.add_face(Face::new(
                    Surface::Cylinder { f, r: 3.0 },
                    false,
                    [vec![Fin { edge: e[0], fwd: false }], vec![Fin { edge: e[1], fwd: true }]],
                ));
            }
        }
        for (s, loops) in caps {
            b.add_face(Face::new(s, true, loops));
        }
        b
    }

    fn tilted() -> Frame {
        Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0))
    }

    /// A body with the signed distance to it, negative inside.
    type Known = (Body, Box<dyn Fn(Point) -> f64>);

    fn known() -> Vec<Known> {
        let f = tilted();
        let local = move |p: Point| f.to_local(p);
        let rho = |q: Vec3| (q.x * q.x + q.y * q.y).sqrt();
        // Distance to a box or cylinder from the distances past each pair of sides.
        let past = |d: [f64; 3]| {
            let out = d.iter().map(|x| x.max(0.0) * x.max(0.0)).sum::<f64>().sqrt();
            if out > 0.0 { out } else { d[0].max(d[1]).max(d[2]) }
        };
        vec![
            (
                block(&f, vec3(4.0, 5.0, 6.0)),
                Box::new(move |p| {
                    let q = local(p) - vec3(2.0, 2.5, 3.0);
                    past([q.x.abs() - 2.0, q.y.abs() - 2.5, q.z.abs() - 3.0])
                }),
            ),
            (
                cylinder(&f, 2.0, 5.0),
                Box::new(move |p| {
                    let q = local(p);
                    past([rho(q) - 2.0, (q.z - 2.5).abs() - 2.5, f64::NEG_INFINITY])
                }),
            ),
            (sphere(&f, 3.0), Box::new(move |p| p.dist(f.o) - 3.0)),
            (
                torus(&f, 4.0, 1.5),
                Box::new(move |p| {
                    let q = local(p);
                    ((rho(q) - 4.0).powi(2) + q.z * q.z).sqrt() - 1.5
                }),
            ),
            (
                cone(&f, 3.0, 0.0, 4.0),
                Box::new(move |p| {
                    // In the plane of the axis: a triangle (0,0) (3,0) (0,4).
                    let q = local(p);
                    let (x, y) = (rho(q), q.z);
                    let seg = |ax: f64, ay: f64, bx: f64, by: f64| {
                        let (dx, dy) = (bx - ax, by - ay);
                        let k = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy);
                        let k = k.clamp(0.0, 1.0);
                        ((x - ax - k * dx).powi(2) + (y - ay - k * dy).powi(2)).sqrt()
                    };
                    let d = seg(0.0, 0.0, 3.0, 0.0).min(seg(3.0, 0.0, 0.0, 4.0));
                    if y > 0.0 && 4.0 * x + 3.0 * y < 12.0 { -d } else { d }
                }),
            ),
        ]
    }

    fn random_in(r: &mut Rng, b: &Aabb) -> Point {
        let s = b.size();
        b.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit())
    }

    /// Parts made by a few random booleans on simple shapes, with faces of all
    /// kinds that meet at all angles.
    pub(crate) fn random_bodies(seed: u64, count: usize) -> Vec<Body> {
        use crate::boolean::{Op, boolean};
        let mut r = Rng::new(seed);
        let mut out = Vec::new();
        while out.len() < count {
            let mut shape = |near: f64| {
                let mut v = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
                let (o, z, x) = (v() * near, v(), v());
                let f = Frame::from_zx(o, z, x);
                let mut k = || 0.6 + 1.4 * r.unit();
                let (a, b, c) = (k(), k(), k());
                match (k() * 1e3) as u32 % 6 {
                    0 | 1 => block(&f.at(o - (f.x * a + f.y * b + f.z * c)), vec3(a, b, c) * 2.0),
                    2 => cylinder(&f.at(o - f.z * b), a, 2.0 * b),
                    3 => cone(&f.at(o - f.z * b), a, 0.4 * c, 2.0 * b),
                    4 => sphere(&f, a),
                    _ => torus(&f, 1.2 + 0.4 * a, 0.3 * b),
                }
            };
            let mut body = shape(0.5);
            for i in 0..3 {
                let op = [Op::Subtract, Op::Union, Op::Subtract][i];
                if let Ok(next) = boolean(&body, &shape(3.0), op)
                    && !next.is_empty()
                {
                    body = next;
                }
            }
            out.push(body);
        }
        out
    }

    /// Points all over a body, and close to its faces, edges and corners at
    /// about the given distances.
    pub(crate) fn telling_points(r: &mut Rng, b: &Body, each: usize, away: &[f64]) -> Vec<Point> {
        let bb = b.bbox().grow(0.05 * b.bbox().diagonal());
        let mut out: Vec<Point> = (0..8 * each).map(|_| random_in(r, &bb)).collect();
        let mut near = |r: &mut Rng, p: Point| {
            for &d in away {
                let v = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit();
                out.push(p + v * (d * (0.5 + r.unit())));
            }
        };
        for (_, v) in b.vertices() {
            near(r, v.p);
        }
        for (_, e) in b.edges() {
            for _ in 0..each {
                let g = &e.geom;
                let t = g.t0 + (g.t1 - g.t0) * r.unit();
                near(r, g.curve.eval(t));
            }
        }
        for (id, f) in b.faces() {
            for _ in 0..4 * each {
                let p = f.surface.closest(random_in(r, &b.face_bbox(id)));
                near(r, p);
            }
        }
        out
    }

    /// Everything that finds the side of a point gives the same answer, and the
    /// right one.
    #[test]
    fn cells_rays_and_batches_agree_on_random_bodies() {
        let mut r = Rng::new(77);
        let mut seen = [0; 3];
        for b in random_bodies(5, 16).iter().chain([&plate(5)]) {
            let away = [0.0, 1e-8, 1e-5, 1e-3, 0.05];
            let points = telling_points(&mut r, b, 6, &away);
            for tol in [1e-9, 1e-7, 1e-4] {
                let batch = contains_many(b, &points, tol);
                for (p, &got) in points.iter().zip(&batch) {
                    assert_eq!(got, by_ray(b, *p, tol), "{p:?} at {tol}");
                    assert_eq!(got, contains(b, *p, tol), "{p:?} at {tol}");
                    seen[matches!(got, Side::In) as usize
                        + 2 * matches!(got, Side::On(_)) as usize] += 1;
                }
                // A solid angle knows nothing of rays, cells or faces. It feels
                // the tiny gaps along an edge when it is as close as they are
                // wide.
                for (p, got) in points.iter().zip(&batch).step_by(331) {
                    let d = closest_point(b, *p).unwrap().dist;
                    if let Side::On(_) = got {
                        // Near the end of a face both ways of being off add up.
                        assert!(d <= 1.5 * tol, "{p:?}: {d} at {tol}");
                    } else if d > 1e-6 {
                        let w = crate::audit::winding(b, *p);
                        let want = if *got == Side::In { 1.0 } else { 0.0 };
                        assert!((w - want).abs() < 1e-3, "{p:?}: {w}, {got:?}");
                    }
                }
            }
        }
        assert!(seen.iter().all(|&n| n > 3_000), "{seen:?}");
    }

    #[test]
    fn a_first_look_and_a_warm_body_give_the_same_side() {
        let mut r = Rng::new(12);
        for b in random_bodies(9, 6) {
            // A copy without any cache. It has its faces in the same order.
            let copy = || b.transformed(&Transform::IDENTITY);
            let warm = copy();
            let points = telling_points(&mut r, &b, 1, &[1e-8, 0.01]);
            let sides = contains_many(&warm, &points, 1e-7);
            for (p, side) in points.iter().zip(sides).step_by(17) {
                assert_eq!(contains(&copy(), *p, 1e-7), side);
            }
        }
    }

    #[test]
    fn points_rays_and_distances_agree_with_known_shapes() {
        let mut r = Rng::new(3);
        for (body, dist) in known() {
            let bb = body.bbox().grow(0.7);
            for _ in 0..1500 {
                let p = random_in(&mut r, &bb);
                let d = dist(p);
                let want = if d < 0.0 { Side::In } else { Side::Out };
                assert_eq!(contains(&body, p, 1e-9), want, "{p:?} at {d}");
                let c = closest_point(&body, p).unwrap();
                assert!((c.dist - d.abs()).abs() < 1e-9, "{} vs {d} at {p:?}", c.dist);
                assert!((c.p.dist(p) - c.dist).abs() < 1e-12);
                assert!(matches!(contains(&body, c.p, 1e-7), Side::On(_)));

                let dir = random_in(&mut r, &bb) - p;
                let hits = ray(&body, p, dir);
                assert_eq!(first_hit(&body, p, dir), hits.first().copied());
                assert_eq!(hits.len() % 2 == 1, d < 0.0);
                let mut inside = d < 0.0;
                let mut last = 0.0;
                for h in &hits {
                    assert!((p + dir * h.t).dist(h.p) < 1e-12 * 20.0 && dist(h.p).abs() < 1e-9);
                    assert_eq!(h.enters, !inside);
                    let mid = p + dir * (0.5 * (last + h.t));
                    assert_eq!(dist(mid) < 0.0, inside);
                    inside = h.enters;
                    last = h.t;
                }
            }
        }
    }

    #[test]
    fn the_plate_with_holes() {
        let b = plate(10);
        crate::topo::check(&b, 1e-9).unwrap();
        let mut r = Rng::new(16);
        let bb = b.bbox().grow(1.0);
        for _ in 0..20_000 {
            let p = random_in(&mut r, &bb);
            let c = |x: f64| (x / 10.0).floor() * 10.0 + 5.0;
            let hole = ((p.x - c(p.x)).powi(2) + (p.y - c(p.y)).powi(2)).sqrt() < 3.0;
            let want = b.bbox().contains(p) && !hole;
            assert_eq!(contains(&b, p, 1e-9) == Side::In, want, "{p:?}");
        }
        // Along a row of holes: in and out at every wall.
        let hits = ray(&b, vec3(-1.0, 5.0, 2.0), Vec3::X * 2.0);
        assert_eq!(hits.len(), 22);
        assert!((hits[1].t - 1.5).abs() < 1e-12 && !hits[1].enters);
        assert!(hits.windows(2).all(|w| w[0].t < w[1].t && w[0].enters != w[1].enters));
    }

    #[test]
    fn rays_through_edges_and_corners_are_worked_out() {
        let b = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        let go =
            |o: Vec3, d: Vec3| ray(&b, o, d).iter().map(|h| (h.t, h.enters)).collect::<Vec<_>>();
        let near = |got: Vec<(f64, bool)>, want: &[(f64, bool)]| {
            assert_eq!(got.len(), want.len(), "{got:?} {want:?}");
            for (g, w) in got.iter().zip(want) {
                assert!((g.0 - w.0).abs() < 1e-9 && g.1 == w.1, "{got:?} {want:?}");
            }
        };
        let s = Vec3::splat;
        // Corner to corner, then through two opposite edges.
        near(go(s(-1.0), s(1.0)), &[(1.0, true), (2.0, false)]);
        near(go(vec3(-1.0, -1.0, 0.5), vec3(1.0, 1.0, 0.0)), &[(1.0, true), (2.0, false)]);
        // Touching an edge, a corner and a face from outside.
        near(go(vec3(-1.0, 1.0, 0.5), vec3(1.0, 1.0, 0.0)), &[]);
        near(go(vec3(0.0, 2.0, 0.5), vec3(1.0, -1.0, 0.0)), &[]);
        near(go(vec3(-1.0, 0.5, 1.0), Vec3::X), &[]);
        near(go(vec3(-1.0, 1.0, 1.0), Vec3::X), &[]);
        // Out through an edge from inside, and from a face.
        near(go(s(0.5), vec3(1.0, 1.0, 0.0)), &[(0.5, false)]);
        near(go(vec3(0.5, 0.5, 0.0), Vec3::Z), &[(0.0, true), (1.0, false)]);
        near(go(vec3(0.5, 0.5, 0.0), -Vec3::Z), &[(0.0, false)]);
        // Through the top edge into the block.
        near(go(vec3(-1.0, 0.5, 1.5), vec3(2.0, 0.0, -1.0)), &[(0.5, true), (1.0, false)]);
        // Tangent to a cylinder wall, a sphere and a torus.
        let c = cylinder(&Frame::WORLD, 1.0, 2.0);
        assert!(ray(&c, vec3(-3.0, 1.0, 1.0), Vec3::X).is_empty());
        assert!(ray(&sphere(&Frame::WORLD, 1.0), vec3(-3.0, 1.0, 0.0), Vec3::X).is_empty());
        let t = torus(&Frame::WORLD, 3.0, 1.0);
        assert!(ray(&t, vec3(-9.0, 0.0, 1.0), Vec3::X).is_empty());
        // Tangent to the inner wall of the ring, but through the ring itself.
        let h = ray(&t, vec3(-9.0, 2.0, 0.0), Vec3::X);
        assert_eq!(h.len(), 2, "{h:?}");
    }

    #[test]
    fn points_lined_up_with_edges_and_corners() {
        // Every test direction that follows an axis or diagonal meets an edge.
        let mut b = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        b.append(&block(&Frame::WORLD.at(vec3(3.0, 0.0, 0.0)), vec3(1.0, 1.0, 1.0)));
        for i in -2..=10 {
            for j in -2..=4 {
                for k in -2..=4 {
                    let p = vec3(i as f64, j as f64, k as f64) * 0.5;
                    let span = |x: f64, lo: f64| (x - lo).min(lo + 1.0 - x);
                    let d = span(p.y, 0.0).min(span(p.z, 0.0));
                    let d = d.min(span(p.x, 0.0).max(span(p.x, 3.0)));
                    match contains(&b, p, 1e-9) {
                        Side::In => assert!(d > 0.0, "{p:?}"),
                        Side::Out => assert!(d < 0.0, "{p:?}"),
                        Side::On(f) => {
                            assert!(d == 0.0, "{p:?}");
                            assert!(b.face(f).surface.dist(p).abs() < 1e-12);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn closest_points_name_the_face_edge_or_vertex() {
        let b = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        let c = closest_point(&b, vec3(0.5, 0.4, 3.0)).unwrap();
        assert!(matches!(c.on, Entity::Face(f) if b.face(f).surface.normal(c.p).z.abs() == 1.0));
        assert_eq!((c.p, c.dist), (vec3(0.5, 0.4, 1.0), 2.0));
        let c = closest_point(&b, vec3(0.5, 2.0, 2.0)).unwrap();
        assert!(matches!(c.on, Entity::Edge(_)) && c.p == vec3(0.5, 1.0, 1.0));
        let c = closest_point(&b, vec3(-1.0, 2.0, 2.0)).unwrap();
        let Entity::Vertex(v) = c.on else { panic!("{c:?}") };
        assert_eq!(b.vertex(v).p, vec3(0.0, 1.0, 1.0));
        assert!(closest_point(&Body::new(), Vec3::ZERO).is_none());
    }

    /// The nearest point of the whole ellipse is off the arc, and the nearest
    /// point of the arc is not one of its ends.
    #[test]
    fn closest_point_of_an_ellipse_arc() {
        let c = Curve::Ellipse { f: Frame::WORLD, a: 3.0, b: 1.0 };
        let g = EdgeGeom::new(c, PI + 0.3, TAU - 0.4);
        let p = vec3(0.1, 0.05, 0.0);
        let t = g.nearest(p).0;
        let d = g.curve.eval(t).dist(p);
        let brute = (0..=100_000)
            .map(|i| g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 1e5).dist(p))
            .fold(f64::INFINITY, f64::min);
        assert!((d - brute).abs() < 1e-9, "{d} {brute}");
        assert!(t > g.t0 && t < g.t1);
    }

    /// The hump closest to a point is cut away. The next one is inside the face, and
    /// closer than any edge.
    #[test]
    fn closest_point_of_a_face_with_two_humps() {
        use crate::boolean::subtract;
        use crate::geom::nurbs::NurbsSurface;
        let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
        let knots = vec![0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
        let hump = |x: f64, y: f64, h: f64| {
            h * libm::exp(-((x - 20.0) * (x - 20.0)) / 200.0 - (y - 8.0) * (y - 8.0) / 40.0)
                + 0.8 * h * libm::exp(-((x - 20.0) * (x - 20.0)) / 200.0 - (y - 32.0) * (y - 32.0) / 40.0)
        };
        let points = (0..64).map(|k| vec3(at[k / 8], at[k % 8], hump(at[k / 8], at[k % 8], 12.0)));
        let s = NurbsSurface::new(3, 3, knots.clone(), knots, points.collect(), None).unwrap();
        let whole = crate::sweep::extrude_surface(&s, vec3(0.0, 0.0, -9.0)).unwrap();
        let tool = block(&Frame::WORLD.at(vec3(-1.0, -1.0, -20.0)), vec3(42.0, 21.0, 50.0));
        let b = subtract(&whole, &tool).unwrap();
        let mut inside = 0;
        for i in 0..40 {
            let p = vec3(18.0 + 0.1 * i as f64, 19.5 + 0.08 * i as f64, 17.0);
            let c = closest_point(&b, p).unwrap();
            let mut least = f64::INFINITY;
            for i in 0..=200 {
                for j in 0..=200 {
                    let q = s.eval(0.2 * i as f64, 0.2 * j as f64);
                    if q.y >= 20.0 {
                        least = least.min(q.dist(p));
                    }
                }
            }
            assert!(c.dist <= least && c.dist > least - 0.05, "{p:?} {c:?} {least}");
            inside += matches!(c.on, Entity::Face(_)) as usize;
        }
        assert!(inside > 20, "{inside}");
    }

    /// The same solids with free-form faces have the same closest points, also around
    /// a tip and beyond the ends of a face.
    #[test]
    fn closest_points_of_free_form_faces() {
        let mut r = Rng::new(35);
        for (body, dist) in known() {
            let b = crate::convert::to_nurbs(&body).unwrap();
            let bb = body.bbox().grow(3.0);
            for _ in 0..300 {
                let p = random_in(&mut r, &bb);
                let c = closest_point(&b, p).unwrap();
                assert!((c.dist - dist(p).abs()).abs() < 1e-9, "{p:?} {c:?} {}", dist(p));
                assert!((c.p.dist(p) - c.dist).abs() < 1e-12 && dist(c.p).abs() < 1e-9);
            }
        }
    }

    /// All points of a rim are equally close to a point on its axis.
    #[test]
    fn closest_points_of_a_rim_seen_from_its_axis() {
        let f = tilted();
        // A pipe, so that nothing but the rim is close.
        let outer = cylinder(&f, 2.0, 5.0);
        let b = crate::boolean::subtract(&outer, &cylinder(&f.at(f.o - f.z), 1.5, 9.0)).unwrap();
        for k in 0..200 {
            let h = 0.0371 * k as f64;
            let c = closest_point(&b, f.o - f.z * h).unwrap();
            assert!((c.dist - (2.25 + h * h).sqrt()).abs() < 1e-13, "{h}: {c:?}");
            let q = f.to_local(c.p);
            assert!(q.z.abs() < 1e-13 && ((q.x * q.x + q.y * q.y).sqrt() - 1.5).abs() < 1e-13);
        }
    }

    #[test]
    fn many_edges_on_one_face_give_the_same_answers_as_few() {
        // The top of the plate, asked often enough to use its fin tree, and
        // asked once on a fresh copy each time.
        let b = plate(4);
        let top = b.faces().map(|f| f.0).max().unwrap();
        let move_by = Transform::rotate(Vec3::ZERO, vec3(0.2, 0.3, 1.0), 0.6);
        let m = b.transformed(&move_by);
        let mut r = Rng::new(8);
        for i in 0..2000 {
            let p = vec3(42.0 * r.unit() - 1.0, 42.0 * r.unit() - 1.0, 5.0);
            let hole = {
                let c = |x: f64| (x / 10.0).floor() * 10.0 + 5.0;
                ((p.x - c(p.x)).powi(2) + (p.y - c(p.y)).powi(2)).sqrt() - 3.0
            };
            let edge = p.x.min(p.y).min(40.0 - p.x).min(40.0 - p.y);
            let want = if hole.min(edge) > 0.0 { Loc::In } else { Loc::Out };
            assert_eq!(b.chart(top).locate(p, 1e-9), want, "{p:?}");
            let q = move_by.point(p);
            let mtop = m.faces().map(|f| f.0).max().unwrap();
            assert_eq!(m.chart(mtop).locate(q, 1e-9), want, "{p:?}");
            if i < 40 {
                let fresh = plate(4);
                assert_eq!(fresh.chart(top).locate(p, 1e-9), want);
            }
        }
        // On the rim of a hole.
        let p = vec3(15.0 + 3.0 * (0.4f64).cos(), 25.0 + 3.0 * (0.4f64).sin(), 5.0);
        let Loc::On { lp, fin, .. } = b.chart(top).locate(p, 1e-9) else { panic!() };
        let e: &Edge = b.edge(b.face(top).loops[lp as usize][fin as usize].edge);
        assert!(e.geom.nearest(p).1 < 1e-12);
    }

    #[test]
    fn a_line_that_touches_the_side_of_a_hole_does_not_end_there() {
        // Points that line up with the sides of the holes, on a face with
        // enough edges for a tree.
        let b = plate(5);
        let top = b.faces().map(|f| f.0).max().unwrap();
        let move_by = Transform::rotate(Vec3::ZERO, vec3(0.2, 0.3, 1.0), 0.6);
        let m = b.transformed(&move_by);
        let mtop = m.faces().map(|f| f.0).max().unwrap();
        for i in 1..100 {
            for j in 1..100 {
                let p = vec3(0.5 * i as f64, 0.5 * j as f64, 5.0);
                let c = |x: f64| (x / 10.0).floor() * 10.0 + 5.0;
                let hole = ((p.x - c(p.x)).powi(2) + (p.y - c(p.y)).powi(2)).sqrt() - 3.0;
                if hole.abs() > 1e-6 {
                    let want = if hole > 0.0 { Loc::In } else { Loc::Out };
                    assert_eq!(b.chart(top).locate(p, 1e-9), want, "{p:?}");
                    assert_eq!(m.chart(mtop).locate(move_by.point(p), 1e-9), want, "{p:?}");
                }
            }
        }
    }

    #[test]
    fn a_point_in_line_with_square_holes_is_found_in_any_position() {
        // Sides of the holes run along the columns of the face, some of them
        // to the last bit and some all but.
        use crate::boolean::subtract;
        use crate::primitives::block;
        let holes = [(3.0, 3.0), (9.0, 3.0), (9.0, 0.0)];
        let mut r = Rng::new(7);
        for _ in 0..100 {
            let mut d = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
            let w = Frame::from_zx(d() * 200.0, d(), d());
            let at = |x: f64, y: f64, z: f64| w.o + w.x * x + w.y * y + w.z * z;
            let mut b = block(&w.at(at(-1.0, -1.0, 0.0)), vec3(12.0, 6.0, 2.0));
            for (x, y) in holes {
                let pin = block(&w.at(at(x, y, -1.0)), vec3(1.0, 1.0, 4.0));
                b = subtract(&b, &pin).unwrap();
            }
            let low = |f: &crate::topo::Face| {
                f.surface.is_plane() && f.surface.dist(w.o).abs() < 1e-9 && f.loops.len() == 4
            };
            let (id, _) = b.faces().find(|f| low(f.1)).unwrap();
            for i in 0..11 * 5 {
                let (x, y) = ((i % 11) as f64, (i / 11) as f64);
                let on = |h: &(f64, f64)| (0.0..=1.0).contains(&(x - h.0)) && (0.0..=1.0).contains(&(y - h.1));
                let loc = b.chart(id).locate(at(x, y, 0.0), 1e-7);
                assert_eq!(holes.iter().any(on), matches!(loc, Loc::On { .. }), "{x} {y} {loc:?}");
                assert_ne!(loc, Loc::Out, "{x} {y}");
            }
        }
    }

    #[test]
    fn answers_follow_edits() {
        // Balls come and go, with questions in between that build the index.
        let at = |i: usize| vec3(3.0 * (i % 7) as f64, 3.0 * (i / 7) as f64, 0.0);
        let mut b = Body::new();
        let mut live = Vec::new();
        for i in 0..210 {
            b.append(&sphere(&Frame::WORLD.at(at(i)), 1.0));
            live.push((b.faces().last().unwrap().0, at(i)));
            if i % 5 == 4 {
                let (f, gone) = live.remove(i * 7 % live.len());
                b.remove_face(f);
                assert_eq!(contains(&b, gone, 1e-9), Side::Out);
                assert_eq!(ray(&b, gone - Vec3::Z * 2.0, Vec3::Z).len(), 0);
            }
            let (f, p) = live[i * 13 % live.len()];
            assert_eq!(contains(&b, p, 1e-9), Side::In);
            assert_eq!(contains(&b, p + Vec3::Z, 1e-9), Side::On(f));
            assert_eq!(first_hit(&b, p - Vec3::Z * 2.0, Vec3::Z).unwrap().face, f);
            let c = closest_point(&b, p + Vec3::Z * 1.5).unwrap();
            assert!(c.on == Entity::Face(f) && (c.dist - 0.5).abs() < 1e-14);
        }
    }

    /// `cargo test --release -p heartwood query_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "prints timings"]
    fn query_speed() {
        for n in [10, 32] {
            let b = plate(n);
            let (lo, hi) = (b.bbox().min, b.bbox().max);
            let pad = (hi - lo) * 0.05;
            let bb = Aabb { min: lo - pad, max: hi + pad };
            let mut r = Rng::new(16);
            let count = 100_000;
            let pts: Vec<Point> = (0..count).map(|_| random_in(&mut r, &bb)).collect();
            let dirs: Vec<Vec3> = (0..count)
                .map(|_| {
                    let z = 2.0 * r.unit() - 1.0;
                    let (s, c) = sin_cos(TAU * r.unit());
                    let q = (1.0 - z * z).sqrt();
                    vec3(q * c, q * s, z)
                })
                .collect();
            let time = |what: &str, f: &dyn Fn() -> usize| {
                f();
                let t = std::time::Instant::now();
                let got = f();
                let e = t.elapsed();
                println!("{:5} holes, {what}: {e:?} for {count}, {got}", n * n);
            };
            let all = || pts.iter().zip(&dirs);
            time("contains", &|| {
                pts.iter().filter(|p| contains(&b, **p, 1e-7) == Side::In).count()
            });
            time("ray, all hits", &|| all().map(|(p, d)| ray(&b, *p, *d).len()).sum());
            time("ray, first hit", &|| all().filter_map(|(p, d)| first_hit(&b, *p, *d)).count());
            time("closest point", &|| {
                pts.iter().take(1000).filter_map(|p| closest_point(&b, *p)).count()
            });
        }
    }

    /// Rays from points near the body, some of them right at an edge or corner.
    fn telling_rays(r: &mut Rng, b: &Body) -> Vec<(Point, Vec3)> {
        let from = telling_points(r, b, 2, &[0.0, 1e-7, 0.3]);
        let to = telling_points(r, b, 1, &[0.0, 1e-7]);
        let mut rays: Vec<(Point, Vec3)> = Vec::new();
        for (i, &o) in from.iter().enumerate() {
            let p = to[(r.unit() * to.len() as f64) as usize];
            rays.push((o, if i % 50 == 7 { Vec3::ZERO } else { p - o }));
        }
        rays
    }

    #[test]
    fn batches_of_rays_agree_with_single_rays() {
        let mut r = Rng::new(31);
        let (mut hits, mut odd, mut all) = (0, 0, 0);
        for b in random_bodies(21, 12).iter().chain([&plate(5), &Body::new()]) {
            let rays = telling_rays(&mut r, b);
            let batch = rays_many(b, &rays);
            assert_eq!(batch.len(), rays.len());
            for (&(o, d), got) in rays.iter().zip(batch.iter()) {
                assert_eq!(got, ray(b, o, d), "{o:?} {d:?}");
                assert_eq!(got.first().copied(), first_hit(b, o, d), "{o:?} {d:?}");
                // In and out take turns.
                let turns = got.windows(2).all(|w| w[0].enters != w[1].enters && w[0].t <= w[1].t);
                odd += !(turns && got.last().is_none_or(|h| !h.enters)) as usize;
                all += 1;
                hits += got.len();
            }
            assert_eq!(batch.all().len(), batch.iter().map(<[_]>::len).sum::<usize>());
        }
        assert!(hits > 5_000, "{hits}");
        // Where three faces meet there can be a gap wider than the tolerance, and
        // these rays are aimed at such places.
        assert!(1000 * odd <= all, "{odd} of {all}");
        assert!(rays_many(&plate(1), &[]).is_empty());
    }

    #[test]
    fn closest_points_are_closest_and_batches_agree() {
        let mut r = Rng::new(32);
        for b in random_bodies(22, 12).iter().chain([&plate(5)]) {
            let points = telling_points(&mut r, b, 2, &[1e-8, 0.02, 0.5]);
            // Points of the boundary to compare with.
            let mut others: Vec<Point> = Vec::new();
            for (id, f) in b.faces() {
                for _ in 0..20 {
                    let p = f.surface.closest(random_in(&mut r, &b.face_bbox(id)));
                    if b.chart(id).contains(p) {
                        others.push(p);
                    }
                }
            }
            for (_, e) in b.edges() {
                others.extend([e.geom.start(), e.geom.mid(), e.geom.end()]);
            }
            let all = closest_many(b, &points);
            for (i, (p, c)) in points.iter().zip(all).enumerate() {
                assert_eq!(c, closest_point(b, *p), "{p:?}");
                let c = c.unwrap();
                assert!((c.p.dist(*p) - c.dist).abs() < 1e-12);
                let least = others.iter().map(|q| q.dist(*p)).fold(f64::INFINITY, f64::min);
                assert!(c.dist <= least + 1e-7, "{p:?} {c:?} {least}");
                if i % 7 == 0 {
                    assert!(matches!(contains(b, c.p, 1e-6), Side::On(_)), "{p:?} {c:?}");
                }
            }
        }
        assert_eq!(closest_many(&Body::new(), &[Vec3::ZERO]), [None]);
    }

    #[test]
    fn the_number_of_threads_makes_no_difference() {
        let b = &random_bodies(23, 1)[0];
        let (points, dirs): (Vec<_>, Vec<_>) = {
            let mut r = Rng::new(33);
            let bb = b.bbox().grow(0.5);
            (0..40_000).map(|_| (random_in(&mut r, &bb), random_in(&mut r, &bb))).unzip()
        };
        let rays: Vec<_> = points.iter().copied().zip(dirs).collect();
        let run = |threads: usize| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            // A body that nobody has asked about.
            let b = b.transformed(&Transform::IDENTITY);
            pool.install(|| {
                (contains_many(&b, &points, 1e-7), rays_many(&b, &rays), closest_many(&b, &points))
            })
        };
        let one = run(1);
        for threads in [2, 5] {
            assert!(run(threads) == one);
        }
    }

    /// A body that was changed gives the same answers as one that was made that
    /// way.
    #[test]
    fn answers_do_not_depend_on_history() {
        let mut r = Rng::new(34);
        for b in random_bodies(24, 6) {
            let mut c = b.clone();
            // Far away and gone again, with questions in between.
            let far = block(&Frame::WORLD.at(Vec3::splat(50.0)), Vec3::splat(9.0));
            let old: Vec<FaceId> = c.faces().map(|f| f.0).collect();
            c.append(&far);
            assert_eq!(contains_many(&c, &[Vec3::splat(55.0); 100], 1e-7)[99], Side::In);
            assert!(closest_point(&c, Vec3::splat(60.0)).is_some());
            let new: Vec<FaceId> = c.faces().map(|f| f.0).filter(|f| !old.contains(f)).collect();
            new.iter().for_each(|f| _ = c.remove_face(*f));
            assert_eq!(c.bbox(), b.bbox());
            let points = telling_points(&mut r, &b, 1, &[1e-8, 0.1]);
            let rays = telling_rays(&mut r, &b);
            assert_eq!(contains_many(&b, &points, 1e-7), contains_many(&c, &points, 1e-7));
            assert_eq!(closest_many(&b, &points), closest_many(&c, &points));
            assert_eq!(rays_many(&b, &rays), rays_many(&c, &rays));
        }
    }

    /// Frames at any place, turned any way.
    fn any_frame(r: &mut Rng) -> Frame {
        let mut v = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
        Frame::from_zx(v() * 10.0, v(), v())
    }

    #[test]
    fn the_closest_point_from_a_place_on_the_axis_is_on_the_body() {
        let mut r = Rng::new(9);
        for _ in 0..200 {
            let f = any_frame(&mut r);
            let at = |z: f64| f.o + f.z * z;
            let pipe = crate::boolean::subtract(
                &cylinder(&f, 9.0, 30.0),
                &cylinder(&f.at(at(-1.0)), 2.0, 40.0),
            );
            for (b, p, d) in [
                (cylinder(&f, 2.0, 30.0), at(15.0), 2.0),
                (cone(&f, 2.0, 1.0, 30.0), at(15.0), 1.5 * 30.0 / 901f64.sqrt()),
                (torus(&f, 5.0, 1.0), at(0.0), 4.0),
                // Above the end of a pipe an edge is closest.
                (pipe.unwrap(), at(35.0), 29f64.sqrt()),
            ] {
                let c = closest_point(&b, p).unwrap();
                assert!((c.dist - d).abs() < 1e-9 && (c.p.dist(p) - d).abs() < 1e-9, "{c:?} {d}");
                assert!(matches!(contains(&b, c.p, 1e-7), Side::On(_)), "{c:?}");
            }
        }
    }

    #[test]
    fn rays_through_the_tip_of_a_cone_go_in_and_out_once() {
        let mut r = Rng::new(5);
        for _ in 0..200 {
            let f = any_frame(&mut r);
            let (r0, h) = (0.5 + 3.0 * r.unit(), 0.5 + 3.0 * r.unit());
            let b = cone(&f, r0, 0.0, h);
            let tip = f.o + f.z * h;
            for _ in 0..10 {
                let k = 0.1 + 0.8 * r.unit();
                let side = f.x * (r.unit() - 0.5) + f.y * (r.unit() - 0.5);
                let o = tip - f.z * (k * h) + side * (k * r0);
                let d = (tip - o).unit();
                let ways = |o, d| ray(&b, o, d).iter().map(|h| h.enters).collect::<Vec<_>>();
                assert_eq!(ways(o, d), [false], "{o:?} {d:?}");
                assert_eq!(ways(tip + d * 3.0, -d), [true, false], "{o:?} {d:?}");
            }
        }
    }

    #[test]
    fn a_ray_that_leaves_through_an_edge_it_grazes_is_seen_to_leave() {
        let w = Frame::WORLD;
        let b = crate::boolean::subtract(
            &block(&w, vec3(10.0, 10.0, 5.0)),
            &block(&w.at(vec3(5.0, -1.0, 2.0)), vec3(9.0, 12.0, 9.0)),
        );
        let b = b.unwrap();
        let mut r = Rng::new(6);
        for _ in 0..1000 {
            // Along the step, less than the tolerance below or above it.
            let o = vec3(4.0, 1.0 + 8.0 * r.unit(), 2.0 - 1.2e-7 * r.unit());
            let d = vec3(1.0, 0.0, 4e-8 * (r.unit() - 0.5));
            let hits = ray(&b, o, d);
            assert_eq!(hits.len() % 2, 1, "{o:?} {d:?} {hits:?}");
            assert!(!hits.last().unwrap().enters);
        }
    }

    #[test]
    fn rays_next_to_the_pole_of_a_free_form_body() {
        let mut r = Rng::new(3);
        let turned = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0));
        for f in [Frame::WORLD, turned] {
            for (b, z) in [(sphere(&f, 1.0), 1.0), (cone(&f, 1.0, 0.0, 2.0), 2.0)] {
                let b = crate::convert::to_nurbs(&b).unwrap();
                let tip = f.to_world(vec3(0.0, 0.0, z));
                for i in 0..200 {
                    let u = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
                    let o = f.to_world(vec3(0.1, 0.05, 0.5)) + u * 0.3;
                    let aim = tip + u * [0.0, 1e-9, 1e-7, 1e-4][i % 4];
                    let ways = |o, d| ray(&b, o, d).iter().map(|h| h.enters).collect::<Vec<_>>();
                    let d = (aim - o).unit();
                    assert_eq!(ways(o, d), [false], "{o:?} {d:?}");
                    assert_eq!(ways(aim + d * 2.0, -d), [true, false], "{o:?} {d:?}");
                }
            }
        }
    }

    #[test]
    fn a_point_that_is_not_a_number_does_not_spoil_its_neighbours() {
        let b = cylinder(&Frame::WORLD, 2.0, 5.0);
        let at = |x: f64| vec3(x, 0.0, 1.0);
        let got = closest_many(&b, &[at(1.0), at(f64::NAN), at(3.0), at(9.0)]);
        let got: Vec<_> = got.iter().map(|c| c.map(|c| c.dist)).collect();
        assert_eq!(got, [Some(1.0), None, Some(1.0), Some(7.0)]);
        assert_eq!(closest_point(&b, at(f64::NAN)), None);
    }

    /// Bodies that nobody has asked yet, asked by several threads at once.
    #[test]
    fn threads_that_ask_a_new_body_together_get_the_right_answers() {
        use std::sync::Barrier;
        let mut row = Body::new();
        for i in 0..400 {
            row.append(&block(&Frame::WORLD.at(vec3(2.0 * i as f64, 0.0, 0.0)), Vec3::splat(1.0)));
        }
        let (few, all) = (4, 400);
        let mut short = Body::new();
        for i in 0..few {
            short.append(&block(&Frame::WORLD.at(vec3(2.0 * i as f64, 0.0, 0.0)), Vec3::splat(1.0)));
        }
        let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        let ask = |b: &Body, n: usize| {
            let down = |i: usize| (vec3(2.0 * (i % n) as f64 + 0.5, 0.5, 3.0), -Vec3::Z);
            let rays: Vec<_> = (0..1200).map(down).collect();
            assert!(rays_many(b, &rays).iter().all(|h| h.len() == 2));
            assert!(rays.iter().take(30).all(|r| ray(b, r.0, r.1).len() == 2));
            let points: Vec<_> = (0..1200).map(|i| down(i).0 - Vec3::Z * 2.5).collect();
            assert!(contains_many(b, &points, 1e-7).iter().all(|s| *s == Side::In));
            assert!((crate::mass::volume(b) - n as f64).abs() < 1e-9);
        };
        for (base, n, rounds) in [(&short, few, 400), (&row, all, 40)] {
            for _ in 0..rounds {
                let b = base.transformed(&Transform::IDENTITY);
                let start = Barrier::new(2);
                std::thread::scope(|s| {
                    s.spawn(|| {
                        start.wait();
                        pool.install(|| rayon::join(|| ask(&b, n), || ask(&b, n)));
                    });
                    start.wait();
                    ask(&b, n);
                });
            }
        }
    }

    /// A sheet with two hills, of which one is cut away. From above the hole the
    /// other hill is closest, though the whole surface comes closer.
    #[test]
    fn the_closest_point_of_a_free_form_face_can_lie_inside_it() {
        use crate::geom::nurbs::NurbsSurface;
        let hill = |x: f64, y: f64| libm::exp(-14.0 * (x * x + y * y));
        let n = 24;
        let at = |i: usize| 2.0 * i as f64 / (n - 1) as f64 - 1.0;
        let high = |x: f64, y: f64| 0.8 * hill(x - 0.5, y) + 0.7 * hill(x + 0.5, y);
        let points = (0..n * n).map(|k| (at(k % n), at(k / n))).map(|(x, y)| vec3(x, y, high(x, y)));
        let mut knots = vec![0.0; 4];
        knots.extend((1..n - 3).map(|i| i as f64));
        knots.extend([(n - 3) as f64; 4]);
        let s = NurbsSurface::new(3, 3, knots.clone(), knots, points.collect(), None).unwrap();
        let hole = cylinder(&Frame::WORLD.at(vec3(0.5, 0.0, -5.0)), 0.3, 10.0);
        let b = crate::sweep::extrude_surface(&s, vec3(0.0, 0.0, -2.0)).unwrap();
        let b = crate::boolean::subtract(&b, &hole).unwrap();
        // Many points of the hill that is left.
        let end = (n - 3) as f64;
        let spread = |k: usize| s.eval(end * (k % 100) as f64 / 200.0, end * (k / 100) as f64 / 99.0);
        let hill: Vec<Point> = (0..100 * 100).map(spread).filter(|p| p.x < 0.1).collect();
        for i in 0..200 {
            let p = vec3(-0.9 + 0.09 * (i % 20) as f64, 0.03, 0.4 + 0.08 * (i / 20) as f64);
            let d = hill.iter().map(|q| q.dist(p)).fold(f64::INFINITY, f64::min);
            let c = closest_point(&b, p).unwrap();
            assert!(c.dist < d + 1e-9, "{p:?}: {c:?}, not {d}");
            assert!(matches!(contains(&b, c.p, 1e-7), Side::On(_)), "{p:?}: {c:?}");
        }
    }
}
