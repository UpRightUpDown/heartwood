//! Round corners, arcs that are given by their radius, and regular polygons.
//!
//! These add to a [`Draw`] what drawings of real parts have: a corner with a radius, an
//! arc with a radius and an end, and a hexagon with its width across the flats.

use super::draw::{Draw, Turn};
use super::profile::{EXACT, ProfileError, Segment, dist, perp};
use crate::TOL;
use crate::math::vec::vec2;
use crate::math::{Vec2, sin_cos};
use std::f64::consts::{PI, TAU};

/// The arc that rounds the corner between two lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// Where the first line ends and the arc begins.
    pub from: Vec2,
    pub centre: Vec2,
    /// Where the arc ends and the second line begins.
    pub to: Vec2,
    pub turn: Turn,
    /// How much of each line the arc takes away.
    pub cut: f64,
}

/// Rounds the corner at `at` between the lines from `before` and to `after`.
///
/// `None` when a number is not finite, the radius is not larger than [`TOL`], a line has
/// no length, or the second line runs on in the direction of the first or straight back.
/// Whether the lines are long enough for the arc is for the caller to see from `cut`,
/// because each line may have a round corner at both ends.
pub fn corner(before: Vec2, at: Vec2, after: Vec2, radius: f64) -> Option<Corner> {
    let (l, m) = (dist(before, at), dist(at, after));
    if !(l > TOL && m > TOL && radius > TOL && (l + m + radius).is_finite()) {
        return None;
    }
    let (d, e) = ((at - before) * (1.0 / l), (after - at) * (1.0 / m));
    let (cross, dot) = (d.cross(e), d.dot(e));
    if cross.abs() <= 1e-9 {
        return None;
    }
    // The tangent of half the angle by which the lines turn, without a loss of digits
    // for small and for large ones.
    let half = if dot > 0.0 { cross.abs() / (1.0 + dot) } else { (1.0 - dot) / cross.abs() };
    let cut = radius * half;
    let (from, to) = (at - d * cut, at + e * cut);
    let left = cross > 0.0;
    let centre = from + perp(d) * if left { radius } else { -radius };
    Some(Corner { from, centre, to, turn: if left { Turn::Left } else { Turn::Right }, cut })
}

impl Draw {
    /// The segments that are drawn so far, in order. The last one that a failed call
    /// would have made is not among them.
    pub fn segments(&self) -> &[Segment] {
        &self.segs
    }

    /// Where the wire is now that is being drawn.
    pub fn position(&self) -> Option<Vec2> {
        self.pen.map(|p| p.1)
    }

    /// The first mistake in the drawing so far. More can show in [`build`](Draw::build).
    pub fn mistake(&self) -> Option<ProfileError> {
        self.error
    }

    /// Adds the arc to `end` with this radius. Two arcs go that way around. The one that
    /// is no more than a half circle is taken, or with `long` the other one.
    pub fn arc_with_radius(
        &mut self,
        end: impl Into<Vec2>,
        radius: f64,
        turn: Turn,
        long: bool,
    ) -> &mut Self {
        let end = end.into();
        let Some(at) = self.position() else { return self.arc_to(end, end, turn) };
        let l = dist(at, end);
        let rest = radius * radius - 0.25 * l * l;
        // The ends may be farther apart than the diameter by the tolerance.
        if !(l > TOL && radius > TOL && radius >= 0.5 * l - 0.5 * TOL) {
            let id = self.id();
            return self.fail(ProfileError::BadArc(id));
        }
        let side = if (turn == Turn::Left) != long { 1.0 } else { -1.0 };
        let centre = (at + end) * 0.5 + perp(end - at) * (side * rest.max(0.0).sqrt() / l);
        self.arc_to(centre, end, turn)
    }

