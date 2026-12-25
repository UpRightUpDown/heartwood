//! Random faces on random free-form surfaces.
//!
//! A leaf is a closed body without thickness: two faces on the same surface
//! that look in opposite directions and share all their edges. So any piece of
//! any surface can be tested without the help of booleans.

use heartwood::audit::Rng;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Point, Vec2, vec::vec2, vec::vec3};
use heartwood::topo::{Body, EdgeGeom, Face, Fin, VertId};
use std::f64::consts::TAU;
use std::sync::Arc;

type Hom = [f64; 4];

/// The point of a surface before the division by the weight, which is a
/// polynomial in both parameters within each patch.
fn homogeneous(s: &NurbsSurface) -> impl Fn(Vec2) -> Hom {
    let part = |f: &dyn Fn(&Hom) -> Point| {
        let p = s.control_points().iter().map(f).collect();
        let (pu, pv) = s.degrees();
        let (ku, kv) = s.knots();
        NurbsSurface::new(pu, pv, ku.to_vec(), kv.to_vec(), p, None).unwrap()
    };
    let xyz = part(&|h| vec3(h[0], h[1], h[2]));
    let w = part(&|h| vec3(h[3], 0.0, 0.0));
    move |q| {
        let p = xyz.eval(q.x, q.y);
        [p.x, p.y, p.z, w.eval(q.x, q.y).x]
    }
}

/// The curve on the surface above a straight line within one patch, exactly.
fn above(f: &impl Fn(Vec2) -> Hom, degree: usize, a: Vec2, b: Vec2) -> NurbsCurve {
    // Bernstein coefficients from as many values.
    let n = degree + 1;
    let mut m: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let t = 0.5 - 0.5 * (std::f64::consts::PI * i as f64 / degree as f64).cos();
            let mut row = vec![1.0];
            for _ in 0..degree {
                let mut next = vec![0.0; row.len() + 1];
                for (k, r) in row.iter().enumerate() {
                    next[k] += r * (1.0 - t);
                    next[k + 1] += r * t;
                }
                row = next;
            }
            row.extend(f(a.lerp(b, t)));
            row
        })
        .collect();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs())).unwrap();
        m.swap(c, p);
        for r in 0..n {
            if r != c {
                let k = m[r][c] / m[c][c];
                for j in c..n + 4 {
                    m[r][j] -= k * m[c][j];
                }
            }
        }
    }
    let points = (0..n).map(|i| [0, 1, 2, 3].map(|k| m[i][n + k] / m[i][i])).collect();
    let knots = [vec![0.0; n], vec![1.0; n]].concat();
    NurbsCurve::from_homogeneous(degree, knots, points).unwrap()
}

/// Places a parameter in the domain. On closed directions it may run over.
fn home(s: &NurbsSurface, q: Vec2) -> Vec2 {
    let (u, v) = s.domain();
    let wrap = |x: f64, (a, b): (f64, f64), closed: bool| {
        if closed { x - ((x - a) / (b - a)).floor() * (b - a) } else { x }
    };
    vec2(wrap(q.x, u, s.closed_u()), wrap(q.y, v, s.closed_v()))
}

