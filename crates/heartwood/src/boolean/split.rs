//! Cuts faces into fragments along the pieces that run through them.

use super::arrange::{AFace, Arrangement, IdMap, NONE, Piece};
use super::{BooleanError, Input};
use crate::bvh::Bvh;
use crate::geom::Surface;
use crate::math::{Aabb, Point, Vec3};
use crate::par::map;
use crate::topo::{Chart, FaceId, LoopChart, LoopCharts, winds, work_surface};
use smallvec::{SmallVec, smallvec};
use std::cell::Cell;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Half pieces: a piece and whether it is used in the direction of its curve.
pub type Halves = SmallVec<[(u32, bool); 16]>;
/// A closed chain of half pieces.
pub type Chain = SmallVec<[(u32, bool); 4]>;

/// A connected part of a face that lies on one side of the other body.
#[derive(Clone, Default)]
pub struct Frag {
    pub side: u8,
    pub id: FaceId,
    /// The fragment is the whole face, with its old loops.
    pub whole: bool,
    /// Loops made of pieces.
    pub loops: SmallVec<[Chain; 1]>,
    /// Layout of `loops`.
    pub charts: LoopCharts,
    /// Loops of the face that nothing touches.
    pub old: Vec<u32>,
}

impl Frag {
    /// A refusal that names the face of this fragment.
    pub fn fails(&self, why: impl Fn(Input, FaceId) -> BooleanError) -> BooleanError {
        why(Input::of(self.side), self.id)
    }
}

#[derive(Clone)]
pub struct Frags {
    pub frags: Vec<Frag>,
    /// Fragment of each fin of each piece. `NONE` where the piece ends inside
    /// a face and cuts nothing.
    pub of_fin: Vec<SmallVec<[u32; 4]>>,
    /// First fragment of each face of the arrangement. The next face starts
    /// where this one ends.
    pub first: Vec<u32>,
    /// Fragment of each face that stays whole, for each body.
    pub whole: [IdMap<u32, u32>; 2],
}

pub fn split(ar: &Arrangement) -> Result<Frags, BooleanError> {
    let mut out = Frags {
        frags: Vec::with_capacity(ar.faces.len()),
        of_fin: ar.pieces.iter().map(|p| smallvec![NONE; p.fins.len()]).collect(),
        first: Vec::with_capacity(ar.faces.len() + 1),
        whole: Default::default(),
    };
    // Pieces at each face, and which of their fins: the list of face `f` is
    // `at[start[f]..start[f + 1]]`.
    let mut start = vec![0u32; ar.faces.len() + 2];
    for f in ar.pieces.iter().flat_map(|p| &p.fins) {
        start[f.face as usize + 2] += 1;
    }
    for f in 2..start.len() {
        start[f] += start[f - 1];
    }
    let mut at = vec![(0u32, 0u32); *start.last().unwrap() as usize];
    for (p, piece) in ar.pieces.iter().enumerate() {
        for (i, f) in piece.fins.iter().enumerate() {
            let k = &mut start[f.face as usize + 1];
            at[*k as usize] = (p as u32, i as u32);
            *k += 1;
        }
    }
    // Fragment of each half piece, for the face at hand.
    let mut owner = vec![NONE; 2 * ar.pieces.len()];
    let plain = |f: &AFace| f.cuts.is_empty() && f.cut.is_empty();
    let jobs: Vec<u32> =
        (0..ar.faces.len() as u32).filter(|&f| !plain(&ar.faces[f as usize])).collect();
    let mut done = map(&jobs, 3000, |&f| split_face(ar, f as usize)).into_iter();
    for (f, face) in ar.faces.iter().enumerate() {
        let base = out.frags.len() as u32;
        out.first.push(base);
        let here = &at[start[f] as usize..start[f + 1] as usize];
        if plain(face) {
            out.frags.push(Frag {
                side: face.side,
                id: face.id,
                whole: true,
                ..Default::default()
            });
            for &(p, i) in here {
                out.of_fin[p as usize][i as usize] = base;
            }
            continue;
        }
        let frags = done.next().unwrap()?;
        // Which fragment has which fin.
        for (k, fr) in frags.iter().enumerate() {
            for &(p, fwd) in fr.loops.iter().flatten() {
                owner[2 * p as usize + fwd as usize] = base + k as u32;
            }
        }
        for &(p, i) in here {
            let fin = ar.pieces[p as usize].fins[i as usize];
            let k = match owner[2 * p as usize + fin.fwd as usize] {
                NONE if fin.inner => NONE,
                // The only fragment has all edges of the face.
                NONE if frags.len() == 1 => base,
                // An edge of a loop that nothing touches.
                NONE => {
                    let lp = face.loop_of(fin.edge);
                    let k = frags
                        .iter()
                        .position(|fr| lp.is_some_and(|l| fr.old.binary_search(&l).is_ok()));
                    k.map_or(NONE, |k| base + k as u32)
                }
                k => k,
            };
            out.of_fin[p as usize][i as usize] = k;
        }
        for &(p, fwd) in frags.iter().flat_map(|fr| &fr.loops).flatten() {
            owner[2 * p as usize + fwd as usize] = NONE;
        }
        out.frags.extend(frags);
    }
    out.first.push(out.frags.len() as u32);
    Ok(out)
}