    /// A polygon whose corners are rounded, each with its own radius. A radius of 0
    /// leaves the corner sharp.
    ///
    /// ```
    /// use heartwood::math::Frame;
    /// use heartwood::sweep::Profile;
    ///
    /// let corners = [((0.0, 0.0), 2.0), ((10.0, 0.0), 0.0), ((10.0, 10.0), 2.0), ((0.0, 10.0), 0.0)];
    /// let profile = Profile::on(Frame::WORLD).rounded_polygon(&corners).build()?;
    /// let lost = 2.0 * (4.0 - std::f64::consts::PI);
    /// assert!((profile.area() - (100.0 - lost)).abs() < 1e-12);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn rounded_polygon<P: Into<Vec2> + Copy>(&mut self, corners: &[(P, f64)]) -> &mut Self {
        let n = corners.len();
        if n < 3 {
            let plain: Vec<P> = corners.iter().map(|c| c.0).collect();
            return self.polygon(&plain);
        }
        let point = |i: usize| -> Vec2 { corners[i % n].0.into() };
        let mut round = Vec::with_capacity(n);
        for i in 0..n {
            let radius = corners[i].1;
            round.push(match radius == 0.0 {
                true => None,
                false => match corner(point(i + n - 1), point(i), point(i + 1), radius) {
                    None => return self.no_round(),
                    some => some,
                },
            });
        }
        let cut = |i: usize| round[i % n].map_or(0.0, |c: Corner| c.cut);
        if (0..n).any(|i| cut(i) + cut(i + 1) > dist(point(i), point(i + 1)) + EXACT) {
            return self.no_round();
        }
        self.move_to(round[0].map_or(point(0), |c| c.to));
        for i in 1..=n {
            match round[i % n] {
                None => self.line_to(point(i)),
                Some(c) => self.rounded_to(&c),
            };
        }
        self.close()
    }

    /// Adds the line to the start of a round corner, unless the corner before took all of
    /// it, and then the arc.
    pub fn rounded_to(&mut self, c: &Corner) -> &mut Self {
        if self.position().is_some_and(|p| dist(p, c.from) > TOL) {
            self.line_to(c.from);
        }
        self.arc_to(c.centre, c.to, c.turn)
    }

    fn no_round(&mut self) -> &mut Self {
        let id = self.id();
        self.fail(ProfileError::BadArc(id))
    }

    /// A polygon with equal sides around `centre`. Its corners are at the distance
    /// `radius`, the first of them in the direction `tilt` from the x axis.
    pub fn regular_polygon(
        &mut self,
        centre: impl Into<Vec2>,
        sides: u32,
        radius: f64,
        tilt: f64,
    ) -> &mut Self {
        let c = centre.into();
        if sides < 3 {
            return self.fail(ProfileError::Empty);
        }
        let at = |i: u32| {
            let (s, k) = sin_cos(tilt + TAU * i as f64 / sides as f64);
            c + vec2(k, s) * radius
        };
        self.polygon(&(0..sides).map(at).collect::<Vec<Vec2>>())
    }
}

