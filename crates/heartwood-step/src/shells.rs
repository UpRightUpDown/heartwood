//! Which shells bound a solid from outside and which are hollows inside it.

use heartwood::Body;
use heartwood::geom::Curve;
use heartwood::geom::nurbs::BezierPatch;
use heartwood::intersect::curve_surface;
use heartwood::math::{Aabb, Point, Vec3};
use heartwood::topo::{Face, FaceId, Loc};

/// One connected piece of a body.
pub struct Lump {
    pub outer: Vec<FaceId>,
    pub voids: Vec<Vec<FaceId>>,
}

/// The faces of a shell with boxes around them.
struct Shell<'a> {
    b: &'a Body,
    faces: &'a [FaceId],
    boxes: Vec<Aabb>,
    size: f64,
}

impl<'a> Shell<'a> {
    fn new(b: &'a Body, faces: &'a [FaceId]) -> Shell<'a> {
        // The kernel has tighter boxes for free-form faces, but works out more
        // about the surface for them than is of use here.
        let around = |&f: &FaceId| match b.face(f).surface.free() {
            Some(s) => {
                let (u, v) = s.border();
                s.surface().bbox(u, v)
            }
            None => b.face_bbox(f),
        };
        let boxes: Vec<Aabb> = faces.iter().map(around).collect();
        let size = boxes
            .iter()
            .fold(Aabb::EMPTY, |a, x| a.union(*x))
            .diagonal();
        Shell {
            b,
            faces,
            boxes,
            size,
        }
    }

    fn bbox(&self) -> Aabb {
        self.boxes.iter().fold(Aabb::EMPTY, |a, x| a.union(*x))
    }

    /// The faces that a ray from `o` along `d` may meet.
    fn ahead(&self, o: Point, d: Vec3) -> impl Iterator<Item = FaceId> {
        let (near, far) = self.range();
        let passes = move |x: &Aabb| x.grow(1e-6 * self.size).clip_line(o, d, near, far).is_some();
        let all = self.faces.iter().zip(&self.boxes);
        all.filter(move |&(&f, x)| {
            passes(x)
                && self.b.face(f).surface.free().is_none_or(|s| {
                    // The box of a long and bent face is mostly empty, and a
                    // face may end where the ray starts.
                    let before = |h: &[f64; 4]| {
                        let p = Vec3::new(h[0], h[1], h[2]) / h[3];
                        (p - o).dot(d) > near
                    };
                    let meets = |x: BezierPatch| passes(&x.bbox) && x.points.iter().any(before);
                    let (u, v) = s.border();
                    let part = s.surface().trimmed(u, v);
                    part.is_err() || part.is_ok_and(|s| s.patches().any(meets))
                })
        })
        .map(|(f, _)| *f)
    }

    fn range(&self) -> (f64, f64) {
        (1e-6 * self.size, 4.0 * self.size)
    }

    fn is_free(&self, f: FaceId) -> bool {
        self.b.face(f).surface.free().is_some()
    }

    /// Counts how often the ray from `o` along `d` passes through the faces.
    /// `None` when it touches an edge or grazes a face, so nothing can be said.
    fn crossings(&self, o: Point, d: Vec3) -> Option<usize> {
        let (near, far) = self.range();
        let ray = Curve::Line { o, d };
        let mut n = 0;
        for id in self.ahead(o, d) {
            let s = &self.b.face(id).surface;
            for z in curve_surface(&ray, near, far, s, 1e-9 * self.size).points() {
                match self.b.chart(id).locate(ray.eval(z.t), 1e-7 * self.size) {
                    Loc::Out => {}
                    Loc::In if z.crosses() => n += 1,
                    _ => return None,
                }
            }
        }
        Some(n)
    }

    /// Whether a ray from `p` passes through the shell an odd number of times.
    fn odd(&self, p: Point, n: Vec3) -> Option<bool> {
        directions(n).find_map(|d| self.crossings(p, d).map(|k| k % 2 == 1))
    }

    /// A point inside some face of the shell, with the outward normal there.
    /// Prefers a simple surface with a short boundary, where the search is
    /// quick.
    fn probe(&self) -> Option<(Point, Vec3)> {
        let id = *self.faces.iter().min_by_key(|&&f| self.effort(f))?;
        self.inside(id)
    }

    fn effort(&self, f: FaceId) -> (bool, usize, usize) {
        let face = self.b.face(f);
        (self.is_free(f), face.loops.len(), face.fins().count())
    }

    fn inside(&self, f: FaceId) -> Option<(Point, Vec3)> {
        let p = self.b.chart(f).interior_point()?;
        Some((p, self.b.face(f).normal(p)))
    }

    /// Whether the normals point to the unbounded side.
    fn outward(&self) -> Option<bool> {
        (self.size.is_finite() && self.size > 0.0).then_some(())?;
        if let &[f] = self.faces
            && let Some(x) = whole(self.b.face(f))
        {
            return Some(x);
        }
        // A ray that starts on a free-form face or meets one takes far longer
        // than one that passes flat and round faces only. Nearly always there
        // is one of these.
        let mut simple: Vec<FaceId> = self.faces.to_vec();
        simple.retain(|&f| !self.is_free(f));
        if !simple.is_empty() && simple.len() < self.faces.len() {
            simple.sort_by_key(|&f| self.effort(f));
            for (p, n) in simple.into_iter().take(6).filter_map(|f| self.inside(f)) {
                let clear = |d: &Vec3| !self.ahead(p, *d).any(|f| self.is_free(f));
                let mut rays = directions(n).filter(clear).take(2);
                if let Some(k) = rays.find_map(|d| self.crossings(p, d)) {
                    return Some(k % 2 == 0);
                }
            }
        }
        let (p, n) = self.probe()?;
        self.odd(p, n).map(|k| !k)
    }
}

