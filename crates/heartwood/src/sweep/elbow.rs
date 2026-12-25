//! Corners of a path next to an arc.
//!
//! Where two lines meet at an angle, `pipe` cuts both sides in the plane halfway, and
//! every wall of one side meets its own wall of the other side there. Next to an arc
//! that plane is only right on the outer side of the corner, where both sides go
//! straight on until they meet. On the inner side one of the walls is bent. There the
//! walls over one point of the profile meet where both sides are equally far from the
//! path, and all these places form a surface through the corner. Seen along the axis of
//! the corner, it is a parabola between a line and an arc, and an ellipse or a hyperbola
//! between two arcs.
//!
//! So each side is made with a straight piece added to it, and cut along this surface.
//! Then the sides are united. This needs arcs that lie in the plane of the corner: for
//! all others, no two walls meet over the same point of the profile.
//!
//! The booleans would also unite sides that run into each other elsewhere. So
//! [`sweep`] proves first that they do not.

use super::draw::{Draw, Turn};
use super::limits;
use super::motion::support;
use super::near::close_pairs;
use super::path::{PathError, Piece, Way};
use super::pipe::{Walk, rename};
use super::profile::{Profile, ProfileError};
use super::section::regions;
use super::{SweepError, extrude_symmetric};
use crate::TOL;
use crate::boolean::{subtract, union};
use crate::geom::nurbs::NurbsCurve;
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Vec2, Vec3, atan2, sin_cos};
use crate::relate::closer_than;
use crate::topo::{Body, VertId};
use std::f64::consts::FRAC_PI_2;

/// The sine of the smallest angle at which two walls may cross on the inner side when
/// one of them is bent. Two flat ones meet in the plane halfway at any angle.
const SLIMMEST: f64 = 1e-3;

/// One side of a corner in its plane, with the corner at the origin: a line or a
/// circle.
#[derive(Clone, Copy)]
struct Track {
    /// The direction of travel at the corner.
    d: Vec2,
    /// Square to that, to the outer side of the corner.
    out: Vec2,
    centre: Option<Vec2>,
}

impl Track {
    fn new(d: Vec2, centre: Option<Vec2>) -> Track {
        Track { d, out: vec2(d.y, -d.x), centre }
    }

    /// Whether a circle turns to the left.
    fn turns_left(&self, c: Vec2) -> bool {
        vec2(c.y, -c.x).dot(self.d) > 0.0
    }

    /// The direction of travel at a place that the track passes on one of its sides.
    fn along(&self, x: Vec2) -> Vec2 {
        let Some(c) = self.centre else { return self.d };
        let r = x - c;
        let turned = vec2(-r.y, r.x) / r.norm();
        if self.turns_left(c) { turned } else { -turned }
    }

    /// The place `long` behind the corner on the track, and `q` farther out than it.
    fn beside(&self, long: f64, q: f64) -> Vec2 {
        let Some(c) = self.centre else { return self.d * long + self.out * q };
        let turn = long / c.norm();
        let (s, k) = sin_cos(if self.turns_left(c) { turn } else { -turn });
        let r = -c * (self.radius(c, q) / c.norm());
        c + r * k + vec2(-r.y, r.x) * s
    }

    /// Draws the way beside the track to `to`, along the track or `back`.
    fn draw(&self, d: &mut Draw, to: Vec2, back: bool) {
        match self.centre {
            Some(c) if self.turns_left(c) != back => d.arc_to(c, to, Turn::Left),
            Some(c) => d.arc_to(c, to, Turn::Right),
            None => d.line_to(to),
        };
    }

    /// The radius of the circle that is `q` farther out than the track.
    fn radius(&self, c: Vec2, q: f64) -> f64 {
        if c.dot(self.out) > 0.0 { c.norm() - q } else { c.norm() + q }
    }
}

