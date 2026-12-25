//! Rows of kernel operations. Every byte string is a script.
//!
//! A script works on up to six bodies and three profiles. The result of every step
//! has to pass `check` and `audit`, or be a typed error.

use crate::bytes::Source;
use crate::findings::{note, report, show, watch};
use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean, subtract_all, union_all};
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface, Spacing};
use heartwood::math::vec::vec3;
use heartwood::math::{Transform, Vec2, Vec3};
use heartwood::mesh::{MeshOptions, edge_line};
use heartwood::relate::{Clash, Group, clash, closer_than, distance, section, split};
use heartwood::sweep::{self, Draw, Path, Profile, Turn};
use heartwood::topo::{Body, check};
use heartwood::{Placed, REACH, TOL, convert, mass, primitives, query, save};
use std::collections::BTreeSet;
use std::fmt::Debug;

/// Larger bodies would take most of the time.
const MOST_FACES: usize = 40;
const STEPS: usize = 16;

struct State<'a> {
    data: &'a [u8],
    s: Source<'a>,
    bodies: Vec<Body>,
    profiles: Vec<Profile>,
}

/// Whether to audit a body. An audit of free-form faces takes seconds, so only one input
/// in eight gets it.
///
/// A body that is smaller than a hundred tolerances is too small for the audit, whose
/// numbers are relative to the size but whose points are rounded like the coordinates.
fn affordable(data: &[u8], bodies: &[&Body]) -> bool {
    if bodies.iter().any(|b| !b.is_empty() && b.bbox().diagonal() < 1e-5) {
        return false;
    }
    let free = bodies.iter().flat_map(|b| b.faces()).any(|f| f.1.surface.free().is_some());
    !free || data.iter().fold(0u8, |h, b| h.wrapping_mul(31) ^ b).is_multiple_of(8)
}

/// Prints the numbers of a step, for making a test of it.
fn say(text: std::fmt::Arguments) {
    if show() {
        eprintln!("{text}");
    }
}

/// The name of an error without its numbers.
fn variant(e: &impl Debug) -> String {
    format!("{e:?}").split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string()
}

/// The kinds of surfaces of some bodies, which tell causes apart.
fn kinds(bodies: &[&Body]) -> String {
    let all: BTreeSet<String> =
        bodies.iter().flat_map(|b| b.faces()).map(|f| variant(&f.1.surface)).collect();
    all.into_iter().collect::<Vec<_>>().join(" ")
}

/// Parts very far from each other. Their volumes are measured from one point and lose
/// their digits, which `found_by_fuzzing.rs` has a test for, so they are not compared.
fn spread(b: &Body) -> bool {
    b.bbox().diagonal() > 1e4
        && b.faces().any(|f| b.face_bbox(f.0).diagonal() < 1e-3 * b.bbox().diagonal())
}

pub fn run(data: &[u8]) {
    let mut st = State { data, s: Source::new(data), bodies: Vec::new(), profiles: Vec::new() };
    for _ in 0..STEPS {
        if st.s.is_empty() {
            break;
        }
        st.step();
    }
}

