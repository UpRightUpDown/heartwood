//! How much of a ball or a ring a face covers, from its boundary alone.
//!
//! A region of a closed surface and the rest of that surface have the same boundary. What
//! tells them apart is the way the boundary runs, and that is the sign of the area here.

use crate::geom::Surface;
use crate::math::{Point, Vec3, angle_diff, atan2, sin_cos};
use crate::topo::EdgeGeom;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// The edges of a loop in order, each with whether it runs forward. The face is to the left.
pub(super) type Loop = Vec<(Arc<EdgeGeom>, bool)>;

/// The places and weights of Gauss's rule with three points, on a piece from 0 to 1.
const GAUSS: [(f64, f64); 3] = [
    (0.112_701_665_379_258_31, 5.0 / 18.0),
    (0.5, 8.0 / 18.0),
    (0.887_298_334_620_741_7, 5.0 / 18.0),
];

/// How far two looks at a share may differ. Most agree far better. A plane that nearly
/// touches the inside of a ring cuts it in a curve that takes this long to settle.
const CLOSE: f64 = 5e-5;

/// The largest step between two places on a loop, as an angle on the surface.
const STEP: f64 = 0.1;

/// The part of the whole surface that a face covers, from -0.5 to 0.5. A face that covers
/// more than half has the part that it leaves out, with a minus sign. `None` for other
/// surfaces, and when the loops cannot be followed.
pub(super) fn share(s: &Surface, sense: bool, loops: &[Loop]) -> Option<f64> {
    let part = match s {
        Surface::Sphere { f, r } => on_ball(f.o, *r, loops)?,
        // A ring without a hole passes through itself.
        Surface::Torus { major, minor, .. } if major > minor => on_ring(s, loops)?,
        _ => return None,
    };
    let part = if sense { part } else { -part };
    part.is_finite().then(|| part - part.round())
}

/// Goes along a loop. `see` gets a place, how the curve runs there, and the weight. It says
/// whether the place is close enough to the one before.
fn along(l: &Loop, mut see: impl FnMut(Point, Vec3, f64) -> bool, n: usize) -> bool {
    l.iter().all(|(g, fwd)| {
        let step = (g.t1 - g.t0) / n as f64;
        (0..3 * n).all(|i| {
            let i = if *fwd { i } else { 3 * n - 1 - i };
            let (x, w) = GAUSS[i % 3];
            let (p, d) = g.curve.d1(g.t0 + step * ((i / 3) as f64 + x));
            see(p, if *fwd { d } else { -d }, w * step)
        })
    })
}

/// Tries more and more places on each edge until the share stays the same. Curves that are
/// kept in pieces need many.
fn finer(f: impl Fn(usize) -> Option<f64>) -> Option<f64> {
    let mut last: Option<f64> = None;
    for n in [16, 40, 100, 250, 625, 1562] {
        let x = f(n);
        if let (Some(a), Some(b)) = (last, x)
            && (a - b - (a - b).round()).abs() < CLOSE
        {
            return x;
        }
        last = x;
    }
    None
}

/// The angle in space that loops around a ball cut out, as a part of the whole.
fn on_ball(o: Point, r: f64, loops: &[Loop]) -> Option<f64> {
    // A fan from one direction fills the loops. It has no answer on the other side of the
    // ball, so that has to be clear of all edges.
    let mids: Vec<Vec3> = loops
        .iter()
        .flatten()
        .flat_map(|(g, _)| {
            (0..=8).map(|i| g.t0 + (g.t1 - g.t0) * i as f64 / 8.0).map(|t| g.curve.eval(t))
        })
        .map(|p| (p - o) / r)
        .collect();
    let clear = |a: &Vec3| mids.iter().map(|q| 1.0 + a.dot(*q)).fold(2.0, f64::min);
    let ways = (0..27).map(|i| {
        let x = |k: i32| f64::from(i / k % 3 - 1);
        Vec3::new(x(1), x(3), x(9))
    });
    let a = ways.filter_map(|a| a.try_unit()).max_by(|a, b| clear(a).total_cmp(&clear(b)))?;
    finer(|n| {
        let mut sum = 0.0;
        for l in loops {
            let mut last: Option<Vec3> = None;
            let ok = along(
                l,
                |p, d, w| {
                    let q = (p - o) / r;
                    let down = 1.0 + a.dot(q);
                    let near = last.is_none_or(|x| x.dist2(q) < STEP * STEP * down.min(1.0));
                    last = Some(q);
                    sum += w * a.dot(q.cross(d / r)) / down;
                    near && down > 1e-3
                },
                n,
            );
            if !ok {
                return None;
            }
        }
        Some(sum / (4.0 * PI))
    })
}

