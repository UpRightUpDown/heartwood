//! Fillets and chamfers, with volumes known from formulas.

use heartwood::audit::audit_body;
use heartwood::blend::{BlendError, Chamfer, chamfer, edge_faces, fillet, smooth_chain};
use heartwood::boolean::{subtract, union};
use heartwood::mass::mass;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, EdgeId, check};
use std::f64::consts::PI;

/// Checks a result in every way there is, and its volume and counts.
#[track_caller]
fn expect(b: &Body, volume: f64, counts: (usize, usize, usize)) {
    sound(b);
    let m = mass(b);
    assert!(
        (m.volume - volume).abs() <= 1e-12 * volume.abs() + 4.0 * m.error,
        "volume {} expected {volume}, off by {:e}",
        m.volume,
        m.volume - volume
    );
    assert_eq!(
        (b.face_count(), b.edge_count(), b.vertex_count()),
        counts,
        "faces, edges, vertices"
    );
}

#[track_caller]
fn sound(b: &Body) {
    if let Err(e) = check(b, 1e-9) {
        panic!("invalid result: {e}");
    }
    if let Err(e) = audit_body(b) {
        panic!("audit: {e}");
    }
}

fn all_edges(b: &Body) -> Vec<EdgeId> {
    b.edges().map(|e| e.0).collect()
}

/// Edges with their middle at a place where `f` holds.
fn edges_where(b: &Body, f: impl Fn(Point) -> bool) -> Vec<EdgeId> {
    b.edges().filter(|(_, e)| f(e.geom.mid())).map(|e| e.0).collect()
}

fn round(b: &Body, edges: &[EdgeId], r: f64) -> Result<Body, BlendError> {
    fillet(b, &edges.iter().map(|&e| (e, r)).collect::<Vec<_>>())
}

fn cut(b: &Body, edges: &[EdgeId], c: Chamfer) -> Result<Body, BlendError> {
    chamfer(b, &edges.iter().map(|&e| (e, c)).collect::<Vec<_>>())
}

fn test_block() -> Body {
    block(&Frame::WORLD, vec3(40.0, 30.0, 20.0))
}

fn bracket() -> Body {
    // An L profile in x and z, extruded along y.
    let f = Frame { o: vec3(0.0, 30.0, 0.0), x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
    let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 8.0), (8.0, 8.0), (8.0, 40.0), (0.0, 40.0)];
    prism(&f, &p.map(|(x, y)| vec2(x, y)), 30.0)
}

fn bracket_fillet1() -> Body {
    let b = bracket();
    let at =
        |x: f64, z: f64| edges_where(&b, |p| (p.x - x).abs() < 1e-9 && (p.z - z).abs() < 1e-9)[0];
    fillet(&b, &[(at(8.0, 8.0), 6.0), (at(0.0, 0.0), 14.0)]).unwrap()
}

#[test]
fn one_edge_of_a_block() {
    let b = test_block();
    let e = edges_where(&b, |p| p.y == 0.0 && p.z == 0.0)[0];
    let r = 3.0;
    expect(&round(&b, &[e], r).unwrap(), 24000.0 - 40.0 * r * r * (1.0 - PI / 4.0), (7, 15, 10));
    expect(&cut(&b, &[e], Chamfer::Equal(r)).unwrap(), 24000.0 - 40.0 * 4.5, (7, 15, 10));
}

#[test]
fn all_edges_of_a_block() {
    let b = test_block();
    let (x, y, z) = (34.0, 24.0, 14.0);
    let sum: f64 = x + y + z;
    let round_block = x * y * z + 6.0 * (x * y + y * z + z * x) + 9.0 * PI * sum + 36.0 * PI;
    expect(&round(&b, &all_edges(&b), 3.0).unwrap(), round_block, (26, 48, 24));
    expect(&cut(&b, &all_edges(&b), Chamfer::Equal(3.0)).unwrap(), 22542.0, (18, 48, 32));
}

