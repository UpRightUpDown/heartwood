//! Proof that a section on its way never comes back to where it was.
//!
//! A section lies in a plane. As long as every point of the profile moves away
//! from that plane, no later section meets it. That holds for a run of stretches
//! as long as the normal of the plane and the velocities of all points are within
//! a right angle, and it settles all pairs of walls in the run at once. Stretches
//! farther on, where the path has turned by more, are clear when a plane fits
//! between their hulls. What is left is for the module `apart`.

use super::motion::Stretch;
use crate::TOL;
use crate::math::{Aabb, Point, Vec2, Vec3, atan2};
use std::f64::consts::FRAC_PI_2;

/// No run needs to be longer, since stretches this far apart rarely come close.
const LONGEST: usize = 64;

/// What one stretch does to a rectangle around the profile.
struct Leg {
    /// Mean normal of the sections.
    axis: Vec3,
    /// Largest angle between that and any normal.
    lean: f64,
    /// Largest angle between that and any velocity.
    drift: f64,
    hull: Vec<Point>,
    bbox: Aabb,
}

/// Largest angle between a unit vector and some others.
fn angle(axis: Vec3, all: impl Iterator<Item = Vec3>) -> f64 {
    all.map(|v| if v == Vec3::ZERO { 4.0 } else { atan2(axis.cross(v).norm(), axis.dot(v)) })
        .fold(0.0, f64::max)
}

impl Leg {
    fn new(s: &Stretch, corners: &[Vec2; 4]) -> Leg {
        let normals = s.a.cross(&s.b).0;
        let axis = normals.iter().fold(Vec3::ZERO, |m, &n| m + n).try_unit().unwrap_or(Vec3::ZERO);
        // Velocities are sums of these for points of the rectangle, and a cone
        // that is narrower than a half space holds the sums of what it holds.
        let [o, a, b] = [&s.o, &s.a, &s.b].map(|w| s.velocity(w).0);
        let speeds = corners
            .iter()
            .flat_map(|c| o.iter().zip(&a).zip(&b).map(|((&o, &a), &b)| o + a * c.x + b * c.y));
        let hull: Vec<Point> =
            corners.iter().flat_map(|c| (0..s.w.len()).map(|i| s.at(i, *c))).collect();
        Leg {
            axis,
            lean: angle(axis, normals.iter().copied()),
            drift: angle(axis, speeds),
            bbox: Aabb::from_points(hull.iter().copied()),
            hull,
        }
    }

    /// How far this leg reaches beyond the other one along `d`, at the least.
    fn gap(&self, o: &Leg, d: Vec3) -> f64 {
        let low = self.hull.iter().map(|p| p.dot(d)).fold(f64::INFINITY, f64::min);
        let high = o.hull.iter().map(|p| p.dot(d)).fold(f64::NEG_INFINITY, f64::max);
        low - high
    }
}