/// Whether the normals of a single closed free-form face point outward. `None`
/// for other faces, and when the answer is not clear.
fn whole(f: &Face) -> Option<bool> {
    let s = f.surface.free().filter(|_| f.loops.is_empty())?.surface();
    // The volume, roughly: normals along the way from a point add to it.
    let (bu, bv) = s.breaks();
    let about = s.patches().fold(Aabb::EMPTY, |a, x| a.union(x.bbox)).center();
    let (mut sum, mut all) = (0.0, 0.0);
    for v in bv.windows(2) {
        for u in bu.windows(2) {
            let area = (u[1] - u[0]) * (v[1] - v[0]);
            for (i, j) in (0..4).flat_map(|i| (0..4).map(move |j| (i, j))) {
                let at = |w: &[f64], k: i32| w[0] + (w[1] - w[0]) * (k as f64 + 0.5) / 4.0;
                let (p, du, dv) = s.d1(at(u, i), at(v, j));
                let part = (p - about).dot(du.cross(dv)) * area;
                sum += part;
                all += part.abs();
            }
        }
    }
    (sum.abs() > 0.1 * all).then_some((sum > 0.0) == f.sense)
}

/// Directions close to the normal `n`, best first.
fn directions(n: Vec3) -> impl Iterator<Item = Vec3> {
    let x = n.any_perp();
    let y = n.cross(x);
    let tilt = [
        (0.0, 0.0),
        (0.13, 0.05),
        (-0.21, 0.11),
        (0.08, -0.31),
        (0.43, 0.37),
        (-0.51, -0.2),
    ];
    tilt.into_iter()
        .map(move |(a, c)| (n + x * a + y * c).unit())
}

/// Whether the normals of a shell point to the unbounded side. A hollow inside
/// a solid gives `false`.
pub fn faces_outward(b: &Body, faces: &[FaceId]) -> Option<bool> {
    Shell::new(b, faces).outward()
}

