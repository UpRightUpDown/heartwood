//! Copies of a body that share it.
//!
//! An assembly has many equal parts. A [`Placed`] copy knows its body and where it
//! stands, so making one takes no longer for a large body than for a small one. Mass
//! and triangles are those of the shared body, moved. Only an operation that needs the
//! faces where they stand makes a body of its own, once for each copy.

use crate::mass::{Mass, mass};
use crate::math::{Aabb, Transform, Vec3, vec::vec3};
use crate::mesh::{Mesh, MeshOptions, TooManyPoints, mesh, mesh_within};
use crate::topo::Body;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

/// A body in a place of its own, which shares everything else with other copies.
///
/// Faces, edges and vertices have the same handles in all copies.
///
/// A copy can be used wherever a `&Body` is wanted. It then becomes the body where it
/// stands, as [`Placed::body`] says. What this type has itself, such as the mass, the
/// triangles and the box, does not need that.
#[derive(Clone, Debug)]
pub struct Placed {
    of: Arc<Body>,
    at: Transform,
    /// The body where it stands, once somebody needed it.
    own: OnceLock<Box<Body>>,
}

impl<B: Into<Arc<Body>>> From<B> for Placed {
    /// The body where it is.
    fn from(body: B) -> Placed {
        Placed::new(body, Transform::IDENTITY)
    }
}

impl Deref for Placed {
    type Target = Body;
    fn deref(&self) -> &Body {
        self.body()
    }
}

impl Placed {
    pub fn new(body: impl Into<Arc<Body>>, at: Transform) -> Placed {
        Placed { of: body.into(), at, own: OnceLock::new() }
    }

    /// Another copy, which stands where `t` moves this one.
    pub fn moved(&self, t: &Transform) -> Placed {
        Placed { of: self.of.clone(), at: t.after(&self.at), own: OnceLock::new() }
    }

    /// The body that the copies share, where it was made.
    pub fn original(&self) -> &Arc<Body> {
        &self.of
    }

    /// What moves the original to this copy.
    pub fn at(&self) -> &Transform {
        &self.at
    }

    /// The body where it stands. It is worked out when it is first asked for, and kept.
    pub fn body(&self) -> &Body {
        if self.at == Transform::IDENTITY {
            return &self.of;
        }
        self.own.get_or_init(|| Box::new(self.of.transformed(&self.at)))
    }

    /// Mass properties. They are worked out once for all copies.
    pub fn mass(&self) -> Mass {
        mass(&self.of).transformed(&self.at)
    }

    /// Triangles within `opt` of this copy.
    ///
    /// To draw many copies, make one mesh of the [original](Self::original) instead and
    /// draw it at each place.
    pub fn mesh(&self, opt: &MeshOptions) -> Mesh {
        self.stand(mesh(&self.of, &self.own(opt)))
    }

    /// Same as [`mesh`](Self::mesh), with an error when it would have more than `most`
    /// points.
    pub fn mesh_within(&self, opt: &MeshOptions, most: usize) -> Result<Mesh, TooManyPoints> {
        mesh_within(&self.of, &self.own(opt), most).map(|m| self.stand(m))
    }

    /// What the options for this copy are for the body that it shares.
    fn own(&self, opt: &MeshOptions) -> MeshOptions {
        MeshOptions { chord: opt.chord / self.at.scale, ..*opt }
    }

    /// Moves a mesh of the shared body to where the copy stands.
    fn stand(&self, m: Mesh) -> Mesh {
        if self.at == Transform::IDENTITY { m } else { m.transformed(&self.at) }
    }

    /// The box of the body where it stands. A copy whose axes still point along those of
    /// the world has the box of the shared body, moved. A turned one needs its own faces.
    pub fn bbox(&self) -> Aabb {
        let b = self.of.bbox();
        // What a quarter turn leaves of a cosine is below rounding.
        let along = |v: &Vec3| [v.x, v.y, v.z].iter().filter(|x| x.abs() > 1e-15).count() == 1;
        if !self.at.cols.iter().all(along) {
            return self.body().bbox();
        }
        if b.is_empty() { b } else { Aabb::from_points([b.min, b.max].map(|p| self.at.point(p))) }
    }

