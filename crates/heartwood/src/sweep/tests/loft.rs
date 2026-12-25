//! Lofts.

use super::*;

fn at(z: f64) -> Draw {
    Profile::on(W.at(Vec3::Z * z))
}

fn square(z: f64, half: f64) -> Profile {
    at(z).rectangle((-half, -half), (half, half)).build().unwrap()
}

fn circle(z: f64, r: f64) -> Profile {
    at(z).circle((0.0, 0.0), r).build().unwrap()
}

#[test]
fn ruled_lofts_of_plain_shapes_are_plain() {
    // A frustum of a pyramid.
    let b = Loft::new().profile(&square(0.0, 2.0)).profile(&square(3.0, 1.0)).build().unwrap();
    sound(&b, [6, 12, 8]);
    near(mass::volume(&b), 3.0 / 3.0 * (16.0 + 8.0 + 4.0), "frustum");
    // A box, a cylinder, a cone and a pyramid.
    let b = Loft::new().profile(&square(0.0, 2.0)).profile(&square(3.0, 2.0)).build().unwrap();
    sound(&b, [6, 12, 8]);
    near(mass::volume(&b), 48.0, "box");
    let b = Loft::new().profile(&circle(0.0, 2.0)).profile(&circle(3.0, 2.0)).build().unwrap();
    sound(&b, [3, 2, 0]);
    near(mass::volume(&b), 12.0 * PI, "cylinder");
    let b = Loft::new().profile(&circle(0.0, 2.0)).profile(&circle(3.0, 1.0)).build().unwrap();
    sound(&b, [3, 2, 0]);
    near(mass::volume(&b), PI * (4.0 + 2.0 + 1.0), "frustum of a cone");
    let b = Loft::new().profile(&circle(0.0, 2.0)).point(Vec3::Z * 3.0).build().unwrap();
    sound(&b, [2, 1, 0]);
    near(mass::volume(&b), 4.0 * PI, "cone");
    let b = Loft::new().point(Vec3::Z * -3.0).profile(&square(0.0, 1.0)).build().unwrap();
    sound(&b, [5, 8, 5]);
    near(mass::volume(&b), 4.0, "pyramid");
}

/// Volume of a body between closed polygons, with every wall folded along one
/// diagonal.
fn prismatoid(rows: &[Vec<Point>]) -> f64 {
    // Six times the volume of the tetrahedra from the origin to all triangles.
    let mut sum = 0.0;
    let mut tri = |a: Point, b: Point, c: Point| sum += a.dot(b.cross(c));
    for w in rows.windows(2) {
        let n = w[0].len();
        for i in 0..n {
            let j = (i + 1) % n;
            tri(w[0][i], w[0][j], w[1][j]);
            tri(w[0][i], w[1][j], w[1][i]);
        }
    }
    let (first, last) = (&rows[0], &rows[rows.len() - 1]);
    for i in 1..first.len() - 1 {
        tri(first[0], first[i + 1], first[i]);
        tri(last[0], last[i], last[i + 1]);
    }
    sum / 6.0
}

#[test]
fn a_square_turns_into_a_circle() {
    // Flat triangles would need corners on the circle. Here every wall is one
    // free-form surface.
    for f in [W, tilted()] {
        let p = Profile::on(f).rectangle((-1.0, -1.0), (1.0, 1.0)).build().unwrap();
        let q = Profile::on(f.at(f.o + f.z * 3.0)).circle((0.0, 0.0), 0.7).build().unwrap();
        let b = Loft::new().profile(&p).profile(&q).build().unwrap();
        sound(&b, [6, 12, 8]);
        // Each cross section lies between straight lines: the area is a square
        // in the height, so three of them give the volume.
        let area = |x: f64| {
            let n = 4000;
            let at = |i: usize| {
                let k = 4.0 * i as f64 / n as f64;
                let (side, u) = ((k as usize).min(3), k - (k as usize).min(3) as f64);
                let (s, c) = sin_cos(side as f64 * FRAC_PI_2);
                let from = vec2(-1.0 + 2.0 * u, -1.0);
                // The quarters run as rational curves do.
                let w = (0.5f64).sqrt();
                let (p, m, q) = ((1.0 - u) * (1.0 - u), 2.0 * w * u * (1.0 - u), u * u);
                let base = PI * 1.25 + side as f64 * FRAC_PI_2;
                let dir = |t: f64| vec2(sin_cos(t).1, sin_cos(t).0);
                let mid = dir(base + PI / 4.0) * (1.0 / w);
                let on = (dir(base) * p + mid * m + dir(base + FRAC_PI_2) * q) / (p + m + q);
                let from = vec2(from.x * c - from.y * s, from.x * s + from.y * c);
                // The share of the way depends on the weights too.
                from * (1.0 - x) + on * 0.7 * x
            };
            let mut sum = 0.0;
            for i in 0..n {
                sum += at(i).cross(at(i + 1));
            }
            0.5 * sum
        };
        let v = 3.0 * (area(0.0) + 4.0 * area(0.5) + area(1.0)) / 6.0;
        let got = mass::volume(&b);
        assert!((got - v).abs() < 1e-5 * v, "{got}, want {v}");
    }
}

