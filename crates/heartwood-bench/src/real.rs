//! Runs one STEP file through many functions of the kernel, for `bench/real`.
//!
//! ```text
//! heartwood-bench real FILE [--most N | --pick 0,3] [--skip 0/mesh,1/drill] [--only 0/drill]
//! ```
//!
//! It prints a line of JSON for each step, with numbers and the texts of errors. It does
//! not say what is right: `bench/real/judge.py` does, with the numbers of OpenCASCADE
//! beside these. A line `{"start": ..}` comes before each step. When the process is
//! stopped there, the caller knows which step it was, and starts the program again with
//! that step in `--skip`.
//!
//! Every solid of the file is checked and measured. The `N` solids with the most faces go
//! through all other steps, 2 by default.

use crate::mem;
use heartwood::audit::AuditFailure;
use heartwood::boolean::{BooleanError, intersect, subtract, union};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::surfaces::{SurfacePair, intersect_surfaces};
use heartwood::math::vec::vec3;
use heartwood::math::{Aabb, Frame, Transform, Vec3, atan2};
use heartwood::mesh::{Mesh, MeshOptions, mesh};
use heartwood::topo::{CheckError, FaceId};
use heartwood::{Body, TOL, audit, mass, primitives, relate, save, topo};
use heartwood_step::{ReadOptions, WriteOptions, read_assembly};
use serde_json::{Map, Value, json};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook};
use std::sync::Mutex;
use std::time::Instant;

/// What the last panic said, and where.
static PANIC: Mutex<String> = Mutex::new(String::new());

/// The steps that the caller left out.
struct Plan {
    skip: Vec<String>,
    only: Vec<String>,
}

fn say(line: Value) {
    let mut out = std::io::stdout().lock();
    // The caller has gone away when this fails, and then nobody needs the rest.
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        std::process::exit(1);
    }
}

/// Runs something that may panic.
fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f))
        .map_err(|_| std::mem::take(&mut *PANIC.lock().unwrap_or_else(|e| e.into_inner())))
}

impl Plan {
    fn wants(&self, key: &str) -> bool {
        let has = |l: &[String]| l.iter().any(|x| x == key);
        !has(&self.skip) && (self.only.is_empty() || has(&self.only))
    }

    /// Times `work`, and then lets `look` measure what came out of it. The time and the
    /// memory are those of `work` alone. The result goes back to the caller when there
    /// is one.
    fn step<T>(
        &self,
        key: &str,
        work: impl FnOnce() -> Result<T, String>,
        look: impl FnOnce(&T, &mut Map<String, Value>),
    ) -> Option<T> {
        if !self.wants(key) {
            return None;
        }
        say(json!({ "start": key }));
        let mut line = Map::new();
        line.insert("step".into(), key.into());
        let clock = Instant::now();
        let (memory, made) = mem::count(|| guard(work));
        let seconds = clock.elapsed().as_secs_f64();
        line.insert("s".into(), json!(seconds));
        line.insert("mem".into(), json!(memory.peak));
        let out = match made {
            Ok(Ok(x)) => {
                // Someone who watches the clock should know that the step itself is over.
                say(json!({ "start": format!("{key}:look"), "s": seconds, "mem": memory.peak }));
                if let Err(text) = guard(|| look(&x, &mut line)) {
                    line.insert("look_panic".into(), text.into());
                }
                Some(x)
            }
            Ok(Err(text)) => {
                line.insert("refused".into(), text.into());
                None
            }
            Err(text) => {
                line.insert("panic".into(), text.into());
                None
            }
        };
        say(Value::Object(line));
        out
    }
}

fn point(p: Vec3) -> Value {
    json!([p.x, p.y, p.z])
}

/// How the results of a solid are judged.
#[derive(Clone, Copy)]
struct Rules {
    /// The gap that the checker accepts.
    tol: f64,
    /// Whether results are audited. Only when the audit of the solid itself was quick, as
    /// there is no way to stop it.
    audit: bool,
}

/// Measures a body that an operation made, and lets both judges of the kernel look at it.
fn facts(b: &Body, Rules { tol, audit }: Rules) -> Value {
    let m = mass::mass(b);
    let mut out = Map::new();
    out.insert("volume".into(), json!(m.volume));
    out.insert("area".into(), json!(m.area));
    out.insert("faces".into(), json!(b.face_count()));
    if let Err(e) = topo::check(b, tol) {
        out.insert("check".into(), format!("{e}{}", between(b, &e)).into());
    }
    out.insert("audited".into(), json!(audit));
    if audit && let Err(e) = audited(b) {
        out.insert("audit".into(), e.into());
    }
    Value::Object(out)
}

