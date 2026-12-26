//! Primitive solids with their own line intervals, for volumes that owe nothing to the kernel.
use heartwood::audit::Rng;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives as prim;
use heartwood::topo::Body;

#[derive(Clone, Copy, Debug)]
pub enum Prim {
    Block { f: Frame, s: Vec3 },
    Cyl { f: Frame, r: f64, h: f64 },
    Cone { f: Frame, r0: f64, r1: f64, h: f64 },
    Ball { f: Frame, r: f64 },
    Torus { f: Frame, major: f64, minor: f64 },
}
use Prim::*;

type Iv = Vec<(f64, f64)>;

impl Prim {
    pub fn body(&self) -> Body {
        match self {
            Block { f, s } => prim::block(f, *s),
            Cyl { f, r, h } => prim::cylinder(f, *r, *h),
            Cone { f, r0, r1, h } => prim::cone(f, *r0, *r1, *h),
            Ball { f, r } => prim::sphere(f, *r),
            Torus { f, major, minor } => prim::torus(f, *major, *minor),
        }
    }
    pub fn frame(&self) -> &Frame {
        match self { Block { f, .. } | Cyl { f, .. } | Cone { f, .. } | Ball { f, .. } | Torus { f, .. } => f }
    }
    pub fn volume(&self) -> f64 {
        use std::f64::consts::PI;
        match self {
            Block { s, .. } => s.x * s.y * s.z,
            Cyl { r, h, .. } => PI * r * r * h,
            Cone { r0, r1, h, .. } => PI * h * (r0 * r0 + r0 * r1 + r1 * r1) / 3.0,
            Ball { r, .. } => 4.0 / 3.0 * PI * r * r * r,
            Torus { major, minor, .. } => 2.0 * PI * PI * major * minor * minor,
        }
    }
    /// A ball that holds the solid.
    pub fn hull(&self) -> (Vec3, f64) {
        match self {
            Block { f, s } => (f.o + f.x * (s.x * 0.5) + f.y * (s.y * 0.5) + f.z * (s.z * 0.5), 0.5 * s.norm()),
            Cyl { f, r, h } => (f.o + f.z * (0.5 * h), (r * r + 0.25 * h * h).sqrt()),
            Cone { f, r0, r1, h } => (f.o + f.z * (0.5 * h), (r0.max(*r1).powi(2) + 0.25 * h * h).sqrt()),
            Ball { f, r } => (f.o, *r),
            Torus { f, major, minor } => (f.o, major + minor),
        }
    }
    /// Where the line is inside. `o` should be near the solid.
    pub fn line(&self, o: Vec3, d: Vec3) -> Iv {
        let f = self.frame();
        let q = o - f.o;
        let (p, w) = (vec3(q.dot(f.x), q.dot(f.y), q.dot(f.z)), vec3(d.dot(f.x), d.dot(f.y), d.dot(f.z)));
        let slab = |p: f64, w: f64, lo: f64, hi: f64| -> (f64, f64) {
            if w.abs() < 1e-300 { return if p >= lo && p <= hi { (f64::NEG_INFINITY, f64::INFINITY) } else { (1.0, 0.0) } }
            let (a, b) = ((lo - p) / w, (hi - p) / w);
            (a.min(b), a.max(b))
        };
        let cap = |a: (f64, f64), b: (f64, f64)| (a.0.max(b.0), a.1.min(b.1));
        let one = |a: (f64, f64)| if a.0 < a.1 { vec![a] } else { vec![] };
        // a t^2 + 2 b t + c <= 0
        let quad = |a: f64, b: f64, c: f64| -> Iv {
            if a.abs() < 1e-300 {
                if b.abs() < 1e-300 { return if c <= 0.0 { vec![(f64::NEG_INFINITY, f64::INFINITY)] } else { vec![] } }
                let t = -c / (2.0 * b);
                return if b > 0.0 { vec![(f64::NEG_INFINITY, t)] } else { vec![(t, f64::INFINITY)] };
            }
            let disc = b * b - a * c;
            if disc <= 0.0 { return if a < 0.0 { vec![(f64::NEG_INFINITY, f64::INFINITY)] } else { vec![] } }
            let s = disc.sqrt();
            let k = if b > 0.0 { -b - s } else { -b + s };
            let (x, y) = (k / a, c / k);
            let (x, y) = (x.min(y), x.max(y));
            if a > 0.0 { vec![(x, y)] } else { vec![(f64::NEG_INFINITY, x), (y, f64::INFINITY)] }
        };
        match self {
            Block { s, .. } => one(cap(cap(slab(p.x, w.x, 0.0, s.x), slab(p.y, w.y, 0.0, s.y)), slab(p.z, w.z, 0.0, s.z))),
            Cyl { r, h, .. } => {
                let z = slab(p.z, w.z, 0.0, *h);
                quad(w.x * w.x + w.y * w.y, p.x * w.x + p.y * w.y, p.x * p.x + p.y * p.y - r * r).into_iter().flat_map(|i| one(cap(i, z))).collect()
            }
            Cone { r0, r1, h, .. } => {
                let z = slab(p.z, w.z, 0.0, *h);
                let k = (r1 - r0) / h;
                let (m, n) = (r0 + k * p.z, k * w.z);
                quad(w.x * w.x + w.y * w.y - n * n, p.x * w.x + p.y * w.y - m * n, p.x * p.x + p.y * p.y - m * m)
                    .into_iter().flat_map(|i| one(cap(i, z))).collect()
            }
            Ball { r, .. } => quad(w.norm2(), p.dot(w), p.norm2() - r * r),
            Torus { major, minor, .. } => {
                // (|x|^2 + R^2 - r^2)^2 <= 4 R^2 (x^2 + y^2), from the point next to the centre.
                let t0 = -p.dot(w) / w.norm2();
                let p = p + w * t0;
                let k = p.norm2() + major * major - minor * minor;
                let (a, r4) = (w.norm2(), 4.0 * major * major);
                let c = [k * k - r4 * (p.x * p.x + p.y * p.y), -r4 * 2.0 * (p.x * w.x + p.y * w.y),
                    2.0 * k * a - r4 * (w.x * w.x + w.y * w.y), 0.0, a * a];
                let far = (major + minor) * 1.01 / w.norm();
                let rs = roots(&c, -far, far);
                let mut out = vec![];
                let mut ts = vec![-far];
                ts.extend(rs);
                ts.push(far);
                for x in ts.windows(2) {
                    let m = 0.5 * (x[0] + x[1]);
                    if x[1] > x[0] && horner(&c, m) < 0.0 { out.push((x[0] + t0, x[1] + t0)); }
                }
                out
            }
        }
    }
}