fn split_face(ar: &Arrangement, f: usize) -> Result<SmallVec<[Frag; 1]>, BooleanError> {
    let af = &ar.faces[f];
    let (side, face) = (af.side as usize, af.face);
    let mut halves = Halves::new();
    for &l in &af.cut {
        for fin in face.loops[l as usize].iter() {
            let e = ar.edge_ix[side][&fin.edge.0] as usize;
            let list = &ar.edges[e].pieces;
            halves.extend(list.iter().map(|&(p, dir)| (p, dir == fin.fwd)));
        }
    }
    let bounds = halves.len();
    for &p in &af.cuts {
        halves.push((p, true));
        halves.push((p, false));
    }
    drop_spurs(ar, &mut halves, bounds);
    let whole = |loops: SmallVec<[Chain; 1]>, charts: LoopCharts| Frag {
        side: af.side,
        id: af.id,
        whole: false,
        loops,
        charts,
        old: (0..face.loops.len() as u32).filter(|i| af.cut.binary_search(i).is_err()).collect(),
    };
    if halves.is_empty() {
        // Nothing left of the cuts.
        return Ok(smallvec![Frag { side: af.side, id: af.id, whole: true, ..Default::default() }]);
    }
    let chains = trace(ar, &face.surface, face.sense, &halves)
        .ok_or(BooleanError::Trace(Input::of(af.side), af.id))?;

    let mut surface = af.chart.surface().clone();
    if matches!(surface, Surface::Sphere { .. }) {
        let old = face.fins().map(|x| &*ar.bodies[side].edge(x.edge).geom);
        let new = halves[bounds.min(halves.len())..].iter().map(|h| &*ar.pieces[h.0 as usize].geom);
        surface = work_surface(&face.surface, old.chain(new));
    }
    let charts: LoopCharts = chains
        .iter()
        .map(|c| {
            let fins = c.iter().map(|&(p, fwd)| (ar.pieces[p as usize].geom.clone(), fwd));
            Arc::new(LoopChart::new(&surface, face.sense, fins))
        })
        .collect();

    // Sort the loops into connected regions.
    let torus = surface.periods().1.is_some();
    let mut parts = charts.clone();
    if torus {
        parts.extend(
            af.chart
                .loops
                .iter()
                .enumerate()
                .filter(|(i, _)| af.cut.binary_search(&(*i as u32)).is_err())
                .map(|(_, l)| l.clone()),
        );
    }
    let chart = Chart::from_loops(surface, face.sense, parts);
    let (groups, rest) = chart.groups();
    let mut names: SmallVec<[u32; 4]> = SmallVec::new();
    let mut slot: SmallVec<[u32; 8]> = smallvec![NONE; groups.len() + 1];
    for &g in &groups {
        if slot[g as usize] == NONE {
            slot[g as usize] = names.len() as u32;
            names.push(g);
        }
    }
    // A region is all of the face or a part of it, and later steps join regions
    // only along whole pieces. So this holds for the faces of the result as well.
    let sound = |fr: &Frag| {
        let old = fr.old.iter().map(|&i| &*af.chart.loops[i as usize]);
        match winds(chart.surface(), fr.charts.iter().map(|c| &**c).chain(old)) {
            true => Err(fr.fails(BooleanError::Regions)),
            false => Ok(()),
        }
    };
    let olds = face.loops.len() - af.cut.len();
    if names.len() == 1 && (olds == 0 || torus || names[0] == rest) {
        let all = whole(chains, charts);
        return sound(&all).map(|()| smallvec![all]);
    }
    if olds > 0 && !torus && !names.contains(&rest) {
        // Regions without the outer part: the old loops are inside them.
        slot[rest as usize] = names.len() as u32;
        names.push(rest);
    }
    let mut boxes: SmallVec<[(Aabb, u32); 4]> = names.iter().map(|&g| (Aabb::EMPTY, g)).collect();
    for (g, c) in groups.iter().zip(&charts) {
        let b = &mut boxes[slot[*g as usize] as usize].0;
        *b = b.union(c.bbox);
    }
    boxes.retain(|b| b.1 != rest);
    let holes = (olds > 16 && boxes.len() > 8).then(|| Bvh::new(boxes.to_vec()));
    let near_hole = |bb: &Aabb| match &holes {
        Some(t) => {
            let any = Cell::new(false);
            t.visit(|b| !any.get() && b.grow(ar.slack).overlaps(bb), |_| any.set(true));
            any.get()
        }
        None => boxes.iter().any(|b| b.0.grow(ar.slack).overlaps(bb)),
    };
    let mut frags: SmallVec<[Frag; 1]> =
        names.iter().map(|_| Frag { side: af.side, id: af.id, ..Default::default() }).collect();
    let mut chains = chains.into_iter();
    let mut charts = charts.into_iter();
    let mut k = 0;
    for (chain, lc) in chains.by_ref().zip(charts.by_ref()) {
        let fr = &mut frags[slot[groups[k] as usize] as usize];
        fr.loops.push(chain);
        fr.charts.push(lc);
        k += 1;
    }
    let plane = chart.surface().is_plane();
    for i in 0..face.loops.len() as u32 {
        if af.cut.binary_search(&i).is_ok() {
            continue;
        }
        let g = if torus {
            k += 1;
            groups[k - 1]
        } else {
            let near = !plane || near_hole(&af.chart.loops[i as usize].bbox);
            let p = af.chart.loops[i as usize].clear_point().filter(|_| near);
            p.and_then(|p| chart.loop_below(p)).map_or(rest, |l| groups[l as usize])
        };
        frags[slot[g as usize] as usize].old.push(i);
    }
    frags.retain(|f| !f.loops.is_empty() || !f.old.is_empty());
    frags.iter().try_for_each(sound)?;
    Ok(frags)
}

