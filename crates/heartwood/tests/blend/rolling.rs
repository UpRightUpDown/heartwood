use super::*;
use heartwood::blend::rolling::{Canal, Carrier, Leader, Rolling, Side, Station, Stop, Trace};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::geom::{Curve, Surface};
use heartwood::math::sin_cos;
use std::f64::consts::TAU;

fn on<'a>(s: &'a Surface, behind: bool) -> Side<'a> {
    Side { carrier: Carrier::Analytic(s), behind }
}

/// The surfaces beside an edge and the side of the ball. At a convex edge the
/// ball lies inside the body.
fn beside<'a>(b: &'a Body, e: EdgeId, convex: bool, r: f64) -> (Rolling<'a>, (f64, f64)) {
    let sides = edge_faces(b, e).unwrap().map(|f| {
        let face = b.face(f);
        on(&face.surface, face.sense == convex)
    });
    let g = &b.edge(e).geom;
    (Rolling { leader: Leader::Curve(&g.curve), sides, r }, (g.t0, g.t1))
}

/// Points spread over the surface.
fn grid(s: &NurbsSurface, (nu, nv): (usize, usize)) -> Vec<(f64, f64, Point)> {
    let ((u0, u1), (v0, v1)) = s.domain();
    let at = |k: usize, n: usize, a: f64, b: f64| a + (b - a) * k as f64 / n as f64;
    (0..=nu)
        .flat_map(|i| (0..=nv).map(move |j| (at(i, nu, u0, u1), at(j, nv, v0, v1))))
        .map(|(u, v)| (u, v, s.eval(u, v)))
        .collect()
}

/// Largest difference between the radius and the distance from the surface to
/// the path of the centre. The closest point of the path is found from the
/// positions alone, without the sections the surface was made from.
fn miss(ball: &Rolling, trace: &Trace, canal: &Canal) -> f64 {
    let all = &canal.stations;
    let (first, last) = (all[0].t, all[all.len() - 1].t);
    let mut worst = 0.0f64;
    for (_, v, p) in grid(&canal.surface, (6, 90)) {
        let k = canal.params.partition_point(|&x| x < v).clamp(1, all.len() - 1);
        let (v0, v1) = (canal.params[k - 1], canal.params[k]);
        let mut t = all[k - 1].t + (all[k].t - all[k - 1].t) * (v - v0) / (v1 - v0);
        let mut s = ball.station(trace, t).unwrap();
        for _ in 0..8 {
            t = (t + (p - s.centre).dot(s.d_centre) / s.d_centre.norm2()).clamp(first, last);
            s = ball.station(trace, t).unwrap();
        }
        worst = worst.max((p.dist(s.centre) - ball.r).abs());
    }
    worst
}

/// Everything that has to hold for a position whatever the surfaces are.
fn hold(ball: &Rolling, s: &Station) {
    let size = 1e-12 * (1.0 + ball.r + s.centre.abs().max_elem());
    for k in 0..2 {
        assert!((s.contacts[k] + s.normals[k] * ball.r).dist(s.centre) <= 1e3 * size);
        assert!((s.normals[k].norm() - 1.0).abs() < 1e-12);
        assert!(s.normals[k].dot(s.d_centre).abs() <= 1e-9 * s.d_centre.norm());
        match ball.sides[k].carrier {
            Carrier::Analytic(f) => assert!(f.dist(s.contacts[k]).abs() <= size),
            Carrier::Nurbs(f) => {
                assert!(f.eval(s.uv[k].x, s.uv[k].y).dist(s.contacts[k]) <= size)
            }
        }
    }
}

/// Traces and fits over the whole range and checks the result against the
/// definition of the blend.
#[track_caller]
fn rolled(ball: &Rolling, range: (f64, f64), tol: f64) -> (Trace, Canal) {
    let trace = ball.trace(range).unwrap();
    assert_eq!((trace.start, trace.end), (None, None));
    trace.stations.iter().for_each(|s| hold(ball, s));
    assert!(trace.stations.windows(2).all(|w| w[0].t < w[1].t));
    let canal = ball.fit(&trace, range, tol).unwrap();
    assert!(canal.error <= tol);
    let off = miss(ball, &trace, &canal);
    assert!(off <= canal.error + 1e-12, "{off:e} is more than {:e}", canal.error);
    let k = canal.stations.len() / 2;
    let (normal, s) = (canal.surface.normal(0.5, canal.params[k]), canal.stations[k]);
    let away = normal.dot(s.normals[0] + s.normals[1]) < 0.0;
    assert_eq!(away, s.is_outward());
    (trace, canal)
}