/// Where the lines or circles meet that are `q` farther out than the two tracks, so
/// that they turn the same way as at the corner.
fn meet(a: &Track, b: &Track, q: f64) -> Option<Vec2> {
    let both = match (a.centre, b.centre) {
        (None, None) => {
            // Both have the same distance from the corner.
            let x = (a.out + b.out) * (q / (1.0 + a.out.dot(b.out)));
            [x, x]
        }
        (Some(c), Some(e)) => {
            let (r, s) = (a.radius(c, q), b.radius(e, q));
            let (w, d) = (e - c, (e - c).norm());
            let along = 0.5 * (d * d + (r - s) * (r + s)) / d;
            let aside = ((r - along) * (r + along)).sqrt();
            let u = w / d;
            let (foot, up) = (c + u * along, vec2(-u.y, u.x) * aside);
            if r <= 0.0 || s <= 0.0 {
                return None;
            }
            [foot + up, foot - up]
        }
        (Some(c), None) | (None, Some(c)) => {
            let (line, bend) = if a.centre.is_none() { (a, b) } else { (b, a) };
            let r = bend.radius(c, q);
            let from = line.out * q;
            let along = (c - from).dot(line.d);
            let away = (c - from).dot(line.out);
            let half = ((r - away) * (r + away)).sqrt();
            if r <= 0.0 {
                return None;
            }
            [along - half, along + half].map(|k| from + line.d * k)
        }
    };
    let least = if a.centre.or(b.centre).is_some() { SLIMMEST } else { 0.0 };
    let turns =
        |x: &Vec2| x.x.is_finite() && x.y.is_finite() && a.along(*x).cross(b.along(*x)) > least;
    both.into_iter().find(turns)
}

/// What a corner takes from its two sides, and what it adds to them.
struct Elbow {
    /// The path before and behind it.
    tracks: [Track; 2],
    /// How far the profile reaches to the outer and to the inner side, or more.
    far: [f64; 2],
    /// The length of the straight pieces.
    extra: f64,
    /// How far along both sides the cut reaches.
    depth: [f64; 2],
    /// What goes away from each.
    tools: [Body; 2],
}

impl Elbow {
    /// The corner between two pieces. `f` is the profile at the end of the first one.
    /// `None` if the pieces do not lie in one plane, or do not meet well enough.
    fn new(w: &Walk, p: &Piece, q: &Piece, f: &Frame) -> Option<Elbow> {
        let (s, t) = (p.directions().1, q.directions().0);
        let axis = s.cross(t).try_unit()?;
        let plane = Frame::from_zx(p.b, axis, s);
        let centre = |p: &Piece| match &p.way {
            Way::Line => Some(None),
            Way::Bend(b) => {
                let flat = b.axis.cross(axis).norm() * (p.length() + w.reach) <= w.step();
                let c = plane.to_local(b.c);
                flat.then_some(Some(vec2(c.x, c.y)))
            }
            Way::Curve(_) => None,
        };
        let flat = |v: Vec3| vec2(v.dot(plane.x), v.dot(plane.y));
        let (a, b) = (Track::new(flat(s), centre(p)?), Track::new(flat(t), centre(q)?));
        // How far the profile reaches to the outer and to the inner side.
        let out = plane.x * a.out.x + plane.y * a.out.y;
        let out = vec2(out.dot(f.x), out.dot(f.y));
        let far = [out, -out].map(|d| support(w.segs, d).max(0.0));
        let tan = a.d.cross(b.d) / (1.0 + a.d.dot(b.d));
        [0.05, 0.002].into_iter().find_map(|more| {
            let [wide, deep] = far.map(|far| far + more * w.reach);
            let tip = (a.out + a.d * tan) * wide;
            let inner = meet(&a, &b, -deep)?;
            // The curve on the inner side, from its inner end to the corner.
            let seam = conic(&a, &b, inner, meet(&a, &b, -0.5 * deep)?)?;
            let extra = wide * tan + 0.1 * w.reach;
            let tool = |t: &Track, ahead: Vec2| -> Option<Body> {
                let mut d = Profile::on(plane);
                let end = ahead * (extra + 0.1 * w.reach);
                d.move_to(vec2(0.0, 0.0)).line_to(tip).line_to(t.out * wide + end);
                d.line_to(end - t.out * deep);
                if let Some(c) = t.centre {
                    // Along the inner side of the piece.
                    let from = -t.out * deep;
                    d.line_to(from);
                    let left = (from - c).cross(inner - c) > 0.0;
                    d.arc_to(c, inner, if left { Turn::Left } else { Turn::Right });
                } else {
                    d.line_to(inner);
                }
                match &seam {
                    Some(c) => d.curve_to(c),
                    None => d.line_to(vec2(0.0, 0.0)),
                };
                d.close();
                extrude_symmetric(&d.build().ok()?, 2.2 * w.reach).ok()
            };
            let depth = |t: &Track| match t.centre {
                None => inner.dot(t.d).abs(),
                Some(c) => c.norm() * atan2((-c).cross(inner - c), (-c).dot(inner - c)).abs(),
            };
            let bent = a.centre.or(b.centre).is_some();
            Some(Elbow {
                tracks: [a, b],
                // Then no piece of the outline that these belong to is too short.
                far: [
                    far[0].max(if bent { 4.0 * TOL / tan } else { 10.0 * TOL }),
                    far[1].max(10.0 * TOL),
                ],
                extra,
                depth: [depth(&a), depth(&b)],
                tools: [tool(&a, a.d)?, tool(&b, -b.d)?],
            })
        })
    }
}

