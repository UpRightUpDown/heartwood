//! Writing bodies to a file.

use crate::fit::fit;
use crate::number::{write_int, write_real};
use crate::part21::encode_string;
use crate::seams::{Corner, Cut, Plan, Shown};
use crate::shells::lumps;
use crate::tree::{Assembly, MAX_FACES, Part, Solid};
use heartwood::Body;
use heartwood::geom::nurbs::{Hom, NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, Point, Transform, Vec3, powi};
use heartwood::topo::{Edge, FaceId};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::sync::Arc;

/// Which application protocol the file follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Schema {
    /// AP214, which every current system reads.
    #[default]
    Ap214,
    Ap242,
}

/// The unit of length in the file. Bodies are always in millimetres.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Unit {
    #[default]
    Millimetre,
    Centimetre,
    Metre,
    Inch,
}

impl Unit {
    pub fn millimetres(self) -> f64 {
        match self {
            Unit::Millimetre => 1.0,
            Unit::Centimetre => 10.0,
            Unit::Metre => 1000.0,
            Unit::Inch => 25.4,
        }
    }
}

#[derive(Clone, Debug)]
pub struct WriteOptions {
    /// Name of the file, and of the part that [`write()`] makes of its bodies.
    pub name: String,
    pub schema: Schema,
    pub unit: Unit,
    /// Time for the file header, such as `2026-01-31T12:00:00`. The current
    /// time in UTC when `None`. Set it to get the same bytes on every run.
    pub time: Option<String>,
    /// How far, in millimetres, a B-spline may lie from the exact intersection
    /// curve it stands for.
    pub tolerance: f64,
}

impl Default for WriteOptions {
    fn default() -> Self {
        WriteOptions {
            name: "Part".into(),
            schema: Schema::default(),
            unit: Unit::default(),
            time: None,
            tolerance: 1e-6,
        }
    }
}

/// Writes bodies as solids of one product, one `MANIFOLD_SOLID_BREP` or
/// `BREP_WITH_VOIDS` for each connected solid.
///
/// Returns a message for each face that needs a seam but did not get one. Such
/// a face is written without a seam, which other systems may reject.
pub fn write(bodies: &[&Body], opts: &WriteOptions, out: impl Write) -> io::Result<Vec<String>> {
    let solid = |b: &&Body| Solid {
        body: Arc::new((*b).clone()),
        name: String::new(),
        tolerance: 0.0,
    };
    let part = Part {
        name: opts.name.clone(),
        solids: (0..bodies.len()).collect(),
        children: Vec::new(),
    };
    let one = Assembly {
        solids: bodies.iter().map(solid).collect(),
        parts: vec![part],
        roots: vec![0],
    };
    write_assembly(&one, opts, out)
}

/// Writes parts with their names, solids and places. Every part is a product,
/// and its solids are in the file once, however often it is placed.
///
/// A placement in the file can only move a part. A part that is placed in
/// another size or as a mirror image becomes a product of its own for that size.
///
/// Returns the same messages as [`write()`], with the numbers of the solids.
pub fn write_assembly(
    a: &Assembly,
    opts: &WriteOptions,
    out: impl Write,
) -> io::Result<Vec<String>> {
    let products = Products::new(a)?;
    let mut w = Out {
        buf: Vec::with_capacity(CHUNK + CHUNK / 4),
        out,
        next: 1,
        directions: HashMap::default(),
        last: ((Vec3::ZERO, Vec3::ZERO), (0, 0)),
        patches: HashMap::new(),
        known: HashMap::new(),
        unit: opts.unit.millimetres(),
        tolerance: opts.tolerance.max(1e-9),
        accuracy: 1e-7,
        finite: true,
    };
    let mut messages = Vec::new();
    w.header(opts);
    let origin = w.placement(&Frame::WORLD);
    let mut items = Vec::with_capacity(products.list.len());
    for p in &products.list {
        let mut own = vec![origin];
        for &i in &a.parts[p.part].solids {
            let s = &a.solids[i];
            w.accuracy = w.accuracy.max(s.tolerance * p.size.scale);
            if p.size == Transform::IDENTITY {
                w.body(&s.body, i, &s.name, &mut own, &mut messages)?;
            } else {
                let b = s.body.transformed(&p.size);
                w.body(&b, i, &s.name, &mut own, &mut messages)?;
            }
        }
        items.push(own);
    }
    let shared = w.shared(opts);
    let mut ids = Ids::default();
    let mut done = Vec::with_capacity(products.list.len());
    for (p, own) in products.list.iter().zip(items) {
        let part = &a.parts[p.part];
        done.push(w.product(part, p, own, &shared, &mut ids, &done));
        w.flush_full()?;
    }
    w.buf.extend_from_slice(b"ENDSEC;\nEND-ISO-10303-21;\n");
    w.flush()?;
    w.out.flush()?;
    Ok(messages)
}

/// A part in the size that its geometry is written in.
struct Product {
    part: usize,
    /// A scale and a mirror at the plane x = 0, and no motion.
    size: Transform,
    /// The products in it, by their place in [`Products::list`].
    children: Vec<(usize, Frame)>,
}

struct Products {
    /// Each product after all products in it.
    list: Vec<Product>,
}

