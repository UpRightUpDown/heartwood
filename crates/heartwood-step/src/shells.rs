//! Which shells bound a solid from outside and which are hollows inside it.

use crate::ray::{self, Hit};
use heartwood::Body;
use heartwood::geom::Curve;
use heartwood::intersect::curve_surface;
use heartwood::math::{Aabb, Point, Vec3};
use heartwood::topo::{FaceId, Loc};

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

/// A place where a line passes through the surface of a face. It may be outside
/// the face itself.
struct Pass {
    f: FaceId,
    hit: Hit,
    /// The line only touches the surface there.
    grazes: bool,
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
        let size = around_all(&boxes).diagonal();
        Shell {
            b,
            faces,
            boxes,
            size,
        }
    }

    fn bbox(&self) -> Aabb {
        around_all(&self.boxes)
    }

    /// Where the line from `o` along the unit vector `d` passes through the
    /// surfaces of faces. `None` when that is not clear.
    fn passes(&self, o: Point, d: Vec3, (near, far): (f64, f64)) -> Option<Vec<Pass>> {
        debug_assert!((d.norm2() - 1.0).abs() < 1e-12);
        let line = Curve::Line { o, d };
        let slack = 1e-6 * self.size;
        let mut out = Vec::new();
        for (&f, x) in self.faces.iter().zip(&self.boxes) {
            if x.grow(slack).clip_line(o, d, near, far).is_none() {
                continue;
            }
            let s = &self.b.face(f).surface;
            if let Some(s) = s.free() {
                let hits = ray::crossings(s.surface(), o, d, (near, far))?;
                out.extend(hits.into_iter().map(|hit| Pass {
                    f,
                    hit,
                    grazes: false,
                }));
                continue;
            }
            for z in curve_surface(&line, near, far, s, 1e-9 * self.size).points() {
                let p = line.eval(z.t);
                let hit = Hit {
                    p,
                    n: s.normal(p),
                    t: z.t,
                };
                let grazes = !z.crosses();
                out.push(Pass { f, hit, grazes });
            }
        }
        Some(out)
    }

    /// Whether a place is inside the face. `None` on its boundary.
    fn within(&self, x: &Pass) -> Option<bool> {
        match self.b.chart(x.f).locate(x.hit.p, 1e-7 * self.size) {
            Loc::Out => Some(false),
            Loc::In if !x.grazes => Some(true),
            _ => None,
        }
    }

    /// Whether a ray from `p` passes through the shell an odd number of times.
    fn odd(&self, p: Point, n: Vec3) -> Option<bool> {
        let range = (1e-6 * self.size, 4.0 * self.size);
        directions(n).find_map(|d| {
            let mut odd = false;
            for x in self.passes(p, d, range)? {
                odd ^= self.within(&x)?;
            }
            Some(odd)
        })
    }

    /// A point inside some face of the shell, with the outward normal there.
    /// Prefers a simple surface with a short boundary, where the search is
    /// quick.
    fn probe(&self) -> Option<(Point, Vec3)> {
        let id = *self.faces.iter().min_by_key(|&&f| {
            let f = self.b.face(f);
            (f.surface.free().is_some(), f.loops.len(), f.fins().count())
        })?;
        let p = self.b.chart(id).interior_point()?;
        Some((p, self.b.face(id).normal(p)))
    }

    /// Whether the normals point to the unbounded side: they do where a line
    /// leaves the shell for good.
    fn outward(&self) -> Option<bool> {
        (self.size.is_finite() && self.size > 0.0).then_some(())?;
        // Lines close to places on the shell, all in different directions.
        let mut d = Vec3::new(0.267, 0.535, 0.802).unit();
        for k in 0..12 {
            let f = self.b.face(self.faces[7 * k % self.faces.len()]);
            let on = match f.fins().next() {
                Some(x) => self.b.edge(x.edge).geom.mid(),
                None => {
                    let g = f.surface.frame();
                    f.surface.closest(g.o + g.x * self.size)
                }
            };
            let aside = d.any_perp() * (0.004 * self.size * (k + 1) as f64);
            let o = on + aside - d * (2.0 * self.size);
            if let Some(x) = self.last(o, d) {
                return Some(x);
            }
            d = Vec3::new(d.y - 0.31 * d.z, d.z + 0.17 * d.x, d.x + 0.43 * d.y).unit();
        }
        let (p, n) = self.probe()?;
        self.odd(p, n).map(|k| !k)
    }

    /// Whether the normal points outward where a line passes through the shell
    /// for the last time.
    fn last(&self, o: Point, d: Vec3) -> Option<bool> {
        let mut all = self.passes(o, d, (0.0, 4.0 * self.size))?;
        all.sort_by(|a, b| b.hit.t.total_cmp(&a.hit.t));
        for (i, x) in all.iter().enumerate() {
            if self.within(x)? {
                // Two faces that touch here come in any order.
                let next = all[i + 1..].iter();
                let mut next = next.take_while(|y| x.hit.t - y.hit.t < 1e-6 * self.size);
                if next.any(|y| self.within(y) != Some(false)) {
                    return None;
                }
                let rise = x.hit.n.dot(d);
                return (rise.abs() > 0.01).then_some((rise > 0.0) == self.b.face(x.f).sense);
            }
        }
        None
    }
}