fn sheet(f: impl Fn(f64, f64) -> f64) -> NurbsSurface {
    let n = 9;
    let points = (0..n * n)
        .map(|k| {
            let (x, y) = ((k % n) as f64, (k / n) as f64);
            vec3(x, y, f(x, y))
        })
        .collect::<Vec<_>>();
    let mut knots = vec![0.0; 4];
    knots.extend((1..n - 3).map(|k| k as f64));
    knots.extend([(n - 3) as f64; 4]);
    NurbsSurface::new(3, 3, knots.clone(), knots, points, None).unwrap()
}

fn sheet_with_valley() -> NurbsSurface {
    sheet(|x, _| if x == 5.0 { -2.0 } else { 0.0 })
}

fn bumpy() -> NurbsSurface {
    sheet(|x, y| 0.35 * sin_cos(1.3 * x + 0.4 * y).0 + 0.25 * sin_cos(1.1 * y).1)
}

#[test]
fn a_boss_on_a_plate_gives_a_torus() {
    let (major, r) = (10.0, 2.0);
    let plate = Surface::Plane(Frame::WORLD);
    let boss = Surface::Cylinder { f: Frame::WORLD, r: major };
    let edge = Curve::circle(Frame::WORLD, major);
    let ball =
        Rolling { leader: Leader::Curve(&edge), sides: [on(&plate, false), on(&boss, false)], r };
    let f = Frame { o: vec3(0.0, 0.0, r), ..Frame::WORLD };
    let torus = Surface::Torus { f, major: major + r, minor: r };
    for tol in [1e-3, 1e-6, 1e-9] {
        let (trace, canal) = rolled(&ball, (0.0, TAU), tol);
        assert!(trace.closed && canal.surface.closed_v());
        for (_, v, p) in grid(&canal.surface, (8, 500)) {
            assert!(torus.dist(p).abs() <= canal.error);
            // `v` is the length of the way along the circle of the centres.
            let (s, c) = sin_cos(v / 12.0);
            assert!((p.y * c - p.x * s).abs() <= 1e-3f64.min(100.0 * canal.error));
        }
        for s in &canal.stations {
            let (s0, c0) = sin_cos(s.t);
            assert!(s.centre.dist(vec3(12.0 * c0, 12.0 * s0, r)) < 1e-12);
            assert!(s.d_centre.dist(vec3(-12.0 * s0, 12.0 * c0, 0.0)) < 1e-11);
        }
    }
}

#[test]
fn a_sharp_groove_takes_two_arcs() {
    // A plate and a flat cone 20 degrees above it: the ball turns by 160.
    let r = 0.7;
    let plate = Surface::Plane(Frame::WORLD);
    let cone = Surface::cone(Frame::WORLD, 5.0, 70f64.to_radians());
    let edge = Curve::circle(Frame::WORLD, 5.0);
    let ball =
        Rolling { leader: Leader::Curve(&edge), sides: [on(&plate, false), on(&cone, false)], r };
    let (_, canal) = rolled(&ball, (0.3, 4.0), 1e-7);
    assert_eq!(canal.surface.counts().0, 5);
    let far = 5.0 + r / 10f64.to_radians().tan();
    let f = Frame { o: vec3(0.0, 0.0, r), ..Frame::WORLD };
    let torus = Surface::Torus { f, major: far, minor: r };
    for (_, _, p) in grid(&canal.surface, (10, 200)) {
        assert!(torus.dist(p).abs() <= canal.error);
        // The arc faces the edge and not the open side.
        assert!(vec2(p.x, p.y).norm() < far + canal.error);
    }
}