/// Takes a placement apart: first `size`, then a motion to a frame.
fn split(t: &Transform) -> (Frame, Transform) {
    let mirror = t.is_mirror();
    let [x, y, z] = t.cols;
    let x = if mirror { -x } else { x };
    let mut size = Transform {
        scale: t.scale,
        ..Transform::IDENTITY
    };
    if mirror {
        size.cols[0] = -Vec3::X;
    }
    (Frame { o: t.t, x, y, z }, size)
}

impl Products {
    fn new(a: &Assembly) -> io::Result<Products> {
        let bad = |m: &str| Err(io::Error::new(io::ErrorKind::InvalidInput, m));
        let n = a.parts.len();
        if a.roots.iter().any(|&r| r >= n) {
            return bad("the assembly names a part that does not exist");
        }
        for (i, p) in a.parts.iter().enumerate() {
            if p.solids.iter().any(|&s| s >= a.solids.len()) {
                return bad("a part names a solid that does not exist");
            }
            if p.children.iter().any(|c| c.part >= i) {
                return bad("a part has to come after all parts in it");
            }
            let odd = |s: f64| !(1e-6..=1e6).contains(&s);
            if p.children.iter().any(|c| odd(c.motion.scale)) {
                return bad("a part is placed with a scale that is not between 1e-6 and 1e6");
            }
        }
        // The sizes in which each part is needed, from the top down.
        let key = |t: &Transform| (t.scale.to_bits(), t.is_mirror());
        let mut sizes: Vec<Vec<Transform>> = vec![Vec::new(); n];
        let mut number: HashMap<(usize, (u64, bool)), usize> = HashMap::new();
        for &r in &a.roots {
            if number.insert((r, key(&Transform::IDENTITY)), 0).is_none() {
                sizes[r].push(Transform::IDENTITY);
            }
        }
        let mut copied = 0;
        for i in (0..n).rev() {
            for size in sizes[i].clone() {
                for c in &a.parts[i].children {
                    let (_, size) = split(&size.after(&c.motion));
                    if number.insert((c.part, key(&size)), 0).is_some() {
                        continue;
                    }
                    if !sizes[c.part].is_empty() {
                        let solids = a.parts[c.part].solids.iter();
                        let faces = solids.map(|&s| a.solids[s].body.face_count());
                        // A product without faces takes room as well.
                        copied += 100 + faces.sum::<usize>();
                    }
                    if copied > MAX_FACES {
                        return bad("the assembly places its parts in too many sizes");
                    }
                    sizes[c.part].push(size);
                }
            }
        }
        let mut list = Vec::with_capacity(n);
        for (part, sizes) in sizes.iter().enumerate() {
            for size in sizes {
                let children = a.parts[part].children.iter().map(|c| {
                    let (to, size) = split(&size.after(&c.motion));
                    (number[&(c.part, key(&size))], to)
                });
                let children = children.collect();
                number.insert((part, key(size)), list.len());
                list.push(Product {
                    part,
                    size: *size,
                    children,
                });
            }
        }
        Ok(Products { list })
    }
}

/// Gives every product an id of its own, because some systems take products
/// with the same id for the same part.
#[derive(Default)]
struct Ids {
    used: HashSet<String>,
    /// How often each name has been asked for.
    count: HashMap<String, usize>,
}

impl Ids {
    fn new_id(&mut self, name: &str) -> String {
        let n = self.count.entry(name.into()).or_insert(0);
        loop {
            *n += 1;
            let id = match *n {
                1 => name.into(),
                n => format!("{name} ({n})"),
            };
            if self.used.insert(id.clone()) {
                return id;
            }
        }
    }
}

/// Instances that all products refer to.
struct Shared {
    /// Units and accuracy.
    units: Id,
    product: Id,
    definition: Id,
}

/// The definition and the representation of a product.
type Written = (Id, Id);

/// A quick hash for vectors that are given by their bits.
#[derive(Default)]
struct BitHash(u64);

impl Hasher for BitHash {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(23) ^ x).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

/// A key for all that makes up a surface.
fn numbers(s: &NurbsSurface) -> u128 {
    let one = |start: u64| {
        let mut h = DefaultHasher::new();
        h.write_u64(start);
        let sizes = (s.degrees(), s.counts());
        sizes.hash(&mut h);
        let knots = s.knots().0.iter().chain(s.knots().1);
        for x in knots.chain(s.control_points().iter().flatten()) {
            h.write_u64(x.to_bits());
        }
        h.finish() as u128
    };
    one(1) << 64 | one(2)
}

type Id = u64;

const CHUNK: usize = 1 << 16;

struct Out<W> {
    buf: Vec<u8>,
    out: W,
    next: Id,
    /// Directions are few and used often, so each is written once.
    directions: HashMap<(u64, u64, u64), Id, BuildHasherDefault<BitHash>>,
    /// The axes of the last placement and their instances.
    last: ((Vec3, Vec3), (Id, Id)),
    /// Free-form surfaces by their numbers. Copies of a body have surfaces of
    /// their own that are the same to the last bit.
    patches: HashMap<u128, Id>,
    /// The same by address, for the body that is being written.
    known: HashMap<*const NurbsSurface, Id>,
    /// Millimetres in the unit of the file.
    unit: f64,
    tolerance: f64,
    /// How far, in millimetres, edges may be from their faces in the file.
    accuracy: f64,
    finite: bool,
}

