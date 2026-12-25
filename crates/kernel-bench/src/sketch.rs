//! Drawings in the plane that rules hold together, as in the window for sketches of a
//! program for CAD. The judge of an answer is here too.

use serde_json::Value;

/// Numbers name points, and circles for `Radius`, `Equal` and the second of `On`.
#[derive(Clone, Copy, Debug)]
pub enum Rule {
    /// A point stays at a place.
    At(usize, [f64; 2]),
    /// Two points are at the same height.
    Horizontal(usize, usize),
    /// Two points are one above the other.
    Vertical(usize, usize),
    Distance(usize, usize, f64),
    Radius(usize, f64),
    /// Two circles have the same radius.
    Equal(usize, usize),
    /// A point lies on a circle.
    On(usize, usize),
    /// The line through the first two points is at right angles to the one through the
    /// others.
    Square([usize; 4]),
}

/// A side of an outline. An arc has a middle and a way around: 1 against the clock, or -1.
pub struct Side {
    pub ends: [usize; 2],
    pub arc: Option<(usize, f64)>,
}

pub struct Sketch {
    /// Where the points are before the rules are followed.
    pub points: Vec<[f64; 2]>,
    /// The middle of each circle, which is a point, and its radius before.
    pub circles: Vec<(usize, f64)>,
    pub rules: Vec<Rule>,
    /// The sides of the region whose area is compared. They run around holes with the
    /// clock.
    pub outline: Vec<Side>,
}

/// The points and radii that follow all rules.
pub struct Solved {
    pub points: Vec<[f64; 2]>,
    pub radii: Vec<f64>,
}

fn less(b: [f64; 2], a: [f64; 2]) -> [f64; 2] {
    [b[0] - a[0], b[1] - a[1]]
}
fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    let [x, y] = less(b, a);
    x.hypot(y)
}

impl Sketch {
    pub(crate) fn read(v: &Value) -> Sketch {
        let num = |v: &Value| v.as_f64().expect("a number");
        let index = |v: &Value| v.as_u64().expect("a number of a point or circle") as usize;
        let list = |v: &Value| v.as_array().expect("a list").clone();
        let rule = |r: &Value| match r[0].as_str().expect("the name of a rule") {
            "at" => Rule::At(index(&r[1]), [num(&r[2]), num(&r[3])]),
            "horizontal" => Rule::Horizontal(index(&r[1]), index(&r[2])),
            "vertical" => Rule::Vertical(index(&r[1]), index(&r[2])),
            "distance" => Rule::Distance(index(&r[1]), index(&r[2]), num(&r[3])),
            "radius" => Rule::Radius(index(&r[1]), num(&r[2])),
            "equal" => Rule::Equal(index(&r[1]), index(&r[2])),
            "on" => Rule::On(index(&r[1]), index(&r[2])),
            "square" => Rule::Square([1, 2, 3, 4].map(|i| index(&r[i]))),
            k => panic!("unknown rule: {k}"),
        };
        let side = |s: &Value| Side {
            ends: [index(&s[0]), index(&s[1])],
            arc: s.get(2).map(|c| (index(c), num(&s[3]))),
        };
        Sketch {
            points: list(&v["points"]).iter().map(|p| [num(&p[0]), num(&p[1])]).collect(),
            circles: list(&v["circles"]).iter().map(|c| (index(&c[0]), num(&c[1]))).collect(),
            rules: list(&v["rules"]).iter().map(rule).collect(),
            outline: list(&v["outline"]).iter().map(side).collect(),
        }
    }

    /// The area inside the outline.
    pub fn area(&self, s: &Solved) -> f64 {
        let mut total = 0.0;
        for side in &self.outline {
            let [a, b] = side.ends.map(|i| s.points[i]);
            total += (a[0] * b[1] - a[1] * b[0]) / 2.0;
            if let Some((middle, turn)) = side.arc {
                let m = s.points[middle];
                let way = |p: [f64; 2]| (p[1] - m[1]).atan2(p[0] - m[0]);
                let swept = (turn * (way(b) - way(a))).rem_euclid(std::f64::consts::TAU);
                total += turn * far(a, m).powi(2) / 2.0 * (swept - swept.sin());
            }
        }
        total
    }

    /// Which rule is missed by the most, if by more than a millionth of a millimetre.
    pub fn broken(&self, s: &Solved) -> Option<String> {
        let p = |i: usize| s.points[i];
        let miss = |r: &Rule| match *r {
            Rule::At(a, to) => far(p(a), to),
            Rule::Horizontal(a, b) => p(b)[1] - p(a)[1],
            Rule::Vertical(a, b) => p(b)[0] - p(a)[0],
            Rule::Distance(a, b, d) => far(p(a), p(b)) - d,
            Rule::Radius(c, r) => s.radii[c] - r,
            Rule::Equal(c, e) => s.radii[c] - s.radii[e],
            Rule::On(a, c) => far(p(a), p(self.circles[c].0)) - s.radii[c],
            // How far the end of the second line is beside the right angle.
            Rule::Square([a, b, c, d]) => {
                let (u, v) = (less(p(b), p(a)), less(p(d), p(c)));
                (u[0] * v[0] + u[1] * v[1]) / far(p(a), p(b))
            }
        };
        let worst = self.rules.iter().map(|r| (miss(r).abs(), r));
        let (by, rule) = worst.max_by(|a, b| a.0.total_cmp(&b.0))?;
        // Not a number is larger than anything here.
        (by.total_cmp(&1e-6).is_gt()).then(|| format!("{rule:?} is missed by {by:.1e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_judge_knows_a_round_corner_and_a_broken_rule() {
        // A quarter of a disc of radius 2.
        let side = |a, b, arc| Side { ends: [a, b], arc };
        let s = Sketch {
            points: vec![],
            circles: vec![(0, 0.0)],
            rules: vec![Rule::On(1, 0), Rule::Square([0, 1, 0, 2])],
            outline: vec![side(0, 1, None), side(1, 2, Some((0, 1.0))), side(2, 0, None)],
        };
        let points = vec![[5.0, 5.0], [7.0, 5.0], [5.0, 7.0]];
        let right = Solved { points: points.clone(), radii: vec![2.0] };
        assert!((s.area(&right) - std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(s.broken(&right), None);
        let wrong = Solved { points, radii: vec![2.1] };
        assert!(s.broken(&wrong).unwrap().starts_with("On(1, 0)"));
    }
}