/// The pairs of stretches that may still meet, for a profile inside of the
/// rectangle with these corners. Nothing if not even neighbours are settled.
pub(super) fn unsettled(
    all: &[&Stretch],
    corners: &[Vec2; 4],
    closed: bool,
) -> Option<Vec<[usize; 2]>> {
    let n = all.len();
    let legs: Vec<Leg> = all.iter().map(|s| Leg::new(s, corners)).collect();
    // How many legs after it a leg is settled with.
    let mut runs: Vec<usize> = Vec::with_capacity(n);
    for (i, a) in legs.iter().enumerate() {
        let left = if closed { n } else { n - i };
        let most = left.min(LONGEST);
        let onward = |k: &usize| {
            let b = &legs[(i + k) % n];
            let between = atan2(a.axis.cross(b.axis).norm(), a.axis.dot(b.axis));
            a.axis != Vec3::ZERO && between + a.lean + b.drift < FRAC_PI_2 - 1e-6
        };
        let run = (0..most).take_while(onward).count();
        if run < most.min(2) {
            return None;
        }
        runs.push(run - 1);
    }
    let mut size = Aabb::EMPTY;
    legs.iter().for_each(|l| size = size.union(l.bbox));
    let size = size.max - size.min;
    let along = |v: Vec3| match size.max_elem() {
        m if m == size.x => v.x,
        m if m == size.y => v.y,
        _ => v.z,
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_unstable_by(|&i, &j| along(legs[i].bbox.min).total_cmp(&along(legs[j].bbox.min)));
    let mut open = Vec::new();
    // Pairs next to each other are often parted by the same plane.
    let mut last = Vec3::Z;
    for (k, &p) in order.iter().enumerate() {
        let end = along(legs[p].bbox.max) + TOL;
        for &q in order[k + 1..].iter().take_while(|&&q| along(legs[q].bbox.min) <= end) {
            let (i, j) = (p.min(q), p.max(q));
            if j - i <= runs[i] || closed && i + n - j <= runs[j] {
                continue;
            }
            let (a, b) = (&legs[i], &legs[j]);
            if (a.bbox.min - b.bbox.max).max(b.bbox.min - a.bbox.max).max_elem() > TOL {
                continue;
            }
            let middle = b.bbox.center() - a.bbox.center();
            let plane = [last, middle, a.axis, b.axis, a.axis.cross(b.axis)]
                .into_iter()
                .filter_map(|d| d.try_unit())
                .find(|&d| a.gap(b, d).max(b.gap(a, d)) > TOL);
            match plane {
                Some(d) => last = d,
                None => open.push([i, j]),
            }
        }
    }
    Some(open)
}

#[cfg(test)]
mod tests {
    use super::super::motion::{Screw, Stand};
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::{vec2, vec3};
    use std::f64::consts::TAU;

    fn rectangle(x: f64, y: f64) -> [Vec2; 4] {
        [vec2(-x, -y), vec2(x, -y), vec2(-x, y), vec2(x, y)]
    }

    /// Where a point of the profile is, at a share of a stretch without weights.
    fn place(s: &Stretch, t: f64, p: Vec2) -> Point {
        s.o.at(t) + s.a.at(t) * p.x + s.b.at(t) * p.y
    }

    #[test]
    fn later_sections_are_ahead_of_earlier_ones() {
        let mut rng = Rng::new(5);
        let mut settled = 0;
        for _ in 0..60 {
            let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
            let screw = Screw {
                o: Vec3::ZERO,
                z: Vec3::Z,
                angle: r(1.0, 9.0),
                rise: r(0.0, 4.0),
                out: Vec3::X,
                grow: r(-0.5, 0.5),
            };
            // A section that leans a little.
            let s = Stand {
                o: vec3(3.0, 0.0, 0.0),
                a: vec3(0.0, r(-0.3, 0.3), 1.0).unit(),
                b: vec3(1.0, r(-0.3, 0.3), 0.0).unit(),
            };
            let all = screw.stretches(&s, 40);
            let corners = rectangle(r(0.1, 1.0), r(0.1, 1.0));
            let Some(open) = unsettled(&all.iter().collect::<Vec<_>>(), &corners, false) else {
                continue;
            };
            settled += 1;
            for _ in 0..200 {
                let (i, k) = (r(0.0, 40.0) as usize, r(0.0, 40.0) as usize);
                let (i, j) = (i.min(k), i.max(k));
                let (mut t, mut u) = (r(0.0, 1.0), r(0.0, 1.0));
                if i == j && t > u {
                    (t, u) = (u, t);
                }
                let turned = screw.angle / 40.0 * (j as f64 + u - i as f64 - t);
                if turned > 1.2 || open.contains(&[i, j]) {
                    continue;
                }
                let n = all[i].a.at(t).cross(all[i].b.at(t));
                for c in corners {
                    let up = (place(&all[j], u, c) - place(&all[i], t, Vec2::default())).dot(n);
                    assert!(up > -1e-12, "{i} {j}: {up}");
                }
            }
        }
        assert!(settled > 50, "{settled}");
    }

    #[test]
    fn turns_that_overlap_stay_open() {
        let s = Stand { o: vec3(3.0, 0.0, 0.0), a: Vec3::Z, b: Vec3::X };
        let open = |rise: f64| {
            let (o, z, out) = (Vec3::ZERO, Vec3::Z, Vec3::X);
            let screw = Screw { o, z, angle: 3.0 * TAU, rise: 3.0 * rise, out, grow: 0.0 };
            let all = screw.stretches(&s, 60);
            unsettled(&all.iter().collect::<Vec<_>>(), &rectangle(0.5, 0.5), false).unwrap()
        };
        assert_eq!(open(1.4), Vec::<[usize; 2]>::new());
        for i in 0..40 {
            assert!(open(0.98).contains(&[i, i + 20]), "{i}");
        }
        // A profile that moves within its own plane is not settled at all.
        let flat =
            Screw { o: Vec3::ZERO, z: Vec3::Y, angle: 1.0, rise: 0.0, out: Vec3::X, grow: 0.0 };
        let all = flat.stretches(&s, 4);
        assert!(unsettled(&all.iter().collect::<Vec<_>>(), &rectangle(0.5, 0.5), false).is_none());
    }
}