/// One use of an edge piece or of a cut in a loop.
#[derive(Clone, Copy)]
struct Use {
    edge: Id,
    fwd: bool,
    from: Corner,
}

/// An edge or a part of one, as written.
#[derive(Clone, Copy)]
struct Piece {
    id: Id,
    from: Corner,
    to: Corner,
}

impl<W: Write> Out<W> {
    fn flush(&mut self) -> io::Result<()> {
        if !self.finite {
            let m = "a coordinate of the body is not a finite number";
            return Err(io::Error::new(io::ErrorKind::InvalidData, m));
        }
        self.out.write_all(&self.buf)?;
        self.buf.clear();
        Ok(())
    }

    /// Hands the text on once there is a good amount of it.
    fn flush_full(&mut self) -> io::Result<()> {
        if self.buf.len() < CHUNK {
            Ok(())
        } else {
            self.flush()
        }
    }

    /// Starts an instance. [`Out::end`] closes it.
    #[inline]
    fn start(&mut self, name: &str) -> Id {
        let id = self.next;
        self.next += 1;
        self.buf.push(b'#');
        write_int(&mut self.buf, id);
        self.buf.push(b'=');
        self.buf.extend_from_slice(name.as_bytes());
        id
    }
    #[inline]
    fn end(&mut self) {
        self.buf.extend_from_slice(b");\n");
    }
    #[inline]
    fn raw(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
    }
    fn string(&mut self, s: &str) {
        encode_string(&mut self.buf, s);
    }
    #[inline]
    fn id(&mut self, id: Id) {
        self.buf.push(b'#');
        write_int(&mut self.buf, id);
    }
    fn ids(&mut self, ids: &[Id]) {
        self.buf.push(b'(');
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                self.buf.push(b',');
            }
            self.id(*id);
        }
        self.buf.push(b')');
    }
    #[inline]
    fn real(&mut self, x: f64) {
        if x.is_finite() {
            write_real(&mut self.buf, x);
        } else {
            self.finite = false;
        }
    }
    fn xyz(&mut self, p: Vec3) {
        self.buf.push(b'(');
        self.real(p.x);
        self.buf.push(b',');
        self.real(p.y);
        self.buf.push(b',');
        self.real(p.z);
        self.buf.push(b')');
    }

    fn point(&mut self, p: Point) -> Id {
        let id = self.start("CARTESIAN_POINT('',");
        self.xyz(p / self.unit);
        self.end();
        id
    }
    fn direction(&mut self, d: Vec3) -> Id {
        let key = (d.x.to_bits(), d.y.to_bits(), d.z.to_bits());
        if let Some(&id) = self.directions.get(&key) {
            return id;
        }
        let id = self.start("DIRECTION('',");
        self.xyz(d);
        self.end();
        self.directions.insert(key, id);
        id
    }
    fn placement(&mut self, f: &Frame) -> Id {
        let o = self.point(f.o);
        // Neighbours in a file mostly point the same way.
        let (z, x) = if (f.z, f.x) == self.last.0 {
            self.last.1
        } else {
            let ids = (self.direction(f.z), self.direction(f.x));
            self.last = ((f.z, f.x), ids);
            ids
        };
        let id = self.start("AXIS2_PLACEMENT_3D('',");
        self.id(o);
        self.raw(",");
        self.id(z);
        self.raw(",");
        self.id(x);
        self.end();
        id
    }
    /// A curve or surface that is given by a placement and lengths.
    fn placed(&mut self, name: &str, f: &Frame, lengths: &[f64]) -> Id {
        self.placed_with(name, f, lengths, None, "")
    }
    /// The same with an angle or a flag at the end.
    fn placed_with(
        &mut self,
        name: &str,
        f: &Frame,
        lengths: &[f64],
        angle: Option<f64>,
        flag: &str,
    ) -> Id {
        let f = self.placement(f);
        let id = self.start(name);
        self.id(f);
        let unit = self.unit;
        for x in lengths.iter().map(|x| x / unit).chain(angle) {
            self.buf.push(b',');
            self.real(x);
        }
        self.raw(flag);
        self.end();
        id
    }

    fn surface(&mut self, s: &Surface) -> Id {
        match s {
            Surface::Plane(f) => self.placed("PLANE('',", f, &[]),
            Surface::Cylinder { f, r } => self.placed("CYLINDRICAL_SURFACE('',", f, &[*r]),
            Surface::Cone { f, r, sin, cos } => {
                let half = heartwood::math::atan2(*sin, *cos);
                self.placed_with("CONICAL_SURFACE('',", f, &[*r], Some(half), "")
            }
            Surface::Sphere { f, r } => self.placed("SPHERICAL_SURFACE('',", f, &[*r]),
            Surface::Torus { f, major, minor } if major >= minor => {
                self.placed("TOROIDAL_SURFACE('',", f, &[*major, *minor])
            }
            // A tube that is wider than its ring makes two surfaces, one in the other. On
            // the inner one the angle starts on the far side of the axis.
            Surface::Torus { f, major, minor } => {
                let (f, flag) = if inner(s) {
                    (Frame::from_zx(f.o, f.z, -f.x), ",.F.")
                } else {
                    (*f, ",.T.")
                };
                let name = "DEGENERATE_TOROIDAL_SURFACE('',";
                self.placed_with(name, &f, &[major.abs(), *minor], None, flag)
            }
            Surface::Nurbs(s) => self.patch(s.surface()),
        }
    }

    /// Repeated knots as numbers of times and as values.
    fn knots(&mut self, axes: &[&[f64]]) {
        let runs = |k: &[f64]| -> Vec<(f64, u64)> {
            let mut out: Vec<(f64, u64)> = Vec::new();
            for &k in k {
                match out.last_mut() {
                    Some(x) if x.0 == k => x.1 += 1,
                    _ => out.push((k, 1)),
                }
            }
            out
        };
        let axes: Vec<_> = axes.iter().map(|k| runs(k)).collect();
        for a in &axes {
            self.list(a, |w, x| write_int(&mut w.buf, x.1));
            self.raw(",");
        }
        for a in &axes {
            self.list(a, |w, x| w.real(x.0));
            self.raw(",");
        }
        self.raw(".UNSPECIFIED.");
    }

    fn list<T>(&mut self, items: &[T], mut f: impl FnMut(&mut Self, &T)) {
        self.raw("(");
        for (i, x) in items.iter().enumerate() {
            if i > 0 {
                self.raw(",");
            }
            f(self, x);
        }
        self.raw(")");
    }

    fn nurbs_curve(&mut self, c: &NurbsCurve) -> Id {
        let mut points: Vec<Id> = Vec::with_capacity(c.control_points().len());
        let first = place(&c.control_points()[0]);
        let tiny = rounding(c.control_points());
        for (i, h) in c.control_points().iter().enumerate() {
            let p = place(h);
            points.push(if i > 0 && p.dist2(first) <= tiny {
                points[0]
            } else {
                self.point(p)
            });
        }
        let closed = if points[0] == points[points.len() - 1] {
            ".T."
        } else {
            ".F."
        };
        let rational = c.is_rational();
        let id = self.start(if rational {
            "(BOUNDED_CURVE()B_SPLINE_CURVE("
        } else {
            "B_SPLINE_CURVE_WITH_KNOTS('',"
        });
        write_int(&mut self.buf, c.degree() as u64);
        self.raw(",");
        self.ids(&points);
        self.raw(",.UNSPECIFIED.,");
        self.raw(closed);
        self.raw(",.F.");
        self.raw(if rational {
            ")B_SPLINE_CURVE_WITH_KNOTS("
        } else {
            ","
        });
        self.knots(&[c.knots()]);
        if rational {
            self.raw(")CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(");
            self.list(c.control_points(), |w, h| w.real(h[3]));
            self.raw(")REPRESENTATION_ITEM('')");
        }
        self.end();
        id
    }

    fn patch(&mut self, s: &NurbsSurface) -> Id {
        let key = numbers(s);
        if let Some(id) = self.patches.get(&key) {
            return *id;
        }
        let id = self.new_patch(s);
        self.patches.insert(key, id);
        id
    }

    fn new_patch(&mut self, s: &NurbsSurface) -> Id {
        let (nu, nv) = s.counts();
        let net = s.control_points();
        let at = |i: usize, j: usize| place(&net[i + j * nu]);
        // Rows of constant `u`, as the file wants them. Points that lie on each
        // other at a pole or where the surface closes are written once, also if
        // rounding has moved them apart. OpenCASCADE takes a surface for open
        // when the points of its ends are not exactly the same.
        let tiny = rounding(net);
        let same = |p: Point, q: Point| p.dist2(q) <= tiny;
        let mut rows: Vec<Vec<Id>> = Vec::with_capacity(nu);
        for i in 0..nu {
            let mut row: Vec<Id> = Vec::with_capacity(nv);
            for j in 0..nv {
                let p = at(i, j);
                row.push(if i > 0 && same(at(0, j), p) {
                    rows[0][j]
                } else if i > 0 && same(at(i - 1, j), p) {
                    rows[i - 1][j]
                } else if j > 0 && same(at(i, 0), p) {
                    row[0]
                } else {
                    self.point(p)
                });
            }
            rows.push(row);
        }
        let flag = |x: bool| if x { ".T." } else { ".F." };
        let closed_u = rows[0] == rows[nu - 1];
        let closed_v = rows.iter().all(|r| r[0] == r[nv - 1]);
        let rational = s.is_rational();
        let id = self.start(if rational {
            "(BOUNDED_SURFACE()B_SPLINE_SURFACE("
        } else {
            "B_SPLINE_SURFACE_WITH_KNOTS('',"
        });
        write_int(&mut self.buf, s.degrees().0 as u64);
        self.raw(",");
        write_int(&mut self.buf, s.degrees().1 as u64);
        self.raw(",");
        self.list(&rows, |w, r| w.ids(r));
        self.raw(",.UNSPECIFIED.,");
        self.raw(flag(closed_u));
        self.raw(",");
        self.raw(flag(closed_v));
        self.raw(",.F.");
        self.raw(if rational {
            ")B_SPLINE_SURFACE_WITH_KNOTS("
        } else {
            ","
        });
        self.knots(&[s.knots().0, s.knots().1]);
        if rational {
            self.raw(")GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(");
            let us: Vec<usize> = (0..nu).collect();
            let vs: Vec<usize> = (0..nv).collect();
            let weight = |i: usize, j: usize| {
                let w = net[i + j * nu][3];
                let near = |x: &f64| (x - w).abs() <= 1e-14 * w;
                let last =
                    |closed: bool, i: usize, n: usize| if closed && i == n - 1 { 0 } else { i };
                let first = net[last(closed_u, i, nu) + last(closed_v, j, nv) * nu][3];
                Some(first).filter(near).unwrap_or(w)
            };
            self.list(&us, |w, i| w.list(&vs, |w, j| w.real(weight(*i, *j))));
            self.raw(")REPRESENTATION_ITEM('')SURFACE()");
        }
        self.end();
        id
    }

    /// A curve that carries an edge from `t0` to `t1`. `start` is the point
    /// already written for the vertex there.
    fn curve(&mut self, c: &Curve, t0: f64, t1: f64, start: (Point, Id)) -> Id {
        match c {
            Curve::Line { o, d } => {
                let p = *o + *d * t0;
                let p = if p == start.0 { start.1 } else { self.point(p) };
                let d = self.direction(*d);
                let v = self.start("VECTOR('',");
                self.id(d);
                self.raw(",1.");
                self.end();
                let id = self.start("LINE('',");
                self.id(p);
                self.raw(",");
                self.id(v);
                self.end();
                id
            }
            Curve::Circle { f, r } => self.placed("CIRCLE('',", f, &[*r]),
            Curve::Ellipse { f, a, b } => self.placed("ELLIPSE('',", f, &[*a, *b]),
            Curve::Parabola { f, focal } => self.placed("PARABOLA('',", f, &[*focal]),
            Curve::Hyperbola { f, a, b } => self.placed("HYPERBOLA('',", f, &[*a, *b]),
            Curve::Nurbs(c) => {
                let whole = (t0, t1) == c.domain();
                let part = if whole { None } else { c.trimmed(t0, t1).ok() };
                self.nurbs_curve(part.as_ref().unwrap_or(c))
            }
            Curve::Section(_) => {
                self.accuracy = self.accuracy.max(self.tolerance);
                let s = fit(c, t0, t1, self.tolerance);
                let points: Vec<Id> = s.points.iter().map(|p| self.point(*p)).collect();
                let id = self.start("B_SPLINE_CURVE_WITH_KNOTS('',3,");
                self.ids(&points);
                self.raw(",.UNSPECIFIED.,.F.,.F.,(4");
                for _ in 2..s.knots.len() {
                    self.raw(",2");
                }
                self.raw(",4),(");
                for (i, k) in s.knots.iter().enumerate() {
                    if i > 0 {
                        self.raw(",");
                    }
                    self.real(*k);
                }
                self.raw("),.UNSPECIFIED.");
                self.end();
                id
            }
        }
    }

    fn body(
        &mut self,
        b: &Body,
        number: usize,
        name: &str,
        items: &mut Vec<Id>,
        messages: &mut Vec<String>,
    ) -> io::Result<()> {
        let plan = Plan::new(b, self.tolerance);
        self.known.clear();
        for f in &plan.failed {
            messages.push(format!("body {number}: found no seam for face {}", f.0));
        }
        // Vertices: the point and the instance that stands for it.
        let count = b
            .vertices()
            .map(|(id, _)| id.0 as usize + 1)
            .max()
            .unwrap_or(0);
        let mut old = vec![(Vec3::ZERO, 0, 0); count];
        for (id, v) in b.vertices() {
            old[id.0 as usize] = self.vertex(v.p);
        }
        let extra: Vec<_> = plan.extra.iter().map(|x| self.vertex(x.p)).collect();
        let at = |c: Corner| match c {
            Corner::Old(i) => old[i as usize],
            Corner::Extra(i) => extra[i as usize],
        };
        // Edges, cut where the plan says so.
        let mut pieces: Vec<Piece> = Vec::with_capacity(b.edge_count());
        let mut range = vec![(0u32, 0u32); plan.edge_slots()];
        let mut stops: Vec<(f64, Corner)> = Vec::new();
        for (id, e) in b.edges() {
            let first = pieces.len() as u32;
            edge_stops(e, plan.on_edge(id), &mut stops);
            let mut shared = None;
            for w in stops.windows(2) {
                let ((t0, from), (t1, to)) = (w[0], w[1]);
                let start = at(from);
                let curve = match (shared, &e.geom.curve) {
                    (Some(c), _) => c,
                    (None, c) => self.curve(c, t0, t1, (start.0, start.1)),
                };
                if !matches!(e.geom.curve, Curve::Section(_) | Curve::Nurbs(_)) {
                    shared = Some(curve);
                }
                let id = self.edge(start.2, at(to).2, curve);
                pieces.push(Piece { id, from, to });
            }
            range[id.0 as usize] = (first, pieces.len() as u32);
            self.flush_full()?;
        }
        for lump in lumps(b) {
            let mut shells = Vec::with_capacity(1 + lump.voids.len());
            for (i, faces) in std::iter::once(&lump.outer).chain(&lump.voids).enumerate() {
                let mut ids = Vec::with_capacity(faces.len());
                for &f in faces {
                    ids.push(self.face(b, f, &plan, &pieces, &range, &at, i > 0));
                    self.flush_full()?;
                }
                let id = self.start("CLOSED_SHELL('',");
                self.ids(&ids);
                self.end();
                shells.push(id);
            }
            // The shell around a hollow is written with its normals away from
            // the hollow and then turned over, as other systems do.
            for s in &mut shells[1..] {
                let id = self.start("ORIENTED_CLOSED_SHELL('',*,");
                self.id(*s);
                self.raw(",.F.");
                self.end();
                *s = id;
            }
            items.push(self.start(if shells.len() == 1 {
                "MANIFOLD_SOLID_BREP("
            } else {
                "BREP_WITH_VOIDS("
            }));
            self.string(name);
            self.raw(",");
            self.id(shells[0]);
            if shells.len() > 1 {
                self.raw(",");
                self.ids(&shells[1..]);
            }
            self.end();
        }
        self.flush()
    }

    fn vertex(&mut self, p: Point) -> (Point, Id, Id) {
        let point = self.point(p);
        let id = self.start("VERTEX_POINT('',");
        self.id(point);
        self.end();
        (p, point, id)
    }

    fn edge(&mut self, a: Id, b: Id, curve: Id) -> Id {
        let id = self.start("EDGE_CURVE('',");
        self.id(a);
        self.raw(",");
        self.id(b);
        self.raw(",");
        self.id(curve);
        self.raw(",.T.");
        self.end();
        id
    }

    fn face(
        &mut self,
        b: &Body,
        id: FaceId,
        plan: &Plan,
        pieces: &[Piece],
        range: &[(u32, u32)],
        at: &impl Fn(Corner) -> (Point, Id, Id),
        turn: bool,
    ) -> Id {
        let f = b.face(id);
        let cut = plan.faces[id.0 as usize].as_ref();
        let surface = match cut.map(|c| &c.surface) {
            None => self.surface(&f.surface),
            Some(Shown::Turned(s)) => self.surface(s),
            Some(Shown::Patch(s)) => match self.known.get(&Arc::as_ptr(s)) {
                Some(id) => *id,
                None => {
                    let id = self.patch(s);
                    self.known.insert(Arc::as_ptr(s), id);
                    id
                }
            },
        };
        let mut loops: Vec<Vec<Use>> = Vec::with_capacity(f.loops.len());
        for l in &f.loops {
            let mut uses = Vec::with_capacity(l.len() + 2);
            for x in l.iter() {
                let (i, j) = range[x.edge.0 as usize];
                let own = pieces[i as usize..j as usize].iter();
                if x.fwd {
                    uses.extend(own.map(|p| Use {
                        edge: p.id,
                        fwd: true,
                        from: p.from,
                    }));
                } else {
                    let back = own.rev();
                    uses.extend(back.map(|p| Use {
                        edge: p.id,
                        fwd: false,
                        from: p.to,
                    }));
                }
            }
            loops.push(uses);
        }
        if let Some(cut) = cut.filter(|c| !c.cuts.is_empty()) {
            let mut seams = Vec::new();
            for c in &cut.cuts {
                let (p, q) = (at(c.a), at(c.b));
                let curve = self.curve(&c.curve, c.t0, c.t1, (p.0, p.1));
                seams.push((self.edge(p.2, q.2, curve), c));
            }
            if cut.round > 0 {
                open_torus(&mut loops, &seams, cut.round, f.sense);
            } else {
                open_up(&mut loops, &seams);
            }
        } else if loops.len() > 1 {
            // The loop around all others comes first.
            let size = |l: &heartwood::topo::Loop| {
                let bb = l.iter().map(|x| b.edge(x.edge).geom.bbox);
                bb.fold(heartwood::math::Aabb::EMPTY, |a, c| a.union(c))
                    .diagonal()
            };
            let sizes: Vec<f64> = f.loops.iter().map(size).collect();
            let outer = (0..sizes.len()).max_by(|&i, &j| sizes[i].total_cmp(&sizes[j]));
            loops.swap(0, outer.unwrap_or(0));
        }
        let mut bounds = Vec::with_capacity(loops.len());
        let mut uses = Vec::new();
        for (i, l) in loops.iter().enumerate() {
            uses.clear();
            for u in l {
                let id = self.start("ORIENTED_EDGE('',*,*,");
                self.id(u.edge);
                self.raw(if u.fwd { ",.T." } else { ",.F." });
                self.end();
                uses.push(id);
            }
            let l = self.start("EDGE_LOOP('',");
            self.ids(&uses);
            self.end();
            let id = self.start(if i == 0 {
                "FACE_OUTER_BOUND('',"
            } else {
                "FACE_BOUND('',"
            });
            self.id(l);
            // Turning a face over turns its loops over as well.
            self.raw(if turn { ",.F." } else { ",.T." });
            self.end();
            bounds.push(id);
        }
        let id = self.start("ADVANCED_FACE('',");
        self.ids(&bounds);
        self.raw(",");
        self.id(surface);
        let same = (f.sense != turn) != inner(&f.surface);
        self.raw(if same { ",.T." } else { ",.F." });
        self.end();
        id
    }

    fn header(&mut self, opts: &WriteOptions) {
        self.raw("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n");
        self.raw("FILE_NAME(");
        self.string(&opts.name);
        self.raw(",");
        let time = opts.time.clone().unwrap_or_else(now);
        self.string(&time);
        self.raw(",(''),(''),'Heartwood','Heartwood','');\n");
        self.raw(match opts.schema {
            Schema::Ap214 => "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 3 1 1 }'));\n",
            Schema::Ap242 => {
                "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }'));\n"
            }
        });
        self.raw("ENDSEC;\nDATA;\n");
    }

    /// An instance that is written as it stands.
    fn text(&mut self, text: &str) -> Id {
        let id = self.start(text);
        self.raw(";\n");
        id
    }

    /// The units, and what the products of a file have in common.
    fn shared(&mut self, opts: &WriteOptions) -> Shared {
        let (about, status, year) = match opts.schema {
            Schema::Ap214 => (
                "core data for automotive mechanical design processes",
                "automotive_design",
                2000,
            ),
            Schema::Ap242 => (
                "managed model based 3d engineering",
                "ap242_managed_model_based_3d_engineering",
                2014,
            ),
        };
        let metric = |prefix: &str| format!("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT({prefix},.METRE.))");
        let length = match opts.unit {
            Unit::Millimetre => self.text(&metric(".MILLI.")),
            Unit::Centimetre => self.text(&metric(".CENTI.")),
            Unit::Metre => self.text(&metric("$")),
            Unit::Inch => {
                let mm = self.text(&metric(".MILLI."));
                let m = format!("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#{mm})");
                let m = self.text(&m);
                let e = self.text("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
                self.text(&format!(
                    "(CONVERSION_BASED_UNIT('INCH',#{m})LENGTH_UNIT()NAMED_UNIT(#{e}))"
                ))
            }
        };
        let angle = self.text("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        let solid = self.text("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
        let accuracy = self.start("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(");
        self.real(self.accuracy / self.unit);
        self.raw(&format!(
            "),#{length},'distance_accuracy_value','confusion accuracy'"
        ));
        self.end();
        let units = self.text(&format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{accuracy}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid}))REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY'))"
        ));
        let context = self.text(&format!("APPLICATION_CONTEXT('{about}')"));
        self.text(&format!(
            "APPLICATION_PROTOCOL_DEFINITION('international standard','{status}',{year},#{context})"
        ));
        let product = self.text(&format!("PRODUCT_CONTEXT('',#{context},'mechanical')"));
        let definition = self.text(&format!(
            "PRODUCT_DEFINITION_CONTEXT('part definition',#{context},'design')"
        ));
        Shared {
            units,
            product,
            definition,
        }
    }

    /// A product with its solids in `items` and the products in it.
    fn product(
        &mut self,
        part: &Part,
        p: &Product,
        mut items: Vec<Id>,
        shared: &Shared,
        ids: &mut Ids,
        done: &[Written],
    ) -> Written {
        let origin = items[0];
        let kind = if items.len() > 1 || part.children.is_empty() {
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',"
        } else {
            "SHAPE_REPRESENTATION('',"
        };
        let product = self.start("PRODUCT(");
        self.string(&ids.new_id(&part.name));
        self.raw(",");
        self.string(&part.name);
        self.raw(&format!(",'',(#{}));\n", shared.product));
        self.text(&format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"
        ));
        let formation = self.text(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let definition = self.text(&format!(
            "PRODUCT_DEFINITION('design','',#{formation},#{})",
            shared.definition
        ));
        let shape = self.text(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        let first = items.len();
        for (_, to) in &p.children {
            items.push(self.placement(to));
        }
        let own = self.start(kind);
        self.ids(&items);
        self.raw(",");
        self.id(shared.units);
        self.end();
        self.text(&format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{own})"));
        for (i, (child, _)) in p.children.iter().enumerate() {
            let (inner, its) = done[*child];
            let (at, n) = (items[first + i], self.next);
            self.start("NEXT_ASSEMBLY_USAGE_OCCURRENCE(");
            self.string(&n.to_string());
            self.raw(",");
            self.string(&part.children[i].name);
            self.raw(&format!(",'',#{definition},#{inner},$);\n"));
            self.text(&format!("PRODUCT_DEFINITION_SHAPE('','',#{n})"));
            self.text(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{origin},#{at})"));
            self.text(&format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{its},#{own})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{})SHAPE_REPRESENTATION_RELATIONSHIP())",
                n + 2
            ));
            self.text(&format!(
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{},#{})",
                n + 3,
                n + 1
            ));
        }
        (definition, own)
    }
}

