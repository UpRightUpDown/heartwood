//! Profiles from the faces of a map.

use super::SketchError;
use super::curve::{noise, part};
use super::map::{Half, Map, NONE};
use super::nodes::{find, unite};
use super::offset::CORNER;
use crate::TOL;
use crate::math::{Frame, Vec2};
use crate::sweep::profile::{
    Profile, Segment, SegmentId, Shape, Wire, dist, joined, open_corner, signed_area,
};
use crate::sweep::spline;

/// A closed way along halves that visits no node twice.
pub(super) type Ring = Vec<Half>;

/// The profile of all chosen faces together. Pieces between two chosen faces are
/// left out. Every group of faces that hang together by such pieces is one lump of
/// the profile, with its holes.
///
/// A boundary that touches itself at a node is taken apart there. So a crescent is
/// an outer circle with a hole that touches it. A profile that was drawn may not do
/// that, but the arrangement has shown that nothing crosses.
pub(super) fn outline(
    map: &Map,
    roots: &[Segment],
    frame: Frame,
    chosen: &[u32],
    id: impl Fn(Half) -> SegmentId,
) -> Result<Option<Profile>, SketchError> {
    let mut is = if chosen.len() == 1 { Vec::new() } else { vec![false; map.around.len()] };
    if chosen.len() != 1 {
        chosen.iter().for_each(|&f| is[f as usize] = true);
    }
    let mut rings: Vec<(u32, Ring)> = Vec::new();
    let one = chosen.len() == 1;
    let on = |h: Half| {
        let (f, g) = (map.face[h as usize], map.face[h as usize ^ 1]);
        f != NONE && if one { f == chosen[0] } else { is[f as usize] && !is[g as usize] }
    };
    let follow = |start: Half, seen: &mut dyn FnMut(Half)| {
        let mut way: Vec<Half> = Vec::new();
        let mut k = start;
        loop {
            way.push(k);
            seen(k);
            // The next piece of the boundary, clockwise from the way back.
            k = map.next[k as usize];
            while !on(k) {
                k = map.next[k as usize ^ 1];
            }
            if k == start {
                return way;
            }
        }
    };
    if let &[f] = chosen {
        // The loops of the face are all there is to see.
        for &l in std::iter::once(&map.around[f as usize]).chain(&map.within[f as usize]) {
            let way = follow(map.loops[l as usize].0, &mut |_| {});
            untie(map, way, &mut |ring| rings.push((0, ring)));
        }
    } else {
        let halves = 2 * map.edges.len() as u32;
        let mut up: Vec<u32> = (0..is.len() as u32).collect();
        for h in (0..halves).step_by(2) {
            let (f, g) = (map.face[h as usize], map.face[h as usize + 1]);
            if f != NONE && is[f as usize] && is[g as usize] {
                unite(&mut up, f, g);
            }
        }
        let mut seen = vec![false; halves as usize];
        for h in 0..halves {
            if !seen[h as usize] && on(h) {
                let lump = find(&mut up, map.face[h as usize]);
                let way = follow(h, &mut |k| seen[k as usize] = true);
                untie(map, way, &mut |ring| rings.push((lump, ring)));
            }
        }
    }
    if rings.is_empty() {
        return Ok(None);
    }
    let mut wires: Vec<(u32, bool, Vec<Segment>, u32)> = Vec::with_capacity(rings.len());
    for (lump, ring) in rings {
        let segs = wire(map, roots, &ring, &id)?;
        let hole = signed_area(&segs) <= 0.0;
        wires.push((lump, hole, segs, map.edges[ring[0] as usize / 2].from[0].curve));
    }
    wires.sort_by_key(|w| (w.0, w.1));
    let mut out = Vec::with_capacity(wires.len());
    let mut segs: Vec<Segment> = Vec::new();
    // Holes that are larger than what is around them come of a wrong order somewhere.
    for lump in wires.chunk_by(|a, b| a.0 == b.0) {
        let area: f64 = lump.iter().map(|w| signed_area(&w.2)).sum();
        let around: f64 = lump.iter().flat_map(|w| &w.2).map(|s| s.length()).sum();
        if !(area >= -TOL * around) {
            return Err(SketchError::Tangled(lump[0].3, lump[0].2[0].a));
        }
    }
    let mut last = NONE;
    for (lump, hole, own, curve) in wires {
        // Exactly one outer boundary for each lump, and it comes first.
        if hole == (lump != last) {
            return Err(SketchError::Tangled(curve, own[0].a));
        }
        last = lump;
        let first = segs.len();
        join(&own, &mut segs);
        open_corner(&mut segs, first);
        out.push(Wire { first: first as u32, len: (segs.len() - first) as u32, hole });
    }
    Ok(Some(Profile { frame, segs, wires: out }))
}

/// Copies a closed wire, with neighbours on one line, circle or ellipse made into one.
///
/// Joining two arcs moves their centre along the chord of both, and by a lot if that is
/// very short. Arcs that would leave their circle stay two.
fn join(wire: &[Segment], out: &mut Vec<Segment>) {
    let first = out.len();
    // Of what each of the segments was made, the first part. All others lie on the same
    // circle to rounding, or they would not have been joined.
    let mut parts: Vec<&Segment> = Vec::with_capacity(wire.len());
    for s in wire {
        if let Some(last) = out[first..].last_mut()
            && let Some(mut both) = joined(last, s)
            && on_circle(&both, parts[parts.len() - 1])
        {
            // A side that goes on around a corner keeps its own name.
            if last.id.segment & CORNER != 0 {
                both.id = s.id;
            }
            *last = both;
        } else {
            out.push(s.clone());
            parts.push(s);
        }
    }
    // Around the start of the wire.
    while out.len() - first > 1 {
        let last = out.len() - 1;
        let Some(s) = joined(&out[last], &out[first]) else { break };
        if !(on_circle(&s, parts[last - first]) && on_circle(&s, parts[0])) {
            break;
        }
        let own = out[first].id;
        out[first] = s;
        if out[first].id.segment & CORNER != 0 {
            out[first].id = own;
        }
        out.pop();
    }
}