impl State<'_> {
    fn step(&mut self) {
        let op = self.s.byte() % 36;
        if show() {
            eprintln!("operation {op}, {} bodies", self.bodies.len());
        }
        match op {
            0..=5 => self.primitive(op),
            6 | 7 => self.profile(),
            8..=10 => self.sweep(op),
            11..=17 => self.boolean(op),
            18 => self.many(),
            19 | 20 => self.moved(),
            21 => self.free(),
            22 | 23 => self.mesh(),
            24 | 25 => self.queries(),
            26 => self.section(),
            27 => self.split(),
            28 | 29 => self.distance(),
            30 => self.group(),
            31 => self.saved(),
            32 => self.slab(),
            33 => self.curves(),
            34 => self.many_questions(),
            _ => self.copies(),
        }
    }

    fn pick(&mut self) -> Option<Body> {
        let i = self.s.below(self.bodies.len());
        // Usually the newest body.
        let n = self.bodies.len();
        self.bodies.get(n.checked_sub(1 + i)?).cloned()
    }

    fn fault(&self, cause: &str, text: &str) {
        report(self.data, cause, text);
    }

    /// Checks a new body and keeps it when it is sound.
    fn keep(&mut self, what: &str, b: Body) -> bool {
        if !self.sound(what, &b) {
            return false;
        }
        if !b.is_empty() && b.face_count() <= MOST_FACES {
            if self.bodies.len() == 6 {
                self.bodies.remove(0);
            }
            self.bodies.push(b);
        }
        true
    }
    fn sound(&self, what: &str, b: &Body) -> bool {
        if show() {
            eprintln!("{what} gave {} faces in {:?}", b.face_count(), b.bbox());
        }
        if !b.is_empty() && !(b.bbox().max_abs() <= REACH) {
            // Beyond this nothing is promised.
            return false;
        }
        match watch(self.data, &format!("check after {what}"), || check(b, 1e-6)) {
            Some(Ok(())) => {}
            Some(Err(e)) => {
                self.fault(
                    &format!(
                        "{what} gives a body that check refuses {} {}",
                        variant(&e),
                        kinds(&[b])
                    ),
                    &e.to_string(),
                );
                return false;
            }
            None => return false,
        }
        // The audit of free-form faces takes most of the time, and `free` compares volumes.
        if b.face_count() > MOST_FACES
            || what == "to_nurbs"
            || spread(b)
            || !affordable(self.data, &[b])
        {
            return true;
        }
        match watch(self.data, &format!("audit after {what}"), || audit_body(b)) {
            Some(Ok(())) => true,
            Some(Err(e)) => {
                self.fault(
                    &format!(
                        "{what} gives a body that audit refuses {} {}",
                        variant(&e),
                        kinds(&[b])
                    ),
                    &e.to_string(),
                );
                false
            }
            None => false,
        }
    }
    /// Notes a typed error when all numbers were ordinary.
    fn refused(&self, what: &str, e: &(impl Debug + std::fmt::Display)) {
        if show() {
            eprintln!("{what} refused: {e}");
        }
        if self.s.ordinary {
            note(self.data, &format!("{what} refused {}", variant(e)), &e.to_string());
        }
    }

    fn primitive(&mut self, op: u8) {
        let f = self.s.frame();
        let s = &mut self.s;
        let sizes = [s.size(), s.size(), s.size()];
        let [a, b, c] = sizes;
        if show() {
            eprintln!("{op}: {f:?} {sizes:?}");
        }
        let (what, make): (_, Box<dyn FnOnce() -> Body>) = match op {
            0 | 1 => ("block", Box::new(move || primitives::block(&f, vec3(a, b, c)))),
            2 => ("cylinder", Box::new(move || primitives::cylinder(&f, a, b))),
            3 => {
                let c = if s.flag() { 0.0 } else { c };
                ("cone", Box::new(move || primitives::cone(&f, a, c, b)))
            }
            4 => ("sphere", Box::new(move || primitives::sphere(&f, a))),
            _ => {
                let (big, small) = (a.max(b), a.min(b));
                // The two radii have to differ by more than rounding and the tolerance.
                let big = if big - small > 2.0 * TOL { big } else { big + small };
                ("torus", Box::new(move || primitives::torus(&f, big, small)))
            }
        };
        if let Some(b) = watch(self.data, what, make) {
            self.keep(what, b);
        }
    }

    fn profile(&mut self) {
        let f = self.s.frame();
        let mut d = Profile::on(f);
        let s = &mut self.s;
        let wires = 1 + s.below(3);
        let built = watch(self.data, "draw a profile", || {
            for _ in 0..wires {
                draw(&mut d, s);
            }
            d.build()
        });
        if show() {
            eprintln!("profile on {f:?}: {built:?}");
        }
        match built {
            Some(Ok(p)) => {
                let area = watch(self.data, "area of a profile", || p.area());
                if area.is_some_and(|a| !(a > 0.0)) {
                    self.fault("profile without a positive area", &format!("{area:?}"));
                }
                if self.profiles.len() == 3 {
                    self.profiles.remove(0);
                }
                self.profiles.push(p);
            }
            Some(Err(e)) if show() => eprintln!("profile refused: {e}"),
            _ => {}
        }
    }

    fn sweep(&mut self, op: u8) {
        let Some(p) = self.profiles.last().cloned() else { return self.profile() };
        let data = self.data;
        let (f, s) = (*p.frame(), &mut self.s);
        let kind = s.below(5);
        let (what, got) = match (op, kind) {
            (8, 0) => {
                let v = f.dir_to_world(vec3(s.any(), s.any(), s.any()));
                say(format_args!("along {v:?}"));
                ("extrude", watch(data, "extrude", || sweep::extrude(&p, v)))
            }
            (8, 1) => {
                let (a, b) = (s.any(), s.any());
                say(format_args!("from {a} to {b}"));
                (
                    "extrude between",
                    watch(data, "extrude between", || sweep::extrude_between(&p, a, b)),
                )
            }
            (8, 2) => {
                let (h, a) = (s.any(), s.angle() * 0.2);
                say(format_args!("height {h} draft {a}"));
                (
                    "extrude drafted",
                    watch(data, "extrude drafted", || sweep::extrude_drafted(&p, h, a)),
                )
            }
            (8, _) => {
                let h = s.any();
                say(format_args!("height {h}"));
                ("extrude", watch(data, "extrude", || sweep::extrude(&p, f.z * h)))
            }
            (9, _) => {
                let o = f.to_world(vec3(s.any(), s.any(), 0.0));
                let axis = [f.y, f.x, -f.y, f.x + f.y, s.direction()][kind];
                // An axis along an edge of the profile, or through two of its corners.
                let first = p.wires().next().map(|w| w.0[0]).filter(|_| s.below(3) == 0);
                let (o, axis) = match first {
                    Some(e) => {
                        let d = f.dir_to_world(vec3(e.b.x - e.a.x, e.b.y - e.a.y, 0.0));
                        (f.to_world(vec3(e.a.x, e.a.y, 0.0)), d)
                    }
                    None => (o, axis),
                };
                let angle = s.angle();
                say(format_args!("about {o:?} along {axis:?} by {angle}"));
                ("revolve", watch(data, "revolve", || sweep::revolve(&p, o, axis, angle)))
            }
            _ => {
                let path = watch(data, "draw a path", || path(&f, s));
                let Some(path) = path else { return };
                say(format_args!("{path:?}"));
                let l = watch(data, "length of a path", || (path.length(), path.start_frame()));
                if l.is_none() {
                    return;
                }
                ("pipe", watch(data, "pipe", || sweep::pipe(&p, &path)))
            }
        };
        match got {
            Some(Ok(b)) => _ = self.keep(what, b),
            Some(Err(e)) => self.refused(what, &e),
            None => {}
        }
    }

    fn boolean(&mut self, op: u8) {
        let (Some(a), Some(b)) = (self.pick(), self.pick()) else { return self.primitive(op % 6) };
        if op == 17 {
            return self.laws(&a, &b);
        }
        let op = [Op::Subtract, Op::Union, Op::Intersect][op as usize % 3];
        self.combine(&a, &b, op);
    }
    fn combine(&mut self, a: &Body, b: &Body, op: Op) -> Option<f64> {
        let what = format!("{op:?}");
        if show() {
            eprintln!(
                "{what} of {} faces in {:?} and {} in {:?}",
                a.face_count(),
                a.bbox(),
                b.face_count(),
                b.bbox()
            );
        }
        match watch(self.data, &what, || boolean(a, b, op))? {
            Ok(c) => {
                if !self.keep(&what, c.clone()) {
                    return None;
                }
                if !affordable(self.data, &[a, b]) {
                    return watch(self.data, "volume", || mass::volume(&c));
                }
                let seed = self.data.len() as u64;
                let right = watch(self.data, "audit a boolean", || {
                    audit_boolean(a, b, &c, |x, y| op.keeps(x, y), 24, seed)
                })?;
                if let Err(e) = right {
                    self.fault(
                        &format!("{what} is wrong {} {}", variant(&e), kinds(&[a, b])),
                        &e.to_string(),
                    );
                    return None;
                }
                watch(self.data, "volume", || mass::volume(&c))
            }
            Err(e) => {
                self.refused(&format!("{what} of {}", kinds(&[a, b])), &e);
                None
            }
        }
    }
    /// The volumes of the three booleans add up.
    fn laws(&mut self, a: &Body, b: &Body) {
        let [u, i, s] = [Op::Union, Op::Intersect, Op::Subtract].map(|op| self.combine(a, b, op));
        let (Some(u), Some(i), Some(s)) = (u, i, s) else { return };
        if a.bbox().union(b.bbox()).diagonal() > 1e4 {
            return;
        }
        let Some((ma, mb)) = watch(self.data, "mass", || (mass::mass(a), mass::mass(b))) else {
            return;
        };
        // Every face may be off by the tolerance.
        let room = 1e-7 * (ma.volume + mb.volume) + 1e-6 * (ma.area + mb.area) + 1e-9;
        if (u + i - ma.volume - mb.volume).abs() > room || (s + i - ma.volume).abs() > room {
            let text = format!("{} and {} gave {u} {i} {s}", ma.volume, mb.volume);
            self.fault(&format!("volumes of booleans do not add up {}", kinds(&[a, b])), &text);
        }
    }
    fn many(&mut self) {
        let Some(a) = self.pick() else { return };
        // A row of moved copies as tools.
        let (d, n) = (self.s.point(), 1 + self.s.below(6));
        say(format_args!("{n} tools, each {d:?} from the last"));
        let tool = self.pick().unwrap();
        // Free-form faces side by side take seconds, which has a test already.
        if tool.faces().any(|f| f.1.surface.free().is_some()) {
            return;
        }
        let tools: Vec<Body> =
            (0..n).map(|i| tool.transformed(&Transform::translate(d * i as f64))).collect();
        let one = self.s.flag();
        let (what, got) = if one {
            ("subtract_all", watch(self.data, "subtract_all", || subtract_all(&a, &tools)))
        } else {
            ("union_all", watch(self.data, "union_all", || union_all(&tools)))
        };
        match got {
            Some(Ok(c)) => _ = self.keep(what, c),
            Some(Err(e)) => self.refused(what, &e),
            None => {}
        }
    }

    fn moved(&mut self) {
        let Some(b) = self.pick() else { return };
        let s = &mut self.s;
        let (t, factor) = match s.below(5) {
            0 | 1 => (Transform::translate(s.point()), 1.0),
            2 => (Transform::rotate(s.point(), s.direction(), s.angle_finite()), 1.0),
            3 => (Transform::mirror(s.point(), s.direction()), 1.0),
            _ => {
                let k = s.size().clamp(1e-3, 1e3);
                (Transform::scale(s.point(), k), k)
            }
        };
        say(format_args!("{t:?}"));
        let Some(c) = watch(self.data, "move", || b.transformed(&t)) else { return };
        // A body that shrinks below the tolerance is none.
        if factor < 1.0 && b.edges().any(|e| e.1.geom.length_hint() * factor < 1e-5) {
            return;
        }
        let far = c.bbox().max_abs().max(b.bbox().max_abs());
        if self.keep("move", c.clone()) && far < 1e4 {
            let v = watch(self.data, "volume", || (mass::volume(&b), mass::volume(&c)));
            if let Some((v, w)) = v
                && (v * factor * factor * factor - w).abs() > 1e-6 * w.abs() + 1e-6
            {
                self.fault("move changes the volume", &format!("{v} times {factor}^3 became {w}"));
            }
        }
    }

    /// A slab between a free-form surface and the same surface farther on.
    fn slab(&mut self) {
        let s = &mut self.s;
        let (n, m) = (2 + s.below(4), 2 + s.below(4));
        let degrees = (1 + s.below(4), 1 + s.below(4));
        let how = s.below(4);
        let points: Vec<Vec3> = (0..n * m)
            .map(|i| vec3((i % n) as f64, (i / n) as f64, 0.125 * (s.below(25) as f64 - 12.0)))
            .collect();
        let by = if s.flag() { Vec3::Z * s.any() } else { s.any_point() };
        say(format_args!(
            "grid of {n} and {m}, degrees {degrees:?}, way {how}, by {by:?}: {points:?}"
        ));
        let data = self.data;
        let line = |j: usize| {
            NurbsCurve::interpolate(
                &points[j * n..(j + 1) * n],
                degrees.0.min(n - 1),
                Spacing::Chord,
                (None, None),
            )
        };
        let surface = watch(data, "make a free-form surface", || match how {
            0 | 1 => NurbsSurface::interpolate_grid(&points, n, degrees.0, degrees.1),
            2 => NurbsSurface::ruled(&line(0)?, &line(m - 1)?),
            _ => NurbsSurface::loft(&(0..m).map(line).collect::<Result<Vec<_>, _>>()?, degrees.1),
        });
        let Some(Ok(surface)) = surface else { return };
        if how < 2 {
            // The surface goes through the points.
            let far = watch(data, "project on a surface", || {
                let off = |p: &Vec3| {
                    let uv = surface.project(*p, None);
                    surface.eval(uv.x, uv.y).dist(*p)
                };
                points.iter().map(off).fold(0.0, f64::max)
            });
            if far.is_some_and(|d| !(d < 1e-6)) {
                self.fault("a surface misses its points", &format!("by {far:?}"));
            }
        }
        match watch(data, "extrude_surface", || sweep::extrude_surface(&surface, by)) {
            Some(Ok(b)) => _ = self.keep("extrude_surface", b),
            Some(Err(e)) => self.refused("extrude_surface", &e),
            None => {}
        }
    }

    /// Free-form curves through points, changed in ways that keep their shape.
    fn curves(&mut self) {
        let s = &mut self.s;
        let points: Vec<Vec3> = (0..2 + s.below(8)).map(|_| s.any_point()).collect();
        let (degree, how, t) = (s.below(8), s.below(4), s.byte() as f64 / 255.0);
        let spacing = [Spacing::Chord, Spacing::Centripetal][s.below(2)];
        let tolerance = [1e-2, 1e-4, 1e-6, s.any()][s.below(4)];
        let size = points.iter().fold(0.0, |m: f64, p| m.max(p.norm()));
        say(format_args!(
            "curve of degree {degree}, way {how}, {spacing:?}, {tolerance}: {points:?}"
        ));
        let data = self.data;
        let made = watch(data, "make a free-form curve", || match how {
            0 => NurbsCurve::fit(&points, degree, tolerance)
                .map(|x| (x.0, x.1.max_error + tolerance.max(0.0))),
            1 => {
                let ends = (Some(Vec3::X), Some(Vec3::Y));
                NurbsCurve::interpolate(&points, degree, spacing, ends).map(|c| (c, 0.0))
            }
            _ => NurbsCurve::interpolate(&points, degree, spacing, (None, None)).map(|c| (c, 0.0)),
        });
        let Some(Ok((c, room))) = made else { return };
        if !(size <= 1e4) {
            return;
        }
        let room = room + 1e-7 * (1.0 + size);
        let whole = c.domain();
        let far = watch(data, "project on a curve", || {
            points.iter().map(|p| c.eval(c.project(*p, None, whole)).dist(*p)).fold(0.0, f64::max)
        });
        if far.is_some_and(|d| !(d <= room)) {
            self.fault("a curve misses its points", &format!("by {far:?}, and {room} is allowed"));
        }
        let at = whole.0 + (whole.1 - whole.0) * t;
        let off = watch(data, "change a curve", || {
            let same = |d: &NurbsCurve| {
                let (a, b) = d.domain();
                let place = |k: i32, (a, b): (f64, f64)| a + (b - a) * k as f64 / 10.0;
                (0..=10)
                    .map(|k| c.eval(place(k, whole)).dist(d.eval(place(k, (a, b)))))
                    .fold(0.0, f64::max)
            };
            let mut off = 0.0f64;
            for d in [
                c.insert_knot(at, 1),
                c.elevate_degree(1),
                c.with_domain(2.0, 5.0),
                Ok(c.reversed().reversed()),
            ]
            .into_iter()
            .flatten()
            {
                off = off.max(same(&d));
            }
            if let Ok((a, b)) = c.split(at) {
                off = off
                    .max(a.eval(a.domain().1).dist(c.eval(at)))
                    .max(b.eval(b.domain().0).dist(c.eval(at)));
            }
            off
        });
        if off.is_some_and(|d| !(d <= 1e-7 * (1.0 + size))) {
            self.fault("a curve changes its shape", &format!("by {off:?}"));
        }
    }

    /// Enough questions about one body that the kernel makes tables for its faces. The
    /// answers must be those of a body that was asked only once.
    fn many_questions(&mut self) {
        let Some(b) = self.pick() else { return };
        let data = self.data;
        let mut rng = heartwood::audit::Rng::new(self.s.byte() as u64);
        let (lo, size) = (b.bbox().min, b.bbox().size());
        // Often in the plane of a face, where many edges are close.
        let mut one = |i: usize| {
            let mut p = lo + vec3(size.x * rng.unit(), size.y * rng.unit(), size.z * rng.unit());
            if i % 3 == 0 {
                p.z = lo.z + size.z;
            }
            p
        };
        let points: Vec<Vec3> = (0..90).map(&mut one).collect();
        let fresh = b.transformed(&Transform::IDENTITY);
        let all = watch(data, "contains_many", || {
            (0..3).for_each(|_| _ = query::contains_many(&b, &points, TOL));
            query::contains_many(&b, &points, TOL)
        });
        let Some(all) = all else { return };
        for (i, p) in points.iter().enumerate().step_by(11) {
            let one = watch(data, "contains", || query::contains(&fresh, *p, TOL));
            let side = |s: query::Side| std::mem::discriminant(&s);
            if one.is_some_and(|x| side(x) != side(all[i])) {
                let text = format!("{one:?} and then {:?} at {p:?}", all[i]);
                self.fault(&format!("contains changes its mind {}", kinds(&[&b])), &text);
            }
        }
        watch(data, "closest_many", || query::closest_many(&b, &points[..40]));
        let rays: Vec<_> = points[..40].iter().map(|p| (*p, Vec3::X)).collect();
        watch(data, "rays_many", || query::rays_many(&b, &rays).all().len());
    }

    /// Copies of a body that share it, and what is asked about a group of them.
    fn copies(&mut self) {
        let Some(b) = self.pick() else { return };
        let (d, c, p) = (self.s.point(), self.s.any(), self.s.any_point());
        if b.face_count() > 12 {
            return;
        }
        let data = self.data;
        let turn = Transform::rotate(Vec3::ZERO, Vec3::Z, 0.5);
        let first = Placed::new(b, Transform::IDENTITY);
        let list = vec![first.clone(), first.moved(&Transform::translate(d)), first.moved(&turn)];
        let bodies: Vec<Body> = list.iter().map(|x| x.body().clone()).collect();
        let (Some(Ok(g)), Some(Ok(h))) = (
            watch(data, "Group::of_copies", || Group::of_copies(&list[..])),
            watch(data, "Group::new", || Group::new(&bodies[..])),
        ) else {
            return;
        };
        let pairs = |g: &Group| {
            g.clashes(c).map(|x| x.pairs.iter().map(|x| (x.a, x.b)).collect::<Vec<_>>())
        };
        let both = watch(data, "Group::clashes", || (pairs(&g), pairs(&h)));
        if let Some((Ok(x), Ok(y))) = both
            && x != y
        {
            self.fault(
                "a group of copies has other clashes than one of bodies",
                &format!("{x:?} {y:?}"),
            );
        }
        watch(data, "Group::nearest_to_point", || g.nearest_to_point(p).map(|x| x.is_some()));
        watch(data, "mesh of a copy", || {
            list[2].mesh(&MeshOptions { chord: 0.5, angle: 0.8 }).triangles.len()
        });
    }

    /// The same solid with free-form faces.
    fn free(&mut self) {
        let Some(b) = self.pick() else { return };
        // Integrals over free-form faces far from the origin or thinner than about a
        // hundred tolerances are known to take seconds.
        let small = b.edges().any(|e| e.1.geom.length_hint() < 1e-5);
        if b.face_count() > 12 || small || b.bbox().max_abs() > 1e4 {
            return;
        }
        match watch(self.data, "to_nurbs", || convert::to_nurbs(&b)) {
            Some(Ok(c)) => {
                let v = watch(self.data, "volume", || (mass::mass(&b), mass::volume(&c)));
                if let Some((m, w)) = v
                    && !spread(&b)
                    && (m.volume - w).abs() > 1e-6 * m.volume + 1e-6 * m.area + 1e-9
                {
                    return self
                        .fault("to_nurbs changes the volume", &format!("{} became {w}", m.volume));
                }
                self.keep("to_nurbs", c);
            }
            Some(Err(e)) => self.refused("to_nurbs", &e),
            None => {}
        }
    }

    fn mesh(&mut self) {
        let Some(b) = self.pick() else { return };
        let s = &mut self.s;
        let size = b.bbox().diagonal();
        let opt = match s.below(4) {
            0 => MeshOptions { chord: 0.1, angle: 0.5 },
            1 => MeshOptions { chord: 0.001 * size, angle: 1.0 },
            2 => MeshOptions { chord: s.any(), angle: 0.6 },
            _ => MeshOptions { chord: 0.02 * size, angle: s.any() },
        };
        // The interface allows many millions of points, which take their time.
        if opt.chord > 0.0 && opt.angle > 0.0 && heartwood_io::points(&b, &opt) > 5e4 {
            return;
        }
        say(format_args!(
            "{opt:?} for {} with {} faces in {:?}",
            kinds(&[&b]),
            b.face_count(),
            b.bbox()
        ));
        let m = match watch(self.data, "mesh", || heartwood_io::mesh(&b, &opt)) {
            Some(Ok(m)) => m,
            _ => return,
        };
        if !m.is_closed() {
            return self.fault(&format!("mesh is open {}", kinds(&[&b])), &format!("{opt:?}"));
        }
        if !m.bad_faces.is_empty() {
            note(
                self.data,
                &format!("mesh has bad faces {}", kinds(&[&b])),
                &format!("{:?} with {opt:?}", m.bad_faces),
            );
            return;
        }
        if spread(&b) {
            return;
        }
        let Some(x) = watch(self.data, "mass", || mass::mass(&b)) else { return };
        let (off, most) =
            ((m.volume() - x.volume).abs(), opt.chord.min(size) * m.area().max(x.area) * 1.01);
        if !(off <= most + 1e-6 * x.volume.abs() + 1e-9) {
            self.fault(
                &format!("mesh has the wrong volume {}", kinds(&[&b])),
                &format!("{} instead of {} with {opt:?}", m.volume(), x.volume),
            );
        }
        watch(self.data, "lines of edges", || {
            b.edges().for_each(|(_, e)| {
                assert!(edge_line(&e.geom, &opt).len() >= 2, "a line needs two points")
            });
        });
        let both = watch(self.data, "copies", || {
            let p = Placed::new(b.clone(), Transform::rotate(Vec3::ZERO, Vec3::Z, 1.0));
            (p.mass().volume, mass::volume(p.body()))
        });
        if let Some((v, w)) = both
            && (v - w).abs() > 1e-6 * v.abs() + 1e-6
        {
            self.fault(
                &format!("a copy has another volume {}", kinds(&[&b])),
                &format!("{v} and {w}"),
            );
        }
    }

    fn queries(&mut self) {
        let Some(b) = self.pick() else { return };
        let (p, d) = (self.s.any_point(), self.s.any_point());
        let data = self.data;
        if show() {
            eprintln!("queries at {p:?} along {d:?}");
        }
        let near = [p.x, p.y, p.z].iter().all(|x| x.abs() <= REACH);
        let side = watch(data, "contains", || query::contains(&b, p, TOL));
        let closest = watch(data, "closest_point", || query::closest_point(&b, p));
        if near && let (Some(side), Some(Some(c))) = (side, closest) {
            let on = matches!(side, query::Side::On(_));
            // Between the two there is room for rounding.
            if !(c.dist >= 0.0) || on && c.dist > 1e-6 || !on && c.dist < 1e-9 {
                self.fault(
                    &format!("contains and closest_point disagree {}", kinds(&[&b])),
                    &format!("{side:?} {c:?} at {p:?}"),
                );
            }
            let size = b.bbox().diagonal();
            if c.dist > 1e-4 * size.max(1.0) {
                let Some(w) = watch(data, "winding", || heartwood::audit::winding(&b, p)) else {
                    return;
                };
                if (w > 0.5) != (side == query::Side::In) {
                    self.fault(
                        &format!("contains is wrong {}", kinds(&[&b])),
                        &format!("{side:?} at {p:?}, but the winding is {w}"),
                    );
                }
                if c.dist > p.dist(b.bbox().center()) + size {
                    self.fault(
                        &format!("closest_point is far {}", kinds(&[&b])),
                        &format!("{c:?} from {p:?}"),
                    );
                }
            }
        }
        if near && let Some(d) = d.try_unit() {
            let hits = watch(data, "ray", || query::ray(&b, p, d));
            let first = watch(data, "first_hit", || query::first_hit(&b, p, d));
            if let (Some(hits), Some(first)) = (hits, first) {
                if hits.windows(2).any(|w| w[0].enters == w[1].enters || w[0].t > w[1].t) {
                    self.fault(
                        &format!("ray hits do not take turns {}", kinds(&[&b])),
                        &format!("{hits:?}"),
                    );
                } else if hits.last().is_some_and(|h| h.enters) {
                    self.fault(&format!("ray ends inside {}", kinds(&[&b])), &format!("{hits:?}"));
                }
                match (hits.first(), first) {
                    (None, None) => {}
                    (Some(a), Some(b)) if (a.t - b.t).abs() <= 1e-6 => {}
                    (x, y) => self.fault(
                        &format!("first_hit is not the first of ray {}", kinds(&[&b])),
                        &format!("{x:?} {y:?}"),
                    ),
                }
            }
        }
    }

    fn section(&mut self) {
        let Some(b) = self.pick() else { return };
        let (o, n) = (self.s.any_point(), self.s.any_point());
        say(format_args!("plane {o:?} {n:?}"));
        match watch(self.data, "section", || section(&b, o, n)) {
            Some(Ok(x)) => {
                let area = watch(self.data, "area of a section", || x.area()).unwrap_or(0.0);
                if !(area >= -1e-6) {
                    self.fault("section has a negative area", &format!("{area}"));
                }
                if let Some(Ok(p)) = watch(self.data, "profile of a section", || x.profile()) {
                    let a = p.area();
                    if (a - area).abs() > 1e-6 * area + 1e-6 {
                        self.fault("section and its profile differ", &format!("{area} {a}"));
                    }
                    if self.profiles.len() == 3 {
                        self.profiles.remove(0);
                    }
                    self.profiles.push(p);
                }
            }
            Some(Err(e)) => self.refused(&format!("section of {}", kinds(&[&b])), &e),
            None => {}
        }
    }

    fn split(&mut self) {
        let Some(b) = self.pick() else { return };
        let (o, n) = (self.s.any_point(), self.s.any_point());
        say(format_args!("plane {o:?} {n:?}"));
        match watch(self.data, "split", || split(&b, o, n)) {
            Some(Ok(p)) => {
                let all = watch(self.data, "volume", || {
                    (mass::mass(&b), mass::volume(&p.below), mass::volume(&p.above))
                });
                if self.keep("split below", p.below)
                    && self.keep("split above", p.above)
                    && let Some((m, x, y)) = all
                    && !spread(&b)
                    && (x + y - m.volume).abs() > 1e-7 * m.volume + 1e-6 * m.area + 1e-9
                {
                    self.fault(
                        &format!("split parts do not add up {}", kinds(&[&b])),
                        &format!("{x} and {y} of {}", m.volume),
                    );
                }
            }
            Some(Err(e)) => self.refused(&format!("split of {}", kinds(&[&b])), &e),
            None => {}
        }
    }

    fn distance(&mut self) {
        let (Some(a), Some(b)) = (self.pick(), self.pick()) else { return };
        say(format_args!("distance of {:?} and {:?}", a.bbox(), b.bbox()));
        if a.face_count() * b.face_count() > 200 {
            return;
        }
        let c = self.s.any();
        let data = self.data;
        let d = match watch(data, "distance", || distance(&a, &b)) {
            Some(Ok(d)) => d,
            Some(Err(e)) => return self.refused(&format!("distance of {}", kinds(&[&a, &b])), &e),
            None => return,
        };
        if !(d.dist >= 0.0) || (d.clash == Clash::Apart) != (d.dist > 0.0) {
            self.fault(
                &format!("distance contradicts itself {}", kinds(&[&a, &b])),
                &format!("{d:?}"),
            );
        }
        if d.clash == Clash::Apart && (d.p[0].dist(d.p[1]) - d.dist).abs() > 1e-6 {
            self.fault(
                &format!("distance is not that of its points {}", kinds(&[&a, &b])),
                &format!("{d:?}"),
            );
        }
        match watch(data, "distance the other way", || distance(&b, &a)) {
            Some(Ok(e)) if e.dist.to_bits() != d.dist.to_bits() || e.clash != d.clash => {
                self.fault(
                    &format!("distance depends on the order {}", kinds(&[&a, &b])),
                    &format!("{d:?} {e:?}"),
                );
            }
            _ => {}
        }
        if let Some(Ok(e)) = watch(data, "clash", || clash(&a, &b))
            && e != d.clash
        {
            self.fault(
                &format!("clash and distance disagree {}", kinds(&[&a, &b])),
                &format!("{e:?} {d:?}"),
            );
        }
        if let Some(Ok(x)) = watch(data, "closer_than", || closer_than(&a, &b, c))
            && (d.dist - c).abs() > 1e-6
            && x != (d.dist < c)
        {
            self.fault(
                &format!("closer_than and distance disagree {}", kinds(&[&a, &b])),
                &format!("{x} for {c}, but {d:?}"),
            );
        }
        // No corner of one body is closer to the other than the distance.
        for (_, v) in a.vertices().take(8) {
            let Some(Some(near)) = watch(data, "closest_point", || query::closest_point(&b, v.p))
            else {
                continue;
            };
            if near.dist < d.dist - 1e-6 {
                self.fault(
                    &format!("distance is too large {}", kinds(&[&a, &b])),
                    &format!("{d:?}, but {near:?}"),
                );
                break;
            }
        }
    }

    fn group(&mut self) {
        let c = self.s.any();
        let p = self.s.any_point();
        let Some(b) = self.pick() else { return };
        if self.bodies.iter().map(Body::face_count).sum::<usize>() > 40 {
            return;
        }
        let list = self.bodies.clone();
        let data = self.data;
        let Some(Ok(g)) = watch(data, "Group::new", || Group::new(&list[..])) else { return };
        watch(data, "Group::clashes", || g.clashes(c).map(|x| x.pairs.len()));
        watch(data, "Group::nearest", || g.nearest(&b).map(|x| x.map(|x| x.0)));
        watch(data, "Group::nearest_to_point", || g.nearest_to_point(p).map(|x| x.is_some()));
    }

    /// Both file formats give the body back.
    fn saved(&mut self) {
        let Some(b) = self.pick() else { return };
        let same = watch(self.data, "save", || {
            let bytes = save::Writer::new().add(&b, "a");
            let c = save::read(&bytes)
                .map_err(|e| e.to_string())?
                .body(0)
                .map_err(|e| e.to_string())?;
            if save::Writer::new().add(&c, "a") == bytes {
                Ok(())
            } else {
                Err("other bytes".to_string())
            }
        });
        if let Some(Err(e)) = same {
            self.fault("save does not give the body back", &e);
        }
        let mut out = Vec::new();
        let opts = heartwood_step::WriteOptions {
            time: Some("2026-01-01T00:00:00".into()),
            ..Default::default()
        };
        let done = watch(self.data, "write STEP", || heartwood_step::write(&[&b], &opts, &mut out));
        let Some(Ok(notes)) = done else { return };
        match watch(self.data, "read STEP", || heartwood_step::read(&out)) {
            Some(Err(e)) => self.fault("STEP that was written cannot be read", &e.to_string()),
            Some(Ok(i)) if i.warnings.is_empty() && notes.is_empty() => {
                let v = watch(self.data, "volume", || {
                    (mass::mass(&b), i.bodies.iter().map(mass::volume).sum::<f64>())
                });
                if let Some((m, w)) = v
                    && !spread(&b)
                    && !((m.volume - w).abs() <= 1e-6 * m.volume.abs() + 2e-6 * m.area + 1e-9)
                {
                    self.fault(
                        &format!("STEP changes the volume {}", kinds(&[&b])),
                        &format!("{} became {w}", m.volume),
                    );
                }
            }
            Some(Ok(i)) => {
                let text = i.warnings.first().map_or_else(|| notes[0].clone(), |w| w.to_string());
                if self.s.ordinary {
                    note(self.data, "STEP of an ordinary body has a warning", &text);
                }
            }
            None => {}
        }
    }
}