impl Elbow {
    /// Whether the parts of the sweep that reach this far before and behind the corner
    /// meet in the cut only. They do when the strip that they cover in the plane of the
    /// corner has an outline that stays clear of itself.
    fn stays_clear(&self, long: [f64; 2]) -> Result<(), ProfileError> {
        let ([a, b], [out, deep]) = (&self.tracks, self.far);
        let Some(inner) = meet(a, b, -deep) else { return Err(ProfileError::Empty) };
        let tip = (a.out + b.out) * (out / (1.0 + a.out.dot(b.out)));
        let mut d = Profile::on(Frame::WORLD);
        d.move_to(a.beside(-long[0], -deep)).line_to(a.beside(-long[0], out));
        if a.centre.is_some() {
            a.draw(&mut d, a.out * out, false);
        }
        d.line_to(tip);
        if b.centre.is_some() {
            d.line_to(b.out * out);
        }
        b.draw(&mut d, b.beside(long[1], out), false);
        d.line_to(b.beside(long[1], -deep));
        b.draw(&mut d, inner, true);
        a.draw(&mut d, a.beside(-long[0], -deep), true);
        d.close().build().map(|_| ())
    }
}

/// The places where both sides are equally far from the path, from one of them to the
/// corner. `Some(None)` for a line.
#[allow(clippy::option_option)]
fn conic(a: &Track, b: &Track, from: Vec2, mid: Vec2) -> Option<Option<NurbsCurve>> {
    // The tangent halves the angle between the two sides.
    let tangent = |x: Vec2| a.along(x) - b.along(x);
    let (d, e) = (tangent(from), tangent(vec2(0.0, 0.0)));
    let turn = d.cross(e);
    if turn.abs() <= 1e-10 * d.norm() * e.norm() {
        return Some(None);
    }
    // Where the tangents at both ends meet, and how strongly the curve is drawn to it.
    let top = from + d * ((-from).cross(e) / turn);
    let whole = (top - from).cross(-from);
    let [x, y, z] =
        [(top - mid).cross(-mid), (-mid).cross(from - mid), (from - mid).cross(top - mid)]
            .map(|part| part / whole);
    let weight = 0.5 * y / (x * z).sqrt();
    if !(x > 0.0 && z > 0.0 && weight > 0.0 && weight.is_finite()) {
        return None;
    }
    let up = |p: Vec2| Vec3::new(p.x, p.y, 0.0);
    let points = vec![up(from), up(top), Vec3::ZERO];
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    NurbsCurve::new(2, knots, points, Some(vec![1.0, weight, 1.0])).ok().map(Some)
}

/// A part of the sweep.
struct Part {
    body: Body,
    /// The piece of the path that it follows.
    piece: u32,
}

