//! Paths with corners between lines and arcs.

use super::*;
use crate::math::vec::{Vec2, vec2};

/// A line or an arc in a plane.
#[derive(Clone, Copy, Debug)]
struct Track {
    from: Vec2,
    d: Vec2,
    /// Curvature, positive for a turn to the left.
    k: f64,
    long: f64,
}

fn left(d: Vec2) -> Vec2 {
    vec2(-d.y, d.x)
}

fn turned(d: Vec2, a: f64) -> Vec2 {
    let (s, c) = sin_cos(a);
    d * c + left(d) * s
}

impl Track {
    fn dir(&self, s: f64) -> Vec2 {
        turned(self.d, self.k * s)
    }
    fn at(&self, s: f64) -> Vec2 {
        if self.k == 0.0 {
            return self.from + self.d * s;
        }
        let r = 1.0 / self.k;
        self.from + left(self.d) * r - left(self.dir(s)) * r
    }
    /// The point beside the track, `q` to the right of it.
    fn beside(&self, s: f64, q: f64) -> Vec2 {
        self.at(s) - left(self.dir(s)) * q
    }
}

/// How long the way is that a point of the profile takes, which is `q` to the right of
/// the path. On the outer side of a corner it goes straight on to the plane halfway. On
/// the inner side it ends where both ways cross.
fn way(all: &[Track], closed: bool, q: f64) -> f64 {
    let n = all.len();
    let mut sum: f64 = all.iter().map(|t| t.long * (1.0 + t.k * q)).sum();
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b) = (&all[i], &all[(i + 1) % n]);
        let (s, t) = (a.dir(a.long), b.d);
        let turn = s.cross(t);
        let straight = q.abs() * turn.abs() / (1.0 + s.dot(t));
        if turn.abs() < 1e-9 {
            continue;
        }
        if q * turn >= 0.0 || a.k == 0.0 && b.k == 0.0 {
            sum += 2.0 * straight * (q * turn).signum();
            continue;
        }
        // Newton's method, on the way from the path to `q`.
        let (mut u, mut v) = (0.0, 0.0);
        for step in 1..=20 {
            let q = q * f64::from(step) / 20.0;
            for _ in 0..8 {
                let off = a.beside(a.long - u, q) - b.beside(v, q);
                let (x, y) = (a.dir(a.long - u) * -(1.0 + a.k * q), b.dir(v) * -(1.0 + b.k * q));
                let det = x.cross(y);
                u -= off.cross(y) / det;
                v -= x.cross(off) / det;
            }
        }
        assert!(u > 0.0 && v > 0.0 && u < a.long && v < b.long, "{a:?} {b:?} {q}: {u} {v}");
        sum -= u * (1.0 + a.k * q) + v * (1.0 + b.k * q);
    }
    sum
}

/// A profile that reaches `w(q)` across the plane of the path at a distance `q` to its
/// right. Between these places it is a smooth function.
struct Section {
    profile: Profile,
    breaks: Vec<f64>,
    w: Box<dyn Fn(f64) -> f64>,
}