/// Removes inner pieces that end inside the face without cutting it.
fn drop_spurs(ar: &Arrangement, halves: &mut Halves, bounds: usize) {
    if halves.len() == bounds {
        return;
    }
    loop {
        // Nodes at the ends of all pieces, sorted: a node that stands there
        // once is a loose end.
        let mut ends: SmallVec<[u32; 32]> = SmallVec::new();
        for (i, &(p, fwd)) in halves.iter().enumerate() {
            if i < bounds || fwd {
                ends.extend(ar.pieces[p as usize].n);
            }
        }
        ends.sort_unstable();
        let loose = |n: u32| {
            let i = ends.partition_point(|&m| m < n);
            n != NONE && ends.get(i + 1) != Some(&n)
        };
        let before = halves.len();
        let mut i = 0;
        halves.retain(|&mut (p, _)| {
            i += 1;
            i <= bounds || !ar.pieces[p as usize].n.iter().any(|&n| loose(n))
        });
        if halves.len() == before {
            return;
        }
    }
}

/// An end of a piece, seen from the node it runs into.
struct Ray {
    dir: Vec3,
    angle: f64,
    piece: u32,
    end: u8,
    /// Half pieces that leave and enter the node here.
    out: u32,
    into: u32,
}

/// Outward normal for ordering directions, also at the apex of a cone.
fn turn_normal(s: &Surface, sense: bool, p: Point, tol: impl Fn() -> f64) -> Vec3 {
    let n = match s.apex() {
        Some(a) if a.dist(p) < 10.0 * tol() => -s.frame().z,
        _ => s.normal(p),
    };
    if sense { n } else { -n }
}