#[test]
fn the_bracket() {
    let one = bracket_fillet1();
    let k = 1.0 - PI / 4.0;
    expect(&one, 30.0 * (576.0 + 36.0 * k - 196.0 * k), (10, 24, 16));
    let rim = edges_where(&one, |p| p.y.abs() < 1e-9);
    assert_eq!(rim.len(), 8);
    let two = round(&one, &rim, 2.0).unwrap();
    sound(&two);
    assert_eq!((two.face_count(), two.edge_count(), two.vertex_count()), (18, 40, 24));
    // The same edges come from one of them by following the outline.
    let mut chain = smooth_chain(&one, &rim[..1]);
    chain.sort();
    assert!(chain.len() < rim.len() && chain.iter().all(|e| rim.contains(e)));
}

#[test]
fn faces_of_an_edge() {
    let b = test_block();
    let e = all_edges(&b)[0];
    let [f, g] = edge_faces(&b, e).unwrap();
    assert!(b.face(f).fins().any(|x| x.edge == e && x.fwd));
    assert!(b.face(g).fins().any(|x| x.edge == e && !x.fwd));
}

// ---------------------------------------------------------------------------
// Every pair of faces with an analytic blend, in all cases of the signs.

mod table {
    use super::*;
    use heartwood::geom::{Curve, Surface};
    use heartwood::math::{Vec2, atan2, sin_cos};
    use heartwood::topo::Face;

    fn drill(o: Point, z: Vec3, r: f64, h: f64) -> Body {
        cylinder(&Frame::from_z(o, z), r, h)
    }
    fn ball(o: Point, r: f64) -> Body {
        sphere(&Frame::WORLD.at(o), r)
    }
    /// A square plate whose top is at height zero.
    fn plate(half: f64, down: f64) -> Body {
        block_between(vec3(-half, -half, -down), vec3(half, half, 0.0))
    }
    fn add(a: &Body, b: &Body) -> Body {
        union(a, b).unwrap()
    }
    fn sub(a: &Body, b: &Body) -> Body {
        subtract(a, b).unwrap()
    }
    fn both(a: &Body, b: &Body) -> Body {
        heartwood::boolean::intersect(a, b).unwrap()
    }

    /// The plane square to an edge, in coordinates found without the kernel's
    /// own solver: distance from the axis and height for a round edge.
    struct Cut {
        o: Point,
        x: Vec3,
        y: Vec3,
        round: bool,
        p: Vec2,
    }

    impl Cut {
        fn new(c: &Curve, t: f64) -> Cut {
            match c {
                Curve::Circle { f, r } => {
                    let (s, k) = sin_cos(t);
                    Cut { o: f.o, x: f.x * k + f.y * s, y: f.z, round: true, p: vec2(*r, 0.0) }
                }
                Curve::Line { o, d } => {
                    let x = d.any_perp();
                    Cut { o: *o + *d * t, x, y: d.cross(x), round: false, p: vec2(0.0, 0.0) }
                }
                _ => panic!("edge is not a line or circle"),
            }
        }
        fn at(&self, v: Vec2) -> Point {
            self.o + self.x * v.x + self.y * v.y
        }
        fn flat(&self, q: Point) -> Vec2 {
            vec2((q - self.o).dot(self.x), (q - self.o).dot(self.y))
        }
        /// Centre of the circle in which a face is cut, or none for a line.
        fn centre(&self, s: &Surface) -> Option<Vec2> {
            match s {
                Surface::Sphere { f, .. } => Some(self.flat(f.o)),
                Surface::Cylinder { f, .. } if !self.round => Some(self.flat(f.o)),
                Surface::Torus { f, major, .. } => {
                    Some(self.flat(f.o + (self.x).reject(f.z).unit() * *major))
                }
                _ => None,
            }
        }
        /// Integral of the area swept by a way through the section: of `x dy`,
        /// or of `2 pi x^2 / 2 dy` around the axis.
        fn sweep(&self, a: Vec2, b: Vec2, centre: Option<Vec2>) -> f64 {
            let (nodes, weights) = gauss();
            let f = |x: f64| if self.round { PI * x * x } else { x };
            let mut sum = 0.0;
            for (&n, &w) in nodes.iter().zip(&weights) {
                match centre {
                    None => sum += w * f(a.x + (b.x - a.x) * n) * (b.y - a.y),
                    Some(c) => {
                        let (u, v) = (a - c, b - c);
                        let r = u.norm();
                        let turn = atan2(u.cross(v), u.dot(v));
                        let (_, k) = sin_cos(atan2(u.y, u.x) + turn * n);
                        sum += w * f(c.x + r * k) * (r * k * turn);
                    }
                }
            }
            sum
        }
    }

