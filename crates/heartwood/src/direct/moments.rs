//! Finds edges that are gone for a while on the way of an edit.
//!
//! The end of an edit shows whether every edge has a length there. It does not
//! show whether one had none on the way. The corners at the ends of a wall can
//! come together and part again, and a face that vanished does not come back.
//!
//! An edge loses its length where the surfaces of its two faces and of the faces
//! at its ends pass through one point. It loses a corner where the line of two of
//! the surfaces there touches the third. Both are equations in the place on the
//! way, and all their roots can be found. So nothing here depends on how close
//! together one looks.
//!
//! - Two planes share a line, and on it every other surface is an equation of
//!   second degree. Two of these with a common root mean a common point.
//! - Two round surfaces with parallel axes that open alike differ by a plane,
//!   which can take the place of one of them.
//! - On a single plane the other surfaces are conics. That three of them share a
//!   point, or that two of them touch, are determinants.
//!
//! For faces that only shift all of these are polynomials of degree eight at
//! most. Faces that turn give trigonometric functions, which polynomials of high
//! degree follow closely over a small angle.
//!
//! One case needs no look: the lines that meet a ball, a cylinder or a cone form
//! a convex set together with its radius. So the corner of a round face with two
//! planes that only shift is there all the way when it is there at both ends.
//!
//! Not looked at are rings, edges with a torus next to them or at their ends,
//! and edges where no plane takes part. For these the end is all there is, as it
//! is for edges where two faces pass smoothly into each other. The solver still
//! follows a corner that goes far, and a point of every ring. So what can go
//! unseen there is an edge that loses its length and gets it back, and a corner or
//! a ring that is gone for less than one step of the solver.

use super::solve::Flaw;
use super::web::{NONE, Web};
use crate::TOL;
use crate::geom::Surface;
use crate::math::poly::{MAX_DEGREE, nodes, roots_from_values, turning_points};
use crate::math::{Point, Vec3};
use smallvec::SmallVec;

/// The points `x` with `a |x|^2 + b (z . x)^2 + 2 n . x + c = 0`. Here `a` is 1
/// for a round surface and 0 for a plane, which has no `b` either.
#[derive(Clone, Copy, Debug)]
struct Form {
    a: f64,
    b: f64,
    z: Vec3,
    n: Vec3,
    c: f64,
}

type Forms = SmallVec<[Form; 4]>;

/// The angle over which one polynomial follows a face that turns.
const TURN: f64 = 0.5;

fn is_along(a: Vec3, b: Vec3) -> bool {
    a.cross(b).norm2() < 1e-24 * a.norm2() * b.norm2()
}

impl Form {
    /// The equation of a surface seen from `o`, with `unit` as the unit of
    /// length. `None` for a torus, which has no equation of this kind.
    fn of(s: &Surface, o: Point, unit: f64) -> Option<Form> {
        let f = s.frame();
        let (z, d) = (f.z, (f.o - o) / unit);
        let h = z.dot(d);
        // Around an axis, with the radius growing by `t` for each step along it.
        let around = |r: f64, t: f64| {
            let r = r / unit - t * h;
            Form {
                a: 1.0,
                b: -(1.0 + t * t),
                z,
                n: z * (h - r * t) - d,
                c: d.norm2() - h * h - r * r,
            }
        };
        Some(match s {
            Surface::Plane(_) => Form { a: 0.0, b: 0.0, z, n: z * 0.5, c: -h },
            Surface::Sphere { r, .. } => {
                Form { a: 1.0, b: 0.0, z, n: -d, c: d.norm2() - (r / unit) * (r / unit) }
            }
            Surface::Cylinder { r, .. } => around(*r, 0.0),
            Surface::Cone { r, sin, cos, .. } => around(*r, sin / cos),
            Surface::Torus { .. } | Surface::Nurbs(_) => return None,
        })
    }

    fn is_flat(&self) -> bool {
        self.a == 0.0
    }