/// How often the triangles of some faces wrap around a point.
fn turns(m: &Mesh, p: Vec3, of: impl Fn(FaceId) -> bool) -> f64 {
    let mut sum = 0.0;
    for (t, _) in m.face_of_triangle.iter().enumerate().filter(|f| of(*f.1)) {
        let [x, y, z] = m.corners(t).map(|q| q - p);
        let (i, j, k) = (x.norm(), y.norm(), z.norm());
        let near = i * j * k + x.dot(y) * k + y.dot(z) * i + z.dot(x) * j;
        sum += 2.0 * atan2(x.dot(y.cross(z)), near);
    }
    sum / (4.0 * std::f64::consts::PI)
}

/// The auditor, and where it counts how often a body wraps around a point, also what the
/// triangles say about the same place. The auditor sends one ray through each face, and one
/// wrong answer changes its count by a whole number. The triangles need no ray.
fn audited(b: &Body) -> Result<(), String> {
    let Err(e) = audit::audit_body(b) else { return Ok(()) };
    let fine = || mesh(b, &MeshOptions { chord: 1e-4 * b.bbox().diagonal(), angle: 0.2 });
    let agree = match &e {
        AuditFailure::Winding { p, .. } => {
            let m = fine();
            let n = turns(&m, *p, |_| true);
            m.is_closed().then(|| !(-0.5..1.5).contains(&n))
        }
        AuditFailure::InsideOutShell(first, volume) => {
            let m = fine();
            let shells = b.shells();
            let shell = shells.iter().find(|s| s.contains(first));
            let own = |f: FaceId| shell.is_some_and(|s| s.contains(&f));
            // The middle of its largest triangle: other shells may touch this one elsewhere.
            let size = |t: usize| {
                let [x, y, z] = m.corners(t);
                (y - x).cross(z - x).norm()
            };
            let largest = (0..m.triangles.len())
                .filter(|&t| own(m.face_of_triangle[t]))
                .max_by(|&x, &y| size(x).total_cmp(&size(y)));
            largest.filter(|_| m.is_closed()).map(|t| {
                let [x, y, z] = m.corners(t);
                let inside = turns(&m, (x + y + z) / 3.0, |f| !own(f)) > 0.5;
                inside == (*volume > 0.0)
            })
        }
        _ => return Err(e.to_string()),
    };
    let told = match agree {
        Some(true) => "and the triangles say the same",
        Some(false) => "but the triangles find nothing wrong there",
        None => "and the triangles do not tell",
    };
    Err(format!("{e}, {told}"))
}

/// The first two surfaces whose curves the kernel cannot find.
fn unknown_pair(a: &Body, b: &Body) -> Option<String> {
    let boxes: Vec<_> = b.faces().map(|(g, y)| (y, b.face_bbox(g).grow(TOL))).collect();
    for (f, x) in a.faces() {
        let near = a.face_bbox(f).grow(TOL);
        for (y, other) in &boxes {
            if near.overlaps(other) {
                let region = near.intersection(*other);
                let met = intersect_surfaces(&x.surface, &y.surface, &region, TOL);
                if matches!(met, SurfacePair::Unknown) {
                    let mut names = [surface_name(&x.surface), surface_name(&y.surface)];
                    names.sort();
                    return Some(format!("{} and {}", names[0], names[1]));
                }
            }
        }
    }
    None
}

