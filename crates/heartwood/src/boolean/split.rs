//! Cuts faces into fragments along the pieces that run through them.

use super::BooleanError;
use super::arrange::{Arrangement, IdMap, NONE, Node, Piece};
use crate::geom::Surface;
use crate::math::{Aabb, Point, Vec3};
use crate::topo::{Chart, FaceId, LoopChart, work_surface};
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

/// A closed chain of pieces.
pub type Chain = Vec<(u32, bool)>;

/// A connected part of a face that lies on one side of the other body.
#[derive(Default)]
pub struct Frag {
    pub side: u8,
    pub id: FaceId,
    /// The fragment is the whole face, with its old loops.
    pub whole: bool,
    /// Loops made of pieces.
    pub loops: Vec<Chain>,
    /// Layout of `loops`.
    pub charts: Vec<Arc<LoopChart>>,
    /// Loops of the face that nothing touches.
    pub old: Vec<u32>,
}

pub struct Frags {
    pub frags: Vec<Frag>,
    /// Fragment of each fin of each piece. `NONE` where the piece ends inside
    /// a face and cuts nothing.
    pub of_fin: Vec<SmallVec<[u32; 4]>>,
    /// First fragment of each face of the arrangement. The next face starts
    /// where this one ends.
    pub first: Vec<u32>,
}

pub fn split(ar: &Arrangement) -> Result<Frags, BooleanError> {
    let mut out = Frags {
        frags: Vec::with_capacity(ar.faces.len()),
        of_fin: ar.pieces.iter().map(|p| smallvec![NONE; p.fins.len()]).collect(),
        first: Vec::with_capacity(ar.faces.len() + 1),
    };
    // Pieces at each face.
    let mut at: Vec<SmallVec<[(u32, u8); 8]>> = vec![smallvec![]; ar.faces.len()];
    for (p, piece) in ar.pieces.iter().enumerate() {
        for (i, f) in piece.fins.iter().enumerate() {
            at[f.face as usize].push((p as u32, i as u8));
        }
    }
    for (f, face) in ar.faces.iter().enumerate() {
        let base = out.frags.len() as u32;
        out.first.push(base);
        if face.cuts.is_empty() && face.cut.is_empty() {
            out.frags.push(Frag { side: face.side, id: face.id, whole: true, ..Default::default() });
            for &(p, i) in &at[f] {
                out.of_fin[p as usize][i as usize] = base;
            }
            continue;
        }
        let frags = split_face(ar, f)?;
        // Which fragment has which fin.
        let mut owner: IdMap<u32, u32> = Default::default();
        for (k, fr) in frags.iter().enumerate() {
            for &(p, fwd) in fr.loops.iter().flatten() {
                owner.insert(p << 1 | fwd as u32, base + k as u32);
            }
        }
        for &(p, i) in &at[f] {
            let fin = ar.pieces[p as usize].fins[i as usize];
            let k = match owner.get(&(p << 1 | fin.fwd as u32)) {
                Some(&k) => k,
                None if fin.inner => NONE,
                // An edge of a loop that nothing touches.
                None => {
                    let e = ar.pieces[p as usize].src[face.side as usize];
                    let lp = face.face.loops.iter().position(|l| l.iter().any(|x| x.edge == e));
                    let k = frags.iter().position(|fr| lp.is_some_and(|l| fr.old.contains(&(l as u32))));
                    k.map_or(NONE, |k| base + k as u32)
                }
            };
            out.of_fin[p as usize][i as usize] = k;
        }
        out.frags.extend(frags);
    }
    out.first.push(out.frags.len() as u32);
    Ok(out)
}