/// The area that loops on a ring go around, as a part of the whole.
fn on_ring(s: &Surface, loops: &[Loop]) -> Option<f64> {
    let Surface::Torus { f, major, minor } = s else { return None };
    // The angle about the axis, the one around the tube, and how the first one changes.
    let at = |p: Point, d: Vec3| {
        let (q, d) = (f.to_local(p), f.dir_to_local(d));
        let r2 = q.x * q.x + q.y * q.y;
        (atan2(q.y, q.x), atan2(q.z, r2.sqrt() - major), (q.x * d.y - q.y * d.x) / r2)
    };
    // The area below an angle around the tube, for one turn about the axis.
    let below = |v: f64| (v + minor / major * sin_cos(v).0) / TAU;
    finer(|n| {
        let mut sum = 0.0;
        for l in loops {
            let mut last: Option<(f64, f64)> = None;
            let mut first = (0.0, 0.0);
            let ok = along(
                l,
                |p, d, w| {
                    let (u, v, du) = at(p, d);
                    let (a, b) = last.unwrap_or((u, v));
                    let step = [angle_diff(u, a), angle_diff(v, b)];
                    if last.is_none() {
                        first = (u, v);
                    }
                    let v = b + step[1];
                    last = Some((u, v));
                    sum -= w * du * below(v) / TAU;
                    step.iter().all(|x| x.abs() < STEP)
                },
                n,
            );
            if !ok {
                return None;
            }
            // A loop around the tube does not close when the ring is laid out flat. The
            // way back is where it starts.
            let (_, end) = last?;
            let turns = ((end - first.1) / TAU).round();
            sum += turns * first.0 / TAU;
        }
        Some(sum)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{intersect, subtract};
    use crate::mass::face_mass;
    use crate::math::vec::vec3;
    use crate::math::{Frame, Transform};
    use crate::primitives::{block_between, cylinder, sphere, torus};
    use crate::topo::Body;

    /// Compares the share of each ball and ring with the area that the mass properties have.
    fn compare(b: &Body) -> usize {
        let mut n = 0;
        for (id, f) in b.faces() {
            let whole = match f.surface {
                Surface::Sphere { r, .. } => 4.0 * PI * r * r,
                Surface::Torus { major, minor, .. } => TAU * major * TAU * minor,
                _ => continue,
            };
            let l = f.loops.iter().map(|l| {
                l.iter().map(|x| (Arc::new((*b.edge(x.edge).geom).clone()), x.fwd)).collect()
            });
            let part = share(&f.surface, f.sense, &l.collect::<Vec<Loop>>()).expect("a share");
            let want = face_mass(b, id).area / whole;
            let off = part - want;
            assert!((off - off.round()).abs() < CLOSE, "{part}, expected {want}");
            n += 1;
        }
        n
    }

    #[test]
    fn shares_agree_with_the_areas_of_faces() {
        let tools = [
            sphere(&Frame::WORLD, 2.0),
            torus(&Frame::WORLD, 2.0, 0.5),
            torus(&Frame::from_z(vec3(0.3, 0.1, 0.2), vec3(1.0, 2.0, 0.5).unit()), 2.0, 1.0),
        ];
        let cuts = [
            block_between(vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 0.2)),
            block_between(vec3(0.4, -9.0, -9.0), vec3(9.0, 9.0, 9.0)),
            block_between(vec3(0.4, 0.3, -9.0), vec3(9.0, 9.0, 0.1)),
            block_between(vec3(-9.0, -9.0, 0.1), vec3(9.0, 9.0, 0.101)),
            cylinder(&Frame::WORLD.at(vec3(1.9, 0.0, -9.0)), 0.8, 18.0),
        ];
        let turn = Transform::translate(vec3(90.0, -40.0, 7.0)).after(&Transform::rotate(
            Vec3::ZERO,
            vec3(1.0, 2.0, 3.0).unit(),
            0.7,
        ));
        let mut n = 0;
        for a in &tools {
            for c in &cuts {
                for b in [intersect(a, c), subtract(a, c), subtract(c, a)].into_iter().flatten() {
                    n += compare(&b) + compare(&b.transformed(&turn));
                }
            }
        }
        assert!(n > 100, "only {n} faces");
    }
}