    /// What the equation gives at a point, with the size of its terms.
    fn at(&self, x: Point) -> (f64, f64) {
        let h = self.z.dot(x);
        let [a, b, n] = [self.a * x.norm2(), self.b * h * h, 2.0 * self.n.dot(x)];
        (a + b + n + self.c, a.abs() + b.abs() + n.abs() + self.c.abs())
    }

    /// The plane through all points that two round surfaces share. Surfaces that
    /// bend in different ways only have one within a plane `floor` that is square
    /// to their axes.
    fn minus(&self, o: &Form, floor: Option<&Form>) -> Option<Form> {
        let mut out = Form { a: 0.0, b: 0.0, z: self.z, n: self.n - o.n, c: self.c - o.c };
        if (self.b - o.b).abs() < 1e-14 && (self.b == 0.0 || is_along(self.z, o.z)) {
            return Some(out);
        }
        let floor = floor?;
        for (x, sign) in [(self, 1.0), (o, -1.0)] {
            if x.b != 0.0 {
                if !is_along(x.z, floor.n) {
                    return None;
                }
                // All of the floor lies at this height.
                let h = 0.5 * floor.c * x.z.dot(floor.n) / floor.n.norm2();
                out.c += sign * x.b * h * h;
            }
        }
        Some(out)
    }
}

/// Puts planes in the place of round surfaces until there are two, without
/// changing which points all of them share. There may be fewer in the end.
fn flatten(mut q: Forms) -> Forms {
    loop {
        let floor = q.iter().find(|x| x.is_flat()).copied();
        if q.iter().filter(|x| x.is_flat()).count() >= 2 {
            return q;
        }
        let n = q.len();
        let plane = (1..n)
            .flat_map(|i| (0..i).map(move |j| (i, j)))
            .filter(|&(i, j)| !q[i].is_flat() && !q[j].is_flat())
            .filter_map(|(i, j)| Some((i, q[i].minus(&q[j], floor.as_ref())?)))
            // Surfaces about one axis have no such plane.
            .find(|x| x.1.n.norm2() > 1e-18);
        let Some((i, plane)) = plane else { return q };
        q[i] = plane;
    }
}

/// The two planes that meet at the clearest angle.
fn clearest(q: &Forms) -> Option<[usize; 2]> {
    let sine2 = |i: usize, j: usize| {
        let (a, b) = (q[i].n, q[j].n);
        a.cross(b).norm2() / (a.norm2() * b.norm2())
    };
    (1..q.len())
        .flat_map(|j| (0..j).map(move |i| [i, j]))
        .filter(|&[i, j]| q[i].is_flat() && q[j].is_flat() && sine2(i, j) > 1e-12)
        .max_by(|a, b| sine2(a[0], a[1]).total_cmp(&sine2(b[0], b[1])))
}

/// A number that is zero where all surfaces share a point, with the size of the
/// terms it is made of. For three surfaces it is negative where they share none.
fn miss(q: &Forms, line: [usize; 2]) -> Option<(f64, f64)> {
    // The points `(x + t m) / d` of the line of two planes.
    let [p, r] = line.map(|i| &q[i]);
    let m = p.n.cross(r.n);
    let d = m.norm2();
    if d < 1e-14 * p.n.norm2() * r.n.norm2() {
        return None;
    }
    let x = (r.n.cross(m) * p.c + m.cross(p.n) * r.c) * -0.5;
    // On that line the other surfaces are `a t^2 + 2 b t + c = 0`.
    let mut on_line = (0..q.len()).filter(|i| !line.contains(i)).map(|i| {
        let f = &q[i];
        let (zm, zx) = (f.z.dot(m), f.z.dot(x));
        let a = f.a * d + f.b * zm * zm;
        let b = f.b * zx * zm + d * f.n.dot(m);
        let c = f.a * x.norm2() + f.b * zx * zx + 2.0 * d * f.n.dot(x) + d * d * f.c;
        (a, b, c, f.is_flat())
    });
    let (a, b, c, flat) = on_line.next()?;
    let Some((e, f, g, also_flat)) = on_line.next() else {
        return (!flat).then_some((b * b - a * c, b * b + (a * c).abs()));
    };
    let (bg, cf) = (b * g, c * f);
    if flat && also_flat {
        return Some((bg - cf, bg.abs() + cf.abs()));
    }
    // Two equations of second degree have a common root where this is zero.
    let (ag, ce, af, be) = (a * g, c * e, a * f, b * e);
    let (k, l) = (ag - ce, 4.0 * (af - be) * (bg - cf));
    let size = |x: f64, y: f64| x.abs() + y.abs();
    Some((k * k - l, crate::math::powi(size(ag, ce), 2) + 4.0 * size(af, be) * size(bg, cf)))
}

