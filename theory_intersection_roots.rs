//! Curve against surface: are the crossings `curve_surface` returns the ones
//! that a function within the tolerance of the distance must have as well?
//!
//! The reference is the order of signs of the distance on a dense grid, where a
//! sign counts only beyond the tolerance. Lines and circles are placed so that
//! they meet the surface to the order two, three and four, and then moved off.
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::curve_surface;
use heartwood::math::poly::Zeros;
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Vec3};

const TOL: f64 = 1e-7;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn dir(&mut self) -> Vec3 {
        loop {
            let v = vec3(self.next() - 0.5, self.next() - 0.5, self.next() - 0.5);
            if v.norm() > 0.05 && v.norm() < 0.5 {
                return v.unit();
            }
        }
    }
}

/// Signs beyond the tolerance in order, without repeats. `None` when a value
/// is so close to the tolerance that either answer is right.
fn dense(c: &Curve, s: &Surface, t0: f64, t1: f64, near: f64) -> Option<Vec<i8>> {
    let mut out: Vec<i8> = Vec::new();
    let mut top = 0.0f64;
    let mut unsure = false;
    let mut ts: Vec<f64> = (0..=4000).map(|i| t0 + (t1 - t0) * i as f64 / 4000.0).collect();
    // More places around the contact, closer and closer.
    for i in 0..=4000 {
        let x = i as f64 / 2000.0 - 1.0;
        ts.push(near + x.powi(3) * 0.5 * (t1 - t0));
    }
    ts.retain(|t| (t0..=t1).contains(t));
    ts.sort_by(f64::total_cmp);
    let finish = |top: f64, unsure: &mut bool| {
        if (top.abs() - TOL).abs() < 0.02 * TOL {
            *unsure = true;
        }
    };
    for t in ts {
        let g = s.dist(c.eval(t));
        if g * top < 0.0 {
            finish(top, &mut unsure);
            top = 0.0;
        }
        if g.abs() > top.abs() {
            top = g;
        }
        if g.abs() > TOL && out.last() != Some(&(g.signum() as i8)) {
            out.push(g.signum() as i8);
        }
    }
    finish(top, &mut unsure);
    (!unsure).then_some(out)
}

fn ours(z: &Zeros, c: &Curve, s: &Surface, t0: f64, t1: f64) -> Vec<i8> {
    let mut out: Vec<i8> = Vec::new();
    let mut put = |v: i8| {
        if v != 0 && out.last() != Some(&v) {
            out.push(v);
        }
    };
    if z.points().is_empty() {
        for t in [t0, t1] {
            let g = s.dist(c.eval(t));
            put(if g > TOL { 1 } else if g < -TOL { -1 } else { 0 });
        }
    }
    for p in z.points() {
        put(p.before);
        put(p.after);
    }
    out
}