/// The square of the distance that rounding may put between two control points
/// that should be the same.
fn rounding(net: &[Hom]) -> f64 {
    let far = |p: Point| p.x.abs().max(p.y.abs()).max(p.z.abs());
    let reach = net.iter().fold(0.0, |r: f64, h| r.max(far(place(h))));
    powi(1e-14 * reach, 2)
}

fn place(h: &Hom) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}

/// Whether a surface is the inner one of the two that a tube wider than its ring makes. In
/// a file its normal points towards the axis.
fn inner(s: &Surface) -> bool {
    matches!(s, Surface::Torus { major, .. } if *major < 0.0)
}

/// Parameters and vertices along an edge, cuts included. For a ring the last
/// one repeats the first after a full turn.
fn edge_stops(e: &Edge, splits: impl Iterator<Item = (f64, u32)>, out: &mut Vec<(f64, Corner)>) {
    out.clear();
    let g = &e.geom;
    let inner = splits.map(|s| (s.0, Corner::Extra(s.1)));
    if e.is_ring() {
        out.extend(inner);
        if let Some(&(t, c)) = out.first() {
            out.push((t + (g.t1 - g.t0), c));
        }
    } else {
        out.push((g.t0, Corner::Old(e.v[0].0)));
        out.extend(inner);
        out.push((g.t1, Corner::Old(e.v[1].0)));
    }
}

