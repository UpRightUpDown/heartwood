//! SolidCore baselines. `scbench CASE_PREFIX...` prints one JSON line per case; `scbench fuzz START`
//! prints one per C18 pair, read from the file named by HEARTWOOD_PAIRS.
use serde_json::{json, Value};
use solidcore::blend::fillet_executive::api::{chamfer_fillet, fillet_edges};
use solidcore::boolean::api_brep::{boolean_difference, boolean_intersection, boolean_lists, boolean_union};
use solidcore::geom::axis2_placement::Axis2Placement;
use solidcore::mass::integrator::properties::{brep_area, brep_volume_default};
use solidcore::offset::offset_executive::{OffsetOptions, ShellOptions};
use solidcore::offset::thin_features::shell_brep;
use solidcore::primitive::api_primitives::{create_box, create_cone, create_cylinder_on, create_sphere, create_torus};
use solidcore::topology::brep::p1::{edges, faces, vertices};
use solidcore::topology::brep::p3::brep_copy;
use solidcore::topology::brep::validation::{check_brep, CheckLevel};
use solidcore::topology::vertex;
use solidcore::{Brep, Kernel, Point3, Vec3};
use std::f64::consts::PI;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

type R<T> = Result<T, Box<dyn std::error::Error>>;
fn p(x: f64, y: f64, z: f64) -> Point3 { Point3::new(x, y, z) }
fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }

fn bx(k: &mut Kernel, a: [f64; 3], b: [f64; 3]) -> R<Brep> {
    Ok(create_box(k, p(a[0], a[1], a[2]), b[0] - a[0], b[1] - a[1], b[2] - a[2])?)
}
#[derive(Clone, Copy)]
enum Ax { X, Y, Z }
fn cyl(k: &mut Kernel, o: [f64; 3], r: f64, h: f64, a: Ax) -> R<Brep> {
    let (x, y) = match a {
        Ax::Z => (v(1., 0., 0.), v(0., 1., 0.)),
        Ax::X => (v(0., 1., 0.), v(0., 0., 1.)),
        Ax::Y => (v(0., 0., 1.), v(1., 0., 0.)),
    };
    Ok(create_cylinder_on(k, &Axis2Placement::new(p(o[0], o[1], o[2]), x, y), r, h)?)
}

fn describe(b: &Brep, row: &mut Value) -> R<()> {
    row["faces"] = json!(faces(b, None)?.len());
    row["edges"] = json!(edges(b, None)?.len());
    row["vertices"] = json!(vertices(b, None)?.len());
    let mut k = Kernel::default();
    let mut c = brep_copy(&mut k, b)?;
    match check_brep(&mut k, &mut c, CheckLevel::Level2) {
        Ok(x) => { row["valid"] = json!(x.is_valid()); if !x.is_valid() { row["check"] = json!(x.lines().iter().take(3).map(|l| format!("{l:?}")).collect::<Vec<_>>()); } }
        Err(e) => { row["valid"] = json!(false); row["check"] = json!(format!("{e}")); }
    }
    match brep_volume_default(&k, &mut c, 1e-7) { Ok(x) => row["volume"] = json!(x), Err(e) => row["volume_error"] = json!(format!("{e}")) }
    match brep_area(&k, &mut c, 1e-7) { Ok(x) => row["area"] = json!(x), Err(e) => row["area_error"] = json!(format!("{e}")) }
    Ok(())
}