/// How far the corners of a regular polygon are from its centre when its sides are at the
/// distance `inside`.
pub fn corner_radius(sides: u32, inside: f64) -> f64 {
    inside / sin_cos(PI / sides as f64).1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::Frame;
    use crate::sweep::Profile;

    /// The corners of a shape, turned and moved, and once more from another corner on.
    fn places(corners: &[(Vec2, f64)]) -> Vec<Vec<(Vec2, f64)>> {
        let mut rng = Rng::new(3);
        let mut out = vec![corners.to_vec()];
        for far in [0.0, 30.0, 1e6] {
            let (s, k) = sin_cos(TAU * rng.unit());
            let by = vec2(far * (rng.unit() - 0.5), far * (rng.unit() - 0.5));
            let go = |p: Vec2| vec2(k * p.x - s * p.y, s * p.x + k * p.y) + by;
            let mut moved: Vec<_> = corners.iter().map(|c| (go(c.0), c.1)).collect();
            out.push(moved.clone());
            moved.rotate_left(1);
            out.push(moved.clone());
            moved.reverse();
            out.push(moved);
        }
        out
    }

    fn area(corners: &[(Vec2, f64)]) -> Result<f64, ProfileError> {
        Ok(Profile::on(Frame::WORLD).rounded_polygon(corners).build()?.area())
    }

    #[test]
    fn round_corners_take_away_what_the_formula_says() {
        // An L with an inner corner, a sharp corner, and sides that are used up.
        let l = [
            (0.0, 0.0, 2.0),
            (10.0, 0.0, 2.0),
            (10.0, 4.0, 2.0),
            (4.0, 4.0, 1.5),
            (4.0, 9.0, 0.0),
            (0.0, 9.0, 1.0),
        ];
        let l = l.map(|(x, y, r)| (vec2(x, y), r));
        let quarter = |r: f64| (1.0 - PI / 4.0) * r * r;
        let want = 40.0 + 20.0 - 3.0 * quarter(2.0) + quarter(1.5) - quarter(1.0);
        for shape in places(&l) {
            let got = area(&shape).unwrap();
            assert!((got - want).abs() < 1e-8, "{got} {want}");
        }
        // A triangle that is rounded as far as it goes is its inner circle.
        let k = 3f64.sqrt();
        let t = [(0.0, 0.0), (6.0, 0.0), (3.0, 3.0 * k)].map(|(x, y)| (vec2(x, y), k));
        for shape in places(&t) {
            assert!((area(&shape).unwrap() - 3.0 * PI).abs() < 1e-8);
        }
        let too_much = t.map(|(p, r)| (p, r * 1.001));
        for shape in places(&too_much) {
            assert!(matches!(area(&shape), Err(ProfileError::BadArc(_))));
        }
    }

    #[test]
    fn random_corners_touch_both_lines() {
        let mut rng = Rng::new(8);
        let mut n = || 20.0 * (rng.unit() - 0.5);
        for _ in 0..5000 {
            let (a, b, c, r) = (vec2(n(), n()), vec2(n(), n()), vec2(n(), n()), n().abs() + 0.01);
            let Some(x) = corner(a, b, c, r) else { continue };
            let (d, e) = ((b - a) * (1.0 / dist(a, b)), (c - b) * (1.0 / dist(b, c)));
            let near = 1e-11 * (1.0 + x.cut);
            assert!(
                (dist(x.centre, x.from) - r).abs() < near
                    && (dist(x.centre, x.to) - r).abs() < near
            );
            assert!(
                (x.from - x.centre).dot(d).abs() < near && (x.to - x.centre).dot(e).abs() < near
            );
            assert_eq!(x.turn == Turn::Left, d.cross(e) > 0.0);
        }
    }

    #[test]
    fn corners_that_cannot_be_round_are_refused() {
        let p = |x, y| vec2(x, y);
        for (a, b, c, r) in [
            (p(0., 0.), p(1., 0.), p(2., 0.), 0.1),
            (p(0., 0.), p(1., 0.), p(0., 0.), 0.1),
            (p(0., 0.), p(0., 0.), p(0., 1.), 0.1),
            (p(0., 0.), p(1., 0.), p(1., 1.), -0.1),
            (p(0., 0.), p(1., 0.), p(1., 1.), f64::NAN),
            (p(0., f64::NAN), p(1., 0.), p(1., 1.), 0.1),
        ] {
            assert_eq!(corner(a, b, c, r), None);
        }
        assert_eq!(area(&[]), Err(ProfileError::Empty));
    }

    #[test]
    fn an_arc_with_a_radius_goes_the_way_that_was_asked_for() {
        let r = 5.0;
        // The part of a disc that a chord of length 6 cuts off, 4 from the centre.
        let cap = r * r * crate::math::acos(0.8) - 4.0 * 3.0;
        for (turn, long, want) in [
            (Turn::Left, false, cap),
            (Turn::Left, true, PI * r * r - cap),
            (Turn::Right, false, cap),
            (Turn::Right, true, PI * r * r - cap),
        ] {
            for by in [0.0, 1e6] {
                let mut d = Profile::on(Frame::WORLD);
                d.move_to((by, 0.0)).arc_with_radius((by + 6.0, 0.0), r, turn, long).close();
                let p = d.build().unwrap();
                assert!((p.area() - want).abs() < 1e-7, "{turn:?} {long} {}", p.area());
            }
        }
        let half = |r| {
            let mut d = Profile::on(Frame::WORLD);
            d.move_to((0.0, 0.0)).arc_with_radius((6.0, 0.0), r, Turn::Right, false).close().build()
        };
        // Rounding of the numbers of a drawing does not spoil a half circle.
        for r in [3.0, 3.0 - 1e-9, 3.0 + 1e-15] {
            assert!((half(r).unwrap().area() - 4.5 * PI).abs() < 1e-3);
        }
        assert!(half(2.9).is_err() && half(f64::NAN).is_err() && half(-3.0).is_err());
        assert!(
            Profile::on(Frame::WORLD)
                .arc_with_radius((1.0, 0.0), 2.0, Turn::Left, false)
                .build()
                .is_err()
        );
    }

    #[test]
    fn a_regular_polygon_has_its_area() {
        for sides in [3, 4, 6, 17] {
            let step = PI / sides as f64;
            let (s, k) = sin_cos(step);
            for tilt in [0.0, 0.3] {
                for c in [vec2(0.0, 0.0), vec2(1e6, -3.0)] {
                    let mut d = Profile::on(Frame::WORLD);
                    let r = corner_radius(sides, 5.0);
                    let p = d.regular_polygon(c, sides, r, tilt).build().unwrap();
                    let want = 25.0 * sides as f64 * s / k;
                    assert!((p.area() - want).abs() < 1e-7, "{} {want}", p.area());
                }
            }
        }
        assert!(
            Profile::on(Frame::WORLD).regular_polygon((0.0, 0.0), 2, 1.0, 0.0).build().is_err()
        );
    }
}