fn horner(c: &[f64], x: f64) -> f64 { c.iter().rev().fold(0.0, |a, k| a * x + k) }

/// Real roots of a polynomial between `lo` and `hi`, by the roots of its derivative.
fn roots(c: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    if c.len() < 2 { return vec![]; }
    let d: Vec<f64> = c.iter().enumerate().skip(1).map(|(i, k)| i as f64 * k).collect();
    let mut ts = vec![lo];
    ts.extend(roots(&d, lo, hi));
    ts.push(hi);
    let mut out = vec![];
    for w in ts.windows(2) {
        let (mut a, mut b) = (w[0], w[1]);
        let (fa, fb) = (horner(c, a), horner(c, b));
        if (fa > 0.0) == (fb > 0.0) { continue; }
        for _ in 0..70 {
            let m = 0.5 * (a + b);
            if (horner(c, m) > 0.0) == (fa > 0.0) { a = m } else { b = m }
        }
        out.push(0.5 * (a + b));
    }
    out
}

pub fn common_len(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let mut s = 0.0;
    for x in a { for y in b { s += (x.1.min(y.1) - x.0.max(y.0)).max(0.0) } }
    s
}

/// The common volume counted along `n * n` lines, and an estimate of its error from two halves.
pub fn count(a: &Prim, b: &Prim, n: usize, seed: u64) -> (f64, f64) {
    let ((p, r), (q, s)) = (a.hull(), b.hull());
    let (c, r) = if r < s { (p, r) } else { (q, s) };
    let mut rng = Rng::new(seed);
    let d = vec3(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5).unit();
    let f = Frame::from_z(c, d);
    let h = 2.0 * r / n as f64;
    let mut sum = [0.0; 2];
    for i in 0..n { for j in 0..n {
        let (x, y) = ((i as f64 + rng.unit()) * h - r, (j as f64 + rng.unit()) * h - r);
        if x * x + y * y > r * r { continue; }
        let o = c + f.x * x + f.y * y;
        sum[(i + j) % 2] += common_len(&a.line(o, d), &b.line(o, d));
    } }
    ((sum[0] + sum[1]) * h * h, (sum[0] - sum[1]).abs() * h * h)
}

