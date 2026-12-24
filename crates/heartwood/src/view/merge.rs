//! Lines that fall onto each other are drawn once.
//!
//! Where several lines run along the same way in the picture, one of them stands for all.
//! A visible line comes before a hidden one, then a sharp edge before an outline and an
//! outline before a smooth edge, then the line closer to the viewer, then the body and
//! the edge with the lower number.

use super::arc::Lap;
use super::flat;
use super::scene::Scene;
use super::see::Stretch;
use super::{Kind, Options};
use crate::TOL;
use smallvec::SmallVec;
use std::cmp::Ordering;

/// A part of a piece that is drawn.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drawn {
    pub t0: f64,
    pub t1: f64,
    pub visible: bool,
}

/// What a piece is drawn as. A smooth edge at which the front ends is an outline.
pub(super) fn kind(scene: &Scene, i: u32) -> Kind {
    let a = &scene.arcs[i as usize];
    match scene.sources[a.source as usize].kind {
        Kind::Smooth if a.hides() => Kind::Outline,
        k => k,
    }
}

fn visible(s: &[Stretch], t: f64) -> bool {
    let k = s.partition_point(|x| x.t1 < t).min(s.len().saturating_sub(1));
    s.get(k).is_some_and(|x| x.visible)
}

/// The parts of piece `i` that are drawn.
pub(super) fn drawn(
    scene: &Scene,
    opt: &Options,
    i: u32,
    laps: &[Lap],
    seen: &[Vec<Stretch>],
) -> Vec<Drawn> {
    let arc = &scene.arcs[i as usize];
    let mine = &seen[i as usize];
    let me = kind(scene, i);
    let wanted = |k: Kind, sees: bool| (k != Kind::Smooth || opt.smooth) && (sees || opt.hidden);
    let mut out: Vec<Drawn> = Vec::new();
    let mut add = |t0: f64, t1: f64, visible: bool| match out.last_mut() {
        Some(l) if l.t1 == t0 && l.visible == visible => l.t1 = t1,
        _ => out.push(Drawn { t0, t1, visible }),
    };
    if !wanted(me, true) {
        return out;
    }
    if std::env::var("LAPS").is_ok() {
        eprintln!("arc {i} {me:?} {:?} {}..{} seen {mine:?}", scene.sources[arc.source as usize].from, arc.t0, arc.t1);
        for l in laps { eprintln!("   {l:?} {:?} seen {:?}", scene.sources[scene.arcs[l.other as usize].source as usize].from, seen[l.other as usize]); }
    }
    if laps.is_empty() {
        mine.iter().filter(|s| wanted(me, s.visible)).for_each(|s| add(s.t0, s.t1, s.visible));
        return out;
    }
    // Something may change where this piece changes, and where one beside it does.
    let mut cuts: SmallVec<[f64; 16]> = SmallVec::new();
    cuts.push(arc.t0);
    cuts.extend(mine.iter().map(|s| s.t1));
    for l in laps {
        cuts.extend([l.t0, l.t1]);
        let o = &scene.arcs[l.other as usize];
        for w in seen[l.other as usize].windows(2) {
            if w[0].visible != w[1].visible {
                let t = arc.near(flat(o.at(w[0].t1))).1;
                if t > l.t0 && t < l.t1 {
                    cuts.push(t);
                }
            }
        }
    }
    cuts.sort_unstable_by(f64::total_cmp);
    let mut last: Option<Option<bool>> = None;
    let mut from = arc.t0;
    let ends = |t: f64| flat(arc.at(t));
    for &t in &cuts[1..] {
        if t <= from {
            continue;
        }
        let d = ends(t) - ends(from);
        let state =
            if d.dot(d) <= 4.0 * TOL * TOL && t < arc.t1 && t - from < 0.1 * (arc.t1 - arc.t0) {
                // Too short to say anything about. It goes with what comes next.
                continue;
            } else if d.dot(d) <= 4.0 * TOL * TOL
                && last.is_some()
                && t - from < 0.1 * (arc.t1 - arc.t0)
            {
                last.unwrap_or(None)
            } else {
                let mid = 0.5 * (from + t);
                let sees = visible(mine, mid);
                let beaten = laps.iter().filter(|l| l.t0 <= mid && mid <= l.t1).any(|l| {
                    let o = &scene.arcs[l.other as usize];
                    let theirs = kind(scene, l.other);
                    let s = o.near(flat(arc.at(mid))).1;
                    let sees_too = visible(&seen[l.other as usize], s);
                    if !wanted(theirs, sees_too) {
                        return false;
                    }
                    let rank = sees
                        .cmp(&sees_too)
                        .then((theirs as u8).cmp(&(me as u8)))
                        .then(0.cmp(&l.above))
                        .then(l.other.cmp(&i));
                    rank == Ordering::Less
                });
                (!beaten && wanted(me, sees)).then_some(sees)
            };
        if let Some(sees) = state {
            add(from, t, sees);
        }
        last = Some(state);
        from = t;
    }
    out
}