#[test]
fn crossing_cylinders() {
    let tube = |x: Vec3, r: f64| cylinder(&Frame::from_z(x * -20.0, x), r, 40.0);
    let (a, b) = (tube(Vec3::Z, 10.0), tube(Vec3::X, 6.0));
    let axes = |p: Point| (vec2(p.x, p.y).norm(), vec2(p.y, p.z).norm());
    for (body, convex) in
        [(union(&a, &b).unwrap(), false), (heartwood::boolean::intersect(&a, &b).unwrap(), true)]
    {
        let curved = |e: EdgeId| matches!(body.edge(e).geom.curve, Curve::Section(_));
        let edges: Vec<_> = all_edges(&body).into_iter().filter(|&e| curved(e)).collect();
        assert_eq!(edges.len(), 2);
        for e in edges {
            let r = 1.5;
            let sign = if convex { -1.0 } else { 1.0 };
            let (ball, range) = beside(&body, e, convex, r);
            let (trace, canal) = rolled(&ball, range, 1e-6);
            assert!(trace.closed && canal.surface.closed_v());
            for s in &canal.stations {
                let (x, y) = axes(s.centre);
                assert!((x - 10.0 - sign * r).abs() < 1e-11 && (y - 6.0 - sign * r).abs() < 1e-11);
            }
            // The rims lie on the two cylinders.
            for (u, _, p) in grid(&canal.surface, (1, 300)) {
                let Carrier::Analytic(f) = ball.sides[u as usize].carrier else { unreachable!() };
                assert!(f.dist(p).abs() <= canal.error);
            }
        }
    }
}

#[test]
fn equal_cylinders_stop_where_their_edges_cross() {
    // Both edges are ellipses through two shared points, where the tangent
    // planes agree and no ball fits.
    let (f, g) = (Frame::WORLD, Frame::from_z(Point::ZERO, Vec3::X));
    let (a, b) = (Surface::Cylinder { f, r: 5.0 }, Surface::Cylinder { f: g, r: 5.0 });
    let half = 0.5f64.sqrt();
    let up = Frame::from_zx(Point::ZERO, vec3(-half, 0.0, half), vec3(half, 0.0, half));
    let edge = Curve::Ellipse { f: up, a: 5.0 / half, b: 5.0 };
    let ball =
        Rolling { leader: Leader::Curve(&edge), sides: [on(&a, false), on(&b, false)], r: 1.0 };
    let trace = ball.trace((-PI, PI)).unwrap();
    assert_eq!((trace.start, trace.end), (Some(Stop::Tangent), Some(Stop::Tangent)));
    let (first, last) = (trace.stations[0], trace.stations[trace.stations.len() - 1]);
    assert!((first.t + PI / 2.0).abs() < 1e-4 && (last.t - PI / 2.0).abs() < 1e-4);
    // Up to there the centre stays on the ellipse of the larger cylinders.
    for s in &trace.stations {
        assert!((s.centre.x - s.centre.z).abs() < 1e-11);
    }
    let canal = ball.fit(&trace, (-1.2, 1.2), 1e-6).unwrap();
    assert!(miss(&ball, &trace, &canal) <= canal.error + 1e-12);
}

#[test]
fn a_nurbs_copy_rolls_like_the_cylinder() {
    let (radius, r) = (4.0, 1.0);
    let exact = Surface::Cylinder { f: Frame::WORLD, r: radius };
    let copy =
        NurbsSurface::cylinder_patch(&Frame::WORLD, radius, (0.0, TAU), (-10.0, 10.0)).unwrap();
    // A plane at an angle, so that the path is an ellipse.
    let plane = Surface::plane(Point::ZERO, vec3(0.5, 0.0, 1.0).unit());
    let up = plane.frame().z;
    let long = Frame::from_zx(Point::ZERO, up, Vec3::X.reject(up).unit());
    let edge = Curve::Ellipse { f: long, a: radius / up.z, b: radius };
    let both = [on(&exact, false), Side { carrier: Carrier::Nurbs(&copy), behind: false }]
        .map(|side| Rolling { leader: Leader::Curve(&edge), sides: [on(&plane, false), side], r });
    let [_, (trace, canal)] = both.map(|ball| rolled(&ball, (0.2, 6.6), 1e-7));
    // The copy has more positions, where the contact comes to the next patch.
    for s in &canal.stations {
        let t = both[0].station(&trace, s.t).unwrap();
        assert!(s.centre.dist(t.centre) < 1e-11);
        for k in 0..2 {
            assert!(s.contacts[k].dist(t.contacts[k]) < 1e-11);
            assert!(s.d_contacts[k].dist(t.d_contacts[k]) < 1e-9);
            assert!(s.d_normals[k].dist(t.d_normals[k]) < 1e-9);
        }
    }
    // At a quarter, half and three quarters of the way around, and at the start.
    let on_line = |s: &&Station| {
        (s.uv[1].x / (PI / 2.0)).fract().min(1.0 - (s.uv[1].x / (PI / 2.0)).fract()) < 1e-8
    };
    assert_eq!(canal.stations.iter().filter(on_line).count(), 4);
}