fn around_all(boxes: &[Aabb]) -> Aabb {
    boxes.iter().fold(Aabb::EMPTY, |a, x| a.union(*x))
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

/// Sorts boxes into halves of halves, with the box around each part at the place of its
/// middle. So the few boxes that hold a point are found without a look at all others.
fn halve(boxes: &mut [(Aabb, usize)], around: &mut [Aabb]) {
    if boxes.is_empty() {
        return;
    }
    let mid = boxes.len() / 2;
    around[mid] = boxes.iter().fold(Aabb::EMPTY, |a, x| a.union(x.0));
    let size = around[mid].size();
    let axis = (0..3).max_by(|&i, &j| size[i].total_cmp(&size[j])).unwrap_or(0);
    let key = |x: &(Aabb, usize)| x.0.center()[axis];
    boxes.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
    halve(&mut boxes[..mid], &mut around[..mid]);
    halve(&mut boxes[mid + 1..], &mut around[mid + 1..]);
}

/// The numbers of the boxes that hold a point.
fn holding(boxes: &[(Aabb, usize)], around: &[Aabb], p: Point, out: &mut Vec<usize>) {
    let mid = boxes.len() / 2;
    if boxes.is_empty() || !around[mid].contains(p) {
        return;
    }
    if boxes[mid].0.contains(p) {
        out.push(boxes[mid].1);
    }
    holding(&boxes[..mid], &around[..mid], p, out);
    holding(&boxes[mid + 1..], &around[mid + 1..], p, out);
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
    let boxes = outer.iter().map(|o| o.bbox().grow(1e-7));
    let mut boxes: Vec<(Aabb, usize)> = boxes.zip(0..).collect();
    let mut around = vec![Aabb::EMPTY; boxes.len()];
    halve(&mut boxes, &mut around);
    let find = |v: &Vec<FaceId>| {
        let (p, n) = Shell::new(b, v).probe()?;
        let mut near = Vec::new();
        holding(&boxes, &around, p, &mut near);
        // The smallest shell around the hollow is the one it belongs to.
        near.sort_by(|&i, &j| outer[i].size.total_cmp(&outer[j].size).then(i.cmp(&j)));
        near.into_iter().find(|&i| outer[i].odd(p, n) == Some(true))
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
    use heartwood::math::{Frame, Transform};
    use heartwood::math::vec::vec3;
    use heartwood::primitives::*;
    use heartwood::topo::{Face, Fin};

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
    fn each_of_many_hollows_finds_its_lump() {
        let (ball, hollow) = (sphere(&Frame::WORLD, 1.0), inside_out(&sphere(&Frame::WORLD, 0.5)));
        let mut b = Body::new();
        let place = |i: i32| {
            let (x, y, z) = (i % 7, i / 7 % 5, i / 35);
            Transform::translate(vec3(2.5 * x as f64, 1.5 * y as f64, 3.0 * z as f64))
        };
        // Neighbours along y overlap, so the box of one holds points of the next.
        for i in 0..210 {
            b.append(&ball.transformed(&place(i)));
        }
        for i in 0..210 {
            b.append(&hollow.transformed(&place((i * 37) % 210)));
        }
        let middle = |f: &FaceId| b.face(*f).surface.frame().o;
        let l = lumps(&b);
        assert_eq!(l.len(), 210);
        for l in &l {
            assert_eq!(l.voids.len(), 1);
            assert_eq!(middle(&l.voids[0][0]), middle(&l.outer[0]));
        }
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