/// An operation on two bodies, with its name.
type Operation = (&'static str, fn(&Body, &Body) -> Result<Body, BooleanError>);

/// The text of an error also names the surfaces behind it.
fn combine(a: &Body, b: &Body, (what, operation): Operation) -> Result<Body, String> {
    let clock = Instant::now();
    operation(a, b).map_err(|e| {
        let kinds = match &e {
            // The search goes over all pairs again, so it is only made when it is quick.
            BooleanError::Surfaces if clock.elapsed().as_secs_f64() < 3.0 => {
                unknown_pair(a, b).unwrap_or("no pair of surfaces".into())
            }
            // The error does not say to which of the two bodies the face belongs.
            BooleanError::Trace(f) | BooleanError::Labels(f) | BooleanError::Regions(f) => {
                let of =
                    |b: &Body| b.faces().find(|x| x.0 == *f).map(|x| surface_name(&x.1.surface));
                let mut names: Vec<_> = [of(a), of(b)].into_iter().flatten().collect();
                names.sort();
                names.dedup();
                names.join(" or ")
            }
            _ => return format!("{what}: {e}"),
        };
        format!("{what}: {e} [{kinds}]")
    })
}

const UNION: Operation = ("union", union);
const SUBTRACT: Operation = ("subtract", subtract);
const INTERSECT: Operation = ("intersect", intersect);

/// The area that a plane cuts out of a mesh.
fn slice(m: &Mesh, o: Vec3, n: Vec3) -> f64 {
    let mut twice = 0.0;
    for t in 0..m.triangles.len() {
        let c = m.corners(t).map(|p| p - o);
        let h = c.map(|p| p.dot(n));
        // The end where the border of the triangle goes up through the plane, and the
        // one where it comes down.
        let mut ends = [None; 2];
        for i in 0..3 {
            let j = (i + 1) % 3;
            if (h[i] > 0.0) != (h[j] > 0.0) {
                ends[(h[i] > 0.0) as usize] = Some(c[i].lerp(c[j], h[i] / (h[i] - h[j])));
            }
        }
        if let [Some(up), Some(down)] = ends {
            twice += up.cross(down).dot(n);
        }
    }
    (0.5 * twice).abs()
}

/// The axes of the world, from the longest side of the box to the shortest.
fn axes(size: Vec3) -> [Vec3; 3] {
    let mut all = [(size.x, Vec3::X), (size.y, Vec3::Y), (size.z, Vec3::Z)];
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.map(|a| a.1)
}

/// The same body without what the kernel has worked out about it so far. Reading a file
/// already measures the solids, so a time would be too short without this.
fn cold(b: &Body) -> Body {
    b.transformed(&Transform::IDENTITY)
}

fn surface_name(s: &Surface) -> &'static str {
    match s {
        Surface::Plane(_) => "plane",
        Surface::Cylinder { .. } => "cylinder",
        Surface::Cone { .. } => "cone",
        Surface::Sphere { .. } => "sphere",
        Surface::Torus { .. } => "torus",
        Surface::Nurbs(_) => "free-form",
    }
}

/// What kind of edge the checker complains about, and between which faces it lies.
fn between(b: &Body, e: &CheckError) -> String {
    let (CheckError::EdgeOffFace(id, ..) | CheckError::VertexOffEdge(id, _)) = e else {
        return String::new();
    };
    let edge = b.edge(*id);
    let curve = match edge.geom.curve {
        Curve::Line { .. } => "line",
        Curve::Circle { .. } => "circle",
        Curve::Ellipse { .. } => "ellipse",
        Curve::Parabola { .. } => "parabola",
        Curve::Hyperbola { .. } => "hyperbola",
        Curve::Section(_) => "section",
        Curve::Nurbs(_) => "spline",
    };
    let mut sides: Vec<_> =
        edge.uses.iter().map(|u| surface_name(&b.face(u.face).surface)).collect();
    sides.sort();
    format!(" [{curve} between {}]", sides.join(" and "))
}

fn kinds(b: &Body) -> Value {
    let mut n = [0; 6];
    for (_, f) in b.faces() {
        let k = match f.surface {
            Surface::Plane(_) => 0,
            Surface::Cylinder { .. } => 1,
            Surface::Cone { .. } => 2,
            Surface::Sphere { .. } => 3,
            Surface::Torus { .. } => 4,
            Surface::Nurbs(_) => 5,
        };
        n[k] += 1;
    }
    json!(n)
}

/// The steps that every solid goes through. Returns whether the audit was quick.
fn measure(plan: &Plan, i: usize, b: &Body, off: f64, tol: f64) -> bool {
    let bb = b.bbox();
    say(json!({
        "solid": i, "faces": b.face_count(), "edges": b.edge_count(), "kinds": kinds(b),
        "off": off, "box": [point(bb.min), point(bb.max)],
    }));
    let key = |s: &str| format!("{i}/{s}");
    let fresh = cold(b);
    plan.step(
        &key("check"),
        || topo::check(&fresh, tol).map_err(|e| format!("{e}{}", between(&fresh, &e))),
        |_, _| (),
    );
    let fresh = cold(b);
    plan.step(
        &key("mass"),
        || Ok(mass::mass(&fresh)),
        |m, l| {
            l.insert("volume".into(), json!(m.volume));
            l.insert("area".into(), json!(m.area));
            l.insert("centroid".into(), point(m.centroid));
            l.insert("error".into(), json!(m.error));
        },
    );
    let clock = Instant::now();
    plan.step(&key("audit"), || audited(b), |_, _| ());
    plan.wants(&key("audit")) && clock.elapsed().as_secs_f64() < 1.5
}