pub struct Got { pub v: [Result<f64, String>; 3], pub off: f64, pub note: String }

/// All three operations with every check there is.
pub fn all(a: &Body, b: &Body, va: f64, vb: f64, audit: bool) -> Got {
    use heartwood::boolean::{Op, boolean};
    use heartwood::topo::check;
    let mut off = 0.0f64;
    let mut note = String::new();
    let v = [Op::Union, Op::Intersect, Op::Subtract].map(|op| {
        let c = std::panic::catch_unwind(|| boolean(a, b, op)).map_err(|_| "PANIC".to_string())?.map_err(|e| format!("{e:?}").split('(').next().unwrap().to_string())?;
        if let Err(e) = check(&c, 1e-6) { note += &format!(" {op:?} check {e};"); }
        if audit {
            if let Err(e) = heartwood::audit::audit_body(&c) { note += &format!(" {op:?} audit {e};"); }
            if let Err(e) = heartwood::audit::audit_boolean(a, b, &c, |x, y| op.keeps(x, y), 30, 5) { note += &format!(" {op:?} audit {e};"); }
        }
        for (_, f) in c.faces() { for x in f.fins() {
            let g = &c.edge(x.edge).geom;
            for k in 0..=200 {
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 200.0);
                let d = f.surface.dist(p).abs();
                off = if d.is_nan() { f64::INFINITY } else { off.max(d) };
            }
        } }
        Ok(heartwood::mass::volume(&c))
    });
    if let (Ok(u), Ok(i)) = (&v[0], &v[1]) { let e = (va + vb - u - i).abs() / (va + vb); if e > 1e-8 + 3e-7 * va.min(vb).powf(2.0 / 3.0) / (va + vb) { note += &format!(" union law {e:.1e};"); } }
    if let (Ok(i), Ok(s)) = (&v[1], &v[2]) { let e = (va - s - i).abs() / va.max(1e-300); if e > 1e-8 + 3e-7 * vb.min(va).powf(2.0 / 3.0) / va { note += &format!(" difference law {e:.1e} ({:.3e});", va - s - i); } }
    Got { v, off, note }
}

pub fn show(name: &str, a: &Prim, b: &Prim, want: Option<f64>) {
    let g = all(&a.body(), &b.body(), a.volume(), b.volume(), true);
    let (c, e) = count(a, b, 400, 1);
    let f = |r: &Result<f64, String>| match r { Ok(v) => format!("{v:.9}"), Err(e) => e.clone() };
    println!("{name}: common {} want {} count {c:.4}±{e:.4} | union {} sub {} | off {:.1e}{}", f(&g.v[1]),
        want.map_or("?".into(), |w| format!("{w:.9}")), f(&g.v[0]), f(&g.v[2]), g.off, g.note);
}

pub fn at(x: f64, y: f64, z: f64) -> Frame { Frame::WORLD.at(vec3(x, y, z)) }
pub fn along(o: Vec3, z: Vec3) -> Frame { Frame::from_z(o, z) }