#[test]
fn a_bumpy_sheet_with_a_wall_and_a_pipe() {
    let sheet = bumpy();
    let side = Side { carrier: Carrier::Nurbs(&sheet), behind: false };
    // The wall stands on a line of the net, which is a curve of the sheet.
    let edge = sheet.iso_v(3.0);
    let wall = Surface::plane(sheet.eval(0.0, 3.0), Vec3::Y);
    let ((u0, u1), _) = sheet.domain();
    for behind in [false, true] {
        let ball =
            Rolling { leader: Leader::Nurbs(&edge), sides: [side, on(&wall, behind)], r: 0.5 };
        let (_, canal) = rolled(&ball, (u0 + 0.8, u1 - 0.8), 1e-6);
        // The rim on the wall is flat, and the rim on the sheet lies on it.
        for (u, _, p) in grid(&canal.surface, (1, 100)) {
            let q = if u == 0.0 {
                let uv = sheet.project(p, None);
                sheet.eval(uv.x, uv.y)
            } else {
                wall.closest(p)
            };
            assert!(p.dist(q) <= canal.error);
        }
    }
    // A pipe has no simple curve in common with the sheet. A circle nearby is
    // enough, because the leader only has to hold the planes.
    let pipe = Surface::Cylinder { f: Frame::from_z(vec3(4.0, 4.0, 0.0), Vec3::Z), r: 2.0 };
    let edge = Curve::circle(*pipe.frame(), 2.0);
    let ball = Rolling { leader: Leader::Curve(&edge), sides: [side, on(&pipe, false)], r: 0.4 };
    let (trace, canal) = rolled(&ball, (0.0, TAU), 1e-6);
    assert!(trace.closed && canal.surface.closed_v());
}

#[test]
fn derivatives_agree_with_differences() {
    let sheet = bumpy();
    let pipe = Surface::Cylinder {
        f: Frame::from_z(vec3(4.0, 4.0, 0.0), vec3(0.1, 0.2, 1.0).unit()),
        r: 2.0,
    };
    let edge = Curve::circle(*pipe.frame(), 2.0);
    let side = Side { carrier: Carrier::Nurbs(&sheet), behind: false };
    let ball = Rolling { leader: Leader::Curve(&edge), sides: [side, on(&pipe, false)], r: 0.4 };
    let trace = ball.trace((0.0, TAU)).unwrap();
    let h = 1e-5;
    for k in 1..40 {
        let t = TAU * k as f64 / 40.0 + 0.01;
        let [a, s, b] = [t - h, t, t + h].map(|t| ball.station(&trace, t).unwrap());
        let near = |d: Vec3, a: Vec3, b: Vec3| {
            let e = ((b - a) / (2.0 * h)).dist(d);
            assert!(e < 1e-6 * (1.0 + d.norm()), "{e:e} at {t}");
        };
        near(s.d_centre, a.centre, b.centre);
        for k in 0..2 {
            near(s.d_contacts[k], a.contacts[k], b.contacts[k]);
            near(s.d_normals[k], a.normals[k], b.normals[k]);
        }
    }
}

#[test]
fn the_fit_is_of_fourth_order() {
    let sheet = bumpy();
    let edge = sheet.iso_v(3.0);
    let wall = Surface::plane(sheet.eval(0.0, 3.0), Vec3::Y);
    let side = Side { carrier: Carrier::Nurbs(&sheet), behind: false };
    let ball = Rolling { leader: Leader::Nurbs(&edge), sides: [side, on(&wall, false)], r: 0.5 };
    let trace = ball.trace((1.0, 5.0)).unwrap();
    let count = |tol: f64| ball.fit(&trace, (1.0, 5.0), tol).unwrap().stations.len() as f64;
    // A tolerance 10,000 times smaller needs pieces 10 times shorter.
    let growth = count(1e-9) / count(1e-5);
    assert!((6.0..14.0).contains(&growth), "{growth}");
}