/// The steps for a few solids of each file.
fn work(plan: &Plan, i: usize, b: &Body, rules: Rules) {
    let key = |s: &str| format!("{i}/{s}");
    let bb: Aabb = b.bbox();
    let (size, mid, diagonal) = (bb.size(), bb.center(), bb.diagonal());
    let [long, middle, short] = axes(size);
    let half = |a: Vec3| 0.5 * size.dot(a);

    let mut fine = None;
    // Very small triangles, to settle a dispute with another kernel. Only on request.
    let tie = plan.only.contains(&key("tie")).then_some(("tie", 1e-5, 0.1));
    for (name, part, angle) in [("mesh", 1e-3, 0.5), ("fine", 1e-4, 0.5)].into_iter().chain(tie) {
        let opt = MeshOptions { chord: part * diagonal, angle };
        let fresh = cold(b);
        let made = plan.step(
            &key(name),
            || Ok(mesh(&fresh, &opt)),
            |m, l| {
                l.insert("chord".into(), json!(opt.chord));
                l.insert("closed".into(), json!(m.is_closed()));
                l.insert("bad".into(), json!(m.bad_faces.len()));
                l.insert("triangles".into(), json!(m.triangles.len()));
                l.insert("volume".into(), json!(m.volume()));
                l.insert("area".into(), json!(m.area()));
            },
        );
        fine = made.or(fine);
    }

    plan.step(
        &key("save"),
        || {
            let bytes = save::Writer::new().add(b, "");
            let back = save::read(&bytes).and_then(|s| s.body(0)).map_err(|e| e.to_string())?;
            Ok((bytes, back))
        },
        |(bytes, back), l| {
            l.insert("bytes".into(), json!(bytes.len()));
            l.insert("same".into(), json!(save::Writer::new().add(back, "") == *bytes));
            l.insert("of".into(), facts(back, rules));
        },
    );

    plan.step(
        &key("step"),
        || {
            let mut file = Vec::new();
            let opt =
                WriteOptions { time: Some("2026-01-01T00:00:00".into()), ..Default::default() };
            heartwood_step::write(&[b], &opt, &mut file).map_err(|e| format!("write: {e}"))?;
            let got = read_assembly(&file, &ReadOptions { check: false });
            got.map_err(|e| format!("read: {e}")).map(|r| (file.len(), r.0, r.1))
        },
        |(bytes, back, warnings), l| {
            l.insert("bytes".into(), json!(bytes));
            l.insert("solids".into(), json!(back.solids.len()));
            let texts: Vec<_> = warnings.iter().take(3).map(|w| &w.message).collect();
            l.insert("warnings".into(), json!(texts));
            if let Some(s) = back.solids.first() {
                l.insert("off".into(), json!(s.tolerance));
                l.insert(
                    "of".into(),
                    facts(&s.body, Rules { tol: s.tolerance.max(rules.tol), ..rules }),
                );
            }
        },
    );

    let turn = Transform::rotate(vec3(10.0, -20.0, 30.0), vec3(1.0, 2.0, 3.0), 1.0);
    plan.step(
        &key("turn"),
        || Ok(b.transformed(&turn)),
        |t, l| {
            l.insert("of".into(), facts(t, rules));
        },
    );

    plan.step(
        &key("section"),
        || relate::section(b, mid, long).map_err(|e| e.to_string()),
        |s, l| {
            l.insert("area".into(), json!(s.area()));
            l.insert("outlines".into(), json!(s.outlines.len()));
            // A plane along a flat face gives another area on each of its sides.
            if let Some(m) = &fine {
                let near = [-1e-5, 0.0, 1e-5].map(|d| slice(m, mid + long * (d * diagonal), long));
                l.insert("slices".into(), json!(near));
            }
        },
    );

    let beside = b.transformed(&Transform::translate(Vec3::X * (size.x + 0.05 * diagonal)));
    plan.step(
        &key("distance"),
        || relate::distance(b, &beside).map_err(|e| e.to_string()),
        |d, l| {
            l.insert("dist".into(), json!(d.dist));
            l.insert("p".into(), json!([point(d.p[0]), point(d.p[1])]));
        },
    );

    // A box that holds one half of the solid.
    let reach = vec3(1.0, 1.0, 1.0) * (0.1 * diagonal);
    let low = bb.min - reach;
    let high = bb.max + reach - middle * (half(middle) + 0.1 * diagonal);
    let tool = primitives::block_between(low, high);
    let halves = plan.step(
        &key("halves"),
        || {
            let one = combine(b, &tool, INTERSECT)?;
            Ok([one, combine(b, &tool, SUBTRACT)?])
        },
        |h, l| {
            l.insert("of".into(), json!([facts(&h[0], rules), facts(&h[1], rules)]));
        },
    );
    if let Some([one, two]) = halves {
        plan.step(
            &key("join"),
            || combine(&one, &two, UNION),
            |u, l| {
                l.insert("of".into(), facts(u, rules));
            },
        );
    }

    // A rod through the middle, along the shortest side.
    let r = 0.3 * half(middle);
    let from = mid - short * (1.2 * half(short) + 0.01 * diagonal);
    let rod = primitives::cylinder(
        &Frame::from_z(from, short),
        r,
        2.0 * (1.2 * half(short) + 0.01 * diagonal),
    );
    let slid = Transform::translate(long * (0.2 * half(long)));
    let shifted = Transform::translate(vec3(0.031, 0.017, 0.043) * diagonal);
    let tools =
        [("drill", rod), ("slide", b.transformed(&slid)), ("shift", b.transformed(&shifted))];
    for (name, tool) in &tools {
        plan.step(
            &key(name),
            || {
                let rest = combine(b, tool, SUBTRACT)?;
                Ok([rest, combine(b, tool, INTERSECT)?])
            },
            |h, l| {
                l.insert("of".into(), json!([facts(&h[0], rules), facts(&h[1], rules)]));
            },
        );
    }
}