/// Two faces on the surface bounded by polygons in its parameters. Seen from
/// the side of the natural normal the face is on the left of each polygon.
/// Sides along an edge that is drawn together to a point are left out.
pub fn leaf(s: &NurbsSurface, polygons: &[Vec<Vec2>]) -> Body {
    let surface = Surface::nurbs(s).unwrap_or_else(|e| panic!("surface refused: {e}"));
    let mut body = Body::new();
    if polygons.is_empty() {
        body.add_face(Face::new(surface, true, []));
        return body;
    }
    let f = homogeneous(s);
    let degree = s.degrees().0 + s.degrees().1;
    let (du, dv) = s.domain();
    let size = s.bbox(du, dv).diagonal();
    let mut there: Vec<Vec<Fin>> = Vec::new();
    for l in polygons {
        // Cut the sides where they pass from patch to patch.
        let mut stops: Vec<Vec2> = Vec::new();
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            // The last side of a loop that runs around ends one turn further.
            let near = |x: f64, y: f64, d: (f64, f64), closed: bool| {
                let p = d.1 - d.0;
                if closed && i + 1 == l.len() { y - ((y - x) / p).round() * p } else { y }
            };
            let b = vec2(near(a.x, b.x, du, s.closed_u()), near(a.y, b.y, dv, s.closed_v()));
            let mut ts = vec![0.0];
            for (x, y, breaks, d, closed) in [
                (a.x, b.x, s.breaks().0, du, s.closed_u()),
                (a.y, b.y, s.breaks().1, dv, s.closed_v()),
            ] {
                for k in if closed { -2..=2 } else { 0..=0 } {
                    ts.extend(breaks.iter().map(|c| (c + k as f64 * (d.1 - d.0) - x) / (y - x)));
                }
            }
            ts.retain(|t| (0.0..1.0 - 1e-9).contains(t) && (*t == 0.0 || *t > 1e-9));
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|a, b| *a - *b < 1e-9);
            stops.extend(ts.iter().map(|&t| a.lerp(b, t)));
        }
        let n = stops.len();
        let at: Vec<Point> = stops
            .iter()
            .map(|&q| {
                let q = home(s, q);
                s.eval(q.x, q.y)
            })
            .collect();
        let mut verts: Vec<VertId> = Vec::new();
        let same = |i: usize| {
            let j = (i + 1) % n;
            let mid = home(s, near_mid(s, stops[i], stops[j]));
            at[i].dist(at[j]) < 1e-9 * size && s.eval(mid.x, mid.y).dist(at[i]) < 1e-9 * size
        };
        for i in 0..n {
            let v = if i > 0 && same(i - 1) { verts[i - 1] } else { body.add_vertex(at[i]) };
            verts.push(v);
        }
        if same(n - 1) {
            let (first, last) = (verts[0], verts[n - 1]);
            verts.iter_mut().filter(|v| **v == last).for_each(|v| *v = first);
        }
        let mut fins = Vec::new();
        for i in 0..n {
            if same(i) {
                continue;
            }
            let j = (i + 1) % n;
            let (a, b) = (stops[i], end_near(s, stops[i], stops[j]));
            // Both ends seen from the patch that holds the middle.
            let mid = a.lerp(b, 0.5);
            let shift = home(s, mid) - mid;
            let c = above(&f, degree, a + shift, b + shift);
            let e = EdgeGeom::new(Curve::Nurbs(Arc::new(c)), 0.0, 1.0);
            fins.push(Fin { edge: body.add_edge(Arc::new(e), [verts[i], verts[j]]), fwd: true });
        }
        there.push(fins);
    }
    let back: Vec<Vec<Fin>> = there
        .iter()
        .map(|l| l.iter().rev().map(|f| Fin { edge: f.edge, fwd: !f.fwd }).collect())
        .collect();
    body.add_face(Face::new(surface.clone(), true, there));
    body.add_face(Face::new(surface, false, back));
    body
}

/// The place that stands for `b` next to `a` on closed directions.
fn end_near(s: &NurbsSurface, a: Vec2, b: Vec2) -> Vec2 {
    let (u, v) = s.domain();
    let near = |x: f64, y: f64, d: (f64, f64), closed: bool| {
        let p = d.1 - d.0;
        if closed { y - ((y - x) / p).round() * p } else { y }
    };
    vec2(near(a.x, b.x, u, s.closed_u()), near(a.y, b.y, v, s.closed_v()))
}

fn near_mid(s: &NurbsSurface, a: Vec2, b: Vec2) -> Vec2 {
    a.lerp(end_near(s, a, b), 0.5)
}

/// Knots of a direction with `n` control points. Closed ones have even steps.
/// Others have steps that differ by up to the factor `uneven`.
fn knots(rng: &mut Rng, degree: usize, n: usize, closed: bool, uneven: f64) -> Vec<f64> {
    if closed {
        return (0..n + degree + 1).map(|i| i as f64).collect();
    }
    let mut out = vec![0.0; degree + 1];
    let mut x = 0.0;
    for _ in 0..n - degree {
        x += uneven.powf(rng.unit());
        out.push(x);
    }
    out.extend(vec![x; degree]);
    out
}

/// What the parameters of a surface run along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Open both ways.
    Sheet,
    /// Closed in one direction.
    Tube,
    /// Closed in one direction and drawn together at one end.
    Cap,
    /// The same at both ends.
    Ball,
    /// Closed both ways.
    Ring,
}