/// Joins loops along their seams. The seam runs forwards behind the first loop
/// and backwards behind the second.
fn open_up(loops: &mut Vec<Vec<Use>>, seams: &[(Id, &Cut)]) {
    let mut merged: Vec<Use> = Vec::new();
    for s in seams {
        // Takes the loop that starts at a corner, turned so that it does.
        let mut take = |c: Corner| {
            for i in 0..loops.len() {
                if let Some(k) = loops[i].iter().position(|u| u.from == c) {
                    let mut l = loops.remove(i);
                    l.rotate_left(k);
                    return l;
                }
            }
            Vec::new()
        };
        // Earlier seams may have used up the loop at either end.
        let own = |m: &[Use], c: Corner| m.iter().position(|u| u.from == c);
        let mut one = std::mem::take(&mut merged);
        let (a, b);
        if let Some(k) = own(&one, s.1.a) {
            one.rotate_left(k);
            (a, b) = (one, take(s.1.b));
        } else if let Some(k) = own(&one, s.1.b) {
            one.rotate_left(k);
            (a, b) = (take(s.1.a), one);
        } else {
            debug_assert!(
                one.is_empty(),
                "the seams of a face do not follow each other"
            );
            (a, b) = (take(s.1.a), take(s.1.b));
        }
        let (fwd, back) = both(s);
        merged = a;
        merged.push(fwd);
        merged.extend(b);
        merged.push(back);
    }
    loops.insert(0, merged);
}