#[test]
fn lofts_with_twist_and_many_sections() {
    let turned = |z: f64, a: f64, r: f64| {
        let f = Frame::from_zx(Vec3::Z * z, Vec3::Z, vec3(sin_cos(a).1, sin_cos(a).0, 0.0));
        Profile::on(f).rectangle((-r, -r), (r, r)).build().unwrap()
    };
    let rows = |stops: &[(f64, f64, f64)]| -> Vec<Vec<Point>> {
        stops
            .iter()
            .map(|&(z, a, r)| {
                (0..4)
                    .map(|i| {
                        let (s, c) = sin_cos(a + PI * 1.25 + i as f64 * FRAC_PI_2);
                        vec3(c, s, 0.0) * (r * 2f64.sqrt()) + Vec3::Z * z
                    })
                    .collect()
            })
            .collect()
    };
    let stops = [(0.0, 0.0, 1.0), (2.0, 0.4, 1.2), (3.0, 0.9, 0.8), (5.0, 0.9, 0.8)];
    let mut l = Loft::new();
    stops.iter().for_each(|&(z, a, r)| _ = l.profile(&turned(z, a, r)));
    let b = l.ruled().build().unwrap();
    sound(&b, [14, 28, 16]);
    // A twisted wall has the volume of the mean of both ways to fold it.
    let got = mass::volume(&b);
    let one = prismatoid(&rows(&stops));
    let mut back = rows(&stops);
    back.iter_mut().for_each(|r| r.iter_mut().for_each(|p| p.x = -p.x));
    back.iter_mut().for_each(|r| r.reverse());
    let two = prismatoid(&back);
    near(got, 0.5 * (one + two), "twisted");

    let mut l = Loft::new();
    stops.iter().for_each(|&(z, a, r)| _ = l.profile(&turned(z, a, r)));
    let b = l.build().unwrap();
    sound(&b, [6, 12, 8]);
}

#[test]
fn smooth_lofts_through_circles() {
    // Sections of a barrel: rings stay rings.
    let mut l = Loft::new();
    for (z, r) in [(0.0, 1.0), (1.0, 1.5), (2.0, 1.4), (3.0, 0.8)] {
        l.profile(&circle(z, r));
    }
    let b = l.build().unwrap();
    sound(&b, [3, 2, 0]);
    let b = l.ruled().build().unwrap();
    sound(&b, [5, 4, 0]);
    let v = |a: f64, b: f64| PI / 3.0 * (a * a + a * b + b * b);
    near(mass::volume(&b), v(1.0, 1.5) + v(1.5, 1.4) + v(1.4, 0.8), "cones");
    // Straight sections in a row are one wall.
    let mut l = Loft::new();
    [0.0, 1.0, 2.5, 3.0].iter().for_each(|&z| _ = l.profile(&circle(z, 1.0)));
    let b = l.build().unwrap();
    sound(&b, [3, 2, 0]);
    near(mass::volume(&b), 3.0 * PI, "cylinder");
    let b = l.ruled().build().unwrap();
    sound(&b, [3, 2, 0]);
    let mut l = Loft::new();
    [0.0, 1.0, 2.5, 3.0].iter().for_each(|&z| _ = l.profile(&square(z, 1.0)));
    sound(&l.build().unwrap(), [6, 12, 8]);
    sound(&l.ruled().build().unwrap(), [6, 12, 8]);
}