fn sections(f: Frame) -> Vec<Section> {
    let draw = || Profile::on(f);
    let make = |d: Draw, breaks: &[f64], w: Box<dyn Fn(f64) -> f64>| Section {
        profile: d.build().unwrap(),
        breaks: breaks.to_vec(),
        w,
    };
    let round = |c: f64, r: f64| move |q: f64| 2.0 * (r * r - sq(q - c)).max(0.0).sqrt();
    let mut all = Vec::new();
    let mut d = draw();
    d.rectangle((-0.5, -0.4), (0.6, 0.3));
    all.push(make(d, &[-0.5, 0.0, 0.6], Box::new(|_| 0.7)));
    let mut d = draw();
    d.circle((0.0, 0.0), 0.6);
    all.push(make(d, &[-0.6, 0.0, 0.6], Box::new(round(0.0, 0.6))));
    // A tube.
    let mut d = draw();
    d.circle((0.0, 0.0), 0.6).circle((0.0, 0.0), 0.5);
    let (a, b) = (round(0.0, 0.6), round(0.0, 0.5));
    all.push(make(d, &[-0.6, -0.5, 0.0, 0.5, 0.6], Box::new(move |q| a(q) - b(q))));
    // All on one side of the path, with the path along its edge, or beside it.
    let mut d = draw();
    d.rectangle((0.0, -0.4), (0.7, 0.3));
    all.push(make(d, &[0.0, 0.7], Box::new(|_| 0.7)));
    let mut d = draw();
    d.rectangle((-0.8, -0.4), (-0.3, 0.3));
    all.push(make(d, &[-0.8, -0.3], Box::new(|_| 0.7)));
    // A channel, open to one side.
    let mut d = draw();
    d.polygon(&[
        (-0.6, -0.5),
        (0.6, -0.5),
        (0.6, 0.5),
        (0.4, 0.5),
        (0.4, -0.3),
        (-0.4, -0.3),
        (-0.4, 0.5),
        (-0.6, 0.5),
    ]);
    let w = |q: f64| if q.abs() < 0.4 { 0.2 } else { 1.0 };
    all.push(make(d, &[-0.6, -0.4, 0.0, 0.4, 0.6], Box::new(w)));
    // Two bars at once.
    let mut d = draw();
    d.circle((-0.35, 0.1), 0.25).rectangle((0.1, -0.3), (0.5, 0.3));
    let c = round(-0.35, 0.25);
    let w = move |q: f64| match q {
        q if q < 0.0 => c(q),
        q if q < 0.1 => 0.0,
        _ => 0.6,
    };
    all.push(make(d, &[-0.6, -0.1, 0.1, 0.5], Box::new(w)));
    all
}

/// The volume over a path, by Gauss's rule. The square root at the ends of a circle
/// goes away when the places run like the cosine.
fn swept(all: &[Track], closed: bool, s: &Section) -> f64 {
    let nodes = [(0.0, 128.0 / 225.0), (0.538_469_310_105_683, 0.478_628_670_499_366_5)];
    let last = (0.906_179_845_938_664, 0.236_926_885_056_189_1);
    let mut sum = 0.0;
    for b in s.breaks.windows(2) {
        let (mid, half) = (0.5 * (b[0] + b[1]), 0.5 * (b[1] - b[0]));
        let steps = 24;
        for i in 0..steps {
            let (lo, wide) = (PI * f64::from(i) / f64::from(steps), PI / f64::from(steps));
            for (x, weight) in
                [nodes[0], nodes[1], (-nodes[1].0, nodes[1].1), last, (-last.0, last.1)]
            {
                let (sin, cos) = sin_cos(lo + 0.5 * wide * (1.0 + x));
                let q = mid - half * cos;
                // Two walls may end at one place, and only one of them counts there.
                sum += 0.5 * wide * weight * half * sin * (s.w)(q) * way(all, closed, q);
            }
        }
    }
    sum
}

/// The path over a plan in the plane of a frame, and a frame at its start with `x` to
/// the right.
fn drawn(all: &[Track], f: &Frame) -> (Path, Frame) {
    let up = |p: Vec2| f.o + f.x * p.x + f.y * p.y;
    let mut path = Path::start(up(all[0].from));
    for t in all {
        match t.k == 0.0 {
            true => path.line_to(up(t.at(t.long))),
            false => path.arc_through(up(t.at(0.5 * t.long)), up(t.at(t.long))),
        };
    }
    let z = f.dir_to_world(vec3(all[0].d.x, all[0].d.y, 0.0));
    let x = f.dir_to_world(vec3(all[0].d.y, -all[0].d.x, 0.0));
    (path, Frame::from_zx(up(all[0].from), z, x))
}

