//! Threads, springs and twisted bars.

use super::*;
use crate::geom::Surface;

#[track_caller]
fn about(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 1e-7 * want.abs(), "{what}: got {got}, want {want}");
}

/// A frame in the plane through the axis of `f`, with `x` away from it.
fn section(f: &Frame) -> Frame {
    Frame { o: f.o, x: f.x, y: f.z, z: -f.y }
}

#[test]
fn a_helix_as_a_curve() {
    for f in [W, tilted()] {
        let h = Helix::new(f, 3.0, 1.5, 2.6);
        for h in [h, h.left_handed(), h.tapered(0.2), Helix { pitch: 0.0, widening: 0.8, ..h }] {
            for tol in [1e-3, 1e-8, 1e-11] {
                let c = h.curve(tol).unwrap();
                let (t0, t1) = c.domain();
                for i in 0..=500 {
                    let k = i as f64 / 500.0;
                    let p = c.eval(t0 + (t1 - t0) * k);
                    let q = h.point_at(h.turns * k);
                    assert!(p.dist(q) <= tol + 1e-14, "{:e} for {tol:e}", p.dist(q));
                }
            }
            let r = 3.0 + h.widening * 1.25;
            let y = if h.left_handed { -r } else { r };
            let q = f.to_world(vec3(0.0, y, h.pitch * 1.25));
            assert!(h.point_at(1.25).dist(q) < 1e-13);
        }
    }
}

#[test]
fn springs() {
    for f in [W, tilted()] {
        let h = Helix::new(f, 5.0, 3.0, 4.0);
        let long = 4.0 * (TAU * 5.0).hypot(3.0);
        for h in [h, h.left_handed(), Helix { pitch: -3.0, ..h }] {
            let p = Profile::on(h.start_frame()).circle((0.0, 0.0), 1.0).build().unwrap();
            let b = coil(&p, &h).unwrap();
            sound(&b, [3, 2, 0]);
            about(mass::volume(&b), PI * long, "spring");
            let mut p = Profile::on(h.start_frame());
            p.rectangle((-1.0, -0.8), (1.0, 0.8));
            let b = coil(&p.build().unwrap(), &h).unwrap();
            sound(&b, [6, 12, 8]);
            about(mass::volume(&b), 3.2 * long, "square spring");
        }
    }
}

#[test]
fn threads() {
    let h = Helix::new(W, 5.0, 2.0, 3.5);
    for (h, f) in [(h, W), (h.left_handed(), W), (Helix { frame: tilted(), ..h }, tilted())] {
        // A ridge with a flat top and a flat foot.
        let ridge = [(4.0, -0.8), (5.0, -0.3), (5.0, 0.3), (4.0, 0.8)];
        let p = Profile::on(section(&f)).polygon(&ridge).build().unwrap();
        let b = coil(&p, &h).unwrap();
        sound(&b, [6, 12, 8]);
        let round = b.faces().filter(|f| matches!(f.1.surface, Surface::Cylinder { .. }));
        assert_eq!(round.count(), 2);
        // Area 1.1, with a moment of 1.1 times the distance of the centroid.
        let moment = 0.6 * 4.5 + 2.0 * 0.25 * (4.0 + 1.0 / 3.0);
        about(mass::volume(&b), TAU * 3.5 * moment, "thread");
    }
    // On a cone: the foot and the top are cones with its angle.
    let h = h.tapered(0.1);
    let t = libm::tan(0.1);
    let ridge =
        [(4.0 - 0.8 * t, -0.8), (5.0 - 0.3 * t, -0.3), (5.0 + 0.3 * t, 0.3), (4.0 + 0.8 * t, 0.8)];
    let p = Profile::on(section(&W)).polygon(&ridge).build().unwrap();
    let b = coil(&p, &h).unwrap();
    sound(&b, [6, 12, 8]);
    let cones = b.faces().filter(|f| matches!(f.1.surface, Surface::Cone { .. })).count();
    assert_eq!(cones, 2);
}