fn split_face(ar: &Arrangement, f: usize) -> Result<Vec<Frag>, BooleanError> {
    let af = &ar.faces[f];
    let (side, face) = (af.side as usize, af.face);
    let mut halves: Chain = Vec::new();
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
    let whole = |loops: Vec<Chain>, charts: Vec<Arc<LoopChart>>| Frag {
        side: af.side,
        id: af.id,
        whole: false,
        loops,
        charts,
        old: (0..face.loops.len() as u32).filter(|i| !af.cut.contains(i)).collect(),
    };
    if halves.is_empty() {
        // Nothing left of the cuts.
        return Ok(vec![Frag { side: af.side, id: af.id, whole: true, ..Default::default() }]);
    }
    let chains = trace(&ar.nodes, &ar.pieces, &face.surface, face.sense, &halves, ar.tol)
        .ok_or(BooleanError::Trace(af.id))?;

    let mut surface = af.chart.surface().clone();
    if matches!(surface, Surface::Sphere { .. }) {
        let old = face.fins().map(|x| &*ar.bodies[side].edge(x.edge).geom);
        let new = halves[bounds.min(halves.len())..].iter().map(|h| &*ar.pieces[h.0 as usize].geom);
        surface = work_surface(&face.surface, old.chain(new));
    }
    let charts: Vec<Arc<LoopChart>> = chains
        .iter()
        .map(|c| {
            let fins = c.iter().map(|&(p, fwd)| (ar.pieces[p as usize].geom.clone(), fwd));
            Arc::new(LoopChart::new(&surface, face.sense, fins))
        })
        .collect();

    // Sort the loops into connected regions.
    let torus = matches!(surface, Surface::Torus { .. });
    let mut parts = charts.clone();
    if torus {
        parts.extend(af.chart.loops.iter().enumerate().filter_map(|(i, l)| {
            (!af.cut.contains(&(i as u32))).then(|| l.clone())
        }));
    }
    let chart = Chart::from_loops(surface, face.sense, parts);
    let (groups, rest) = chart.groups();
    let mut names: SmallVec<[u32; 4]> = SmallVec::new();
    for &g in &groups {
        if !names.contains(&g) {
            names.push(g);
        }
    }
    let olds = face.loops.len() - af.cut.len();
    if names.len() == 1 && (olds == 0 || torus || names[0] == rest) {
        return Ok(vec![whole(chains, charts)]);
    }
    if olds > 0 && !torus && !names.contains(&rest) {
        // Regions without the outer part: the old loops are inside them.
        names.push(rest);
    }
    let boxes: SmallVec<[Aabb; 4]> = names
        .iter()
        .map(|&g| {
            groups.iter().zip(&charts).filter(|x| *x.0 == g).fold(Aabb::EMPTY, |b, x| b.union(x.1.bbox))
        })
        .collect();
    let mut frags: Vec<Frag> = names
        .iter()
        .map(|_| Frag { side: af.side, id: af.id, ..Default::default() })
        .collect();
    let slot = |g: u32| names.iter().position(|&x| x == g).unwrap();
    let mut chains = chains.into_iter();
    let mut charts = charts.into_iter();
    let mut k = 0;
    for (chain, lc) in chains.by_ref().zip(charts.by_ref()) {
        let fr = &mut frags[slot(groups[k])];
        fr.loops.push(chain);
        fr.charts.push(lc);
        k += 1;
    }
    let plane = chart.surface().is_plane();
    for i in 0..face.loops.len() as u32 {
        if af.cut.contains(&i) {
            continue;
        }
        let g = if torus {
            k += 1;
            groups[k - 1]
        } else {
            let bb = &af.chart.loops[i as usize].bbox;
            let near = !plane
                || names.iter().zip(&boxes).any(|(&g, b)| g != rest && b.grow(ar.tol).overlaps(bb));
            let below = near.then(|| {
                let fin = face.loops[i as usize][0];
                chart.loop_below(ar.bodies[side].edge(fin.edge).geom.mid())
            });
            below.flatten().map_or(rest, |l| groups[l as usize])
        };
        frags[slot(g)].old.push(i);
    }
    frags.retain(|f| !f.loops.is_empty() || !f.old.is_empty());
    Ok(frags)
}