/// Whether an arc keeps to the circle of another one within a tenth of the tolerance.
///
/// The distance of the arc from the other centre is largest or smallest at its ends or on
/// the line of the two centres, and it rises and falls between these.
fn on_circle(new: &Segment, old: &Segment) -> bool {
    let (&Shape::Arc { c, r, .. }, &Shape::Arc { c: o, r: s, .. }) = (&new.shape, &old.shape)
    else {
        return true;
    };
    let off = |p: Vec2| (dist(p, o) - s).abs() <= 0.1 * TOL;
    let d = c - o;
    let l = d.norm();
    let far = |e: Vec2| !new.spans(e) || off(c + e * r);
    off(new.a) && off(new.b) && (l == 0.0 || far(d / l) && far(-d / l))
}

/// Takes a loop apart where it visits a node again. The parts lie within each other
/// or side by side, so a node that comes up again always closes the last one.
pub(super) fn untie(map: &Map, way: Vec<Half>, emit: &mut dyn FnMut(Ring)) {
    let mut nodes: Vec<(u32, u32)> =
        way.iter().enumerate().map(|(i, &h)| (map.origin(h), i as u32)).collect();
    nodes.sort_unstable();
    if nodes.windows(2).all(|w| w[0].0 != w[1].0) {
        return emit(way);
    }
    // For each place of the way, the place before it at the same node.
    let mut before = vec![NONE; way.len()];
    for w in nodes.windows(2).filter(|w| w[0].0 == w[1].0) {
        before[w[1].1 as usize] = w[0].1;
    }
    // The way so far, as places.
    let mut open: Vec<u32> = Vec::new();
    // Where each place is in it, and where its node was moved to by a closed part.
    let mut at = vec![NONE; way.len()];
    for i in 0..way.len() {
        let mut b = before[i];
        while b != NONE && at[b as usize] == NONE {
            b = before[b as usize];
        }
        if b != NONE {
            let part = open.split_off(at[b as usize] as usize);
            part.iter().for_each(|&k| at[k as usize] = NONE);
            emit(part.iter().map(|&k| way[k as usize]).collect());
        }
        at[i] = open.len() as u32;
        open.push(i as u32);
    }
    emit(open.iter().map(|&k| way[k as usize]).collect());
}

/// The segments of a ring. Pieces that follow each other on one spline become one
/// again, and those of one line or arc do when the profile is put together.
fn wire(
    map: &Map,
    roots: &[Segment],
    ring: &[Half],
    id: &impl Fn(Half) -> SegmentId,
) -> Result<Vec<Segment>, SketchError> {
    let n = ring.len();
    let edge = |h: Half| &map.edges[h as usize / 2];
    // Whether the second piece goes on from the first along one spline.
    let goes_on = |g: Half, h: Half| {
        let (e, f) = (edge(g), edge(h));
        if !(e.seg.is_spline() && f.seg.is_spline()) || e.root.0 != f.root.0 || (g ^ h) & 1 != 0 {
            return false;
        }
        let (e, f) = if g & 1 == 0 { (e, f) } else { (f, e) };
        let s = &roots[e.root.0 as usize];
        if !s.is_spline() {
            return false;
        }
        let v = if g & 1 == 0 { map.origin(h) } else { map.origin(g ^ 1) };
        let p = map.at[v as usize];
        let on = dist(s.point_at(e.root.2), p) <= 4.0 * noise(p);
        // Over the place where a smooth closed spline starts it goes on as well,
        // but a new curve would have to be made for that.
        on && e.root.2 == f.root.1
    };
    let start = (0..n).find(|&i| !goes_on(ring[(i + n - 1) % n], ring[i])).unwrap_or(0);
    let mut out: Vec<Segment> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let at = |i: usize| ring[(start + i) % n];
        let mut j = i + 1;
        while j < n && goes_on(at(j - 1), at(j)) {
            j += 1;
        }
        let h = at(i);
        let mut seg = if j == i + 1 {
            edge(h).seg.clone()
        } else {
            let (first, last) = if h & 1 == 0 { (h, at(j - 1)) } else { (at(j - 1), h) };
            let (e, f) = (edge(first), edge(last));
            let ends: [Vec2; 2] = [map.at[e.ends[0] as usize], map.at[f.ends[1] as usize]];
            let shares = (e.root.1, f.root.2);
            let chain = part(&roots[e.root.0 as usize], shares, ends[0], ends[1]);
            let name = e.from[0].curve;
            let mut chain = chain.ok_or(SketchError::Undecided(name, name, ends[0]))?;
            chain.pop().expect("a spline is one segment")
        };
        if h & 1 == 1 {
            seg = seg.reversed();
        }
        seg.id = id(h);
        // A spline that was cut next to a knot, or that hardly moves at one, has a
        // direction there that is made of rounding. It is cut where it is not smooth,
        // as a drawn one is.
        let parts = match &seg.shape {
            Shape::Spline(c) if c.breaks().len() > 2 => spline::segments(c, seg.id),
            _ => None,
        };
        match parts {
            Some(parts) if parts.len() > 1 => out.extend(parts),
            _ => out.push(seg),
        }
        i = j;
    }
    Ok(out)
}