    /// A box around the copy, which takes no body of its own. It can be larger than the
    /// box of the body when the copy is turned.
    pub fn around(&self) -> Aabb {
        let b = self.of.bbox();
        if b.is_empty() || self.at == Transform::IDENTITY {
            return b;
        }
        let (half, [x, y, z]) = (b.size() * (0.5 * self.at.scale), self.at.cols);
        let reach = x.abs() * half.x + y.abs() * half.y + z.abs() * half.z;
        let c = self.at.point(b.center());
        // Rounding of the points of the body, which are moved one by one.
        let far = b.max_abs() * self.at.scale + self.at.t.abs().max_elem();
        let reach = reach + vec3(1.0, 1.0, 1.0) * (1e-15 * far);
        Aabb { min: c - reach, max: c + reach }
    }
}

impl Mass {
    /// The mass properties of the same body moved by `t`.
    pub fn transformed(&self, t: &Transform) -> Mass {
        let area = t.scale * t.scale;
        let (volume, second) = (area * t.scale, area * area * t.scale);
        // Turns the tensor: R I R^T, where the columns of R are the images of the axes.
        let row = |i: usize| vec3(t.cols[0][i], t.cols[1][i], t.cols[2][i]);
        let times = |v: Vec3| {
            let along = |k: usize| vec3(self.inertia[k][0], self.inertia[k][1], self.inertia[k][2]);
            vec3(along(0).dot(v), along(1).dot(v), along(2).dot(v))
        };
        let mut inertia = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in i..3 {
                inertia[i][j] = row(i).dot(times(row(j))) * second;
                inertia[j][i] = inertia[i][j];
            }
        }
        Mass {
            volume: self.volume * volume,
            area: self.area * area,
            centroid: t.point(self.centroid),
            inertia,
            error: self.error * volume,
        }
    }
}