/// Direction in which a piece leaves its end.
fn leaving(piece: &Piece, end: u8) -> Vec3 {
    let g = &piece.geom;
    let (t, sign) = if end == 0 { (g.t0, 1.0) } else { (g.t1, -1.0) };
    let (p, d) = g.curve.d1(t);
    let d = d * sign;
    let far = g.curve.eval(t + sign * 1e-3 * (g.t1 - g.t0)) - p;
    // The derivative fails where branches of a curve cross.
    match (d.try_unit(), far.try_unit()) {
        (Some(a), Some(b)) if a.dot(b) > 0.95 => a,
        (_, Some(b)) => b,
        (Some(a), None) => a,
        _ => Vec3::ZERO,
    }
}

/// Lateral order of two rays that leave the node at `o` in nearly the same
/// direction, where they are more than `tol` apart. A piece can start a little
/// beside its node.
fn turns_left(a: (&Piece, u8), b: (&Piece, u8), o: Point, n: Vec3, tol: f64) -> Option<bool> {
    let la = a.0.geom.length_hint();
    let lb = b.0.geom.length_hint();
    let l = la.min(lb);
    let at = |x: (&Piece, u8), k: f64| {
        let g = &x.0.geom;
        let dt = (g.t1 - g.t0) * k;
        g.curve.eval(if x.1 == 0 { g.t0 + dt } else { g.t1 - dt }) - o
    };
    for k in [0.02, 0.1, 0.3, 0.6] {
        let (p, q) = (at(a, k * l / la), at(b, k * l / lb));
        let off = n.dot(p.cross(q)) / p.norm().max(1e-300);
        if off.abs() > tol {
            return Some(off > 0.0);
        }
    }
    None
}

/// Joins half pieces into loops that keep the face on their left. Returns
/// `None` when the pieces do not close.
pub fn trace(
    ar: &Arrangement,
    surface: &Surface,
    sense: bool,
    halves: &[(u32, bool)],
) -> Option<SmallVec<[Chain; 1]>> {
    let (nodes, pieces) = (&ar.nodes, &ar.pieces);
    // Ends by node: the node, the piece, which of its ends, whether the
    // boundary leaves there, and the place in the list.
    type End = (u32, u32, u8, bool, u32);
    let mut ends: SmallVec<[End; 24]> = SmallVec::new();
    let mut loops: SmallVec<[Chain; 1]> = SmallVec::new();
    for (h, &(p, fwd)) in halves.iter().enumerate() {
        let n = pieces[p as usize].n;
        if n[0] == NONE {
            loops.push(smallvec![(p, fwd)]);
            continue;
        }
        ends.push((n[0], p, 0, fwd, h as u32));
        ends.push((n[1], p, 1, !fwd, h as u32));
    }
    ends.sort_unstable();
    let mut next: SmallVec<[u32; 16]> = smallvec![NONE; halves.len()];
    let mut i = 0;
    while i < ends.len() {
        let node = ends[i].0;
        let mut j = i;
        while j < ends.len() && ends[j].0 == node {
            j += 1;
        }
        let here = &ends[i..j];
        i = j;
        if here.len() == 2 {
            let (a, b) = (here[0], here[1]);
            match (a.3, b.3) {
                (true, false) => next[b.4 as usize] = a.4,
                (false, true) => next[a.4 as usize] = b.4,
                _ => return None,
            }
            continue;
        }
        let mut rays: SmallVec<[Ray; 8]> = SmallVec::new();
        for &(_, p, end, leaves, h) in here {
            let known = rays.iter_mut().find(|r| {
                r.piece == p && r.end == end && if leaves { r.out == NONE } else { r.into == NONE }
            });
            let r = match known {
                Some(r) => r,
                None => {
                    let dir = leaving(&pieces[p as usize], end);
                    rays.push(Ray { dir, angle: 0.0, piece: p, end, out: NONE, into: NONE });
                    rays.last_mut().unwrap()
                }
            };
            if leaves {
                r.out = h;
            } else {
                r.into = h;
            }
        }
        let room = || here.iter().map(|e| pieces[e.1 as usize].room).fold(0.0, f64::max);
        let n = turn_normal(surface, sense, nodes[node as usize].p, || ar.tol + room());
        let e1 = rays[0].dir.reject(n).try_unit().unwrap_or_else(|| n.any_perp());
        let e2 = n.cross(e1);
        for r in &mut rays {
            r.angle = crate::math::atan2(r.dir.dot(e2), r.dir.dot(e1));
        }
        rays.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        settle_ties(ar, &mut rays, nodes[node as usize].p, n);
        let m = rays.len();
        for k in 0..m {
            if rays[k].into != NONE {
                // The face is on the left, so its next edge is the first one
                // clockwise.
                let r = &rays[(k + m - 1) % m];
                if r.out == NONE {
                    return None;
                }
                next[rays[k].into as usize] = r.out;
            }
        }
    }
    let mut used: SmallVec<[bool; 16]> = smallvec![false; halves.len()];
    for h in 0..halves.len() {
        if used[h] || next[h] == NONE {
            continue;
        }
        let mut chain = Chain::new();
        let mut k = h;
        while !used[k] {
            used[k] = true;
            chain.push(halves[k]);
            k = next[k] as usize;
            if k == NONE as usize {
                return None;
            }
        }
        if k != h {
            return None;
        }
        loops.push(chain);
    }
    Some(loops)
}

