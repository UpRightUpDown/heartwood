use crate::big::*;
use crate::crossings::*;
use crate::shape::*;
use heartwood::math::poly::*;
fn h(s: &str) -> f64 {
    let (n, s) = if let Some(x) = s.strip_prefix('-') { (-1.0, x) } else { (1.0, s) };
    let s = &s[2..];
    let (m, e) = s.split_once('p').unwrap();
    let (i, f) = m.split_once('.').unwrap_or((m, ""));
    let mut x = i.parse::<f64>().unwrap();
    let mut k = 1.0 / 16.0;
    for c in f.chars() {
        x += k * c.to_digit(16).unwrap() as f64;
        k /= 16.0;
    }
    n * x * 2f64.powi(e.parse().unwrap())
}
pub fn cas() {
    use heartwood::boolean::*;
    use heartwood::{audit, mass, topo};
    let g: Vec<f64> = std::env::args().nth(4).unwrap().split(", ").map(h).collect();
    let c = crate::solids::case(&g).unwrap();
    println!("op {:?} size {}", c.op, c.size);
    for s in &c.solids {
        for w in &s.walls {
            println!("  wall {} {:?}", w.1, w.0);
        }
        println!("  --");
    }
    println!(
        "volume {} check {:?} audit {:?} {:?}",
        mass::volume(&c.body),
        topo::check(&c.body, 1e-7).is_ok(),
        audit::audit_body(&c.body),
        audit::audit_boolean(
            &c.solids[0].body,
            &c.solids[1].body,
            &c.body,
            |a, b| match c.op {
                Op::Union => a || b,
                Op::Subtract => a && !b,
                _ => a && b,
            },
            200,
            1
        )
        .map_err(|e| format!("{e:?}").chars().take(300).collect::<String>())
    );
    for (id, f) in c.body.faces() {
        println!(
            "  face {id:?} sense {} {} loops {:?}",
            f.sense,
            format!("{:?}", f.surface).chars().take(9).collect::<String>(),
            f.loops.iter().map(|l| l.len()).collect::<Vec<_>>()
        );
    }
    for (id, e) in c.body.edges() {
        println!(
            "  edge {id:?} {} {}..{} box {:?} v {:?}",
            format!("{:?}", e.geom.curve).chars().take(8).collect::<String>(),
            e.geom.t0,
            e.geom.t1,
            e.geom.bbox,
            e.v
        );
    }
    for (id, e) in c.body.edges() {
        let mut w = 0.0f64;
        let mut at = 0.0;
        for k in 0..=400 {
            let t = e.geom.t0 + (e.geom.t1 - e.geom.t0) * k as f64 / 400.0;
            let p = e.geom.curve.eval(t);
            let mut fs = vec![];
            for (_, f) in c.body.faces() {
                if f.fins().any(|x| x.edge == id) {
                    fs.push(Exact::new(&f.surface).dist(&v_(p)).abs().f())
                }
            }
            let m = fs.iter().fold(0.0f64, |a, b| a.max(*b));
            if m > w {
                w = m;
                at = t
            }
        }
        println!("  edge {id:?} off its faces by {w:.2e} at {at}");
        if w > 1e-6 {
            if let heartwood::geom::Curve::Section(s) = &e.geom.curve {
                println!("   nodes {}", s.nodes.len());
                for n in &s.nodes {
                    println!(
                        "     {} sin {:.2e} {:?} {:?}",
                        n.t,
                        s.a.normal(n.p).cross(s.b.normal(n.p)).norm(),
                        n.p,
                        n.d
                    );
                }
            }
        }
    }
    if let Some(q) = std::env::args().nth(5) {
        let x: Vec<f64> = q.split(',').map(|x| x.parse().unwrap()).collect();
        let p = heartwood::math::vec::vec3(x[0], x[1], x[2]);
        println!("point {p:?} depth {}", c.depth(&v_(p)));
        for (id, f) in c.body.faces() {
            println!(
                "   {id:?} dist {:.3e} uv {:?} {:?} chart {:?}",
                f.surface.dist(p),
                f.surface.invert(p),
                c.body.locate(id, p, 1e-9),
                c.body.chart(id).locate(p, 1e-9)
            );
            if f.surface.dist(p).abs() < 1e-6 {
                let ch = c.body.chart(id);
                println!("   hits {:?}", ch.column(f.surface.invert(p).x, false));
                for s in ch.loops.iter().flat_map(|l| l.segs(false)) {
                    println!("     seg {s:?}");
                }
                for e in c.body.edges().filter(|e| f.fins().any(|x| x.edge == e.0)) {
                    if let heartwood::geom::Curve::Section(s) = &e.1.geom.curve {
                        let u = |t: f64| f.surface.invert(e.1.geom.curve.eval(t));
                        let mut turns = vec![];
                        let n = 4000;
                        let h = (e.1.geom.t1 - e.1.geom.t0) / n as f64;
                        for i in 1..n {
                            let t = e.1.geom.t0 + h * i as f64;
                            let (a, b, c) = (u(t - h).x, u(t).x, u(t + h).x);
                            if (b - a) * (c - b) < 0.0 {
                                turns.push((t, b));
                            }
                        }
                        println!(
                            "     edge {:?} turns in u at {turns:?}; nodes {:?}",
                            e.0,
                            s.nodes
                                .iter()
                                .filter(|n| n.t >= e.1.geom.t0 && n.t <= e.1.geom.t1)
                                .map(|n| (n.t, u(n.t).x))
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
            for k in -5..=5 {
                let mut uv = f.surface.invert(p);
                uv.x += k as f64 * 0.02;
                let z = f.surface.eval(uv);
                print!(" {:?}/{:.3}", c.body.locate(id, z, 1e-9), c.depth(&v_(z)));
            }
            println!();
        }
    }
    let v: Vec<f64> = [Op::Union, Op::Subtract, Op::Intersect]
        .iter()
        .map(|o| {
            boolean(&c.solids[0].body, &c.solids[1].body, *o).map_or(f64::NAN, |b| mass::volume(&b))
        })
        .collect();
    let (a, b) = (mass::volume(&c.solids[0].body), mass::volume(&c.solids[1].body));
    println!(
        "a {a} b {b} union {} sub {} int {}; laws {:e} {:e}",
        v[0],
        v[1],
        v[2],
        v[0] + v[2] - a - b,
        v[1] + v[2] - a
    );
    // Volume by points, from the exact walls.
    let bb = c.solids[0].body.bbox().union(c.solids[1].body.bbox());
    let mut r = crate::search::Rng::new(1);
    let (mut n, mut m) = (0, 0);
    let t = 60000;
    for _ in 0..t {
        let s = bb.size();
        let p = bb.min + heartwood::math::vec::vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit());
        if c.depth(&v_(p)) < 0.0 {
            n += 1
        }
        if heartwood::query::contains(&c.body, p, 1e-7) == heartwood::query::Side::In {
            m += 1
        }
    }
    let s = bb.size();
    let w = s.x * s.y * s.z / t as f64;
    println!("by points: exact {} contains {}", n as f64 * w, m as f64 * w);
}
fn v_(p: heartwood::math::Vec3) -> V {
    v(p)
}
pub fn spl() {
    use heartwood::math::vec::vec3;
    let g: Vec<f64> = std::env::args().nth(4).unwrap().split(", ").map(h).collect();
    match std::env::args().nth(5).unwrap().as_str() {
        "curve" => {
            let c = crate::splines::curve(&g).unwrap();
            let last = 9 + 60;
            let p = vec3(g[last + 1], g[last + 2], g[last + 3]);
            println!(
                "deg {} breaks {:?} closed {} rational {}",
                c.c.degree(),
                c.c.breaks(),
                c.c.is_closed(),
                c.c.is_rational()
            );
            for h in c.c.control_points() {
                println!("  {:?} w {}", h.iter().map(|x| x / h[3]).collect::<Vec<_>>(), h[3]);
            }
            println!("p {p:?}");
            let e = c.c.domain().1;
            let t = c.c.project(p, None, (0.0, e));
            println!("t {t} dist {}", c.c.eval(t).dist(p));
            let b = (0..=100000)
                .map(|i| e * i as f64 / 100000.0)
                .min_by(|a, b| c.c.eval(*a).dist(p).total_cmp(&c.c.eval(*b).dist(p)))
                .unwrap();
            println!("sampled {b} {}", c.c.eval(b).dist(p));
        }
        "cell" => {
            use heartwood::math::Vec3;
            let s = crate::splines::sheet(&g, 5).unwrap();
            let n = 18 + 324;
            let (m, h) = ([g[n], g[n + 1]], [g[n + 2], g[n + 3]]);
            println!("deg {:?} rational {} m {m:?} h {h:?}", s.s.degrees(), s.s.is_rational());
            let mut side = heartwood::intersect::free::side::Side::new(
                &s.s,
                s.s.bounds().center(),
                (s.s.domain(), 0.0),
                1e-9,
                1e-13,
            );
            let id = side.patch(0, 0);
            let c = side.cell(id, m, h);
            println!(
                "poles {} stretch {:?}\n{c:?}\nbend {:?}\nthird {:?}",
                side.patches[id as usize].poles.len(),
                side.stretch,
                side.patches[id as usize].bend,
                side.patches[id as usize].third
            );
            for w in side.patches[id as usize].net.iter() {
                println!("   {w:?}");
            }
            for i in 0..=8 {
                for j in 0..=8 {
                    let (a, b) = (i as f64 / 4.0 - 1.0, j as f64 / 4.0 - 1.0);
                    let q = heartwood::intersect::free::side::second(
                        &side.patches[id as usize].net,
                        side.patches[id as usize].degree,
                        side.patches[id as usize].rational,
                        m[0] + h[0] * a,
                        m[1] + h[1] * b,
                    );
                    let r = q[0] - (c.p + c.d[0] * a + c.d[1] * b);
                    if j % 4 == 0 && i % 4 == 0 {
                        println!(
                            "{a} {b}: off {:.3e} of {:.3e}, n {:.3e} of {:.3e}; axes {:.3e}/{:.3e} {:.3e}/{:.3e} {:.3e}/{:.3e} uu {:.3e} uv {:.3e} vv {:.3e}",
                            r.norm(),
                            c.off,
                            r.dot(c.n).abs(),
                            c.off_n,
                            r.x,
                            c.off_along(Vec3::X),
                            r.y,
                            c.off_along(Vec3::Y),
                            r.z,
                            c.off_along(Vec3::Z),
                            q[3].norm(),
                            q[4].norm(),
                            q[5].norm()
                        );
                    }
                }
            }
        }
        _ => {
            let s = crate::splines::sheet(&g, 5).unwrap();
            let n = 18 + 324;
            println!(
                "deg {:?} breaks {:?} closed {} {} rational {}",
                s.s.degrees(),
                s.s.breaks(),
                s.s.closed_u(),
                s.s.closed_v(),
                s.s.is_rational()
            );
            println!("counts {:?}", s.s.counts());
            for h in s.s.control_points() {
                println!("  {:?} w {}", h[..3].iter().map(|x| x / h[3]).collect::<Vec<_>>(), h[3]);
            }
            println!("rest {:?}", &g[n..]);
            let p = vec3(g[n], g[n + 1], g[n + 2]);
            let uv = s.s.project(p, None);
            println!("uv {uv:?} dist {}", s.s.eval(uv.x, uv.y).dist(p));
            let ((_, u), (_, w)) = s.s.domain();
            let b = (0..1000 * 1000)
                .map(|k| (u * (k % 1000) as f64 / 999.0, w * (k / 1000) as f64 / 999.0))
                .min_by(|a, b| s.s.eval(a.0, a.1).dist(p).total_cmp(&s.s.eval(b.0, b.1).dist(p)))
                .unwrap();
            println!("sampled {b:?} {}", s.s.eval(b.0, b.1).dist(p));
        }
    }
}
pub fn sect() {
    let g: Vec<f64> = std::env::args().nth(4).unwrap().split(", ").map(h).collect();
    let (ka, kb): (usize, usize) = (
        std::env::args().nth(5).unwrap().parse().unwrap(),
        std::env::args().nth(6).unwrap().parse().unwrap(),
    );
    let (a, b) = (surface(ka, &g[..11]).unwrap(), surface(kb, &g[11..22]).unwrap());
    println!("{a:?}\n{b:?}\nregion {:?} half {}", &g[22..25], g[25]);
    let r = heartwood::math::Aabb {
        min: crate::maths::p3(&g[22..]) - heartwood::math::Vec3::splat(g[25]),
        max: crate::maths::p3(&g[22..]) + heartwood::math::Vec3::splat(g[25]),
    };
    let x = heartwood::intersect::intersect_surfaces(&a, &b, &r, 1e-7);
    match x {
        heartwood::intersect::SurfacePair::Meets { curves, singular } => {
            println!("singular {singular:?}");
            for c in curves {
                match &c.curve {
                    heartwood::geom::Curve::Section(s) => {
                        println!(
                            "section {} closed {} t {} {}",
                            s.nodes.len(),
                            s.closed,
                            c.t0,
                            c.t1
                        );
                        for n in s.nodes.iter().take(60) {
                            println!(
                                "   {:.6} {:?} d {:?} sin {:.2e} off {:.1e} {:.1e}",
                                n.t,
                                n.p,
                                n.d,
                                a.normal(n.p).cross(b.normal(n.p)).norm(),
                                a.dist(n.p),
                                b.dist(n.p)
                            );
                        }
                    }
                    o => println!("{o:?} {} {}", c.t0, c.t1),
                }
            }
        }
        o => println!("{o:?}"),
    }
    println!("{:?}", crate::sections::judge(ka, kb, &g));
    use br::Sweep;
    use heartwood::intersect::{branches as br, surfaces as q};
    let (a, b) = if ka > kb { (b, a) } else { (a, b) };
    let c = r.center();
    for (a, b) in [(&a, &b), (&b, &a)] {
        if !matches!(
            a,
            heartwood::geom::Surface::Cylinder { .. } | heartwood::geom::Surface::Cone { .. }
        ) {
            continue;
        }
        let Some(qq) = q::quadric(b) else { continue };
        let limit = 1e3 * (r.diagonal() + c.dist(a.frame().o) + 1.0);
        let o = match a {
            heartwood::geom::Surface::Cylinder { f, .. } => f.o + f.z * (c - f.o).dot(f.z),
            _ => a.apex().unwrap(),
        };
        let ru = q::Rulings { a, b, o, q: qq, limit };
        println!(
            "sweep of {}",
            if matches!(a, heartwood::geom::Surface::Cylinder { .. }) {
                "cylinder"
            } else {
                "cone"
            }
        );
        let n = 11;
        let start = (0..n)
            .map(|i| std::f64::consts::TAU * (i as f64 + 0.137) / n as f64)
            .min_by(|a, b| ru.reach(*a).total_cmp(&ru.reach(*b)))
            .unwrap();
        let mut t = Params::new();
        heartwood::geom::curve::trig_turning_params(
            |u| ru.poly(u),
            2,
            start,
            start + 6.283185307179586,
            0.0,
            &mut t,
        );
        println!("  start {start} reach {:e} poles {:?}", ru.reach(start), ru.poles());
        for x in &t {
            let (aa, bb, cc) = ru.coeffs(*x);
            println!(
                "   turn {x} reach {:e} poly {:e} abc {aa:e} {bb:e} {cc:e} roots {:?} {:?}",
                ru.reach(*x),
                ru.poly(*x),
                ru.root(*x, 1),
                ru.root(*x, -1)
            );
        }
        println!(
            "  zeros {:?}",
            zeros(|u| ru.reach(u), start, start + 6.283185307179586, &t, 1e-7)
        );
        let bs = br::stretches(&ru, &r, 1e-7);
        for k in &bs.curves {
            println!(
                "  stretch {} points closed {} from {:?} to {:?}",
                k.points.len(),
                k.closed,
                k.points[0],
                k.points.last().unwrap()
            );
        }
    }
}
pub fn run() {
    let g: Vec<f64> = std::env::args().nth(4).unwrap().split(", ").map(h).collect();
    let (sf, cv) = (
        std::env::args().nth(5).unwrap().parse().unwrap(),
        std::env::args().nth(6).unwrap().parse().unwrap(),
    );
    let (s, c, t0, t1) = pair(sf, cv, &g).unwrap();
    println!("{s:?}\n{c:?}\n{t0} {t1}");
    let e = Exact::new(&s);
    for (t, z) in events(&e, &c, t0, t1) {
        println!(
            "  {z} {} g={:e} kernel {:e}",
            t.f(),
            e.dist(&curve_at(&c, &t)).f(),
            s.dist(c.eval(t.f()))
        );
    }
    let tp = c.turning_params(|p| s.implicit(p), s.implicit_degree(), t0, t1, 1e-13);
    println!("turn {tp:?}");
    let mut n = 0;
    let f = |t: f64| s.dist(c.eval(t));
    {
        let (a, b) = (tp.first().copied().unwrap_or(t0), t1);
        let cnt = std::cell::RefCell::new(vec![]);
        let x = find_root(
            |t| {
                let y = f(t);
                cnt.borrow_mut().push((t, y));
                y
            },
            a,
            f(a),
            b,
            f(b),
        );
        println!("root {x} g {:e}", f(x));
        for k in cnt.borrow().iter() {
            n += 1;
            println!("   {n} {} {:e}", k.0, k.1);
        }
    }
}
/// Points of a stored pair of bodies at which the inside tests disagree with the exact walls.
pub fn wrong() {
    use heartwood::math::vec::vec3;
    use heartwood::query::*;
    let g: Vec<f64> = std::env::args().nth(4).unwrap().split(", ").map(h).collect();
    let c = crate::solids::case(&g).unwrap();
    let bb = c.solids[0].body.bbox().union(c.solids[1].body.bbox());
    let s = bb.size();
    let mut r = crate::search::Rng::new(1);
    println!("box {:?} body box {:?}", bb, c.body.bbox());
    let mut n = 0;
    let mut seen = [0; 3];
    for _ in 0..20000 {
        let p = bb.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit());
        let d = c.depth(&v_(p));
        if d.abs() < 1e-6 {
            continue;
        }
        let want = if d < 0.0 { Side::In } else { Side::Out };
        let (a, b, m) = (
            contains(&c.body, p, 1e-7),
            by_ray(&c.body, p, 1e-7),
            contains_many(&c.body, &[p], 1e-7)[0],
        );
        n += 1;
        seen[0] += (a != want) as i32;
        seen[1] += (b != want) as i32;
        seen[2] += (m != want) as i32;
        if a != want && seen[0] < 6 {
            println!(
                "{p:?} depth {d:e} want {want:?} contains {a:?} ray {b:?} many {m:?}; closest {:?}",
                closest_point(&c.body, p)
            );
            for (id, f) in c.body.faces() {
                let q = p - f.surface.normal(p) * f.surface.dist(p);
                println!(
                    "    {id:?} dist {:e} foot {q:?} {:?}",
                    f.surface.dist(p),
                    c.body.locate(id, q, 1e-7)
                );
            }
        }
    }
    println!("of {n}: contains {} ray {} many {}", seen[0], seen[1], seen[2]);
}
/// A stored pair of surfaces with a piece of its section: how far the points between nodes run.
pub fn boxed() {
    let g: Vec<f64> = std::env::args().nth(4).unwrap().split(", ").map(h).collect();
    let (ka, kb): (usize, usize) = (
        std::env::args().nth(5).unwrap().parse().unwrap(),
        std::env::args().nth(6).unwrap().parse().unwrap(),
    );
    let (a, b) = (surface(ka, &g[..11]).unwrap(), surface(kb, &g[11..22]).unwrap());
    let c = crate::maths::p3(&g[22..]);
    let e = heartwood::math::Vec3::splat(g[25]);
    let r = heartwood::math::Aabb { min: c - e, max: c + e };
    println!("{a:?}\n{b:?}\nhalf {}", g[25]);
    let (x, y) = (g[26].min(g[27]), g[26].max(g[27]));
    if let heartwood::intersect::SurfacePair::Meets { curves, .. } =
        heartwood::intersect::intersect_surfaces(&a, &b, &r, 1e-7)
    {
        for c in &curves {
            let heartwood::geom::Curve::Section(s) = &c.curve else { continue };
            let (t0, t1) = (c.t0 + (c.t1 - c.t0) * x, c.t0 + (c.t1 - c.t0) * y);
            let bb = c.curve.bbox(t0, t1);
            println!(
                "curve {}..{} nodes {} piece {t0}..{t1} box {bb:?}",
                c.t0,
                c.t1,
                s.nodes.len()
            );
            let mut w = (0.0, 0.0);
            for i in 0..=2000 {
                let t = t0 + (t1 - t0) * i as f64 / 2000.0;
                let p = c.curve.eval(t);
                let d = (bb.min - p).max(p - bb.max).max_elem();
                if d > w.0 {
                    w = (d, t)
                }
            }
            let t = w.1;
            let p = c.curve.eval(t);
            let k = s.nodes.windows(2).find(|n| n[0].t <= t && t <= n[1].t);
            println!(
                "  out by {:e} at {t}: {p:?} rough {:?} off {:e} {:e} sin {:e}; between {:?}",
                w.0,
                s.rough(t).0,
                a.dist(p),
                b.dist(p),
                a.normal(p).cross(b.normal(p)).norm(),
                k.map(|n| (n[0].t, n[0].p, n[0].d, n[1].t, n[1].p, n[1].d))
            );
        }
    }
}