/// Sorts the shells of a body into lumps with their voids.
pub fn lumps(b: &Body) -> Vec<Lump> {
    let shells = b.shells();
    if shells.len() < 2 {
        return shells
            .into_iter()
            .map(|outer| Lump {
                outer,
                voids: Vec::new(),
            })
            .collect();
    }
    let (mut out, mut voids) = (Vec::new(), Vec::new());
    for s in shells {
        if faces_outward(b, &s) == Some(false) {
            voids.push(s);
        } else {
            out.push(Lump {
                outer: s,
                voids: Vec::new(),
            });
        }
    }
    // The shell around each hollow, `None` if there is none.
    let outer: Vec<Shell> = out.iter().map(|l| Shell::new(b, &l.outer)).collect();
    let find = |v: &Vec<FaceId>| {
        let shell = Shell::new(b, v);
        let center = shell.bbox().center();
        // The smallest shell around the hollow is the one it belongs to.
        let mut best: Option<(f64, usize)> = None;
        for (i, o) in outer.iter().enumerate() {
            if best.is_some_and(|x| x.0 <= o.size) || !o.bbox().grow(1e-7).contains(center) {
                continue;
            }
            if shell.probe().and_then(|(p, n)| o.odd(p, n)) == Some(true) {
                best = Some((o.size, i));
            }
        }
        best.map(|x| x.1)
    };
    let homes: Vec<Option<usize>> = voids.iter().map(find).collect();
    for (v, home) in voids.into_iter().zip(homes) {
        match home {
            Some(i) => out[i].voids.push(v),
            None => out.push(Lump {
                outer: v,
                voids: Vec::new(),
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::Frame;
    use heartwood::math::vec::vec3;
    use heartwood::primitives::*;
    use heartwood::topo::Fin;

    /// The same body with its inside and outside exchanged.
    pub fn inside_out(b: &Body) -> Body {
        let mut out = Body::new();
        let v: Vec<_> = b.vertices().map(|(_, v)| out.add_vertex(v.p)).collect();
        for (_, e) in b.edges() {
            out.add_edge(
                e.geom.clone(),
                e.v.map(|x| if x.is_none() { x } else { v[x.0 as usize] }),
            );
        }
        for (_, f) in b.faces() {
            let loops: Vec<Vec<Fin>> = f
                .loops
                .iter()
                .map(|l| {
                    l.iter()
                        .rev()
                        .map(|x| Fin {
                            edge: x.edge,
                            fwd: !x.fwd,
                        })
                        .collect()
                })
                .collect();
            out.add_face(Face::new(f.surface.clone(), !f.sense, loops));
        }
        out
    }

    #[test]
    fn hollows_go_to_the_lump_around_them() {
        let f = Frame::from_z(vec3(0.0, 0.0, 0.0), vec3(0.1, 0.2, 1.0));
        let mut b = block_between(vec3(-10.0, -10.0, -10.0), vec3(10.0, 10.0, 10.0));
        b.append(&sphere(&f.at(vec3(30.0, 0.0, 0.0)), 5.0));
        b.append(&inside_out(&torus(&f, 6.0, 1.0)));
        b.append(&inside_out(&block(
            &f.at(vec3(29.0, 0.0, 0.0)),
            vec3(1.0, 1.0, 1.0),
        )));
        b.append(&cylinder(&f, 1.0, 2.0));
        let l = lumps(&b);
        let voids: Vec<usize> = l.iter().map(|l| l.voids.len()).collect();
        assert_eq!(voids, [1, 1, 0]);
        for b in [
            cone(&f, 2.0, 0.0, 3.0),
            cone(&f, 2.0, 1.0, 3.0),
            torus(&f, 5.0, 2.0),
        ] {
            let faces: Vec<_> = b.faces().map(|f| f.0).collect();
            assert_eq!(faces_outward(&b, &faces), Some(true));
            assert_eq!(faces_outward(&inside_out(&b), &faces), Some(false));
        }
    }
}