/// A random smooth surface about ten units wide. `rough` says how far control
/// points are moved, as a part of their distance.
pub fn surface(rng: &mut Rng, kind: Kind, rough: f64, uneven: f64) -> NurbsSurface {
    let mut pick = |from: usize, to: usize| from + (rng.unit() * (to - from + 1) as f64) as usize;
    let closed = kind != Kind::Sheet;
    let round = kind == Kind::Ring;
    // Closed directions repeat their first control points at the end.
    let (pu, pv) = if closed {
        (pick(2, 4), if round { pick(2, 3) } else { pick(1, 4) })
    } else {
        (pick(1, 5), pick(1, 5))
    };
    // Creases are not allowed, so a direction of degree one is one straight
    // step.
    let more = |p: usize, n: usize| if p == 1 { 2 } else { p + n };
    let mu = if closed { pick(6, 10) } else { more(pu, pick(1, 5)) };
    let mv = if round { pick(6, 9) } else { more(pv, pick(1, 4)) };
    let (nu, nv) = (mu + if closed { pu } else { 0 }, mv + if round { pv } else { 0 });
    let ku = knots(rng, pu, nu, closed, uneven);
    let kv = knots(rng, pv, nv, round, uneven);
    let row: Vec<f64> = (0..mv).map(|_| rng.unit() - 0.5).collect();
    let mut net = vec![vec3(0.0, 0.0, 0.0); mu * mv];
    let mut weights = vec![1.0; mu * mv];
    let rational = rng.unit() < 0.5;
    let wide = 1.0 + rng.unit();
    let col: Vec<f64> = (0..mu).map(|_| rng.unit() - 0.5).collect();
    for j in 0..mv {
        for i in 0..mu {
            let mut r = || rng.unit() - 0.5;
            let k = i + j * mu;
            if rational {
                weights[k] = (1.4 * r()).exp();
            }
            let (x, y) = (i as f64 / mu as f64, j as f64 / (mv - 1).max(1) as f64);
            net[k] = if kind == Kind::Sheet {
                // Greville points keep the surface even when knots are not.
                let step = 10.0 / (mu.min(mv)) as f64;
                let z = 3.0 * (rough * (col[i] + row[j])) + 2.0 * rough * r();
                let x = 10.0 * i as f64 / (mu - 1) as f64;
                vec3(x + 0.5 * rough * step * r(), 10.0 * y + 0.5 * rough * step * r(), z * step)
            } else {
                let (s, c) = (TAU * x).sin_cos();
                let around = 1.0 + 0.5 * rough * r();
                let (big, z) = match kind {
                    Kind::Ring => {
                        let (s, c) = (TAU * j as f64 / mv as f64).sin_cos();
                        (4.0 + 1.5 * c * around, 1.5 * s * around)
                    }
                    Kind::Ball | Kind::Cap => {
                        let end = if kind == Kind::Ball { 1.0 } else { 0.6 };
                        let a = end * std::f64::consts::PI * y;
                        // Rows next to a pole are plane, so that it is smooth.
                        let next = j == 1 || (kind == Kind::Ball && j + 2 == mv);
                        let k = if next { 1.0 } else { around };
                        (4.0 * k * a.sin(), if next { -4.0 * a.cos() } else { -4.0 * a.cos() * k })
                    }
                    _ => (3.0 * around * (1.0 + rough * row[j]), 10.0 * y),
                };
                vec3(wide * big * c, big * s, z)
            };
        }
        let pole =
            matches!(kind, Kind::Ball | Kind::Cap) && j == 0 || kind == Kind::Ball && j + 1 == mv;
        if pole {
            let z = if j == 0 { -4.0 } else { 4.0 };
            for i in 0..mu {
                let k = i + j * mu;
                net[k] = vec3(0.0, 0.0, z);
                weights[k] = 1.0;
            }
        }
    }
    let mut points = Vec::new();
    let mut w = Vec::new();
    for j in 0..nv {
        for i in 0..nu {
            points.push(net[i % mu + (j % mv) * mu]);
            w.push(weights[i % mu + (j % mv) * mu]);
        }
    }
    NurbsSurface::new(pu, pv, ku, kv, points, rational.then_some(w)).unwrap()
}

/// Whether the parameters span the tangent plane everywhere but at the poles,
/// and the surface does not bend more sharply than its patches are wide.
pub fn sound(s: &NurbsSurface) -> bool {
    let n = 60;
    let (du, dv) = s.domain();
    let size = s.bbox(du, dv).diagonal();
    (0..=n * n).all(|k| {
        let q = vec2((k % n) as f64 + 0.5, (k / n) as f64 + 0.5) / (n + 1) as f64;
        let q = inside(s, q);
        let d = s.d2(q.x, q.y);
        let n = d.du.cross(d.dv);
        let (e, f, g) = (d.du.norm2(), d.du.dot(d.dv), d.dv.norm2());
        let n = n / n.norm();
        let (l, m, k) = (d.duu.dot(n), d.duv.dot(n), d.dvv.dot(n));
        let sum = (e * k - 2.0 * f * m + g * l) / (e * g - f * f);
        let gauss = (l * k - m * m) / (e * g - f * f);
        let bend = (sum * sum - 2.0 * gauss).max(0.0).sqrt();
        e * g - f * f > 0.02 * e * g && bend * size < 200.0
    })
}