    /// Sixteen point Gauss-Legendre rule on `[0, 1]`.
    fn gauss() -> (Vec<f64>, Vec<f64>) {
        let n = 16;
        let legendre = |x: f64| {
            let (mut p, mut q) = (1.0, x);
            for k in 2..=n {
                let k = k as f64;
                (p, q) = (q, ((2.0 * k - 1.0) * x * q - (k - 1.0) * p) / k);
            }
            (q, n as f64 * (x * q - p) / (x * x - 1.0))
        };
        (0..n)
            .map(|i| {
                let mut x = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
                for _ in 0..50 {
                    let (p, d) = legendre(x);
                    x -= p / d;
                }
                let d = legendre(x).1;
                (0.5 + 0.5 * x, 1.0 / ((1.0 - x * x) * d * d))
            })
            .unzip()
    }

    fn out(f: &Face, q: Point) -> f64 {
        if f.sense { f.surface.dist(q) } else { -f.surface.dist(q) }
    }

    /// The ball that touches both faces: found by Newton steps from the edge,
    /// growing the radius slowly so that it stays on the right branch.
    fn roll(cut: &Cut, a: &Face, b: &Face, convex: bool, r: f64) -> Vec2 {
        let s = if convex { -1.0 } else { 1.0 };
        let mut m = cut.p;
        for i in 1..=2000 {
            let want = s * r * i as f64 / 2000.0;
            for _ in 0..if i == 2000 { 20 } else { 3 } {
                let q = cut.at(m);
                let (na, nb) = (a.normal(q), b.normal(q));
                let (na, nb) =
                    (vec2(na.dot(cut.x), na.dot(cut.y)), vec2(nb.dot(cut.x), nb.dot(cut.y)));
                let (ea, eb) = (out(a, q) - want, out(b, q) - want);
                let det = na.cross(nb);
                m = m - vec2(ea * nb.y - eb * na.y, eb * na.x - ea * nb.x) * (1.0 / det);
            }
        }
        m
    }

    /// Volume between an edge and its blend, for a strip that ends square to
    /// the edge or closes on itself.
    fn change(b: &Body, e: EdgeId, flat: Option<[f64; 2]>, r: f64) -> f64 {
        let [fa, fb] = edge_faces(b, e).unwrap().map(|f| b.face(f));
        let g = &b.edge(e).geom;
        let (p, d) = g.curve.d1(g.t0);
        let convex = fa.normal(p).cross(d).dot(fb.normal(p)) < 0.0;
        let cut = Cut::new(&g.curve, g.t0);
        let m = roll(&cut, fa, fb, convex, r);
        let ends = match flat {
            None => [fa, fb].map(|f| cut.flat(f.surface.closest(cut.at(m)))),
            Some(d) => [0, 1].map(|i| {
                // Along the face, on the side where the ball touches it.
                let f = [fa, fb][i];
                let c = cut.flat(f.surface.closest(cut.at(m)));
                match cut.centre(&f.surface) {
                    None => cut.p + (c - cut.p) * (d[i] / (c - cut.p).norm()),
                    Some(o) => {
                        let (u, v) = (cut.p - o, c - o);
                        let turn = (d[i] / u.norm()).copysign(u.cross(v));
                        let (s, k) = sin_cos(turn);
                        o + vec2(u.x * k - u.y * s, u.x * s + u.y * k)
                    }
                }
            }),
        };
        let blend = if flat.is_some() { None } else { Some(m) };
        let area = cut.sweep(cut.p, ends[0], cut.centre(&fa.surface))
            + cut.sweep(ends[0], ends[1], blend)
            + cut.sweep(ends[1], cut.p, cut.centre(&fb.surface));
        let length = if cut.round { 1.0 } else { g.t1 - g.t0 };
        area.abs() * length * if convex { -1.0 } else { 1.0 }
    }