/// The sweep along a path that has corners in front of the pieces with these numbers.
///
/// Three proofs together show that it meets itself nowhere. Within a smooth run of the
/// path, it is the one that all pipes need. Around a corner, the strip that both sides
/// cover in their plane has an outline that does not touch itself. And all parts that do
/// not follow each other are farther than [`TOL`] from each other.
pub(super) fn sweep(w: &Walk, corners: &[usize]) -> Result<Body, SweepError> {
    let m = w.pieces.len();
    // Where the profile gets to along some pieces, the first of them with this number.
    let walked = |pieces: &[Piece], f: Frame, name: usize| -> Result<Frame, SweepError> {
        let part = Walk { pieces, closed: false, f, ..*w };
        let (_, end) = part.walk(0.0).map_err(|e| rename(e, |i| (i + name as u32) % m as u32))?;
        Ok(Frame::from_zx(pieces[pieces.len() - 1].b, end.t, end.x))
    };
    let behind = |k: usize, end: &Frame| -> Result<Frame, SweepError> {
        let t = w.pieces[k].directions().0;
        Ok(Frame::from_zx(end.o, t, w.around_corner(k, end.z, t, end.x)?))
    };
    let mut all: Vec<Elbow> = Vec::with_capacity(corners.len());
    // The runs between the corners. A closed path starts at its first corner.
    let mut runs: Vec<Vec<usize>> = Vec::with_capacity(corners.len() + 1);
    let mut f = w.f;
    if w.closed {
        for (i, &from) in corners.iter().enumerate() {
            let to = corners.get(i + 1).copied().unwrap_or(corners[0] + m);
            runs.push((from..to).map(|k| k % m).collect());
        }
        let k = corners[0];
        let end = if k == 0 {
            // The profile was drawn behind this corner.
            let s = w.pieces[m - 1].directions().1;
            Frame::from_zx(f.o, s, around(f.z, s, f.x))
        } else {
            walked(&w.pieces[..k], f, 0)?
        };
        all.push(elbow(w, k, &end)?);
        f = behind(k, &end)?;
    } else {
        let mut from = 0;
        for &to in corners.iter().chain([&m]) {
            runs.push((from..to).collect());
            from = to;
        }
    }
    let start = f;
    let mut parts: Vec<Part> = Vec::new();
    // How far the parts next to each corner reach before and behind it.
    let mut long: Vec<[f64; 2]> = vec![[0.0; 2]; corners.len()];
    for (i, names) in runs.iter().enumerate() {
        let pieces: Vec<Piece> = names.iter().map(|&k| w.pieces[k].clone()).collect();
        let end = walked(&pieces, f, names[0])?;
        let head = if w.closed { Some(i) } else { i.checked_sub(1) };
        let tail = if i + 1 < runs.len() {
            all.push(elbow(w, runs[i + 1][0], &end)?);
            Some(all.len() - 1)
        } else {
            w.closed.then_some(0)
        };
        let ends = [head, tail].map(|c| c.map(|c| &all[c]));
        let far = run(w, &pieces, names, f, ends, &mut parts)?;
        head.into_iter().for_each(|c| long[c][1] = far[0]);
        tail.into_iter().for_each(|c| long[c][0] = far[1]);
        if let Some(c) = tail {
            f = behind(corners[c], &end)?;
        }
    }
    if w.closed && !w.comes_back(&start, f.x) {
        return Err(PathError::Twisted.into());
    }
    for ((c, long), &k) in all.iter().zip(long).zip(corners) {
        let (a, b) = (((k + m - 1) % m) as u32, k as u32);
        c.stays_clear(long).map_err(|e| match e {
            ProfileError::Contact(..) => PathError::Contact(a.min(b), a.max(b)),
            _ => PathError::NotProved(a.min(b), a.max(b)),
        })?;
    }
    put_together(w, parts)
}

/// The corner in front of piece `k`. `f` is the profile where it gets there.
fn elbow(w: &Walk, k: usize, f: &Frame) -> Result<Elbow, PathError> {
    let m = w.pieces.len();
    let (p, q) = (&w.pieces[(k + m - 1) % m], &w.pieces[k]);
    let angle = p.directions().1.angle(q.directions().0);
    Elbow::new(w, p, q, f).ok_or(PathError::Kink(k as u32, angle))
}

/// The direction `x` after the smallest rotation that takes `s` to `t`.
pub(super) fn around(s: Vec3, t: Vec3, x: Vec3) -> Vec3 {
    x - (s + t) * (x.dot(t) / (1.0 + s.dot(t)))
}