/// A polygon around a place, as a part of the domain, anticlockwise.
fn star(rng: &mut Rng, s: &NurbsSurface, at: Vec2, r: f64) -> Vec<Vec2> {
    let n = 3 + (rng.unit() * 7.0) as usize;
    // No side of a large one may be longer than half a turn.
    let n = if r > 0.25 { n.max(5) } else { n };
    let from = rng.unit();
    (0..n)
        .map(|i| {
            let (y, x) = (TAU * (i as f64 + from) / n as f64).sin_cos();
            let r = r * (0.5 + 0.5 * rng.unit());
            inside(s, at + vec2(x, y) * r)
        })
        .collect()
}

/// A place given as parts of the domain.
pub fn inside(s: &NurbsSurface, q: Vec2) -> Vec2 {
    let ((u0, u1), (v0, v1)) = s.domain();
    vec2(u0 + (u1 - u0) * q.x, v0 + (v1 - v0) * q.y)
}

/// A line that runs once around a tube at about the height `y`.
fn belt(rng: &mut Rng, s: &NurbsSurface, y: f64, wave: f64) -> Vec<Vec2> {
    let n = 3 + (rng.unit() * 5.0) as usize;
    let from = rng.unit();
    let mut at = |i: usize| vec2(from + i as f64 / n as f64, y + wave * (rng.unit() - 0.5));
    (0..n).map(|i| inside(s, at(i))).collect()
}

/// Polygons that cut a random piece out of a surface.
pub fn piece(rng: &mut Rng, kind: Kind, s: &NurbsSurface) -> Vec<Vec<Vec2>> {
    let back = |mut l: Vec<Vec2>| {
        l.reverse();
        l
    };
    let open = kind == Kind::Sheet;
    let whole = rng.unit() < 0.3;
    if open {
        let mut out = Vec::new();
        if whole {
            let corners = [vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0)];
            out.push(corners.map(|q| inside(s, q)).to_vec());
        } else {
            out.push(star(rng, s, vec2(0.5, 0.5), 0.5));
        }
        if rng.unit() < 0.5 {
            out.push(back(star(rng, s, vec2(0.5, 0.5), if whole { 0.2 } else { 0.08 })));
        }
        return out;
    }
    let mut out = Vec::new();
    // A patch, which may lie across the seam, or everything but the patch, or
    // a belt.
    let k = rng.unit();
    let at = vec2(rng.unit(), 0.5);
    let level = rng.unit() < 0.3;
    let wave = if level { 0.0 } else { 0.2 };
    let poles = [matches!(kind, Kind::Cap | Kind::Ball), kind == Kind::Ball];
    if k < 0.3 {
        out.push(star(rng, s, at, 0.4));
        if rng.unit() < 0.4 {
            out.push(back(star(rng, s, at, 0.08)));
        }
    } else if k < 0.4 && poles[0] {
        // A piece that ends in the pole.
        let (a, w) = (rng.unit(), 0.1 + 0.6 * rng.unit());
        let end = 0.3 + 0.5 * rng.unit();
        let l = [
            vec2(a, 0.0),
            vec2(a + w, 0.0),
            vec2(a + w, end),
            vec2(a + 0.5 * w, end),
            vec2(a, end),
        ];
        out.push(l.map(|q| inside(s, q)).to_vec());
    } else {
        if !(poles[0] || whole && kind == Kind::Ring) || (!whole && k < 0.7) {
            out.push(belt(rng, s, if whole { 0.0 } else { 0.2 }, if whole { 0.0 } else { wave }));
        }
        if !(poles[1] || whole && kind == Kind::Ring) || (!whole && k < 0.6) {
            let y = if whole { 1.0 } else { 0.8 };
            out.push(back(belt(rng, s, y, if whole { 0.0 } else { wave })));
        }
        if kind == Kind::Ring && out.len() == 1 {
            out.clear();
        }
        if rng.unit() < 0.5 {
            out.push(back(star(rng, s, at, 0.15)));
        }
    }
    out
}