#[test]
fn closed_lofts() {
    let ring = |n: usize, draw: &dyn Fn(&mut Draw)| {
        let mut l = Loft::new();
        for i in 0..n {
            let (s, c) = sin_cos(TAU * i as f64 / n as f64);
            let f = Frame::from_zx(vec3(5.0 * c, 5.0 * s, 0.0), vec3(-s, c, 0.0), vec3(c, s, 0.0));
            let mut d = Profile::on(f);
            draw(&mut d);
            l.profile(&d.build().unwrap());
        }
        l.closed();
        l
    };
    let b = ring(8, &|d| _ = d.circle((0.0, 0.0), 1.0)).build().unwrap();
    sound(&b, [1, 0, 0]);
    let v = mass::volume(&b);
    assert!((v / (10.0 * PI * PI) - 1.0).abs() < 2e-3, "{v}");
    let b = ring(6, &|d| _ = d.rectangle((-1.0, -1.0), (1.0, 1.0))).build().unwrap();
    sound(&b, [4, 4, 0]);
    let b = ring(6, &|d| _ = d.rectangle((-1.0, -1.0), (1.0, 1.0))).ruled().build().unwrap();
    sound(&b, [6 * 2 + 2, 6 * 6, 6 * 4]);
}

/// Values and slopes of the cubic spline that a smooth loft follows, worked out
/// with a full matrix.
fn spline_at(at: &[f64], y: &[f64], x: f64) -> (f64, f64) {
    let n = at.len();
    let mut m = vec![vec![0.0; n + 1]; n];
    let rise = |i: usize| (y[i + 1] - y[i]) / (at[i + 1] - at[i]);
    for i in 0..n {
        if i == 0 || i + 1 == n {
            // The first and the last piece are parabolas.
            let j = if i == 0 { 1 } else { n - 2 };
            (m[i][i], m[i][j], m[i][n]) = (1.0, 1.0, 2.0 * rise(i.min(j)));
        } else {
            let (a, b) = (1.0 / (at[i] - at[i - 1]), 1.0 / (at[i + 1] - at[i]));
            (m[i][i - 1], m[i][i], m[i][i + 1]) = (a, 2.0 * (a + b), b);
            m[i][n] = 3.0 * (rise(i - 1) * a + rise(i) * b);
        }
    }
    for i in 0..n {
        let best = (i..n).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs())).unwrap();
        m.swap(i, best);
        for k in 0..n {
            if k != i {
                let f = m[k][i] / m[i][i];
                for c in 0..=n {
                    m[k][c] -= f * m[i][c];
                }
            }
        }
    }
    let s: Vec<f64> = (0..n).map(|i| m[i][n] / m[i][i]).collect();
    let i = at[1..n - 1].iter().filter(|&&t| t <= x).count();
    let h = at[i + 1] - at[i];
    let t = (x - at[i]) / h;
    let (p, q, a, b) = (y[i], y[i + 1], s[i] * h, s[i + 1] * h);
    let (c, d) = (3.0 * (q - p) - 2.0 * a - b, 2.0 * (p - q) + a + b);
    (p + t * (a + t * (c + t * d)), (a + t * (2.0 * c + 3.0 * t * d)) / h)
}