impl Source<'_> {
    /// An angle that a rotation takes, which has no error to give.
    fn angle_finite(&mut self) -> f64 {
        let a = self.angle();
        if a.abs() <= 1e3 { a } else { 1.0 }
    }
}

/// Draws one wire.
fn draw(d: &mut Draw, s: &mut Source) {
    match s.below(9) {
        0 => _ = d.rectangle(s.flat(), s.flat()),
        1 => _ = d.circle(s.flat(), s.any()),
        2 => _ = d.ellipse(s.flat(), (s.any(), s.any()), s.angle()),
        3 => _ = d.rounded_rectangle(s.flat(), s.flat(), s.any()),
        4 => _ = d.slot(s.flat(), s.flat(), s.any()),
        5 => {
            let points: Vec<Vec2> = (0..3 + s.below(6)).map(|_| s.flat()).collect();
            d.polygon(&points);
        }
        _ => {
            d.move_to(s.flat());
            for _ in 0..1 + s.below(6) {
                let turn = if s.flag() { Turn::Left } else { Turn::Right };
                match s.below(6) {
                    0 | 1 => _ = d.line_to(s.flat()),
                    2 => _ = d.arc_through(s.flat(), s.flat()),
                    3 => _ = d.arc_to(s.flat(), s.flat(), turn),
                    4 => _ = d.tangent_arc_to(s.flat()),
                    _ => {
                        _ = d.ellipse_arc_to(
                            s.flat(),
                            (s.any(), s.any()),
                            s.angle(),
                            s.flat(),
                            turn,
                        )
                    }
                }
            }
            d.close();
        }
    }
}

