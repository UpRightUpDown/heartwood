//! Whether a flat shape that moves goes forwards, out of the plane that it is in.
//!
//! When all of it does, all the way, then no two sections close to each other meet
//! and the walls have no folds. The speed out of the plane is linear across the
//! shape. So it is positive everywhere if it is positive at the points that are
//! farthest out: at the three corners of a triangle, or at one point of a profile.
//! Along a piece of a path that speed is a polynomial, and its Bernstein
//! coefficients settle its sign for the whole piece and not only for samples.

use super::bern::{self, Poly, Way, size};
use super::carrier::point;
use super::motion::velocity;
use crate::geom::nurbs::Hom;
use crate::math::vec::vec2;
use crate::math::{Vec2, hypot};

/// How often a piece is halved. A speed that is still unsettled after that counts
/// as zero.
const DEPTH: u32 = 40;

/// Whether a polynomial is positive all the way.
pub(super) fn positive(p: Poly) -> bool {
    let mut todo = vec![(p, 0)];
    while let Some((q, depth)) = todo.pop() {
        if q.iter().all(|&x| x > 1e-9 * size(&q)) {
            continue;
        }
        if depth == DEPTH || !(q[0] > 0.0 && q[q.len() - 1] > 0.0) {
            return false;
        }
        todo.extend(bern::halves(&q).map(|h| (h, depth + 1)));
    }
    true
}

/// Whether all points of a shape go forwards all the way.
///
/// The point `(x, y)` has the speed `s[0] + x s[1] + y s[2]`. `support` tells how
/// far the shape reaches along a direction, times the length of the direction, and
/// `reach` how far its points are from the origin at most.
pub(super) fn all_positive(s: [Poly; 3], support: impl Fn(Vec2) -> f64, reach: f64) -> bool {
    let mut todo = vec![(s, 0)];
    while let Some((q, depth)) = todo.pop() {
        let mid = q.each_ref().map(|q| 0.5 * (q[0] + q[q.len() - 1]));
        let off = |i: usize| q[i].iter().map(|c| (c - mid[i]).abs()).fold(0.0, f64::max);
        let least = mid[0] - support(vec2(-mid[1], -mid[2]));
        if least > off(0) + reach * hypot(off(1), off(2)) + 1e-7 * mid[0].abs() {
            continue;
        }
        if depth == DEPTH || !(least > -off(0) - reach * hypot(off(1), off(2))) {
            return false;
        }
        let [o, a, b] = q.each_ref().map(|q| bern::halves(q));
        for i in 0..2 {
            todo.push(([o[i].clone(), a[i].clone(), b[i].clone()], depth + 1));
        }
    }
    true
}