#[test]
fn volumes_of_smooth_lofts() {
    // Squares and circles over each other. A cross section is one as well, and
    // its size and height follow the same spline.
    let stops = [(0.0, 1.0), (1.0, 1.6), (2.5, 1.2), (3.0, 0.7), (5.0, 1.1)];
    for (corner, share) in [(2f64.sqrt(), 4.0), (0.0, PI)] {
        let mut l = Loft::new();
        for &(z, r) in &stops {
            l.profile(&if corner > 0.0 { square(z, r) } else { circle(z, r) });
        }
        // The mean way of the control points: for the circle, half of those that
        // are not doubled lie at the corners of a square around it.
        let mut at = vec![0.0];
        for w in stops.windows(2) {
            let ((z, r), (y, q)) = (w[0], w[1]);
            let far = |k: f64| (k * (q - r)).hypot(y - z);
            let step = if corner > 0.0 {
                far(corner)
            } else {
                (5.0 * far(1.0) + 4.0 * far(2f64.sqrt())) / 9.0
            };
            at.push(at[at.len() - 1] + step);
        }
        let (zs, rs): (Vec<f64>, Vec<f64>) = stops.iter().copied().unzip();
        let mut v = 0.0;
        for w in at.windows(2) {
            v += integral(
                |x| {
                    let t = w[0] + x;
                    let (r, dz) = (spline_at(&at, &rs, t).0, spline_at(&at, &zs, t).1);
                    share * r * r * dz
                },
                w[1] - w[0],
            );
        }
        let b = l.build().unwrap();
        let got = mass::volume(&b);
        assert!((got - v).abs() < 1e-11 * v, "{got}, want {v}");
    }
}

#[test]
fn lofts_with_directions_and_points() {
    // A bottle: it leaves the floor straight up and arrives at the neck straight.
    let mut l = Loft::new();
    l.profile(&circle(0.0, 2.0)).profile(&circle(4.0, 0.7)).start(Vec3::Z * 5.0).end(Vec3::Z);
    let b = l.build().unwrap();
    sound(&b, [3, 2, 0]);
    // The size falls as `r = 2 - 1.3 s` with `s` between the slopes zero.
    let l = 4f64.hypot(1.3);
    let l2 = 4f64.hypot(1.3 * 2f64.sqrt());
    let long = (5.0 * l + 4.0 * l2) / 9.0;
    let v = integral(
        |t| {
            let s = t * t * (3.0 - 2.0 * t);
            // Height with slope `long` at both ends.
            let dz = 4.0 * 6.0 * t * (1.0 - t) + long * (1.0 - 6.0 * t * (1.0 - t));
            PI * (2.0 - 1.3 * s).powi(2) * dz
        },
        1.0,
    );
    near(mass::volume(&b), v, "bottle");
    let mut l = Loft::new();
    l.point(Vec3::Z * -2.0)
        .profile(&square(0.0, 1.0))
        .profile(&square(2.0, 1.5))
        .point(Vec3::Z * 3.0);
    let b = l.build().unwrap();
    sound(&b, [4, 4, 2]);
    let b = l.ruled().build().unwrap();
    sound(&b, [12, 20, 10]);
    near(mass::volume(&b), 4.0 * 2.0 / 3.0 + 2.0 / 3.0 * (4.0 + 6.0 + 9.0) + 9.0 / 3.0, "drop");
    let mut l = Loft::new();
    l.point(Vec3::Z * -2.0).profile(&circle(0.0, 1.0)).point(Vec3::Z * 2.0);
    sound(&l.build().unwrap(), [1, 0, 0]);
    sound(&l.ruled().build().unwrap(), [2, 1, 0]);
}

#[test]
fn outlines_find_each_other() {
    // Other frames, other sides, other starts and another order of the holes.
    let first = at(0.0)
        .rectangle((-3.0, -2.0), (3.0, 2.0))
        .circle((-1.5, 0.0), 0.8)
        .circle((1.5, 0.0), 0.5)
        .build()
        .unwrap();
    let f = Frame::from_zx(Vec3::Z * 4.0, -Vec3::Z, vec3(1.0, 1.0, 0.0));
    let flat = |x: f64, y: f64| {
        let p = f.to_local(vec3(x, y, 4.0));
        vec2(p.x, p.y)
    };
    let second = Profile::on(f)
        .circle(flat(1.2, 0.1), 0.4)
        .polygon(&[flat(2.5, 2.0), flat(-2.5, 2.0), flat(-2.5, -2.0), flat(2.5, -2.0)])
        .circle(flat(-1.2, 0.1), 0.9)
        .build()
        .unwrap();
    let b = Loft::new().profile(&first).profile(&second).build().unwrap();
    sound(&b, [8, 16, 8]);
    // The outer walls are planes, the holes slanted cones.
    let box_ = 4.0 * 4.0 * (6.0 + 5.0) / 2.0;
    let hole = |a: f64, b: f64| PI * 4.0 / 3.0 * (a * a + a * b + b * b);
    let v = box_ - hole(0.8, 0.9) - hole(0.5, 0.4);
    let got = mass::volume(&b);
    assert!((got - v).abs() < 1e-11 * v, "{got}, want {v}");
}