    /// The blend has to touch both faces smoothly all along.
    fn touches(old: &Body, new: &Body, e: EdgeId) {
        let sides = edge_faces(old, e).unwrap();
        let first = old.faces().map(|f| f.0).max().unwrap();
        let mut seen = 0;
        for (_, x) in new.edges() {
            let [a, b] = [x.uses[0].face, x.uses[1].face];
            let (a, b) = if a < b { (a, b) } else { (b, a) };
            if b > first && sides.contains(&a) {
                seen += 1;
                for i in 0..=16 {
                    let q =
                        x.geom.curve.eval(x.geom.t0 + (x.geom.t1 - x.geom.t0) * i as f64 / 16.0);
                    let (m, n) = (new.face(a).normal(q), new.face(b).normal(q));
                    assert!((m - n).norm() < 1e-9, "normals differ by {:e}", (m - n).norm());
                }
            }
        }
        assert_eq!(seen, 2, "contact curves");
    }

    fn placements() -> Vec<Transform> {
        let turn = Transform::rotate(vec3(1.0, -3.0, 2.0), vec3(1.0, 2.0, -0.7), 1.234);
        vec![
            Transform::IDENTITY,
            Transform::translate(vec3(130.0, -77.0, 41.0)).after(&turn),
            Transform::scale(vec3(5.0, 1.0, 0.0), 0.31).after(&turn),
            Transform::mirror(vec3(1.0, 1.0, 1.0), vec3(0.3, -1.0, 0.8)),
        ]
    }

    /// Blends the only edge that has its middle near `at`, in many placements,
    /// and compares the volume with the integral over the section.
    #[track_caller]
    fn blend_at(name: &str, b: &Body, at: impl Fn(Point) -> bool, r: f64) {
        let list = edges_where(b, at);
        assert_eq!(list.len(), 1, "{name}: edges found");
        let e = list[0];
        let index = b.edges().position(|x| x.0 == e).unwrap();
        for t in placements() {
            let moved = b.transformed(&t);
            let e = moved.edges().nth(index).unwrap().0;
            let r = r * t.scale;
            let v0 = mass(&moved);
            let check = |c: &Body, dv: f64, what: &str| {
                sound(c);
                let v = mass(c);
                let want = v0.volume + dv;
                assert!(
                    (v.volume - want).abs() <= 1e-11 * v0.volume + 4.0 * (v.error + v0.error),
                    "{name}, {what}: volume {} expected {want}, off by {:e}",
                    v.volume,
                    v.volume - want
                );
            };
            let c = round(&moved, &[e], r).unwrap_or_else(|x| panic!("{name}: {x}"));
            check(&c, change(&moved, e, None, r), "fillet");
            touches(&moved, &c, e);
            let (d1, d2) = (0.7 * r, 1.1 * r);
            for (d, k) in [([r, r], Chamfer::Equal(r)), ([d1, d2], Chamfer::Setbacks(d1, d2))] {
                let c = cut(&moved, &[e], k).unwrap_or_else(|x| panic!("{name}: {x}"));
                check(&c, change(&moved, e, Some(d), 0.2 * r), "chamfer");
            }
        }
    }

    fn high(z: f64) -> impl Fn(Point) -> bool {
        move |p| (p.z - z).abs() < 1e-6 && p.x.abs().max(p.y.abs()) < 9.99
    }