#[test]
fn a_ball_that_stops() {
    let plate = Surface::Plane(Frame::WORLD);
    let circle = Curve::circle(Frame::WORLD, 2.0);
    let hole = Surface::Cylinder { f: Frame::WORLD, r: 2.0 };
    let with = |r: f64| Rolling {
        leader: Leader::Curve(&circle),
        sides: [on(&plate, false), on(&hole, true)],
        r,
    };
    // Larger than the hole.
    assert_eq!(with(2.5).trace((0.0, 1.0)).unwrap_err(), Stop::Fold(1));
    assert!(with(1.9).trace((0.0, 1.0)).is_ok());

    // A cone that gets narrower. The ball swings over to the other side before
    // it reaches the tip, and its path turns back.
    let wall = Surface::plane(Point::ZERO, Vec3::Y);
    let cone = Surface::cone(Frame::WORLD, 3.0, 0.3);
    let (s, c) = sin_cos(0.3);
    let line = Curve::Line { o: vec3(3.0, 0.0, 0.0), d: vec3(s, 0.0, c) };
    let ball = Rolling {
        leader: Leader::Curve(&line),
        sides: [on(&wall, false), on(&cone, true)],
        r: 0.5,
    };
    let trace = ball.trace((-12.0, 12.0)).unwrap();
    assert_eq!((trace.start, trace.end), (Some(Stop::Leader), None));

    // A sheet with a valley across the wall that is too tight for the ball.
    let sheet = sheet_with_valley();
    let edge = sheet.iso_v(3.0);
    let wall = Surface::plane(sheet.eval(0.0, 3.0), Vec3::Y);
    let side = Side { carrier: Carrier::Nurbs(&sheet), behind: false };
    let with =
        |r: f64| Rolling { leader: Leader::Nurbs(&edge), sides: [side, on(&wall, false)], r };
    assert_eq!(with(0.1).trace((0.8, 5.2)).unwrap().end, None);
    assert_eq!(with(0.8).trace((0.8, 5.2)).unwrap().end, Some(Stop::Fold(0)));

    // A sheet ends.
    let sheet = bumpy();
    let edge = sheet.iso_v(3.0);
    let wall = Surface::plane(sheet.eval(0.0, 3.0), Vec3::Y);
    let side = Side { carrier: Carrier::Nurbs(&sheet), behind: false };
    let ball = Rolling { leader: Leader::Nurbs(&edge), sides: [side, on(&wall, false)], r: 0.5 };
    let trace = ball.trace(sheet.domain().0).unwrap();
    for stop in [trace.start, trace.end] {
        assert!(matches!(stop, None | Some(Stop::Left(0))), "{stop:?}");
    }
    assert!(trace.start.is_some() || trace.end.is_some());

    // A straight leader for a round path.
    let boss = Surface::Cylinder { f: Frame::WORLD, r: 2.0 };
    let line = Curve::Line { o: vec3(0.0, -2.0, 0.0), d: Vec3::X };
    let ball = Rolling {
        leader: Leader::Curve(&line),
        sides: [on(&plate, false), on(&boss, false)],
        r: 0.5,
    };
    let trace = ball.trace((-4.0, 4.0)).unwrap();
    assert_eq!((trace.start, trace.end), (Some(Stop::Leader), Some(Stop::Leader)));
    assert!((trace.stations.last().unwrap().centre.x - 2.5).abs() < 1e-4);

    // Inside one pipe and outside another, a ball just fits through the gap of
    // width 1 between them. A little smaller, it turns so sharply behind the
    // gap that the blend would run into itself.
    let tilted = Frame::from_z(Point::ZERO, vec3(0.3, 0.1, 1.0).unit());
    let outer = Surface::Cylinder { f: tilted, r: 3.0 };
    let inner = Surface::Cylinder { f: Frame::from_z(Point::ZERO, Vec3::X), r: 2.0 };
    let round = Frame { o: vec3(3.0, 0.0, 0.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X };
    let circle = Curve::circle(round, 2.0);
    let stops = |r: f64| {
        let ball = Rolling {
            leader: Leader::Curve(&circle),
            sides: [on(&outer, true), on(&inner, false)],
            r,
        };
        let trace = ball.trace((0.0, TAU)).unwrap();
        (trace.start, trace.end)
    };
    assert_eq!(stops(0.45), (None, None));
    assert_eq!(stops(0.49), (Some(Stop::Overlap), Some(Stop::Overlap)));
    assert_eq!(stops(0.5), (Some(Stop::Tangent), Some(Stop::Tangent)));

    // Two sides of one plane.
    let line = Curve::Line { o: Point::ZERO, d: Vec3::X };
    let ball = Rolling {
        leader: Leader::Curve(&line),
        sides: [on(&plate, false), on(&plate, false)],
        r: 0.5,
    };
    assert_eq!(ball.trace((0.0, 1.0)).unwrap_err(), Stop::Tangent);
}

/// A floor and a wall that is flat except for one bump at 21.3. The wall has
/// lines between its patches around the bump and few elsewhere.
fn wall_with_a_bump(half: f64, height: f64) -> NurbsSurface {
    let mut knots = vec![0.0, 0.0, 0.0, 0.0, 5.0, 10.0, 15.0];
    knots.extend((-4..=4).map(|i| 21.3 + half * i as f64 / 4.0));
    knots.extend([27.0, 33.0, 40.0, 40.0, 40.0, 40.0]);
    let along: Vec<f64> = knots.windows(5).map(|k| (k[1] + k[2] + k[3]) / 3.0).collect();
    let row = |z: f64| {
        let out = |x: f64| if (x - 21.3).abs() < 1e-9 { height } else { 0.0 };
        along.iter().map(|&x| vec3(x, out(x), z)).collect::<Vec<_>>()
    };
    let points = [row(0.0), row(20.0)].concat();
    NurbsSurface::new(3, 1, knots, vec![0.0, 0.0, 20.0, 20.0], points, None).unwrap()
}

#[test]
fn a_bump_between_two_positions_is_seen() {
    let floor = Surface::Plane(Frame::WORLD);
    let mut seen = [0; 2];
    for half in [0.05, 0.1, 0.4, 1.0] {
        for height in [1e-6, 1e-5, 1e-4, 4e-4, 3e-3, 0.02, 0.2] {
            let wall = wall_with_a_bump(half, height);
            let edge = wall.iso_v(0.0);
            // The normal of the wall points away from the side with the bump.
            let side = Side { carrier: Carrier::Nurbs(&wall), behind: true };
            let sides = [on(&floor, false), side];
            let ball = Rolling { leader: Leader::Nurbs(&edge), sides, r: 5.0 };
            // The tightest hollow at the foot of the bump.
            let n = 4000;
            let y = |k: i32| wall.eval(21.3 + 1.1 * half * k as f64 / n as f64, 5.0).y;
            let step = 1.1 * half / n as f64;
            let bend = (-n..=n).map(|k| (y(k - 1) - 2.0 * y(k) + y(k + 1)) / (step * step));
            let fits = 5.0 * bend.fold(0.0, f64::max) < 1.0;
            let canal = ball.trace((0.0, 40.0)).and_then(|t| match t.start.or(t.end) {
                Some(stop) => Err(stop),
                None => ball.fit(&t, (0.0, 40.0), 1e-7),
            });
            seen[fits as usize] += 1;
            match canal {
                Ok(c) => {
                    assert!(fits, "bump of {height} over {half}");
                    for i in 0..=40_000 {
                        let (_, (v0, v1)) = c.surface.domain();
                        let p = c.surface.eval(1.0, v0 + (v1 - v0) * i as f64 / 40_000.0);
                        let q = wall.eval(p.x, p.z);
                        assert!((p.y - q.y).abs() <= c.error, "off by {:e}", p.y - q.y);
                    }
                }
                Err(stop) => {
                    assert!(!fits, "bump of {height} over {half}: {stop:?}");
                    assert!(matches!(stop, Stop::Fold(1) | Stop::Leader | Stop::Lost), "{stop:?}");
                }
            }
        }
    }
    assert!(seen[0] > 5 && seen[1] > 5, "{seen:?}");
}

#[test]
fn moved_and_scaled() {
    let sheet = bumpy();
    let wall = Surface::plane(sheet.eval(0.0, 3.0), Vec3::Y);
    let edge = sheet.iso_v(3.0);
    let mut before = None;
    for scale in [1.0, 1e-2, 1e3] {
        let spin = Transform::rotate(Point::ZERO, vec3(1.0, 2.0, 3.0).unit(), 0.7);
        let moved = Transform::translate(vec3(50.0, -20.0, 7.0)).after(&spin);
        let t = Transform::scale(Point::ZERO, scale).after(&moved);
        let (sheet, edge, wall) =
            (sheet.transformed(&t), edge.transformed(&t), wall.transformed(&t).0);
        let side = Side { carrier: Carrier::Nurbs(&sheet), behind: false };
        let ball = Rolling {
            leader: Leader::Nurbs(&edge),
            sides: [side, on(&wall, false)],
            r: 0.5 * scale,
        };
        let (_, canal) = rolled(&ball, (1.0, 5.0), 1e-6 * scale);
        let count = canal.stations.len();
        assert_eq!(*before.get_or_insert(count), count);
    }
}