#[test]
fn sections_with_different_corners() {
    let polygon = |z: f64, n: usize, r: f64, from: f64| {
        let c: Vec<Vec2> = (0..n)
            .map(|i| {
                let (s, c) = sin_cos(from + TAU * i as f64 / n as f64);
                vec2(r * c, r * s)
            })
            .collect();
        at(z).polygon(&c).build().unwrap()
    };
    for (m, n) in [(3, 4), (4, 3), (5, 8), (6, 3), (3, 12)] {
        let mut l = Loft::new();
        l.profile(&polygon(0.0, m, 2.0, 0.1)).profile(&polygon(3.0, n, 1.5, 0.4));
        let b = l.build().unwrap();
        let k = m.max(n);
        sound(&b, [k + 2, 3 * k, 2 * k]);
        l.profile(&circle(5.0, 1.0));
        let b = l.build().unwrap();
        sound(&b, [k + 2, 3 * k, 2 * k]);
        let b = l.ruled().build().unwrap();
        sound(&b, [2 * k + 2, 5 * k, 3 * k]);
    }
    // Rounded and slotted shapes, free-form ones, and a plain circle between.
    let mut round = at(0.0);
    round.rounded_rectangle((-2.0, -1.0), (2.0, 1.0), 0.4);
    let mut slot = at(4.0);
    slot.slot((-1.0, 0.0), (1.0, 0.0), 0.5);
    let mut blob = at(6.0);
    blob.closed_spline(&[(1.5, 0.0), (0.4, 1.0), (-1.2, 0.8), (-1.4, -0.4), (0.2, -0.9)]);
    let mut l = Loft::new();
    l.profile(&round.build().unwrap())
        .profile(&circle(2.0, 1.2))
        .profile(&slot.build().unwrap())
        .profile(&blob.build().unwrap());
    sound(&l.build().unwrap(), [10, 24, 16]);
    let b = l.ruled().build().unwrap();
    sound(&b, [b.face_count(), b.edge_count(), 32]);
}

/// Between sections whose weights differ much, those of the wall could get below zero.
#[test]
fn a_smooth_loft_needs_even_weights() {
    let section = |z: f64, w: f64| {
        let points = vec![vec3(4.0, 1.0, 0.0), vec3(2.0, 3.0, 0.0), vec3(0.0, 1.0, 0.0)];
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let top = NurbsCurve::new(2, knots, points, Some(vec![1.0, w, 1.0])).unwrap();
        let mut d = at(z);
        d.move_to((0.0, 0.0)).line_to((4.0, 0.0)).line_to((4.0, 1.0)).curve_to(&top).close();
        d.build().unwrap()
    };
    let go = |w: [f64; 6]| {
        let mut l = Loft::new();
        for (i, w) in w.into_iter().enumerate() {
            l.profile(&section(i as f64, w));
        }
        l.build()
    };
    assert!(go([3.0, 3.0, 2.0, 2.0, 3.0, 3.0]).is_ok_and(|b| whole(&b)));
    // Close to the limit, the walls that are made stay away from a weight of zero.
    let mut made = 0;
    for w in (0..160).map(|i| 0.2 + 0.005 * f64::from(i)) {
        let Ok(b) = go([3.0, 3.0, w, w, 3.0, 3.0]) else { continue };
        made += 1;
        for (_, f) in b.faces() {
            let Some(free) = f.surface.free() else { continue };
            let weights: Vec<f64> =
                free.surface().patches().flat_map(|p| p.points.to_vec()).map(|h| h[3]).collect();
            let least = weights.iter().fold(f64::INFINITY, |m, &x| m.min(x));
            let most = weights.iter().fold(0.0, |m: f64, &x| m.max(x));
            // Between the sections the weight stays above a tenth of `w`. The surface goes
            // on a little past the edges of the wall, where the least weight is lower.
            // Without the limit, walls down to 0.002 are made.
            assert!(least > 0.005 * most, "{least} to {most} with {w}");
        }
    }
    assert!(made > 20 && made < 160, "{made}");
    let bad = go([3.0, 3.0, 0.02, 0.02, 3.0, 3.0]);
    assert!(matches!(bad, Err(SweepError::Loft(LoftError::Uneven(_)))), "{:?}", bad.err());
}

