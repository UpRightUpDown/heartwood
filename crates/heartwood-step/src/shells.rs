//! Which shells bound a solid from outside and which are hollows inside it.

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

/// Counts how often the ray from `o` along `d` passes through the faces.
/// `None` when it touches an edge or grazes a face, so nothing can be said.
fn crossings(b: &Body, faces: &[FaceId], o: Point, d: Vec3, size: f64) -> Option<usize> {
    let (near, far) = (1e-6 * size, 4.0 * size);
    let ray = Curve::Line { o, d };
    let mut n = 0;
    for &id in faces {
        if b.face_bbox(id)
            .grow(1e-6 * size)
            .clip_line(o, d, near, far)
            .is_none()
        {
            continue;
        }
        let s = &b.face(id).surface;
        for z in curve_surface(&ray, near, far, s, 1e-9 * size).points() {
            match b.chart(id).locate(ray.eval(z.t), 1e-7 * size) {
                Loc::Out => {}
                Loc::In if z.crosses() => n += 1,
                _ => return None,
            }
        }
    }
    Some(n)
}

/// Whether a ray from `p` passes through the shell an odd number of times.
fn odd(b: &Body, faces: &[FaceId], p: Point, n: Vec3, size: f64) -> Option<bool> {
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
    tilt.iter().find_map(|(a, c)| {
        let d = (n + x * *a + y * *c).unit();
        crossings(b, faces, p, d, size).map(|k| k % 2 == 1)
    })
}

fn shell_box(b: &Body, faces: &[FaceId]) -> Aabb {
    faces
        .iter()
        .fold(Aabb::EMPTY, |a, &f| a.union(b.face_bbox(f)))
}

/// A point inside some face of the shell, with the outward normal there.
/// Prefers a face with a short boundary, where the search is quick.
fn probe(b: &Body, faces: &[FaceId]) -> Option<(Point, Vec3)> {
    let id = *faces.iter().min_by_key(|&&f| {
        let f = b.face(f);
        (f.loops.len(), f.fins().count())
    })?;
    let p = b.chart(id).interior_point()?;
    Some((p, b.face(id).normal(p)))
}

/// Whether the normals of a shell point to the unbounded side. A hollow inside
/// a solid gives `false`.
pub fn faces_outward(b: &Body, faces: &[FaceId]) -> Option<bool> {
    let (p, n) = probe(b, faces)?;
    let size = shell_box(b, faces).diagonal();
    (size.is_finite() && size > 0.0).then_some(())?;
    odd(b, faces, p, n, size).map(|k| !k)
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
    let boxes: Vec<Aabb> = out.iter().map(|l| shell_box(b, &l.outer)).collect();
    for v in voids {
        let vb = shell_box(b, &v);
        // The smallest shell around the hollow is the one it belongs to.
        let mut best: Option<(f64, usize)> = None;
        for (i, bb) in boxes.iter().enumerate() {
            let size = bb.diagonal();
            if best.is_some_and(|x| x.0 <= size) || !bb.grow(1e-7).contains(vb.center()) {
                continue;
            }
            let inside = probe(b, &v).and_then(|(p, n)| odd(b, &out[i].outer, p, n, size));
            if inside == Some(true) {
                best = Some((size, i));
            }
        }
        match best {
            Some((_, i)) => out[i].voids.push(v),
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