    #[test]
    fn plane_and_cylinder() {
        let base = plate(10.0, 6.0);
        let boss = add(&base, &drill(vec3(0.5, 0.2, -1.0), Vec3::Z, 4.0, 6.0));
        blend_at("boss rim", &boss, high(5.0), 1.5);
        blend_at("boss foot", &boss, high(0.0), 1.5);
        // The used arc faces away from the axis, so more than half works too.
        blend_at("boss rim, large", &boss, high(5.0), 3.1);
        let hole = sub(&base, &drill(vec3(0.5, 0.2, -9.0), Vec3::Z, 4.0, 20.0));
        blend_at("bore rim", &hole, high(0.0), 1.5);
        let pocket = sub(&base, &drill(vec3(0.5, 0.2, -3.0), Vec3::Z, 4.0, 20.0));
        blend_at("pocket rim", &pocket, high(0.0), 1.5);
        blend_at("pocket floor", &pocket, high(-3.0), 1.5);
    }

    #[test]
    fn plane_and_cone() {
        let base = plate(10.0, 6.0);
        let f = |z: f64| Frame::WORLD.at(vec3(0.3, -0.4, z));
        for (r0, r1) in [(4.0, 2.5), (2.5, 4.0)] {
            let boss = add(&base, &cone(&f(-1.0), r0, r1, 6.0));
            blend_at("cone rim", &boss, high(5.0), 0.8);
            blend_at("cone foot", &boss, high(0.0), 0.8);
            let pocket = sub(&base, &cone(&f(-4.0), r0, r1, 6.0));
            blend_at("conical pocket rim", &pocket, high(0.0), 0.8);
            blend_at("conical pocket floor", &pocket, high(-4.0), 0.8);
        }
    }

    #[test]
    fn plane_and_sphere() {
        let base = plate(10.0, 6.0);
        for h in [-1.5, 1.0] {
            let c = vec3(0.4, 0.1, h);
            blend_at("dome foot", &add(&base, &ball(c, 4.0)), high(0.0), 0.7);
            blend_at("dimple rim", &sub(&base, &ball(c, 4.0)), high(0.0), 0.7);
            let above = block_between(vec3(-9.0, -9.0, 0.0), vec3(9.0, 9.0, 9.0));
            blend_at("cut ball rim", &both(&above, &ball(c, 4.0)), high(0.0), 0.7);
        }
        // A round pocket with a flat floor.
        let slab = block_between(vec3(-9.0, -9.0, -3.0), vec3(9.0, 9.0, 9.0));
        for h in [-1.2, -3.9] {
            let pocket = sub(&base, &both(&slab, &ball(vec3(0.4, 0.1, h), 4.5)));
            blend_at("spherical pocket floor", &pocket, high(-3.0), 0.7);
        }
    }

    #[test]
    fn two_spheres() {
        let (a, b) = (ball(Vec3::ZERO, 5.0), ball(vec3(0.0, 0.0, 4.0), 4.0));
        let any = |_: Point| true;
        blend_at("two balls joined", &add(&a, &b), any, 0.6);
        blend_at("lens", &both(&a, &b), any, 0.6);
        blend_at("ball with a dent", &sub(&a, &b), any, 0.6);
        blend_at("smaller ball with a dent", &sub(&b, &a), any, 0.6);
    }

    #[test]
    fn sphere_and_cylinder() {
        let a = ball(Vec3::ZERO, 5.0);
        let rod = drill(vec3(0.0, 0.0, -9.0), Vec3::Z, 2.0, 18.0);
        let upper = |p: Point| p.z > 3.0 && p.z < 5.0;
        blend_at("rod through a ball", &add(&a, &rod), upper, 0.5);
        blend_at("bore through a ball", &sub(&a, &rod), upper, 0.5);
        blend_at("round end of a rod", &both(&a, &rod), upper, 0.5);
        let half = sub(&rod, &a);
        blend_at("rod with a hollow end", &half, |p| p.z > 3.0 && p.z < 5.0, 0.3);
    }