impl Mesh {
    /// The same triangles moved by `t`, still anticlockwise when seen from outside.
    pub fn transformed(&self, t: &Transform) -> Mesh {
        let mirror = t.is_mirror();
        let turn = |x: &[u32; 3]| if mirror { [x[0], x[2], x[1]] } else { *x };
        let normal = |n: &[f32; 3]| {
            let d = t.dir(vec3(n[0] as f64, n[1] as f64, n[2] as f64));
            [d.x as f32, d.y as f32, d.z as f32]
        };
        let point = |p: &[f64; 3]| {
            let q = t.point(vec3(p[0], p[1], p[2]));
            [q.x, q.y, q.z]
        };
        Mesh {
            positions: self.positions.iter().map(point).collect(),
            normals: self.normals.iter().map(normal).collect(),
            triangles: self.triangles.iter().map(turn).collect(),
            triangle_normals: self.triangle_normals.iter().map(turn).collect(),
            face_of_triangle: self.face_of_triangle.clone(),
            bad_faces: self.bad_faces.clone(),
            deviation: self.deviation * t.scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::boolean::subtract;
    use crate::math::Frame;
    use crate::primitives::{block, cone, cylinder};

    /// A part without any symmetry.
    fn part() -> Body {
        let b = block(&Frame::WORLD, vec3(4.0, 3.0, 2.0));
        let b = subtract(&b, &cylinder(&Frame::WORLD.at(vec3(1.0, 1.0, -1.0)), 0.5, 4.0)).unwrap();
        subtract(&b, &cone(&Frame::WORLD.at(vec3(3.0, 2.0, 1.0)), 0.2, 0.8, 2.0)).unwrap()
    }

    fn moves() -> Vec<Transform> {
        let mut rng = Rng::new(5);
        let mut r = move || rng.unit() - 0.5;
        (0..12)
            .map(|i| {
                let turn = Transform::rotate(vec3(r(), r(), r()), vec3(r(), r(), r()), 6.0 * r());
                let mut t =
                    Transform::translate(vec3(90.0 * r(), 90.0 * r(), 9.0 * r())).after(&turn);
                if i % 3 == 1 {
                    t = Transform::mirror(vec3(r(), r(), r()), vec3(r(), r(), r())).after(&t);
                }
                if i % 4 == 2 {
                    t = Transform::scale(vec3(r(), r(), r()), 1.0 + 2.0 * r().abs()).after(&t);
                }
                t
            })
            .collect()
    }

    #[test]
    fn a_copy_has_the_mass_of_its_own_body() {
        let first = Placed::from(part());
        for t in moves() {
            let copy = first.moved(&t);
            let (got, want) = (copy.mass(), mass(copy.body()));
            let near = |a: f64, b: f64| (a - b).abs() < 1e-12 * (1.0 + b.abs());
            assert!(near(got.volume, want.volume) && near(got.area, want.area));
            assert!(got.centroid.dist(want.centroid) < 1e-12);
            for i in 0..3 {
                for j in 0..3 {
                    assert!(
                        (got.inertia[i][j] - want.inertia[i][j]).abs()
                            < 1e-11 * want.volume.powi(2)
                    );
                }
            }
        }
    }

    #[test]
    fn a_copy_has_the_triangles_of_its_own_body() {
        let first = Placed::from(part());
        let opt = MeshOptions { chord: 1e-3, angle: 0.3 };
        for t in moves() {
            let copy = first.moved(&t);
            let m = copy.mesh(&opt);
            assert!(m.is_closed());
            // The bound belongs to the size of the copy, not to that of its body.
            assert!(m.deviation <= opt.chord * (1.0 + 1e-9) && m.deviation > 0.5 * opt.chord);
            let n = m.positions.len();
            assert!(copy.mesh_within(&opt, 2 * n).is_ok_and(|x| x == m));
            assert_eq!(copy.mesh_within(&opt, n / 2), Err(TooManyPoints));
            let volume = copy.mass().volume;
            assert!((m.volume() - volume).abs() < 1e-3 * m.area(), "{} {volume}", m.volume());
            for (i, f) in m.face_of_triangle.iter().enumerate() {
                let (s, [n, ..]) = (&copy.body().face(*f), m.triangle_normals[i]);
                let (p, n) = (m.corners(i)[0], m.normals[n as usize]);
                assert!(s.surface.dist(p).abs() < 1e-9);
                assert!(s.normal(p).dot(vec3(n[0] as f64, n[1] as f64, n[2] as f64)) > 0.999_999);
            }
        }
    }

    #[test]
    fn a_copy_lies_in_its_box() {
        let first = Placed::from(part());
        assert_eq!(first.around(), first.body().bbox());
        for t in moves() {
            let copy = first.moved(&t);
            assert!(copy.around().contains_box(&copy.body().bbox()));
        }
        assert!(Placed::from(Body::new()).moved(&moves()[0]).around().is_empty());
    }

    #[test]
    fn a_copy_that_is_not_turned_needs_no_body_for_its_box() {
        let first = Placed::from(part());
        let x = vec3(1.0, 0.0, 0.0);
        let quarter = Transform::rotate(vec3(1.0, 2.0, 3.0), x, std::f64::consts::FRAC_PI_2);
        for t in [
            Transform::translate(vec3(7.0, 0.1, -3.3)),
            Transform::scale(x, 2.5),
            Transform::mirror(x, x),
            quarter,
            Transform::mirror(x, x).after(&Transform::scale(x, 0.3)).after(&quarter),
        ] {
            let copy = first.moved(&t);
            let got = copy.bbox();
            assert!(copy.own.get().is_none(), "{t:?}");
            let want = copy.body().bbox();
            assert!(got.min.dist(want.min).max(got.max.dist(want.max)) < 1e-14, "{t:?}");
        }
        let turned = first.moved(&Transform::rotate(x, vec3(1.0, 1.0, 0.0), 0.7));
        assert_eq!(turned.bbox(), turned.body().bbox());
        // Where a body is wanted, a copy will do.
        assert_eq!((turned.face_count(), mass(&turned).volume > 0.0), (first.face_count(), true));
    }

    #[test]
    fn moving_twice_is_moving_once() {
        let first = Placed::from(part());
        let m = moves();
        let (one, two) = (first.moved(&m[1]).moved(&m[2]), first.moved(&m[2].after(&m[1])));
        assert!(Arc::ptr_eq(one.original(), first.original()));
        assert_eq!(one.at(), two.at());
        assert_eq!(first.moved(&m[1]).body().bbox(), first.body().transformed(&m[1]).bbox());
    }
}