/// Adds the parts of the sweep between two corners: one next to each corner, and the rest
/// between these. `f` is the profile at the start. The result says how long the parts next
/// to the corners are.
fn run(
    w: &Walk,
    pieces: &[Piece],
    names: &[usize],
    f: Frame,
    ends: [Option<&Elbow>; 2],
    parts: &mut Vec<Part>,
) -> Result<[f64; 2], SweepError> {
    let n = pieces.len();
    let outer = [0, n - 1];
    // How much of the first and of the last piece can go to the parts at the corners.
    let need = [0, 1].map(|i| ends[i].map_or(0.0, |c| c.depth[1 - i]));
    let mut room = outer.map(|k| pieces[k].length());
    if n == 1 && ends.iter().all(|c| c.is_some()) {
        let left = 0.5 * (room[0] - need[0] - need[1]);
        room = need.map(|need| need + left);
    }
    let mut long = [0.0; 2];
    for i in [0, 1].into_iter().filter(|&i| ends[i].is_some()) {
        // With a quarter turn at most, all of the part and of the straight piece added to
        // it stay on one side of the section at its other end.
        let p = &pieces[outer[i]];
        let quarter = p.bend().map_or(f64::INFINITY, |b| p.length() / b.angle * FRAC_PI_2);
        long[i] = if room[i] > quarter { quarter.min(0.75 * room[i]) } else { room[i] };
        if long[i] <= need[i] + 2.0 * TOL {
            return Err(PathError::TooShort(names[outer[i]] as u32).into());
        }
    }
    let whole = [0, 1].map(|i| ends[i].is_none() || long[i] == room[i]);
    let share = [0, 1].map(|i| long[i] / pieces[outer[i]].length());
    // The part of a piece between these fractions of it.
    let cut = |k: usize, from: f64, to: f64| match from == 0.0 && to == 1.0 {
        true => pieces[k].clone(),
        false => pieces[k].part(from, to),
    };
    let next_to = |i: usize| match i {
        0 => cut(0, 0.0, share[0].min(1.0)),
        _ => cut(n - 1, 1.0 - share[1].min(1.0), 1.0),
    };
    // What is left between them, with the names of the pieces.
    let mut rest: Vec<(Piece, usize)> = Vec::with_capacity(n);
    for k in 0..n {
        let from = if k == 0 { share[0] } else { 0.0 };
        let to = if k == n - 1 { 1.0 - share[1] } else { 1.0 };
        let gone = match n {
            1 => whole[0] && whole[1],
            _ => (0..2).any(|i| k == outer[i] && ends[i].is_some() && whole[i]),
        };
        if !gone {
            rest.push((cut(k, from, to), names[k]));
        }
    }

    let name = |i: usize| names[outer[i]] as u32;
    let unsure = |i: usize| PathError::NotProved(name(i), name(i));
    let start = f;
    let mut f = f;
    // The straight pieces that are added beyond the corners.
    let mut stubs: Vec<(Body, usize)> = Vec::new();
    let mut end_part = |i: usize, c: &Elbow, f: Frame, parts: &mut Vec<Part>| {
        let named = |e: SweepError| match e {
            SweepError::Path(PathError::TooTight(_)) => PathError::TooTight(name(i)).into(),
            SweepError::Path(_) => unsure(i).into(),
            e => e,
        };
        let p = next_to(i);
        let (s, t) = p.directions();
        let more = [Piece::line(p.a - s * c.extra, p.a), Piece::line(p.b, p.b + t * c.extra)];
        let along = match (p.is_line(), i) {
            (true, 0) => vec![Piece::line(more[0].a, p.b)],
            (true, _) => vec![Piece::line(p.a, more[1].b)],
            (_, 0) => vec![more[0].clone(), p.clone()],
            _ => vec![p.clone(), more[1].clone()],
        };
        let from = if i == 0 { Frame { o: more[0].a, ..f } } else { f };
        let (body, end) = tube(w, &along, from).map_err(named)?;
        w.at(&along, from).stays_clear_of_itself().map_err(|e| named(e.into()))?;
        let body = subtract(&body, &c.tools[1 - i]).map_err(|_| unsure(i))?;
        parts.push(Part { body, piece: name(i) });
        let end = Frame { o: p.b, ..end };
        let from = if i == 0 { from } else { end };
        stubs.push((tube(w, &more[i..=i], from).map_err(named)?.0, i));
        Ok::<Frame, SweepError>(end)
    };
    if let Some(c) = ends[0] {
        f = end_part(0, c, f, parts)?;
    }
    let mut middle = None;
    if !rest.is_empty() {
        let (pieces, called): (Vec<Piece>, Vec<usize>) = rest.into_iter().unzip();
        let named = |e: SweepError, all: &[usize]| match e {
            SweepError::Path(e) => rename(e, |i| all[i as usize] as u32).into(),
            e => e,
        };
        let (body, end) = tube(w, &pieces, f).map_err(|e| named(e, &called))?;
        // The proof takes in the pieces next to the corners. It takes them one by one,
        // since both may be at the same corner.
        for i in [0, 1].into_iter().filter(|&i| ends[i].is_some()) {
            let (mut pieces, mut called) = (pieces.clone(), called.clone());
            let k = i * pieces.len();
            pieces.insert(k, next_to(i));
            called.insert(k, names[outer[i]]);
            let from = if i == 0 { start } else { f };
            let all = w.at(&pieces, from);
            all.stays_clear_of_itself().map_err(|e| named(e.into(), &called))?;
        }
        middle = Some(parts.len());
        parts.push(Part { body, piece: called[0] as u32 });
        f = end;
    }
    if let Some(c) = ends[1] {
        end_part(1, c, f, parts)?;
    }
    if let Some(m) = middle {
        for (stub, i) in &stubs {
            if !matches!(closer_than(stub, &parts[m].body, TOL), Ok(false)) {
                return Err(unsure(*i).into());
            }
        }
    }
    Ok(long)
}

