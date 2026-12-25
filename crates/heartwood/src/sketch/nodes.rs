//! Points that are one point.
//!
//! Every end of a curve and every contact is a point. Points no farther apart than
//! the tolerance are joined, and a group of joined points is a node with a number.
//! All later steps use the number and never compare places again.

use super::SketchError;
use super::curve::noise;
use super::tree::Rect;
use crate::TOL;
use crate::math::{Vec2, sq};
use crate::sweep::profile::norm2;

/// Side of the squares that sort the points. Few points come within [`TOL`] of the
/// border of one, and only those look into the squares next to it.
const CELL: f64 = 1024.0 * TOL;

/// Joining is not transitive: a chain of points can lead far away. A group that is
/// wider than this is refused.
const WIDEST: f64 = 4.0 * TOL;

const NONE: u32 = u32::MAX;

pub(super) struct Nodes {
    /// The node of each point.
    pub of: Vec<u32>,
    /// Where each node is: at the first of its points.
    pub at: Vec<Vec2>,
}

/// The last point in each square. A square has no entry of its own: its numbers follow from
/// the point, and most places that are asked for are empty.
struct Table {
    slots: Vec<u32>,
    mask: usize,
}

/// The numbers of the square of a point.
#[inline]
fn square(p: Vec2) -> (f64, f64) {
    ((p.x / CELL).floor(), (p.y / CELL).floor())
}

impl Table {
    #[inline]
    fn slot(&self, points: &[Vec2], x: f64, y: f64) -> usize {
        let h = (x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (y as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
        let mut i = (h ^ h >> 29) as usize & self.mask;
        loop {
            let s = self.slots[i];
            if s == NONE || square(points[s as usize]) == (x, y) {
                return i;
            }
            i = (i + 1) & self.mask;
        }
    }
}

pub(super) fn find(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// Joins two groups. The smaller number stands for both.
pub(super) fn unite(up: &mut [u32], a: u32, b: u32) {
    let (a, b) = (find(up, a), find(up, b));
    up[a.max(b) as usize] = a.min(b);
}

/// Groups the points. `pairs` are one point each, whatever their distance. `name`
/// tells which curve a point belongs to.
pub(super) fn group(
    points: &[Vec2],
    pairs: &[(u32, u32)],
    name: impl Fn(u32) -> u32,
) -> Result<Nodes, SketchError> {
    let n = points.len();
    let mask = (2 * n + 1).next_power_of_two() - 1;
    let blur = 1e-3 * TOL;
    let mut table = Table { slots: vec![NONE; mask + 1], mask };
    let mut up: Vec<u32> = (0..n as u32).collect();
    // The point before each one in the same square. Points at the place of an earlier
    // one, up to rounding, are left out.
    let mut before = vec![NONE; n];
    // Points that were joined with one at another place.
    let mut moved: Vec<u32> = Vec::new();
    for &(i, j) in pairs {
        unite(&mut up, i, j);
        moved.extend([i, j]);
    }
    for (i, &p) in points.iter().enumerate() {
        // Most pieces start where the one before them ends.
        if i > 0 && points[i - 1] == p {
            unite(&mut up, i as u32, i as u32 - 1);
            continue;
        }
        let i = i as u32;
        let (x, y) = (p.x / CELL, p.y / CELL);
        let (cx, cy) = square(p);
        let home = table.slot(points, cx, cy);
        let mut j = table.slots[home];
        let mut same = false;
        while j != NONE {
            // Where many curves pass one point, each two of them have a contact there,
            // and all of these differ by rounding only. One stands for them.
            if norm2(points[j as usize] - p) <= sq(blur.max(noise(p))) {
                unite(&mut up, i, j);
                same = true;
                break;
            }
            j = before[j as usize];
        }
        if same {
            continue;
        }
        let (fx, fy) = (x - cx, y - cy);
        const EDGE: f64 = 1.5 * TOL / CELL;
        let side = |f: f64| if f < EDGE { -1.0 } else { (f > 1.0 - EDGE) as u8 as f64 };
        let (sx, sy) = (side(fx), side(fy));
        for (k, (dx, dy)) in [(0.0, 0.0), (sx, 0.0), (0.0, sy), (sx, sy)].into_iter().enumerate() {
            // The same square is not looked at twice.
            if k & 1 != 0 && sx == 0.0 || k & 2 != 0 && sy == 0.0 {
                continue;
            }
            let mut j = table.slots[table.slot(points, cx + dx, cy + dy)];
            while j != NONE {
                if norm2(points[j as usize] - p) <= TOL * TOL {
                    unite(&mut up, i, j);
                    moved.push(i);
                    moved.push(j);
                }
                j = before[j as usize];
            }
        }
        before[i as usize] = table.slots[home];
        table.slots[home] = i;
    }
    if !moved.is_empty() {
        moved.sort_unstable();
        moved.dedup();
        let mut groups: Vec<(u32, u32)> = moved.iter().map(|&i| (find(&mut up, i), i)).collect();
        groups.sort_unstable();
        for g in groups.chunk_by(|a, b| a.0 == b.0) {
            let place = |x: &(u32, u32)| points[x.1 as usize];
            let mut around = Rect::EMPTY;
            g.iter().for_each(|x| around.add(place(x)));
            if norm2(around.hi - around.lo) <= WIDEST * WIDEST {
                continue;
            }
            for (k, a) in g.iter().enumerate() {
                for b in &g[k + 1..] {
                    let (p, q) = (points[a.1 as usize], points[b.1 as usize]);
                    if norm2(p - q) > WIDEST * WIDEST {
                        return Err(SketchError::Crowded(name(a.1), name(b.1), p));
                    }
                }
            }
        }
    }
    let mut of = vec![NONE; n];
    let mut at = Vec::new();
    for i in 0..n as u32 {
        // The first point of a group has the smallest number.
        let r = find(&mut up, i);
        if r == i {
            of[i as usize] = at.len() as u32;
            at.push(points[i as usize]);
        } else {
            of[i as usize] = of[r as usize];
        }
    }
    Ok(Nodes { of, at })
}