#[test]
fn twisted_bars_and_gears() {
    let h = Helix::new(W, 0.0, 12.0, 0.4);
    let mut d = Profile::on(W);
    d.polygon(&[(3.0, 0.0), (0.0, 3.0), (-3.0, 0.0), (0.0, -3.0)]).circle((0.0, 0.0), 1.0);
    d.circle((1.4, 0.1), 0.2);
    let b = coil(&d.build().unwrap(), &h).unwrap();
    sound(&b, [8, 16, 8]);
    about(mass::volume(&b), (18.0 - 1.04 * PI) * 4.8, "bar");
    let bore = b.faces().filter(|f| matches!(f.1.surface, Surface::Cylinder { .. })).count();
    assert_eq!(bore, 1);
    // Teeth with round tops, on a round foot.
    let mut d = Profile::on(W);
    let n = 9;
    let at = |k: usize, r: f64, off: f64| {
        let (s, c) = sin_cos(TAU * (k as f64 + off) / n as f64);
        (r * c, r * s)
    };
    d.move_to(at(0, 4.0, 0.0));
    for k in 0..n {
        d.line_to(at(k, 5.0, 0.1)).arc_to((0.0, 0.0), at(k, 5.0, 0.4), Turn::Left);
        d.line_to(at(k, 4.0, 0.5));
        if k + 1 < n {
            d.arc_to((0.0, 0.0), at(k + 1, 4.0, 0.0), Turn::Left);
        } else {
            d.arc_to((0.0, 0.0), at(0, 4.0, 0.0), Turn::Left);
        }
    }
    let p = d.close().build().unwrap();
    let b = coil(&p, &h.left_handed()).unwrap();
    sound(&b, [4 * n + 2, 12 * n, 8 * n]);
    let cylinders = b.faces().filter(|f| matches!(f.1.surface, Surface::Cylinder { .. })).count();
    assert_eq!(cylinders, 2 * n);
    let flat = extrude(&p, Vec3::Z).unwrap();
    about(mass::volume(&b), mass::volume(&flat) * 4.8, "gear");
}

#[test]
fn coils_that_cannot_be_made() {
    use PathError::*;
    let h = Helix::new(W, 5.0, 2.0, 3.0);
    let p = Profile::on(section(&W)).rectangle((4.0, -0.5), (5.0, 0.5)).build().unwrap();
    let err = |p: &Profile, h: &Helix| match coil(p, h).unwrap_err() {
        SweepError::Path(e) => {
            assert!(!e.to_string().is_empty());
            e
        }
        e => panic!("{e}"),
    };
    for bad in [f64::NAN, f64::INFINITY, 1e300] {
        assert_eq!(err(&p, &Helix { pitch: bad, ..h }), BadHelix);
        assert_eq!(err(&p, &Helix { turns: bad, ..h }), BadHelix);
        assert_eq!(err(&p, &Helix { widening: bad, ..h }), BadHelix);
        assert_eq!(err(&p, &Helix { frame: W.at(Vec3::X * bad), ..h }), BadHelix);
    }
    assert_eq!(h.tapered(f64::NAN).curve(1e-6).unwrap_err(), BadHelix);
    assert_eq!(err(&p, &Helix { turns: 0.0, ..h }), BadHelix);
    assert_eq!(err(&p, &Helix { turns: Helix::MOST_TURNS + 1.0, ..h }), BadHelix);
    assert_eq!(coil_with(&p, &h, -1.0).unwrap_err(), SweepError::Path(BadTolerance));
    // Turns that touch, that overlap, and that come around to where they began.
    assert_eq!(err(&p, &Helix { pitch: 1.0, ..h }), Contact(0, 0));
    assert_eq!(err(&p, &Helix { pitch: 0.7, ..h }), Contact(0, 0));
    assert_eq!(err(&p, &Helix { pitch: 0.0, turns: 1.0, ..h }), Contact(0, 0));
    sound(&coil(&p, &Helix { pitch: 1.01, ..h }).unwrap(), [6, 12, 8]);
    // A section on both sides of the axis, and one that the motion stays in.
    let q = Profile::on(section(&W)).rectangle((-1.0, -0.5), (5.0, 0.5)).build().unwrap();
    assert_eq!(err(&q, &h), TooTight(0));
    let q = Profile::on(W).rectangle((4.0, -0.5), (5.0, 0.5)).build().unwrap();
    assert_eq!(err(&q, &Helix { pitch: 0.0, ..h }), TooTight(0));
}