    #[test]
    fn planes_and_lengthwise_cylinders() {
        // A half round rail on a plate, a groove, and a flat on a shaft.
        let base = plate(10.0, 6.0);
        let side = |s: f64| {
            move |p: Point| p.x * s > 0.5 && p.z.abs() < 1e-6 && p.x.abs().max(p.y.abs()) < 9.0
        };
        for h in [-1.0, 1.2] {
            let rod = drill(vec3(0.0, -10.0, h), Vec3::Y, 4.0, 20.0);
            blend_at("rail", &add(&base, &rod), side(1.0), 0.8);
            blend_at("groove", &sub(&base, &rod), side(-1.0), 0.8);
            blend_at("shaft with a flat", &both(&base, &rod), side(1.0), 0.8);
            blend_at("other half of the shaft", &sub(&rod, &base), side(-1.0), 0.8);
        }
    }

    #[test]
    fn parallel_cylinders() {
        let a = drill(Vec3::ZERO, Vec3::Z, 5.0, 7.0);
        let b = drill(vec3(5.0, 1.0, 0.0), Vec3::Z, 3.0, 7.0);
        let side = |p: Point| (p.z - 3.5).abs() < 0.5 && p.y > 0.0;
        blend_at("two rods joined", &add(&a, &b), side, 0.7);
        blend_at("common part", &both(&a, &b), side, 0.7);
        blend_at("rod with a flute", &sub(&a, &b), side, 0.7);
        blend_at("the other way round", &sub(&b, &a), side, 0.4);
    }

    #[test]
    fn coaxial_cones_and_cylinders() {
        let f = |z: f64| Frame::WORLD.at(vec3(0.0, 0.0, z));
        let level = |z: f64| move |p: Point| (p.z - z).abs() < 1e-6;
        let rod = cylinder(&f(0.0), 4.0, 5.0);
        blend_at("pencil", &add(&rod, &cone(&f(5.0), 4.0, 1.0, 4.0)), level(5.0), 0.9);
        blend_at("funnel", &add(&rod, &cone(&f(5.0), 4.0, 7.0, 4.0)), level(5.0), 0.9);
        let two = add(&cone(&f(0.0), 2.0, 4.0, 3.0), &cone(&f(3.0), 4.0, 1.0, 5.0));
        blend_at("two cones", &two, level(3.0), 0.7);
        let waist = add(&cone(&f(0.0), 5.0, 2.0, 3.0), &cone(&f(3.0), 2.0, 5.0, 5.0));
        blend_at("waist", &waist, level(3.0), 0.7);
        let block = plate(10.0, 12.0).transformed(&Transform::translate(Vec3::Z * 9.0));
        blend_at("hollow of two cones", &sub(&block, &two), level(3.0), 0.7);
        blend_at("hollow waist", &sub(&block, &waist), level(3.0), 0.7);
    }

    #[test]
    fn cone_and_sphere() {
        let f = Frame::WORLD.at(vec3(0.0, 0.0, 0.0));
        let c = cone(&f, 5.0, 2.0, 9.0);
        let b = ball(vec3(0.0, 0.0, 9.0), 3.5);
        let near = |p: Point| p.z > 5.0 && p.z < 8.0;
        blend_at("ball on a cone", &add(&c, &b), near, 0.5);
        blend_at("cone with a socket", &sub(&c, &b), |p| p.z < 8.0 && p.z > 1.0, 0.3);
    }