/// Puts tracks one after the other. Each is given by the turn before it, its curvature
/// and its length.
fn plan(parts: &[(f64, f64, f64)]) -> Vec<Track> {
    let mut all: Vec<Track> = Vec::new();
    for &(turn, k, long) in parts {
        let (from, d) = all
            .last()
            .map_or((vec2(0.5, 0.2), vec2(0.6, 0.8)), |t: &Track| (t.at(t.long), t.dir(t.long)));
        all.push(Track { from, d: turned(d, turn), k, long });
    }
    all
}

#[track_caller]
fn judge(b: &Body, want: f64, what: &str) {
    if let Err(e) = check(b, 1e-9) {
        panic!("{what}: check: {e}");
    }
    if let Err(e) = audit_body(b) {
        panic!("{what}: audit: {e}");
    }
    let got = mass::mass(b).volume;
    assert!((got / want - 1.0).abs() < 1e-8, "{what}: volume {got}, want {want}");
}

#[test]
fn a_line_that_meets_an_arc() {
    let mut names = Vec::new();
    for (i, f) in [W, tilted(), tilted().at(vec3(4e3, -7e3, 1e3))].iter().enumerate() {
        for (j, parts) in [
            // The arc turns away from the line, or back to it.
            [(0.0, 0.0, 5.0), (1.2, 0.2, 6.0)],
            [(0.0, 0.0, 5.0), (1.2, -0.2, 6.0)],
            [(0.0, 0.25, 4.0), (-0.9, 0.0, 6.0)],
            [(0.0, 0.25, 4.0), (FRAC_PI_2, -0.4, 5.0)],
            [(0.0, -0.3, 5.0), (2.2, 0.1, 5.0)],
            [(0.0, 0.0, 5.0), (0.05, 0.2, 6.0)],
        ]
        .iter()
        .enumerate()
        {
            let all = plan(parts);
            let (path, at) = drawn(&all, f);
            for (k, s) in sections(at).iter().enumerate() {
                let what = format!("frame {i}, path {j}, section {k}");
                match pipe(&s.profile, &path) {
                    Ok(b) => judge(&b, swept(&all, false, s), &what),
                    Err(e) => names.push(format!("{what}: {e}")),
                }
            }
        }
    }
    assert!(names.is_empty(), "{names:#?}");
}

#[test]
fn the_faces_at_a_corner() {
    // Top and bottom are one face each. The arc has a flat face where its outer wall
    // goes on to the plane halfway.
    let all = plan(&[(0.0, 0.0, 5.0), (1.2, 0.2, 6.0)]);
    let (path, at) = drawn(&all, &tilted());
    let b = pipe(&sections(at)[0].profile, &path).unwrap();
    sound(&b, [9, 21, 14]);
}

#[test]
fn closed_paths_with_corners_at_arcs() {
    // A half circle over its diameter, a drop, and a lens of two arcs.
    let half = [(0.0, 0.0, 8.0), (FRAC_PI_2, 0.25, 4.0 * PI)];
    let a = 2.0 * crate::math::asin(0.8);
    let lens = [(0.0, 0.2, 5.0 * a), (PI - a, 0.2, 5.0 * a)];
    for (j, parts) in [&half[..], &lens[..]].into_iter().enumerate() {
        let all = plan(parts);
        assert!((all[1].at(all[1].long) - all[0].from).norm() < 1e-12);
        for f in [W, tilted()] {
            let (mut path, at) = drawn(&all, &f);
            path.close();
            for (k, s) in sections(at).iter().enumerate() {
                let b = pipe(&s.profile, &path)
                    .unwrap_or_else(|e| panic!("path {j}, section {k}: {e}"));
                judge(&b, swept(&all, true, s), &format!("path {j}, section {k}"));
            }
        }
    }
    // From the middle of the diameter.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(Vec3::X * 4.0).arc_through(Vec3::Y * 4.0, Vec3::X * -4.0).close();
    let s = &sections(Frame::from_zx(Vec3::ZERO, Vec3::X, -Vec3::Y))[0];
    let b = pipe(&s.profile, &path).unwrap();
    judge(&b, swept(&plan(&half), true, s), "from the middle");
    sound(&b, [8, 18, 12]);
}