/// A conic `x . m x = 0` in a plane, for `x = (u, v, 1)`: the symmetric matrix
/// `m` as `[uu, vv, 11, uv, u1, v1]`.
type Conic = [f64; 6];

/// The conics that the other surfaces cut out of the only plane.
fn conics(q: &Forms) -> Option<SmallVec<[Conic; 3]>> {
    let mut flat = q.iter().filter(|x| x.is_flat());
    let (Some(p), None) = (flat.next(), flat.next()) else { return None };
    let l = p.n.norm();
    let o = p.n * (-0.5 * p.c / (l * l));
    // Turning these two about the normal changes nothing in what is asked of the
    // conics, so they need not follow the plane evenly.
    let u = p.n.any_perp().unit();
    let v = p.n.cross(u) / l;
    let on_plane = |f: &Form| {
        let (zu, zv, zo) = (f.z.dot(u), f.z.dot(v), f.z.dot(o));
        [
            f.a + f.b * zu * zu,
            f.a + f.b * zv * zv,
            f.a * o.norm2() + f.b * zo * zo + 2.0 * f.n.dot(o) + f.c,
            f.b * zu * zv,
            f.b * zu * zo + f.n.dot(u),
            f.b * zv * zo + f.n.dot(v),
        ]
    };
    Some(q.iter().filter(|x| !x.is_flat()).map(on_plane).collect())
}

/// A number that is zero where two conics touch: the discriminant of
/// `det(p + t q)`, whose three roots are the pairs of lines through their common
/// points.
fn touching(p: &Conic, q: &Conic) -> f64 {
    let adjugate = |m: &Conic| {
        let [a, b, c, d, e, f] = *m;
        [b * c - f * f, a * c - e * e, a * b - d * d, e * f - d * c, d * f - b * e, d * e - a * f]
    };
    let trace = |x: &Conic, y: &Conic| {
        let [a, b, c, d, e, f]: Conic = std::array::from_fn(|i| x[i] * y[i]);
        a + b + c + 2.0 * (d + e + f)
    };
    let (p1, q1) = (adjugate(p), adjugate(q));
    let (a, b, c, d) = (trace(q, &q1) / 3.0, trace(p, &q1), trace(q, &p1), trace(p, &p1) / 3.0);
    18.0 * a * b * c * d - 4.0 * b * b * b * d + b * b * c * c
        - 4.0 * a * c * c * c
        - 27.0 * a * a * d * d
}

/// A number that is zero where three conics share a point. This is Sylvester's
/// determinant: at a common point the derivatives of the Jacobian are zero as
/// well, and the six of them are linear in the six products of coordinates.
fn meeting(q: &[Conic]) -> f64 {
    // The gradient of a conic is a matrix times the place.
    let rows = |m: &Conic| {
        let [a, b, c, d, e, f] = *m;
        [Vec3::new(a, d, e), Vec3::new(d, b, f), Vec3::new(e, f, c)]
    };
    // A product of two linear forms, in the order of the entries of a conic.
    let times = |x: Vec3, y: Vec3| -> Conic {
        let mixed = |a: f64, b: f64, c: f64, d: f64| a * b + c * d;
        [
            x.x * y.x,
            x.y * y.y,
            x.z * y.z,
            mixed(x.x, y.y, x.y, y.x),
            mixed(x.x, y.z, x.z, y.x),
            mixed(x.y, y.z, x.z, y.y),
        ]
    };
    let g = [rows(&q[0]), rows(&q[1]), rows(&q[2])];
    let mut m = [[0.0; 6]; 6];
    for (row, q) in m.iter_mut().zip(q) {
        let [a, b, c, d, e, f] = *q;
        *row = [a, b, c, 2.0 * d, 2.0 * e, 2.0 * f];
    }
    for i in 0..3 {
        let (g1, g2) = (&g[(i + 1) % 3], &g[(i + 2) % 3]);
        for j in 0..3 {
            // One entry of the cross product of two gradients.
            let (k, l) = ((j + 1) % 3, (j + 2) % 3);
            let (x, y) = (times(g1[k], g2[l]), times(g1[l], g2[k]));
            for (at, row) in m[3..].iter_mut().enumerate() {
                let w = [g[i][j].x, g[i][j].y, g[i][j].z][at];
                for (t, (x, y)) in row.iter_mut().zip(x.iter().zip(y)) {
                    *t += w * (x - y);
                }
            }
        }
    }
    determinant(m)
}