fn main() {
    let o = vec3(0.0, 0.0, 0.0);
    let z = vec3(0.0, 0.0, 1.0);
    let mut rng = Rng(0x9e3779b97f4a7c15);
    println!("{:<44} {:>5} {:>6} {:>6}  first", "contact", "runs", "unsure", "wrong");
    for scale in [1.0, 100.0] {
        for (name, kind) in [
            ("line, order 2, torus", 0),
            ("line, order 3, torus (asymptotic direction)", 1),
            ("line, order 4, torus (top circle)", 2),
            ("circle, order 2 to 4, torus (at the top)", 3),
            ("circle, osculating, cylinder", 4),
            ("line near the apex, cone", 5),
            ("line, no contact, any surface", 6),
        ] {
            let (mut runs, mut unsure, mut wrong) = (0, 0, 0);
            // How many runs change sides 0, 1, 2 ... times, and how many hold a touch.
            let (mut changes, mut touches) = ([0; 6], 0);
            let mut first = String::new();
            for i in 0..400 {
                let (major, minor) = (2.0 * scale, 0.7 * scale);
                let ring = Surface::Torus { f: Frame::from_z(o, z), major, minor };
                let v = match kind {
                    1 => std::f64::consts::PI * (0.55 + 0.9 * rng.next()),
                    2 | 3 => 0.5 * std::f64::consts::PI,
                    _ => std::f64::consts::TAU * rng.next(),
                };
                let (sv, cv) = v.sin_cos();
                let p = vec3(major + minor * cv, 0.0, minor * sv);
                let (n, m, t) = (vec3(cv, 0.0, sv), vec3(-sv, 0.0, cv), vec3(0.0, 1.0, 0.0));
                // Curvatures along the tube's circle and across it.
                let (k1, k2) = (1.0 / minor, cv / (major + minor * cv));
                let size = 10f64.powf(-10.0 + 9.0 * rng.next()) * if i % 2 == 0 { 1.0 } else { -1.0 };
                let off = if i % 10 == 0 { 0.0 } else { size };
                let turn = if i % 3 == 0 { 0.0 } else { size.abs().sqrt() * (rng.next() - 0.5) };
                let l = 4.0 * scale;
                let (c, s, t0, t1) = match kind {
                    0..=2 => {
                        let d = match kind {
                            0 => m * rng.next() + t * (rng.next() - 0.5),
                            1 => m * (-k2).max(0.0).sqrt() + t * k1.sqrt(),
                            _ => t,
                        };
                        let d = (d.unit() + n * (turn / scale)).unit();
                        (Curve::Line { o: p + n * off, d }, ring, -l * (0.5 + 0.5 * rng.next()), l)
                    }
                    3 => {
                        // Circles through the top of the tube along the ring, with
                        // centres on either side.
                        let r = scale * (0.5 + 3.0 * rng.next());
                        let side = if i % 4 < 2 { 1.0 } else { -1.0 };
                        let f = Frame::from_zx(p + n * off - m * (-side * r), n, m * -side);
                        (Curve::Circle { f, r }, ring, -2.0, 2.5)
                    }
                    4 => {
                        // The ellipse of a tilted plane has this circle as its
                        // circle of curvature.
                        let a = 0.2 + rng.next();
                        let cyl = Surface::Cylinder { f: Frame::from_z(o, z), r: scale };
                        let (sa, ca) = a.sin_cos();
                        let r = if i % 2 == 0 { scale * ca * ca } else { scale / (ca * ca) };
                        let e = if i % 4 < 2 { vec3(0.0, ca, sa) } else { vec3(0.0, 1.0, 0.0) };
                        let x = vec3(1.0, 0.0, 0.0);
                        let f = Frame::from_zx(x * (scale - r + off), x.cross(e), x);
                        (Curve::Circle { f, r }, cyl, -2.0, 2.5)
                    }
                    5 => {
                        let cone = Surface::cone(Frame::from_z(o, z), scale, 0.5);
                        let x = cone.apex().unwrap();
                        let d = rng.dir();
                        (Curve::Line { o: x + rng.dir() * off, d }, cone, -l, l)
                    }
                    _ => {
                        let c = Curve::Line { o: rng.dir() * (2.0 * scale * rng.next()), d: rng.dir() };
                        let s = match i % 3 {
                            0 => ring,
                            1 => Surface::cone(Frame::from_z(o, rng.dir()), scale, 0.4),
                            _ => Surface::Cylinder { f: Frame::from_z(o, rng.dir()), r: scale },
                        };
                        (c, s, -l, l)
                    }
                };
                runs += 1;
                let Some(want) = dense(&c, &s, t0, t1, 0.0) else {
                    unsure += 1;
                    continue;
                };
                let zs = curve_surface(&c, t0, t1, &s, TOL);
                touches += zs.points().iter().any(|p| p.before * p.after > 0) as i32;
                changes[(want.len().max(1) - 1).min(5)] += 1;
                let got = ours(&zs, &c, &s, t0, t1);
                if got != want {
                    wrong += 1;
                    if first.is_empty() {
                        first = format!("run {i}: off {off:.1e} turn {turn:.1e}: signs {got:?}, right {want:?}");
                    }
                }
            }
            println!("{:<44} {runs:>5} {unsure:>6} {wrong:>6}  sides changed {changes:?}, with a touch {touches}  {first}", format!("{name}, size {scale}"));
        }
    }
}