pub fn run(args: &[String]) {
    set_hook(Box::new(|info| {
        let what = info.payload();
        let what = what
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| what.downcast_ref::<&str>().map(|s| s.to_string()));
        let place = info.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        let text = format!("{} at {place}", what.unwrap_or_default());
        *PANIC.lock().unwrap_or_else(|e| e.into_inner()) = text;
    }));
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let list =
        |name: &str| after(name).map_or(Vec::new(), |l| l.split(',').map(String::from).collect());
    let plan = Plan { skip: list("--skip"), only: list("--only") };
    let most = after("--most").map_or(2, |n| n.parse().expect("number of solids"));
    let data = std::fs::read(&args[0]).expect("a file that can be read");

    // Reading is not optional, because everything else needs it.
    let read = Plan { skip: Vec::new(), only: Vec::new() };
    let made = read.step(
        "read",
        || read_assembly(&data, &ReadOptions { check: false }).map_err(|e| e.to_string()),
        |(a, warnings), l| {
            l.insert("solids".into(), json!(a.solids.len()));
            l.insert("placed".into(), json!(a.count()));
            // The judge counts the solids that were left out, so it gets all of these.
            let (left, rest): (Vec<_>, Vec<_>) =
                warnings.iter().partition(|w| w.message.contains("was left out"));
            let texts: Vec<_> = left
                .into_iter()
                .chain(rest.into_iter().take(20))
                .map(|w| json!([format!("{:?}", w.kind), w.message]))
                .collect();
            l.insert("warnings".into(), json!(texts));
            l.insert("warned".into(), json!(warnings.len()));
        },
    );
    let Some((assembly, _)) = made else { return };

    // Every solid once, in the first of its places.
    let mut seen = vec![false; assembly.solids.len()];
    let mut solids = Vec::new();
    for p in assembly.placed() {
        if !std::mem::replace(&mut seen[p.solid], true) {
            let off = assembly.tolerance(&p);
            solids.push((assembly.body(&p), off, off.max(1e-6)));
        }
    }
    let each = solids.iter().enumerate();
    let quick: Vec<bool> =
        each.map(|(i, (b, off, tol))| measure(&plan, i, b, *off, *tol)).collect();
    let mut order: Vec<usize> = (0..solids.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(solids[i].0.face_count()), i));
    let picked: Vec<usize> =
        list("--pick").iter().map(|i| i.parse().expect("number of a solid")).collect();
    if !picked.is_empty() {
        order.retain(|i| picked.contains(i));
    }
    for &i in order.iter().take(most) {
        let (b, _, tol) = &solids[i];
        if !b.is_empty() {
            work(&plan, i, b, Rules { tol: *tol, audit: quick[i] });
        }
    }
    say(json!({ "end": true }));
}