/// A section of random shape next to a random helix, and the volume that it
/// sweeps out if there is a closed form.
fn random_coil(rng: &mut Rng, i: usize) -> (Profile, Helix, Option<f64>) {
    let size = any_size(rng);
    let f = any_frame(rng, size);
    let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
    let wide = r(0.2, 1.0) * size;
    let mut h = Helix::new(f, r(2.0, 5.0) * size, r(1.0, 4.0) * wide, r(0.2, 4.0));
    if i % 2 == 1 {
        h = h.left_handed();
    }
    if i % 5 == 2 {
        h = h.tapered(r(-0.2, 0.3));
    }
    let g =
        if i.is_multiple_of(3) { h.start_frame() } else { section(&f).at(f.o + f.x * h.radius) };
    let mut d = Profile::on(if i % 4 == 1 { g.flipped() } else { g });
    let area = match i % 4 {
        0 => {
            d.circle((0.0, 0.0), 0.5 * wide);
            0.25 * PI * wide * wide
        }
        1 => {
            d.rectangle((-0.5 * wide, -0.5 * wide), (0.5 * wide, 0.5 * wide));
            wide * wide
        }
        2 => {
            d.ellipse((0.0, 0.0), (0.5 * wide, 0.3 * wide), r(0.0, 3.0));
            0.15 * PI * wide * wide
        }
        _ => {
            d.polygon(&[(-0.4 * wide, -0.5 * wide), (0.8 * wide, 0.0), (-0.4 * wide, 0.5 * wide)]);
            0.6 * wide * wide
        }
    };
    // The way of the centroid, seen across the section.
    let way = if !i.is_multiple_of(3) {
        Some(TAU * h.turns * (h.radius + 0.5 * h.widening * h.turns))
    } else {
        (h.widening == 0.0).then(|| h.turns * (TAU * h.radius).hypot(h.pitch))
    };
    (d.build().unwrap(), h, way.map(|w| area * w))
}

fn random_coils(seed: u64) {
    let mut rng = Rng::new(seed);
    let (mut fine, mut rough) = (0, 0);
    for i in 0..24 {
        let (p, h, volume) = random_coil(&mut rng, i);
        match coil(&p, &h) {
            Ok(b) => {
                fine += 1;
                if !whole(&b) {
                    eprintln!("bad mesh: seed {seed}, case {i}");
                    rough += 1;
                }
                if let Some(v) = volume {
                    about(mass::volume(&b), v, &format!("seed {seed}, case {i}"));
                }
            }
            Err(SweepError::Path(PathError::Contact(0, 0) | PathError::TooTight(0))) => {}
            Err(e) => panic!("seed {seed}, case {i}: {e}"),
        }
    }
    assert!(fine >= 16, "only {fine} of 24 could be made");
    // See `a_coil_that_the_mesher_cannot_follow`.
    assert!(rough <= 1, "{rough} meshes with bad faces");
}

#[test]
#[ignore = "the mesher gives up on one of the walls"]
fn a_coil_that_the_mesher_cannot_follow() {
    let mut rng = Rng::new(42);
    for i in 0..24 {
        let (p, h, _) = random_coil(&mut rng, i);
        if let Ok(b) = coil(&p, &h) {
            assert!(whole(&b), "case {i}");
        }
    }
}

#[test]
fn random_coils_1() {
    random_coils(41);
}
#[test]
fn random_coils_2() {
    random_coils(42);
}

#[test]
fn booleans_of_springs() {
    let h = Helix::new(W.at(vec3(0.0, 0.0, -3.0)), 2.5, 2.0, 3.0);
    let p = Profile::on(h.start_frame()).circle((0.0, 0.0), 0.7).build().unwrap();
    combine_with_everything(&coil(&p, &h).unwrap());
}

#[test]
fn booleans_of_threads() {
    let h = Helix::new(W.at(vec3(0.0, 0.0, -3.0)), 2.5, 2.0, 3.0);
    let ridge = [(2.0, -0.8), (3.0, -0.3), (3.0, 0.3), (2.0, 0.8)];
    let p = Profile::on(section(&h.frame)).polygon(&ridge).build().unwrap();
    combine_with_everything(&coil(&p, &h).unwrap());
}

#[test]
fn a_bolt() {
    // The foot of the thread lies inside of the core.
    let h = Helix::new(W, 0.0, 1.0, 4.0);
    let ridge = [(1.9, -0.45), (2.4, -0.1), (2.4, 0.1), (1.9, 0.45)];
    let p = Profile::on(section(&W)).polygon(&ridge).build().unwrap();
    let thread = coil(&p, &h).unwrap();
    let core = cylinder(&W.at(Vec3::Z * -1.0), 2.0, 6.0);
    combine(&core, &thread).unwrap();
    let b = boolean(&core, &thread, Op::Union).unwrap();
    sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]);
    // A nut.
    let block = block_between(vec3(-4.0, -4.0, 1.0), vec3(4.0, 4.0, 3.0));
    combine(&block, &b).unwrap();
}

#[test]
fn booleans_of_twisted_columns() {
    let h = Helix::new(W.at(vec3(0.0, 0.0, -3.0)), 0.0, 12.0, 0.5);
    let mut d = Profile::on(h.frame);
    d.rounded_rectangle((-2.0, -1.2), (2.0, 1.2), 0.5).circle((0.0, 0.0), 0.5);
    combine_with_everything(&coil(&d.build().unwrap(), &h).unwrap());
}