fn determinant(mut m: [[f64; 6]; 6]) -> f64 {
    let mut out = 1.0;
    for i in 0..6 {
        let p = (i..6).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs())).unwrap_or(i);
        if m[p][i] == 0.0 {
            return 0.0;
        }
        if p != i {
            m.swap(p, i);
            out = -out;
        }
        out *= m[i][i];
        let top = m[i];
        for row in &mut m[i + 1..] {
            let k = row[i] / top[i];
            for (x, t) in row.iter_mut().zip(top).skip(i) {
                *x -= k * t;
            }
        }
    }
    out
}

/// Adds the places between `from` and `to` where a polynomial of some degree is
/// zero. It comes with the size of the terms that its value is made of.
fn add_roots(
    f: impl Fn(f64) -> Option<(f64, f64)>,
    [from, to]: [f64; 2],
    degree: usize,
    out: &mut SmallVec<[f64; 8]>,
) {
    let place = |x: f64| from + (to - from) * x;
    let mut vals = [0.0; MAX_DEGREE + 1];
    let (mut clear, mut most) = (false, 0.0f64);
    for (v, &x) in vals.iter_mut().zip(nodes(degree)) {
        let Some((y, size)) = f(place(x)) else { return };
        *v = y;
        clear |= y.abs() > 1e-13 * size;
        most = most.max(y.abs());
    }
    // Surfaces that always share a point say nothing.
    if !clear {
        return;
    }
    let vals = &vals[..=degree];
    roots_from_values(vals, 0.0, |x| out.push(place(x)));
    // In a part with a mirror plane two things happen at once, on both sides of
    // it. Then the polynomial is a square, and only touches zero.
    turning_points(vals, 0.0, |x| {
        if f(place(x)).is_some_and(|y| y.0.abs() < 1e-9 * most) {
            out.push(place(x));
        }
    });
}