/// Whether a strip that is made of arcs goes forwards all the way, so that it has
/// no folds. It may run along its rows or against them.
///
/// The rows are the three rows of control points of one Bézier piece of the strip.
/// The outer ones are the lines of contact of a rolling ball, and in the middle
/// one the tangents at both contacts meet. At each moment the three points span a
/// triangle that holds the arc, and it is the triangle that has to go forwards. It
/// is not enough to look at the contacts: when the path bends towards the arc, the
/// middle of the strip folds first. An arc of half a turn or more has to be cut in
/// two. Where the triangle has no width, the strip counts as standing still.
//
// The rolling ball in the module `blend` is to call this.
#[allow(dead_code)]
pub(crate) fn strip_goes_forwards(rows: [&[Hom]; 3]) -> bool {
    // Seen from one of its points, so that a place far from the origin costs no
    // digits.
    let o = point(&rows[0][0]);
    let rows = rows.map(|row| -> Vec<Hom> {
        let near = |h: &Hom| [h[0] - o.x * h[3], h[1] - o.y * h[3], h[2] - o.z * h[3], h[3]];
        row.iter().map(near).collect()
    });
    let ways = rows.each_ref().map(|row| super::motion::path_of(row));
    let weights = rows.each_ref().map(|row| row.iter().map(|h| h[3]).collect::<Poly>());
    // Two sides of the triangle, times the weights at their ends.
    let side =
        |i: usize| -> Way { ways[i].times(&weights[0]).plus(-1.0, &ways[0].times(&weights[i])) };
    let normal = side(1).cross(&side(2));
    let speeds = rows.each_ref().map(|row| velocity(row).dot(&normal));
    let way = speeds[0][0].signum();
    speeds.into_iter().all(|s| positive(s.iter().map(|x| x * way).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::geom::nurbs::NurbsCurve;
    use crate::math::{Frame, Point, Vec3, vec::vec3};

    /// The rows of a strip that turns by two radians about the z axis of `f`. Each
    /// has a distance from the axis, a height and a weight.
    fn turned(f: Frame, rows: [[f64; 3]; 3]) -> [Vec<Hom>; 3] {
        let (s, c) = (1.0f64.sin(), 1.0f64.cos());
        rows.map(|[r, z, w]| {
            let net = [(vec3(r, 0.0, z), 1.0), (vec3(r, r * s / c, z), c)];
            let end = (vec3(r * (c * c - s * s), 2.0 * r * s * c, z), 1.0);
            [net[0], net[1], end]
                .map(|(p, v)| {
                    let p = f.to_world(p) * (v * w);
                    [p.x, p.y, p.z, v * w]
                })
                .to_vec()
        })
    }

    fn forwards(rows: &[Vec<Hom>; 3]) -> bool {
        strip_goes_forwards(rows.each_ref().map(|r| r.as_slice()))
    }

    #[test]
    fn a_strip_folds_first_in_the_middle() {
        let far = Frame::from_zx(vec3(4e4, -7e4, 1e4), vec3(0.3, -0.5, 0.8), Vec3::X);
        for f in [Frame::WORLD, far] {
            // A ball with radius one between a floor and a round wall.
            let ring = |r: f64| turned(f, [[r - 1.0, 0.0, 1.0], [r, 0.0, 0.7], [r, 1.0, 1.0]]);
            assert!(forwards(&ring(3.0)) && forwards(&ring(1.001)));
            assert!(!forwards(&ring(1.0)) && !forwards(&ring(0.999)) && !forwards(&ring(0.5)));
            // Both contacts go forwards, and the middle does not.
            let tent = |r: f64| turned(f, [[1.0, -1.0, 1.0], [r, 0.0, 0.7], [1.0, 1.0, 1.0]]);
            assert!(forwards(&tent(0.5)) && forwards(&tent(1e-3)));
            assert!(!forwards(&tent(0.0)) && !forwards(&tent(-1e-3)) && !forwards(&tent(-0.5)));
            // The other way along, and with the contacts swapped.
            for (r, fine) in [(0.5, true), (-0.5, false)] {
                let mut rows = tent(r);
                rows.iter_mut().for_each(|r| r.reverse());
                assert_eq!(forwards(&rows), fine);
                rows.reverse();
                assert_eq!(forwards(&rows), fine);
            }
            // No width at all.
            assert!(!forwards(&turned(f, [[2.0, 0.0, 1.0]; 3])));
        }
    }

    #[test]
    fn signs_of_strips_agree_with_many_samples() {
        let mut rng = Rng::new(9);
        let mut seen = [0; 2];
        for _ in 0..400 {
            let mut any = |a: f64, b: f64| a + (b - a) * rng.unit();
            // Three rows along x that wander off, with weights.
            let wild = any(0.1, 1.2);
            let rows = [vec3(0.0, 0.0, 0.0), vec3(0.0, 2.0, 0.0), vec3(0.0, 2.0, 2.0)].map(|o| {
                let at = |i: i32| {
                    let off = vec3(any(-wild, wild), any(-wild, wild), any(-wild, wild));
                    let (p, w) = (o + Vec3::X * f64::from(i) + off, any(0.6, 1.4));
                    [p.x * w, p.y * w, p.z * w, w]
                };
                (0..4).map(at).collect::<Vec<Hom>>()
            });
            let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
            let curve = |r: &Vec<Hom>| NurbsCurve::from_homogeneous(3, knots.clone(), r.clone());
            let curves = rows.each_ref().map(|r| curve(r).unwrap());
            let speeds = |k: usize| -> [f64; 3] {
                let at: [(Point, Vec3); 3] = curves.each_ref().map(|c| c.d1(k as f64 / 500.0));
                let n = (at[1].0 - at[0].0).cross(at[2].0 - at[0].0);
                at.map(|(_, d)| d.dot(n))
            };
            let way = speeds(0)[0].signum();
            let least = (0..=500).flat_map(speeds).map(|s| s * way).fold(f64::INFINITY, f64::min);
            // Too close to call from samples.
            if least.abs() < 1e-3 {
                continue;
            }
            let fine = forwards(&rows);
            assert_eq!(fine, least > 0.0, "{least}");
            seen[usize::from(fine)] += 1;
        }
        assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
    }
}