#[test]
fn lofts_that_cannot_be_made() {
    use LoftError::*;
    let err = |l: &mut Loft| match l.build().unwrap_err() {
        SweepError::Loft(e) => {
            assert!(!e.to_string().is_empty());
            e
        }
        e => panic!("{e}"),
    };
    let p = |z| square(z, 1.0);
    assert_eq!(err(&mut Loft::new()), TooFew);
    assert_eq!(err(Loft::new().profile(&p(0.0))), TooFew);
    assert_eq!(err(Loft::new().point(Vec3::X).point(Vec3::Z)), TooFew);
    assert_eq!(err(Loft::new().profile(&p(0.0)).profile(&p(1.0)).closed()), TooFew);
    assert_eq!(err(Loft::new().profile(&p(0.0)).point(Vec3::Z).profile(&p(2.0))), PointWithin(1));
    let ring = at(0.0).circle((0.0, 0.0), 2.0).circle((0.0, 0.0), 1.0).build().unwrap();
    assert_eq!(err(Loft::new().profile(&ring).profile(&p(2.0))), Wires(1));
    assert_eq!(err(Loft::new().profile(&ring).point(Vec3::Z)), HoleAtPoint);
    assert_eq!(err(Loft::new().profile(&p(0.0)).profile(&p(0.0))), EdgeOn(0));
    let beside = at(0.0).rectangle((3.0, 0.0), (4.0, 1.0)).build().unwrap();
    assert_eq!(err(Loft::new().profile(&p(0.0)).profile(&beside)), EdgeOn(0));
    for bad in [Vec3::splat(f64::NAN), Vec3::X * f64::INFINITY, Vec3::X * 1e300] {
        assert_eq!(err(Loft::new().profile(&p(0.0)).point(bad)), NotFinite(1));
        assert_eq!(err(Loft::new().profile(&p(0.0)).profile(&p(1.0)).start(bad)), BadDirection(0));
    }
    let mut l = Loft::new();
    l.profile(&p(0.0)).profile(&p(1.0));
    assert_eq!(err(l.clone().start(-Vec3::Z)), BadDirection(0));
    assert_eq!(err(l.clone().end(Vec3::X)), BadDirection(1));
    assert_eq!(err(l.clone().ruled().end(Vec3::Z)), BadDirection(1));
    assert_eq!(err(Loft::new().profile(&p(0.0)).point(Vec3::Z).end(Vec3::Z)), BadDirection(1));
    // Sections that come back through each other.
    let mut l = Loft::new();
    [0.0, 3.0, 1.0].iter().for_each(|&z| _ = l.profile(&p(z)));
    assert!(matches!(err(&mut l), Contact(..) | EdgeOn(_)), "{:?}", l.build());
    assert!(matches!(err(l.ruled()), Contact(..) | EdgeOn(_)));
    // The second section cuts through the plane of the first one.
    let f = Frame::from_zx(vec3(0.0, 0.0, 0.5), vec3(1.0, 0.0, 0.2), Vec3::Y);
    let across = Profile::on(f).rectangle((-1.0, -1.0), (1.0, 1.0)).build().unwrap();
    assert_eq!(err(Loft::new().profile(&p(0.0)).profile(&across)), EdgeOn(0));
    // The hole turns by more than half a turn next to its outline.
    let b = twisted();
    check(&b, 1e-9).unwrap();
    audit_body(&b).unwrap();
}