/// The sweep along some pieces that go on smoothly, and the profile at their end.
fn tube(w: &Walk, pieces: &[Piece], f: Frame) -> Result<(Body, Frame), SweepError> {
    let part = w.at(pieces, f);
    let (tube, end) = part.walk(0.0)?;
    let body = tube.assemble(tube.walls()?, part.size());
    Ok((body, Frame::from_zx(pieces[pieces.len() - 1].b, end.t, end.x)))
}

/// Unites the parts in their order. Those that do not follow each other must be apart.
fn put_together(w: &Walk, parts: Vec<Part>) -> Result<Body, SweepError> {
    let n = parts.len();
    let boxes: Vec<Aabb> = parts.iter().map(|p| p.body.bbox()).collect();
    for [i, j] in close_pairs(&boxes) {
        if j == i + 1 || w.closed && i == 0 && j == n - 1 {
            continue;
        }
        let (a, b) = (parts[i].piece, parts[j].piece);
        let (a, b) = (a.min(b), a.max(b));
        match closer_than(&parts[i].body, &parts[j].body, TOL) {
            Ok(false) => {}
            Ok(true) => return Err(PathError::Contact(a, b).into()),
            Err(_) => return Err(PathError::NotProved(a, b).into()),
        }
    }
    // The parts meet where one goes on in the next, and nowhere else. So the result must
    // have this form, or a boolean went wrong.
    let lumps = regions(w.wires).count();
    let open = (lumps, w.wires.len() - lumps);
    let mut whole = Body::new();
    for (k, p) in parts.iter().enumerate() {
        whole = union(&whole, &p.body).map_err(|_| PathError::NotProved(p.piece, p.piece))?;
        let last = w.closed && k + 1 == n;
        let want = if last { (w.wires.len(), w.wires.len()) } else { open };
        if form(&p.body) != open || form(&whole) != want {
            return Err(PathError::NotProved(p.piece, p.piece).into());
        }
    }
    limits::within_reach(whole)
}

/// The number of shells of a body, and of handles on all of them together.
fn form(b: &Body) -> (usize, usize) {
    // An edge without a corner counts as much as its missing vertex.
    let edges = b.edges().filter(|(_, e)| e.v[0] != VertId::NONE).count() as i64;
    let faces: i64 = b.faces().map(|(_, f)| 2 - f.loops.len() as i64).sum();
    let shells = b.shells().len();
    let handles = shells as i64 - (b.vertices().count() as i64 - edges + faces) / 2;
    (shells, handles.max(0) as usize)
}