/// Removes inner pieces that end inside the face without cutting it.
fn drop_spurs(ar: &Arrangement, halves: &mut Chain, bounds: usize) {
    if halves.len() == bounds {
        return;
    }
    loop {
        let mut degree: IdMap<u32, u32> = Default::default();
        for (i, &(p, fwd)) in halves.iter().enumerate() {
            if i < bounds || fwd {
                for n in ar.pieces[p as usize].n {
                    *degree.entry(n).or_default() += 1;
                }
            }
        }
        let before = halves.len();
        let mut i = 0;
        halves.retain(|&(p, _)| {
            i += 1;
            i <= bounds || ar.pieces[p as usize].n.iter().all(|&n| n == NONE || degree[&n] > 1)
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
fn turn_normal(s: &Surface, sense: bool, p: Point, tol: f64) -> Vec3 {
    let n = match s.apex() {
        Some(a) if a.dist(p) < 10.0 * tol => -s.frame().z,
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

/// Lateral order of two rays that leave in nearly the same direction.
fn turns_left(a: (&Piece, u8), b: (&Piece, u8), n: Vec3, tol: f64) -> Option<bool> {
    let la = a.0.geom.length_hint();
    let lb = b.0.geom.length_hint();
    let l = la.min(lb);
    let at = |x: (&Piece, u8), k: f64| {
        let g = &x.0.geom;
        let dt = (g.t1 - g.t0) * k;
        let (t, u) = if x.1 == 0 { (g.t0, g.t0 + dt) } else { (g.t1, g.t1 - dt) };
        g.curve.eval(u) - g.curve.eval(t)
    };
    for k in [0.02, 0.1, 0.3, 0.6] {
        let (p, q) = (at(a, k * l / la), at(b, k * l / lb));
        let off = n.dot(p.cross(q)) / p.norm().max(1e-300);
        if off.abs() > 10.0 * tol {
            return Some(off > 0.0);
        }
    }
    None
}

/// Joins half pieces into loops that keep the face on their left. Returns
/// `None` when the pieces do not close.
pub fn trace(
    nodes: &[Node],
    pieces: &[Piece],
    surface: &Surface,
    sense: bool,
    halves: &[(u32, bool)],
    tol: f64,
) -> Option<Vec<Chain>> {
    // Ends by node.
    let mut ends: Vec<(u32, u32, u8, bool, u32)> = Vec::with_capacity(halves.len() * 2);
    let mut loops: Vec<Chain> = Vec::new();
    for (h, &(p, fwd)) in halves.iter().enumerate() {
        let n = pieces[p as usize].n;
        if n[0] == NONE {
            loops.push(vec![(p, fwd)]);
            continue;
        }
        ends.push((n[0], p, 0, fwd, h as u32));
        ends.push((n[1], p, 1, !fwd, h as u32));
    }
    ends.sort_unstable();
    let mut next = vec![NONE; halves.len()];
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
        let n = turn_normal(surface, sense, nodes[node as usize].p, tol);
        let e1 = rays[0].dir.reject(n).try_unit().unwrap_or_else(|| n.any_perp());
        let e2 = n.cross(e1);
        for r in &mut rays {
            r.angle = crate::math::atan2(r.dir.dot(e2), r.dir.dot(e1));
        }
        rays.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        settle_ties(&mut rays, pieces, n, tol);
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
    let mut used = vec![false; halves.len()];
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

/// Orders neighbours whose directions agree by where they go later.
fn settle_ties(rays: &mut [Ray], pieces: &[Piece], n: Vec3, tol: f64) {
    let m = rays.len();
    for _ in 0..m {
        let mut swapped = false;
        for i in 0..m {
            let j = (i + 1) % m;
            let gap = crate::math::angle_diff(rays[j].angle, rays[i].angle);
            if gap.abs() < 1e-3 && m > 1 {
                let a = (&pieces[rays[i].piece as usize], rays[i].end);
                let b = (&pieces[rays[j].piece as usize], rays[j].end);
                if turns_left(a, b, n, tol) == Some(false) {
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