    #[test]
    fn torus_with_planes_and_cylinders() {
        let ring = torus(&Frame::WORLD, 7.0, 2.5);
        let low = block_between(vec3(-12.0, -12.0, -5.0), vec3(12.0, 12.0, 1.0));
        let flat = both(&ring, &low);
        let far = |s: f64| move |p: Point| ((p.x * p.x + p.y * p.y).sqrt() - 7.0) * s > 0.0;
        blend_at("flat ring, outer rim", &flat, far(1.0), 0.6);
        blend_at("flat ring, inner rim", &flat, far(-1.0), 0.6);
        let bead = add(&cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -8.0)), 7.5, 16.0), &ring);
        blend_at("bead on a rod", &bead, |p| p.z > 1.0 && p.z < 5.0, 0.6);
        let groove = sub(&cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -8.0)), 7.5, 16.0), &ring);
        blend_at("round groove", &groove, |p| p.z > 1.0 && p.z < 5.0, 0.6);
    }

    #[test]
    fn planes_at_any_angle() {
        for deg in [20.0f64, 60.0, 90.0, 135.0, 170.0] {
            let (s, c) = sin_cos(deg.to_radians());
            let pts = [vec2(0.0, 0.0), vec2(30.0, 0.0), vec2(30.0 * c, 30.0 * s)];
            let b = prism(&Frame::WORLD, &pts, 5.0);
            let tip = |p: Point| p.x.abs() < 1e-9 && p.y.abs() < 1e-9;
            blend_at("wedge", &b, tip, 1.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Blends that use up a face completely.

mod used_up {
    use super::*;

    const K: f64 = 1.0 - PI / 4.0;

    /// Runs a case where it stands, and again moved and turned.
    #[track_caller]
    fn all_around(
        b: &Body,
        edges: &[EdgeId],
        run: impl Fn(&Body, &[EdgeId]) -> Result<Body, BlendError>,
        volume: f64,
        counts: (usize, usize, usize),
    ) {
        expect(&run(b, edges).unwrap(), volume, counts);
        let turn = Transform::rotate(vec3(3.0, -7.0, 2.0), vec3(1.0, 0.4, -0.7).unit(), 1.1);
        let there = b.transformed(&turn);
        // The handles of a moved body are packed, so look the edges up again.
        let mids: Vec<Point> = edges.iter().map(|&e| turn.point(b.edge(e).geom.mid())).collect();
        let edges = edges_where(&there, |p| mids.iter().any(|m| m.dist(p) < 1e-9));
        assert_eq!(edges.len(), mids.len());
        expect(&run(&there, &edges).unwrap(), volume, counts);
    }

    fn top(b: &Body) -> Vec<EdgeId> {
        let z = b.bbox().max.z;
        edges_where(b, |p| (p.z - z).abs() < 1e-9)
    }

    #[test]
    fn full_round_on_a_rib() {
        let b = block(&Frame::WORLD, vec3(10.0, 6.0, 20.0));
        let long = edges_where(&b, |p| p.z == 20.0 && (p.y == 0.0 || p.y == 6.0));
        all_around(&b, &long, |b, e| round(b, e, 3.0), 1200.0 - 180.0 * K, (7, 15, 10));
        let c = Chamfer::Equal(3.0);
        all_around(&b, &long, |b, e| cut(b, e, c), 1200.0 - 90.0, (7, 15, 10));
    }

    #[test]
    fn round_as_high_as_the_plate() {
        let b = block(&Frame::WORLD, vec3(10.0, 6.0, 3.0));
        let one = edges_where(&b, |p| p.z == 3.0 && p.y == 0.0);
        all_around(&b, &one, |b, e| round(b, e, 3.0), 180.0 - 90.0 * K, (6, 12, 8));
        // Two of them, on both sides and around a corner.
        let two = edges_where(&b, |p| p.z == 3.0 && (p.y == 0.0 || p.x == 0.0));
        let corner = 27.0 * (5.0 / 3.0 - PI / 2.0);
        let v = 180.0 - 9.0 * K * 16.0 + corner;
        all_around(&b, &two, |b, e| round(b, e, 3.0), v, (6, 12, 8));
    }

    #[test]
    fn inner_round_as_long_as_the_legs() {
        let b = bracket();
        let e = edges_where(&b, |p| p.x == 8.0 && p.z == 8.0);
        let v = 30.0 * (576.0 + 1024.0 * K);
        all_around(&b, &e, |b, e| round(b, e, 32.0), v, (7, 15, 10));
        assert!(matches!(round(&b, &e, 32.1), Err(BlendError::TooLarge { .. })));
    }

    #[test]
    fn a_cube_becomes_a_ball() {
        let b = block(&Frame::WORLD, vec3(6.0, 6.0, 6.0));
        all_around(&b, &all_edges(&b), |b, e| round(b, e, 3.0), 36.0 * PI, (8, 12, 6));
        assert!(matches!(round(&b, &all_edges(&b), 3.01), Err(BlendError::TooLarge { .. })));
    }

    #[test]
    fn a_slab_with_a_round_rim() {
        let b = block(&Frame::WORLD, vec3(20.0, 10.0, 4.0));
        let v = 4.0 * 96.0 + 4.0 * PI * 22.0 + 32.0 / 3.0 * PI;
        all_around(&b, &all_edges(&b), |b, e| round(b, e, 2.0), v, (18, 32, 16));
    }

    #[test]
    fn discs_and_washers() {
        let b = cylinder(&Frame::WORLD, 5.0, 4.0);
        let pill = 36.0 * PI + 4.0 * PI * PI * (3.0 + 8.0 / (3.0 * PI));
        expect(&round(&b, &all_edges(&b), 2.0).unwrap(), pill, (4, 3, 0));
        let b = cylinder(&Frame::WORLD, 2.0, 4.0);
        expect(&round(&b, &all_edges(&b), 2.0).unwrap(), 32.0 / 3.0 * PI, (2, 1, 0));
        let ring = subtract(
            &cylinder(&Frame::WORLD, 6.0, 10.0),
            &cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -1.0)), 2.0, 12.0),
        )
        .unwrap();
        let v = 320.0 * PI - 64.0 * PI * K;
        expect(&round(&ring, &top(&ring), 2.0).unwrap(), v, (5, 5, 0));
        let v = 320.0 * PI - 32.0 * PI;
        expect(&cut(&ring, &top(&ring), Chamfer::Equal(2.0)).unwrap(), v, (5, 5, 0));
        // The rim of the bore reaches the outer wall.
        let one = edges_where(&ring, |p| p.z > 9.9 && p.x * p.x + p.y * p.y < 4.1);
        let v = 320.0 * PI - 2.0 * PI * (2.0 * 16.0 * K + 64.0 * (5.0 / 6.0 - PI / 4.0));
        expect(&round(&ring, &one, 4.0).unwrap(), v, (4, 4, 0));
    }

    #[test]
    fn an_edge_with_a_slot_in_it() {
        // Both pieces of the edge get a strip on the same cylinder.
        let b = block(&Frame::WORLD, vec3(20.0, 10.0, 10.0));
        let slot = block(&Frame::WORLD.at(vec3(8.0, -1.0, 6.0)), vec3(4.0, 12.0, 5.0));
        let b = subtract(&b, &slot).unwrap();
        let e = edges_where(&b, |p| p.y == 0.0 && p.z == 10.0);
        assert_eq!(e.len(), 2);
        all_around(&b, &e, |b, e| round(b, e, 3.0), 1840.0 - 144.0 * K, (12, 30, 20));
        // One after the other.
        let one = round(&b, &e[..1], 3.0).unwrap();
        expect(&round(&one, &e[1..], 3.0).unwrap(), 1840.0 - 144.0 * K, (12, 30, 20));
    }

    #[test]
    fn roofs() {
        let c = Chamfer::Equal(3.0);
        let b = block(&Frame::WORLD, vec3(10.0, 6.0, 20.0));
        all_around(&b, &top(&b), |b, e| cut(b, e, c), 1092.0, (9, 17, 10));
        let v = 1200.0 - 32.0 * 9.0 * K + 4.0 * 27.0 * (5.0 / 3.0 - PI / 2.0);
        all_around(&b, &top(&b), |b, e| round(b, e, 3.0), v, (9, 17, 10));
        let b = block(&Frame::WORLD, vec3(6.0, 6.0, 20.0));
        all_around(&b, &top(&b), |b, e| cut(b, e, c), 36.0 * 18.0, (9, 16, 9));
        let v = 720.0 - 24.0 * 9.0 * K + 4.0 * 27.0 * (5.0 / 3.0 - PI / 2.0);
        all_around(&b, &top(&b), |b, e| round(b, e, 3.0), v, (9, 16, 9));
    }
}