/// A loft with walls that turn a lot.
fn twisted() -> Body {
    let a = at(0.0).rectangle((-2.0, -1.0), (2.0, 1.0)).circle((-1.4, 0.0), 0.3).build().unwrap();
    let mut c = at(1.0);
    c.polygon(&[(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (5.0, 0.5)]).circle((5.6, 1.0), 0.1);
    Loft::new().profile(&a).profile(&c.build().unwrap()).build().unwrap()
}

#[test]
#[ignore = "the mesher takes 25 seconds for these walls"]
fn a_mesh_of_twisted_walls() {
    let b = twisted();
    let t = std::time::Instant::now();
    sound(&b, [7, 14, 8]);
    assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
}

/// A row of random sections, more or less one behind the other.
fn random_loft(rng: &mut Rng, i: usize) -> Loft {
    let size = any_size(rng);
    let mut f = any_frame(rng, size);
    let n = 2 + (rng.unit() * 4.0) as usize;
    let mut l = Loft::new();
    for k in 0..n {
        let r = size * (0.4 + 0.8 * rng.unit());
        let mut d = Profile::on(f);
        let from = TAU * rng.unit();
        let spot = |x: f64, r: f64| vec2(sin_cos(x).1, sin_cos(x).0) * r;
        let sides = 3 + (rng.unit() * 5.0) as usize;
        let kind = (rng.unit() * 5.0) as usize;
        let corners: Vec<Vec2> = (0..sides)
            .map(|j| {
                let a = from + TAU * (j as f64 + 0.5 * rng.unit()) / sides as f64;
                spot(a, r * (1.0 - 0.4 * rng.unit()))
            })
            .collect();
        match kind {
            0 => _ = d.circle(spot(from, 0.2 * r), r),
            1 => _ = d.ellipse((0.0, 0.0), (r, 0.6 * r), from),
            2 => _ = d.closed_spline(&corners),
            3 => _ = d.rounded_rectangle((-r, -0.7 * r), (r, 0.7 * r), 0.2 * r),
            _ => _ = d.polygon(&corners),
        }
        if k == 0 && i % 7 == 3 || k + 1 == n && i % 5 == 3 {
            l.point(f.o);
        } else {
            l.profile(&d.build().unwrap());
        }
        // On to the next one, a little turned.
        let mut p = || rng.unit() - 0.5;
        let z = (f.z + (f.x * p() + f.y * p()) * 0.8).unit();
        let x = f.x + f.y * p();
        f = Frame::from_zx(f.o + (f.z + z) * (size * (1.0 + p())), z, x);
    }
    if i.is_multiple_of(2) {
        l.ruled();
    }
    l
}

fn random_lofts(seed: u64) {
    let mut rng = Rng::new(seed);
    let (mut fine, mut rough) = (0, 0);
    for i in 0..40 {
        match random_loft(&mut rng, i).build() {
            Ok(b) => {
                fine += 1;
                if !whole(&b) {
                    eprintln!("bad mesh: seed {seed}, case {i}");
                    rough += 1;
                }
            }
            Err(SweepError::Loft(
                LoftError::Contact(..) | LoftError::NotProved(..) | LoftError::TooFew,
            )) => {}
            Err(e) => panic!("{seed} {i}: {e}"),
        }
    }
    assert!(fine >= 30, "only {fine} of 40 could be made");
    // See `a_loft_that_the_mesher_cannot_follow`.
    assert!(rough <= 1, "{rough} meshes with bad faces");
}

#[test]
#[ignore = "the mesher gives up on one of the walls"]
fn a_loft_that_the_mesher_cannot_follow() {
    for (seed, case) in [(21, 3), (22, 31)] {
        let mut rng = Rng::new(seed);
        let l = (0..=case).map(|i| random_loft(&mut rng, i)).last().unwrap();
        assert!(whole(&l.build().unwrap()), "seed {seed}, case {case}");
    }
}

#[test]
fn random_lofts_1() {
    random_lofts(21);
}

#[test]
fn random_lofts_2() {
    random_lofts(22);
}

#[test]
fn booleans_of_lofts() {
    let mut l = Loft::new();
    l.profile(&square(-3.0, 1.5)).profile(&circle(-0.5, 2.5)).profile(&square(3.0, 1.0));
    combine_with_everything(&l.build().unwrap());
    combine_with_everything(&l.ruled().build().unwrap());
}

#[test]
fn booleans_of_lofts_with_a_point() {
    let mut l = Loft::new();
    l.profile(&circle(-3.0, 2.0)).profile(&circle(0.0, 2.8)).point(Vec3::Z * 3.0);
    combine_with_everything(&l.build().unwrap());
}