/// A seam as its face uses it, once in each direction.
fn both((edge, c): &(Id, &Cut)) -> (Use, Use) {
    let one = |fwd: bool, from: Corner| Use { edge: *edge, fwd, from };
    (one(true, c.a), one(false, c.b))
}

/// Joins loops along the seams of a whole torus, of which the first `round` go round the
/// axis and the others round the tube. They cut the face open so that all of them, and all
/// holes that they meet, are in one loop.
fn open_torus(loops: &mut Vec<Vec<Use>>, seams: &[(Id, &Cut)], round: usize, sense: bool) {
    // Each seam in both directions with the corner where it ends. The numbers of the
    // directions go anticlockwise: round the axis, round the tube, and back.
    let mut ways: Vec<(Use, Corner, usize)> = Vec::new();
    for (i, s) in seams.iter().enumerate() {
        let (there, back) = both(s);
        let along = (i >= round) as usize;
        ways.extend([(there, s.1.b, along), (back, s.1.a, along + 2)]);
    }
    let mut own = std::mem::take(loops);
    let mut met = vec![false; own.len()];
    let start = if sense { 0 } else { 2 * round };
    let mut all = Vec::new();
    let mut way = start;
    loop {
        let (u, end, along) = ways[way];
        all.push(u);
        let hole = own.iter().enumerate().find_map(|(i, l)| {
            l.iter().position(|u| u.from == end).map(|k| (i, k))
        });
        let leaves = |c: Corner, d: Option<usize>| {
            ways.iter().position(|w| w.0.from == c && d.is_none_or(|d| w.2 == d))
        };
        let next = if let Some((i, k)) = hole {
            // Along the hole up to the next seam.
            met[i] = true;
            let l = &own[i];
            let mut j = k;
            loop {
                all.push(l[j]);
                j = (j + 1) % l.len();
                if let Some(w) = leaves(l[j].from, None) {
                    break Some(w);
                }
            }
        } else {
            // Where the two lines cross, the face goes on round the first corner on its side.
            let turn = if sense { 1 } else { 3 };
            (0..4).find_map(|i| leaves(end, Some((along + turn + i * (4 - turn)) % 4)))
        };
        match next {
            Some(w) if w != start && all.len() <= 1_000_000 => way = w,
            _ => break,
        }
    }
    let mut met = met.into_iter();
    own.retain(|_| met.next() != Some(true));
    loops.push(all);
    loops.append(&mut own);
}

/// The current time in UTC, as the file header wants it.
fn now() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let s = since.map_or(0, |d| d.as_secs());
    let (days, s) = ((s / 86400) as i64, s % 86400);
    // Days are counted from 1 March of year 0, so leap days come last.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}