impl Web<'_> {
    /// Whether the corners of an edge between flat faces move by less than half of
    /// its length each, however they get to the end. Most edges of a part are long
    /// and turn by a small angle, and then nothing else has to be looked at.
    ///
    /// The corner of three planes with the normals `N` moves by `N^-1 r`, where `r`
    /// has the distances of the planes from its old place. The inverse is at most
    /// `sqrt(3) / det N`, and the determinant falls by no more than the normals
    /// move.
    fn stays_long(&self, beside: [u32; 2], last: &[u32], ends: [u32; 2], from: f64) -> bool {
        let [Some(p), Some(q)] = ends.map(|v| self.vertex_at(v, from)) else { return false };
        let half = 0.5 * p.dist(q) - TOL;
        let moved = |v: &u32| self.verts[*v as usize].moved;
        let ends = ends.iter().zip([p, q]).filter(|x| moved(x.0));
        // Both corners can be on the same third face.
        ends.zip([0, last.len().saturating_sub(1)]).all(|((_, p), i)| {
            let third = last[i];
            let around = [beside[0], beside[1], third].map(|f| &self.faces[f as usize]);
            let turn: f64 = around.iter().map(|x| x.change.turns()).sum();
            let far = around.map(|x| x.change.reach(p, 0.0));
            let far = (far[0] * far[0] + far[1] * far[1] + far[2] * far[2]).sqrt();
            let [Some(a), Some(b), Some(c)] =
                [beside[0], beside[1], third].map(|f| Some(self.surf(f, from)?.frame().z))
            else {
                return false;
            };
            // A point on an arc is no farther away than 1.1 times the chord to its
            // end, as long as the arc is shorter than 1.5 radii.
            let det = a.dot(b.cross(c)).abs() - turn;
            turn < 1.5 && 1.1 * 3f64.sqrt() * far < half * det
        })
    }

    /// A place after `from` where an edge is gone that is sound at the end, and
    /// why. The way back to the first such place starts there.
    pub fn gone_between(&self, e: u32, from: f64) -> Option<(f64, Flaw)> {
        let link = &self.edges[e as usize];
        let ends = link.v;
        if ends[0] == NONE || ends[0] == ends[1] || link.sign.abs() != 1 {
            return None;
        }
        // The faces beside the edge, and those that end it. At a corner that
        // stays where it is the last one does not matter.
        let beside = [self.left(2 * e + 1), self.left(2 * e)];
        let mut last: SmallVec<[u32; 2]> = SmallVec::new();
        let mut fixed = None;
        for (v, h) in ends.into_iter().zip([2 * e + 1, 2 * e]) {
            if self.verts[v as usize].moved {
                last.push(self.left(self.others(v, h)?[0]));
            } else {
                fixed = Some(self.verts[v as usize].from);
            }
        }
        last.dedup();
        // Between two corners that stay the edge is where it was.
        if last.is_empty() {
            return None;
        }
        let faces = || beside.iter().chain(&last).map(|&f| &self.faces[f as usize]);
        let turns = faces().map(|p| p.change.turns()).fold(0.0, f64::max);
        let round = faces().any(|p| !p.old.surface.is_plane());
        if faces().all(|p| p.change.is_still())
            || turns == 0.0 && !round
            || faces().any(|p| p.change.jumps(&p.old.surface))
        {
            return None;
        }
        let from = from.max(link.born);
        if !round && self.stays_long(beside, &last, ends, from) {
            return None;
        }
        let (o, unit) = (link.base.mid(), link.base.bbox.diagonal().max(TOL));
        let form = |f: u32, s: f64| Form::of(&*self.surf(f, s)?, o, unit);
        let all = |last: &[u32], s: f64| -> Option<Forms> {
            beside.iter().chain(last).map(|&f| form(f, s)).collect()
        };
        let degree = if turns == 0.0 { 8 } else { MAX_DEGREE };
        // The polynomials follow turning faces over a part of the way only.
        let parts = (turns / TURN).ceil().max(1.0);
        let place = |i: f64| from + (1.0 - from) * i / parts;
        let pieces = || (0..parts as usize).map(|i| [place(i as f64), place(i as f64 + 1.0)]);
        let mut places: SmallVec<[f64; 8]> = SmallVec::new();
        let mut meet = |last: &[u32]| {
            for part in pieces() {
                let Some(q) = all(last, 0.5 * (part[0] + part[1])) else { return };
                if let Some(line) = clearest(&flatten(q)) {
                    let f = |s| miss(&flatten(all(last, s)?), line);
                    add_roots(f, part, degree, &mut places);
                } else {
                    let f = |s| {
                        let q = conics(&all(last, s)?)?;
                        Some((if let [p, q] = &q[..] { touching(p, q) } else { meeting(&q) }, 0.0))
                    };
                    add_roots(f, part, degree, &mut places);
                }
            }
        };
        if last.len() == 2 {
            meet(&last);
        }
        for f in last.chunks(1) {
            let flat = |f: &&u32| self.faces[**f as usize].old.surface.is_plane();
            if turns > 0.0 || beside.iter().chain(f).filter(flat).count() < 2 {
                meet(f);
            }
        }
        if let Some(p) = fixed {
            for part in pieces() {
                let f = |s| Some(form(last[0], s)?.at((p - o) / unit));
                add_roots(f, part, degree, &mut places);
            }
        }
        // The edge is sound at both ends, so it can only be gone between two of
        // the places.
        places.sort_unstable_by(f64::total_cmp);
        places.windows(2).filter(|w| w[1] - w[0] > 1e-9).find_map(|w| {
            let s = 0.5 * (w[0] + w[1]);
            self.whole_edge_at(e, s).err().map(|flaw| (s, flaw))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use crate::math::vec::vec3;

    /// Values of `f` at the places, as signs.
    fn signs(f: impl Fn(f64) -> f64, at: &[f64]) -> Vec<i8> {
        at.iter().map(|&s| f(s).signum() as i8).collect()
    }

    fn cylinder(o: Point, z: Vec3, r: f64) -> Surface {
        Surface::Cylinder { f: Frame::from_z(o, z), r }
    }

    fn forms(s: &[Surface]) -> Forms {
        s.iter().map(|s| Form::of(s, vec3(0.3, -0.2, 0.1), 2.0).unwrap()).collect()
    }

    /// Two circles of radius 2 and 1 in a plane touch at distance 1 and 3, and an
    /// oblique plane or cylinder changes nothing in how the number behaves.
    #[test]
    fn conics_that_touch_are_found() {
        let floor = Surface::Plane(Frame::WORLD);
        let at = |s: f64| {
            let c = [cylinder(Vec3::ZERO, Vec3::Z, 2.0), cylinder(vec3(s, 0.0, 0.0), Vec3::Z, 1.0)];
            let q = conics(&forms(&[floor.clone(), c[0].clone(), c[1].clone()])).unwrap();
            touching(&q[0], &q[1])
        };
        // It changes its sign at both, and not at 0, where nothing touches.
        let s = signs(at, &[0.5, 0.999, 1.001, 2.9999, 3.0001, 5.0]);
        assert!(s[0] == s[1] && s[1] == -s[2] && s[2] == s[3] && s[3] == -s[4] && s[4] == s[5]);
        // A round hole of radius 1 and an oblique cylinder that passes it. Its
        // ellipse has the half axes 1 and 1 / cos.
        let t = 0.7f64;
        let slanted = vec3(crate::math::sin_cos(t).0, 0.0, crate::math::sin_cos(t).1);
        let at = |s: f64| {
            let c = [cylinder(Vec3::ZERO, Vec3::Z, 1.0), cylinder(vec3(0.0, s, 0.0), slanted, 1.0)];
            let q = conics(&forms(&[floor.clone(), c[0].clone(), c[1].clone()])).unwrap();
            touching(&q[0], &q[1])
        };
        let s = signs(at, &[1.9999, 2.0001]);
        assert_eq!(s[0], -s[1]);
    }

    /// Three cylinders with different axes meet in a point of a plane at one
    /// place of the way only.
    #[test]
    fn conics_that_share_a_point_are_found() {
        let p = vec3(1.0, 2.0, 0.0);
        let through = |z: Vec3, side: Vec3, r: f64| {
            let z = z.unit();
            cylinder(p + side.reject(z).unit() * r, z, r)
        };
        let floor = Surface::Plane(Frame::WORLD);
        let a = through(vec3(0.1, 0.2, 1.0), Vec3::X, 1.3);
        let b = through(vec3(1.0, -0.4, 0.3), Vec3::Z, 0.8);
        let c = through(vec3(-0.3, 1.0, 0.6), vec3(1.0, 1.0, 0.0), 2.1);
        let at = |s: f64| {
            let Surface::Cylinder { f, r } = &c else { unreachable!() };
            let c = Surface::Cylinder { f: *f, r: r + s };
            meeting(&conics(&forms(&[floor.clone(), a.clone(), b.clone(), c])).unwrap())
        };
        assert_eq!(signs(at, &[-1e-6, 1e-6]).iter().sum::<i8>(), 0);
        assert!(at(0.0).abs() < 1e-9 * at(0.1).abs(), "{:e} {:e}", at(0.0), at(0.1));
    }
}