struct Run { only: Vec<String> }
impl Run {
    fn wants(&self, name: &str) -> bool { self.only.is_empty() || self.only.iter().any(|o| name == o || name.starts_with(&format!("{o}/"))) }
    fn case<I>(&self, name: &str, exact: Option<f64>, setup: impl Fn(&mut Kernel) -> R<I>, op: impl Fn(&mut Kernel, I) -> R<Brep>) {
        if !self.wants(name) { return; }
        let got = catch_unwind(AssertUnwindSafe(|| -> R<(Vec<f64>, Brep)> {
            let once = || -> R<(f64, Brep)> {
                let mut k = Kernel::default();
                let i = setup(&mut k)?;
                let t = Instant::now();
                let b = op(&mut k, i)?;
                Ok((t.elapsed().as_secs_f64() * 1e3, b))
            };
            let (first, mut b) = once()?;
            if first > 20e3 { return Ok((vec![first], b)); }
            let (min_n, t0) = (if first > 3e3 { 3 } else { 5 }, Instant::now());
            let mut times = vec![];
            while times.len() < 200 && (times.len() < min_n || t0.elapsed().as_secs_f64() < 1.0) {
                let (t, x) = once()?;
                times.push(t);
                b = x;
            }
            Ok((times, b))
        }));
        let mut row = json!({"case": name, "exact": exact});
        match got {
            Ok(Ok((t, b))) => { row["times"] = json!(t); if let Err(e) = describe(&b, &mut row) { row["error"] = json!(format!("describe: {e}")); } }
            Ok(Err(e)) => row["error"] = json!(format!("{e}")),
            Err(e) => row["error"] = json!(format!("panic: {}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
        }
        println!("{row}");
    }
}

type Pair = (Brep, Vec<Brep>);
fn cut(k: &mut Kernel, (mut a, t): Pair) -> R<Brep> { for t in t { a = boolean_difference(k, a, t)?; } Ok(a) }
fn fuse(k: &mut Kernel, (mut a, t): Pair) -> R<Brep> { for t in t { a = boolean_union(k, a, t)?; } Ok(a) }
fn common(k: &mut Kernel, (mut a, t): Pair) -> R<Brep> { for t in t { a = boolean_intersection(k, a, t)?; } Ok(a) }
fn multi(k: &mut Kernel, (a, t): Pair) -> R<Brep> {
    let mut r = boolean_lists(k, &[a], &[], &t, &[], 3)?;
    if r.breps.len() != 1 { return Err(format!("boolean_lists returned {} bodies", r.breps.len()).into()); }
    Ok(r.breps.remove(0))
}
fn plate(k: &mut Kernel, n: usize) -> R<Pair> {
    let mut t = vec![];
    for i in 0..n { for j in 0..n { t.push(cyl(k, [10. * i as f64 + 5., 10. * j as f64 + 5., -1.], 3., 7., Ax::Z)?); } }
    Ok((bx(k, [0.; 3], [10. * n as f64, 10. * n as f64, 5.])?, t))
}
fn menger(level: u32) -> Vec<([f64; 3], [f64; 3])> {
    let mut out = vec![];
    for ax in 0..3 { for l in 1..=level {
        let (w, n) = (27. / 3f64.powi(l as i32), 3usize.pow(l - 1));
        for i in 0..n { for j in 0..n {
            if (0..l - 1).any(|k| (i / 3usize.pow(k)) % 3 == 1 && (j / 3usize.pow(k)) % 3 == 1) { continue; }
            let (a, b) = (3. * w * i as f64 + w, 3. * w * j as f64 + w);
            let (mut lo, mut hi) = (vec![a, b], vec![a + w, b + w]);
            lo.insert(ax, -1.); hi.insert(ax, 28.);
            out.push(([lo[0], lo[1], lo[2]], [hi[0], hi[1], hi[2]]));
        } }
    } }
    out
}
fn picked(b: &Brep, f: impl Fn(&[Point3]) -> bool) -> R<Vec<solidcore::topology::EdgeId>> {
    let mut out = vec![];
    for e in edges(b, None)? {
        let mut q = vec![];
        for x in vertex::edge_vertices(b, e)?.into_iter().flatten() { q.push(vertex::point(b, x)?); }
        if !q.is_empty() && f(&q) { out.push(e); }
    }
    Ok(out)
}
fn round(k: &mut Kernel, mut b: Brep, r: f64, f: impl Fn(&[Point3]) -> bool) -> R<Brep> {
    let e = picked(&b, f)?;
    fillet_edges(k, &mut b, &e, r, 1, 1, 1.0)?;
    Ok(b)
}
fn bracket(k: &mut Kernel) -> R<Brep> {
    let a = bx(k, [0.; 3], [40., 30., 8.])?;
    let b = bx(k, [0.; 3], [8., 30., 40.])?;
    Ok(boolean_union(k, a, b)?)
}
fn bracket1(k: &mut Kernel, b: Brep) -> R<Brep> {
    let near = |x: f64, z: f64| move |q: &[Point3]| q.len() == 2 && q.iter().all(|c| (c.x - x).abs() + (c.z - z).abs() < 1e-6);
    let b = round(k, b, 6., near(8., 8.))?;
    round(k, b, 14., near(0., 0.))
}

fn cases(r: &Run) {
    let one = |k: &mut Kernel, a: R<Brep>, b: R<Brep>| -> R<Pair> { let _ = k; Ok((a?, vec![b?])) };
    r.case("C1", Some(120000. - 2000. * PI), |k| { let a = bx(k, [0.; 3], [100., 60., 20.]); let b = cyl(k, [50., 30., -5.], 10., 30., Ax::Z); one(k, a, b) }, cut);
    r.case("C2", Some(1875.), |k| { let a = bx(k, [0.; 3], [10.; 3]); let b = bx(k, [5.; 3], [15.; 3]); one(k, a, b) }, fuse);
    r.case("C3", Some(5000.), |k| { let a = bx(k, [0.; 3], [20., 20., 10.]); let b = bx(k, [20., 5., 0.], [30., 15., 10.]); one(k, a, b) }, fuse);
    for n in [4usize, 10, 32] {
        let x = (n * n) as f64 * (500. - 45. * PI);
        r.case(&format!("C4/N{n}/seq"), Some(x), |k| plate(k, n), cut);
        r.case(&format!("C4/N{n}/multi"), Some(x), |k| plate(k, n), multi);
    }
    if r.wants("C5") {
        // The perforated plate is made once; each repeat cuts a copy of it.
        let made = (|| -> R<Brep> { let mut k = Kernel::default(); let q = plate(&mut k, 32)?; cut(&mut k, q) })();
        match made {
            Ok(b) => r.case("C5", Some(1024. * (500. - 45. * PI) - 5. * PI), |k| { let a = brep_copy(k, &b)?; Ok((a, vec![cyl(k, [10., 10., -1.], 1., 7., Ax::Z)?])) }, cut),
            Err(e) => println!("{}", json!({"case": "C5", "error": format!("plate: {e}")})),
        }
    }
    let cross = |k: &mut Kernel| { let a = cyl(k, [-15., 0., 0.], 5., 30., Ax::X); let b = cyl(k, [0., -15., 0.], 5., 30., Ax::Y); one(k, a, b) };
    r.case("C6/common", Some(2000. / 3.), cross, common);
    r.case("C6/fuse", Some(1500. * PI - 2000. / 3.), cross, fuse);
    r.case("C7", Some(1360. * PI - 269.3703275280591), |k| { let a = cyl(k, [0., 0., -20.], 5., 40., Ax::Z); let b = cyl(k, [-20., 0., 0.], 3., 40., Ax::X); one(k, a, b) }, fuse);
    let o = p(0., 0., 0.);
    r.case("C8/sphere-box", Some(3500. * PI / 3.), |k| { let a = Ok(create_sphere(k, o, 10.)?); let b = bx(k, [0.; 3], [20.; 3]); one(k, a, b) }, cut);
    r.case("C8/sphere+sphere", Some(8000. * PI / 3. - PI * 52. * 64. / 12.), |k| { let a = Ok(create_sphere(k, o, 10.)?); let b = Ok(create_sphere(k, p(12., 0., 0.), 10.)?); one(k, a, b) }, fuse);
    r.case("C8/cone-cylinder", Some(1040. * PI - 189.33893884021717), |k| { let a = Ok(create_cone(k, o, 10., 4., 20.)?); let b = cyl(k, [-15., 0., 8.], 2., 30., Ax::X); one(k, a, b) }, cut);
    r.case("C8/torus-box", Some(135. * PI * PI), |k| { let a = Ok(create_torus(k, o, 10., 3.)?); let b = bx(k, [0., 0., -5.], [20., 20., 5.]); one(k, a, b) }, cut);
    r.case("C8/torus*cylinder", Some(70.94385724803638), |k| { let a = Ok(create_torus(k, o, 10., 3.)?); let b = cyl(k, [10., 0., -5.], 2., 10., Ax::Z); one(k, a, b) }, common);
    for l in 1..=3 {
        let t = menger(l);
        let mk = |k: &mut Kernel| -> R<Pair> { let mut b = vec![]; for (a, c) in &t { b.push(bx(k, *a, *c)?); } Ok((bx(k, [0.; 3], [27.; 3])?, b)) };
        let x = Some(19683. * (20f64 / 27.).powi(l as i32));
        r.case(&format!("C9/L{l}/seq"), x, mk, cut);
        r.case(&format!("C9/L{l}/multi"), x, mk, multi);
    }
    let blk = |k: &mut Kernel| bx(k, [0.; 3], [20., 20., 10.]);
    let hole = 4000. - 250. * PI;
    r.case("C10/tangent-hole", Some(hole), |k| { let a = blk(k); let b = cyl(k, [5., 10., -1.], 5., 12., Ax::Z); one(k, a, b) }, cut);
    r.case("C10/tangent-boss", Some(4000. + 250. * PI), |k| { let a = blk(k); let b = cyl(k, [5., 10., 10.], 5., 10., Ax::Z); one(k, a, b) }, fuse);
    r.case("C10/cyl+cyl-tangent", Some(500. * PI), |k| { let a = cyl(k, [0.; 3], 5., 10., Ax::Z); let b = cyl(k, [10., 0., 0.], 5., 10., Ax::Z); one(k, a, b) }, fuse);
    r.case("C10/cyl-cyl-inner-tangent", Some(160. * PI), |k| { let a = cyl(k, [0.; 3], 5., 10., Ax::Z); let b = cyl(k, [2., 0., -1.], 3., 12., Ax::Z); one(k, a, b) }, cut);
    r.case("C10/coincident-wall", Some(hole), |k| { let a = blk(k)?; let h = cyl(k, [10., 10., 5.], 5., 6., Ax::Z)?; let a = Ok(boolean_difference(k, a, h)?); let b = cyl(k, [10., 10., -1.], 5., 7., Ax::Z); one(k, a, b) }, cut);
    r.case("C10/same-hole-again", Some(hole), |k| { let a = blk(k)?; let h = cyl(k, [10., 10., -1.], 5., 12., Ax::Z)?; let a = Ok(boolean_difference(k, a, h)?); let b = cyl(k, [10., 10., -1.], 5., 12., Ax::Z); one(k, a, b) }, cut);
    let block = |k: &mut Kernel| bx(k, [0.; 3], [40., 30., 20.]);
    let rounded = 34. * 24. * 14. + 6. * (34. * 24. + 24. * 14. + 14. * 34.) + 9. * PI * 72. + 36. * PI;
    r.case("C11/fillet-box12", Some(rounded), block, |k, b| round(k, b, 3., |_| true));
    r.case("C11/bracket-fillet1", Some(30. * (576. - 160. * (1. - PI / 4.))), bracket, bracket1);
    r.case("C11/bracket-fillet2", None, |k| { let b = bracket(k)?; bracket1(k, b) }, |k, b| round(k, b, 2., |q| q.iter().all(|c| c.y.abs() < 1e-9)));
    // chamfer_fillet takes the chord of the chamfer, so a setback of 3 is a chord of 3 sqrt 2.
    r.case("C11/chamfer-box12", Some(24000. - 18. * 72. - 162.), block, |k, mut b| { chamfer_fillet(k, &mut b, 3. * 2f64.sqrt())?; Ok(b) });
    r.case("C12", Some(7152.), block, |k, b| {
        let mut top = vec![];
        for f in faces(&b, None)? {
            let q = solidcore::topology::face::p4::vertices(&b, f, None, false, None)?;
            let mut all = !q.is_empty();
            for x in q { all &= (vertex::point(&b, x)?.z - 20.).abs() < 1e-9; }
            if all { top.push(f); }
        }
        let o = ShellOptions { offset: OffsetOptions { distance: -2., extend_convex_edges: true, merge_results: true }, create_offset_solid: true, merge_sheet_side_walls: true };
        Ok(shell_brep(k, &b, o, &top)?)
    });
    // C14: both boxes are made in a frame turned by sqrt(2) rad about (1, 2, 3).
    let (s, c) = 2f64.sqrt().sin_cos();
    let n = [1. / 14f64.sqrt(), 2. / 14f64.sqrt(), 3. / 14f64.sqrt()];
    let rot = |q: [f64; 3]| -> [f64; 3] {
        let d = n[0] * q[0] + n[1] * q[1] + n[2] * q[2];
        let w = [n[1] * q[2] - n[2] * q[1], n[2] * q[0] - n[0] * q[2], n[0] * q[1] - n[1] * q[0]];
        std::array::from_fn(|i| q[i] * c + w[i] * s + n[i] * d * (1. - c))
    };
    let tilted = |k: &mut Kernel, a: [f64; 3], b: [f64; 3]| -> R<Brep> {
        let (o, x, y) = (rot(a), rot([1., 0., 0.]), rot([0., 1., 0.]));
        placed(k, &Axis2Placement::new(p(o[0], o[1], o[2]), v(x[0], x[1], x[2]), v(y[0], y[1], y[2])), "box", &[b[0] - a[0], b[1] - a[1], b[2] - a[2]])
    };
    for (d, l) in [(1e-9, "1e-09"), (1e-7, "1e-07"), (1e-5, "1e-05"), (1e-3, "1e-03")] {
        for (name, a, b, x) in [("gap", [2., 2., 10. + d], [8., 8., 16. + d], 1216.), ("overlap", [2., 2., 10. - d], [8., 8., 16.], 1216.), ("step", [5., 0., 0.], [15., 10., 10. + d], 1500. + 100. * d)] {
            r.case(&format!("C14/{name}/{l}"), Some(x), |k| { let q = tilted(k, [0.; 3], [10.; 3]); let w = tilted(k, a, b); one(k, q, w) }, fuse);
        }
    }
}

/// A primitive in a frame: the box corner, or the centre of the base or of the solid, at its origin.
fn placed(k: &mut Kernel, f: &Axis2Placement, kind: &str, d: &[f64]) -> R<Brep> {
    use solidcore::primitive::primitive_creation::PrimitiveCreation;
    let mut b = solidcore::topology::brep::p3::new_brep(k, solidcore::geom::tol::USE_DEFAULT, solidcore::geom::tol::USE_DEFAULT)?;
    let mut c = PrimitiveCreation::new(b.infinite_region(), 0, true);
    match kind {
        "box" => c.create_box(k, &mut b, d[0], d[1], d[2], f)?,
        "cylinder" => return Ok(create_cylinder_on(k, f, d[0], d[1])?),
        "cone" => c.create_cone(k, &mut b, d[2], d[0], d[1], f)?,
        "sphere" => c.create_sphere(k, &mut b, d[0], f)?,
        _ => c.create_torus(k, &mut b, d[0], d[1], f)?,
    }
    b.refresh_cached_topology();
    Ok(b)
}
fn fuzz(start: usize) -> R<()> {
    let pairs: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("HEARTWOOD_PAIRS")?)?)?;
    let make = |k: &mut Kernel, s: &Value| -> R<Brep> {
        let f = |x: &Value| x.as_f64().unwrap_or(f64::NAN);
        let d: Vec<f64> = s["dims"].as_array().ok_or("dims")?.iter().map(f).collect();
        let m = |r: usize, c: usize| f(&s["rot"][r][c]);
        let a = Axis2Placement::new(p(f(&s["t"][0]), f(&s["t"][1]), f(&s["t"][2])), v(m(0, 0), m(1, 0), m(2, 0)), v(m(0, 1), m(1, 1), m(2, 1)));
        placed(k, &a, s["kind"].as_str().ok_or("kind")?, &d)
    };
    for q in pairs.as_array().ok_or("pairs")?.iter().skip(start) {
        let mut row = json!({"id": q["id"]});
        let got = catch_unwind(AssertUnwindSafe(|| -> R<()> {
            for (key, side) in [("va", "a"), ("vb", "b")] {
                let mut k = Kernel::default();
                let mut b = make(&mut k, &q[side])?;
                row[key] = json!(brep_volume_default(&k, &mut b, 1e-7)?);
            }
            for name in ["fuse", "common", "cut"] {
                let mut k = Kernel::default();
                let (a, b) = (make(&mut k, &q["a"])?, make(&mut k, &q["b"])?);
                let t = Instant::now();
                let x = match name { "fuse" => boolean_union(&mut k, a, b), "common" => boolean_intersection(&mut k, a, b), _ => boolean_difference(&mut k, a, b) };
                row[format!("{name}_ms")] = json!(t.elapsed().as_secs_f64() * 1e3);
                let mut x = x.map_err(|e| format!("{name}: {e}"))?;
                if faces(&x, None)?.is_empty() { row[name] = json!(0.0); row[format!("{name}_valid")] = json!(true); continue; }
                row[name] = json!(brep_volume_default(&k, &mut x, 1e-7).map_err(|e| format!("{name} volume: {e}"))?);
                row[format!("{name}_valid")] = json!(check_brep(&mut k, &mut x, CheckLevel::Level2).map(|c| c.is_valid()).unwrap_or(false));
            }
            Ok(())
        }));
        match got { Ok(Ok(())) => {} Ok(Err(e)) => row["error"] = json!(format!("{e}")), Err(_) => row["error"] = json!("panic") }
        println!("{row}");
    }
    Ok(())
}

fn main() -> R<()> {
    std::panic::set_hook(Box::new(|_| {}));
    let a: Vec<String> = std::env::args().skip(1).collect();
    let work = move || -> Result<(), String> {
        if a.first().is_some_and(|x| x == "fuzz") { return fuzz(a[1].parse().map_err(|_| "START")?).map_err(|e| e.to_string()); }
        cases(&Run { only: a });
        Ok(())
    };
    // SolidCore asks its callers for a stack of 8 MiB; this gives it 256.
    std::thread::Builder::new().stack_size(256 << 20).spawn(work)?.join().map_err(|_| "worker died")?.map_err(Into::into)
}
