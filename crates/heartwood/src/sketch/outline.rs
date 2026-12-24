//! Profiles from the faces of a map.

use super::SketchError;
use super::curve::{noise, part};
use super::map::{Half, Map, NONE};
use super::nodes::{find, unite};
use crate::TOL;
use crate::math::{Frame, Vec2};
use crate::sweep::profile::{
    Profile, Segment, SegmentId, Wire, dist, join_up, open_corner, signed_area,
};

/// A closed way along halves that visits no node twice.
type Ring = Vec<Half>;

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
    chosen: &[bool],
    id: impl Fn(Half) -> SegmentId,
) -> Result<Option<Profile>, SketchError> {
    let halves = 2 * map.edges.len() as u32;
    let on = |h: Half| {
        let (f, g) = (map.face[h as usize], map.face[h as usize ^ 1]);
        f != NONE && chosen[f as usize] && !chosen[g as usize]
    };
    let mut up: Vec<u32> = (0..chosen.len() as u32).collect();
    for h in (0..halves).step_by(2) {
        let (f, g) = (map.face[h as usize], map.face[h as usize + 1]);
        if f != NONE && chosen[f as usize] && chosen[g as usize] {
            unite(&mut up, f, g);
        }
    }
    // The rings around each lump, outer ones first.
    let mut rings: Vec<(u32, bool, Ring)> = Vec::new();
    let mut seen = vec![false; halves as usize];
    let mut place = vec![NONE; map.at.len()];
    for h in 0..halves {
        if seen[h as usize] || !on(h) {
            continue;
        }
        let lump = find(&mut up, map.face[h as usize]);
        // The way so far. A node that comes up again closes a ring.
        let mut way: Vec<Half> = Vec::new();
        let mut k = h;
        loop {
            let v = map.origin(k) as usize;
            if place[v] != NONE {
                let ring = way.split_off(place[v] as usize);
                ring.iter().for_each(|&r| place[map.origin(r) as usize] = NONE);
                rings.push((lump, false, ring));
            }
            if seen[k as usize] {
                break;
            }
            place[v] = way.len() as u32;
            way.push(k);
            seen[k as usize] = true;
            // The next piece of the boundary, clockwise from the way back.
            k = map.next[k as usize];
            while !on(k) {
                k = map.next[k as usize ^ 1];
            }
        }
        debug_assert!(way.is_empty());
    }
    if rings.is_empty() {
        return Ok(None);
    }
    let mut wires: Vec<(u32, bool, Vec<Segment>)> = Vec::with_capacity(rings.len());
    for (lump, _, ring) in rings {
        let segs = wire(map, roots, &ring, &id)?;
        let hole = signed_area(&segs) <= 0.0;
        wires.push((lump, hole, segs));
    }
    wires.sort_by_key(|w| (w.0, w.1));
    let mut out = Vec::with_capacity(wires.len());
    let mut segs: Vec<Segment> = Vec::new();
    let mut last = NONE;
    for (lump, hole, mut own) in wires {
        // Exactly one outer boundary for each lump, and it comes first.
        if hole == (lump != last) {
            let s = &own[0];
            return Err(SketchError::Tangled(s.id.wire, s.a));
        }
        last = lump;
        let first = segs.len();
        join_up(&own, &mut segs);
        // Joining two arcs moves their centre along the chord of both, and by a lot
        // if that is very short. Such arcs stay two.
        let size: f64 = own.iter().map(|s| s.length()).sum();
        if (signed_area(&segs[first..]) - signed_area(&own)).abs() > 0.1 * TOL * size {
            segs.truncate(first);
            segs.append(&mut own);
        }
        open_corner(&mut segs, first);
        out.push(Wire { first: first as u32, len: (segs.len() - first) as u32, hole });
    }
    Ok(Some(Profile { frame, segs, wires: out }))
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
        out.push(seg);
        i = j;
    }
    Ok(out)
}