/// Where to start a round of directions that are sorted by angle: behind the
/// widest gap. All that agree stand next to each other from there, and the last
/// one is not a neighbour of the first.
pub fn round_start(angles: &[f64]) -> usize {
    let gap = |i: usize| match i {
        0 => angles[0] + TAU - angles[angles.len() - 1],
        _ => angles[i] - angles[i - 1],
    };
    (0..angles.len()).max_by(|&i, &j| gap(i).total_cmp(&gap(j))).unwrap_or(0)
}

/// Orders neighbours whose directions agree by where they go later. The curve
/// that a face is cut along can miss the node at a loose edge. Then it is also a
/// little turned, and the direction says less.
fn settle_ties(ar: &Arrangement, rays: &mut [Ray], o: Point, n: Vec3) {
    let tol = ar.tol;
    let m = rays.len();
    let angles: SmallVec<[f64; 8]> = rays.iter().map(|r| r.angle).collect();
    rays.rotate_left(round_start(&angles));
    let miss = |r: &Ray| {
        let g = &ar.pieces[r.piece as usize].geom;
        o.dist(if r.end == 0 { g.start() } else { g.end() })
    };
    for _ in 0..m {
        let mut swapped = false;
        for (i, j) in (1..m).map(|j| (j - 1, j)) {
            let gap = crate::math::angle_diff(rays[j].angle, rays[i].angle);
            let close = if ar.loose { 0.05 } else { 1e-3 };
            if gap.abs() >= close {
                continue;
            }
            let miss = if ar.loose { miss(&rays[i]).max(miss(&rays[j])) } else { 0.0 };
            let misses = miss > 10.0 * tol;
            if misses || gap.abs() < 1e-3 {
                let [a, b] = [i, j].map(|k| (&ar.pieces[rays[k].piece as usize], rays[k].end));
                let room = 10.0 * tol + a.0.room.max(b.0.room);
                let clear = |far: f64| turns_left(a, b, o, n, room + far);
                // Curves that cross beside the node are in order after that. If they
                // never get far apart, they run side by side.
                let left = if misses { clear(2.0 * miss) } else { None };
                let swap = match left.or_else(|| clear(0.0)) {
                    Some(left) => !left,
                    // Both run together to the end, as the sides of a slit. Going
                    // round the node, the face starts at an edge that leaves and
                    // ends at one that arrives.
                    None => {
                        let starts = rays[(i + m - 1) % m].out != NONE;
                        let ends = |k: usize| rays[k].into != NONE;
                        ends(i) != starts && ends(j) == starts
                    }
                };
                if swap {
                    rays.swap(i, j);
                    swapped = true;
                }
            }
        }
        if !swapped {
            return;
        }
    }
}