#[test]
fn slight_corners_between_lines() {
    for turn in [1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 0.1] {
        let all = plan(&[(0.0, 0.0, 5.0), (turn, 0.0, 5.0), (1.0, 0.2, 6.0)]);
        let (path, at) = drawn(&all, &tilted());
        for (k, s) in sections(at).iter().enumerate() {
            let b = pipe(&s.profile, &path).unwrap_or_else(|e| panic!("{turn}, section {k}: {e}"));
            judge(&b, swept(&all, false, s), &format!("{turn}, section {k}"));
        }
    }
}

#[test]
fn random_paths_with_corners() {
    let mut rng = Rng::new(71);
    let (mut fine, mut refused) = (0, Vec::new());
    for i in 0..150 {
        let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
        let n = 2 + i % 3;
        let parts: Vec<(f64, f64, f64)> = (0..n)
            .map(|_| {
                let turn = match r(0.0, 1.0) < 0.2 {
                    true => 0.0,
                    false => r(0.2, 1.8) * r(-1.0, 1.0).signum(),
                };
                match r(0.0, 1.0) < 0.4 {
                    true => (turn, 0.0, r(4.0, 8.0)),
                    false => (turn, r(-1.0, 1.0).signum() / r(2.0, 8.0), r(4.0, 7.0)),
                }
            })
            .collect();
        let all = plan(&parts);
        let (path, at) = drawn(&all, &any_frame(&mut rng, 10.0));
        let s = &sections(at)[i % 7];
        match pipe(&s.profile, &path) {
            Ok(b) => {
                fine += 1;
                judge(&b, swept(&all, false, s), &format!("path {i}: {parts:?}"));
            }
            Err(e) => refused.push(format!("{i}: {e}")),
        }
    }
    assert!(fine > 110, "{fine} made, {refused:#?}");
}

#[test]
fn corners_that_cannot_be_made() {
    use PathError::*;
    let err = |path: &Path| {
        let p =
            Profile::on(path.start_frame()).rectangle((-1.0, -1.0), (1.0, 1.0)).build().unwrap();
        match pipe(&p, path) {
            Err(SweepError::Path(e)) => e,
            other => panic!("{:?}", other.map(|b| b.face_count())),
        }
    };
    // An arc that leaves the plane of the corner.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(Vec3::X * 9.0).arc_through(vec3(9.0, 6.0, 2.0), vec3(9.0, 8.0, 8.0));
    assert!(matches!(err(&path), Kink(1, _)), "{:?}", err(&path));
    // One that comes back to the line.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(Vec3::X * 12.0).arc_through(vec3(7.0, 5.0, 0.0), Vec3::X * 2.0);
    assert_eq!(err(&path), Contact(0, 1));
    // One that is too short for the cuts at both ends.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(Vec3::X * 12.0).arc_through(vec3(12.1, 0.5, 0.0), vec3(12.0, 1.0, 0.0));
    path.line_to(vec3(0.0, 1.5, 9.0));
    assert!(matches!(err(&path), TooShort(1) | Kink(..)), "{:?}", err(&path));
}

#[test]
fn a_corner_is_an_operand() {
    let all = plan(&[(0.0, 0.0, 5.0), (1.2, -0.2, 6.0), (-0.8, 0.0, 4.0)]);
    let (path, at) = drawn(&all, &W);
    let b = pipe(&sections(at)[2].profile, &path).unwrap();
    let p = all[1].from;
    let ball = sphere(&W.at(vec3(p.x, p.y, 0.2)), 0.9);
    for op in [Op::Union, Op::Subtract, Op::Intersect] {
        let c = boolean(&b, &ball, op).unwrap();
        check(&c, 1e-7).unwrap();
        audit_boolean(&b, &ball, &c, |a, b| op.keeps(a, b), 60, 7).unwrap();
    }
}