/// A path that starts at the origin of the frame, mostly along its normal.
fn path(f: &heartwood::math::Frame, s: &mut Source) -> Path {
    let at = |s: &mut Source| f.to_world(vec3(s.any(), s.any(), s.any()));
    let first = f.to_world(vec3(0.0, 0.0, s.any()));
    if s.flag() {
        let mut points = vec![f.o, first];
        points.extend((0..s.below(4)).map(|_| at(s)));
        return Path::rounded(&points, s.any().max(0.0));
    }
    let mut p = Path::start(f.o);
    p.line_to(first);
    for _ in 0..s.below(4) {
        match s.below(4) {
            0 => _ = p.line_to(at(s)),
            1 => _ = p.arc_through(at(s), at(s)),
            _ => _ = p.tangent_arc_to(at(s)),
        }
    }
    if s.below(4) == 0 {
        p.close();
    }
    p
}

/// Scripts to start from, as byte strings with a name.
pub fn seeds() -> Vec<(String, Vec<u8>)> {
    // Worlds of simple shapes: `frame` is the point, z and x, one byte each.
    let world = [0u8, 0, 1];
    let at = |x: u8, y: u8, z: u8| [4u8, x, y, z, 0, 1];
    let mut out = Vec::new();
    let shapes: Vec<Vec<u8>> =
        (0..6u8).map(|k| [&[k][..], &world, &[30, 24, 26, 0]].concat()).collect();
    let extra = [
        vec![17, 0, 1],
        vec![22, 0, 0],
        vec![24, 0, 4, 22, 23, 24, 1, 22],
        vec![26, 0, 1, 22, 1, 22],
    ];
    let last = [
        vec![27, 0, 3, 23, 3, 22],
        vec![28, 0, 1, 25],
        vec![31, 0],
        vec![21, 0],
        vec![30, 25, 0, 0],
    ];
    for (i, a) in shapes.iter().enumerate() {
        for k in 0..6u8 {
            // Without the byte after the sizes, except for the cone that reads it.
            let cut =
                |v: &[u8], k: usize| if k == 3 { v.to_vec() } else { v[..v.len() - 1].to_vec() };
            let b = [&[k][..], &at(22, 21, 23), &[24, 26, 28, 0]].concat();
            let op = extra.iter().chain(&last).nth((i * 6 + k as usize) % 9).unwrap();
            let script =
                [cut(a, i), cut(&b, k as usize), vec![11 + k % 3, 0, 1], op.clone()].concat();
            out.push((format!("pair-{i}-{k}"), script));
        }
    }
    for wire in 0..9u8 {
        for sweep in 0..3u8 {
            let mut script = vec![6];
            script.extend(world);
            script.extend([0, wire, 26, 22, 30, 24, 21, 28, 27, 30, 20, 22, 1, 25]);
            script.extend([8 + sweep, 3, 20, 20, 30, 6, 0]);
            script.extend([22, 0, 0, 31, 0]);
            out.push((format!("sweep-{wire}-{sweep}"), script));
        }
    }
    for k in 0..24u8 {
        let heights = [12, 14, 10, 13, 12, 9, 15, 12, 11, 12, 16, 12];
        let slab = [&[32, k, k / 2, 2, 1 + k / 6, k][..], &heights, &[1, 28, 24, 0, 1]].concat();
        out.push((format!("slab-{k}"), slab));
        let curve =
            [&[33, k % 7][..], &[4, 22, 21, 24, 5, 26, 23, 20].repeat(3), &[k % 5, k, 90, k, 1]]
                .concat();
        out.push((format!("curve-{k}"), curve));
    }
    for (i, a) in shapes.iter().enumerate() {
        let body = if i == 3 { a.clone() } else { a[..a.len() - 1].to_vec() };
        out.push((format!("many-{i}"), [body.clone(), vec![34, 0, 5]].concat()));
        out.push((format!("copies-{i}"), [body, vec![35, 0, 1, 24, 22, 1, 25]].concat()));
    }
    out
}
