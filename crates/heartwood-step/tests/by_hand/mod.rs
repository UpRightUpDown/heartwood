//! Writes STEP files entry by entry, so that a test does not depend on the writer. The
//! volumes of the solids here follow from formulas.
#![allow(dead_code)]

use heartwood::Body;
use heartwood::audit::audit_body;
use heartwood::mass::mass;
use heartwood::math::{Transform, vec::vec3};
use heartwood::topo::check;
use heartwood_step::{Import, read};

/// The instances of a file.
#[derive(Default)]
pub struct Hand {
    lines: String,
    next: usize,
    /// Moves every point and turns every direction.
    pose: Option<Transform>,
}

/// An edge and whether a loop runs along it.
pub type Use = (usize, bool);

impl Hand {
    /// A file that has everything in this place.
    pub fn placed(pose: Option<Transform>) -> Hand {
        Hand { pose, ..Default::default() }
    }
    pub fn add(&mut self, text: &str) -> usize {
        self.next += 1;
        self.lines += &format!("#{}={text};\n", self.next);
        self.next
    }
    /// The number that the next instance gets.
    pub fn next(&self) -> usize {
        self.next + 1
    }
    pub fn point(&mut self, p: [f64; 3]) -> usize {
        let q = vec3(p[0], p[1], p[2]);
        let q = self.pose.as_ref().map_or(q, |t| t.point(q));
        self.add(&format!("CARTESIAN_POINT('',({:?},{:?},{:?}))", q.x, q.y, q.z))
    }
    pub fn direction(&mut self, d: [f64; 3]) -> usize {
        let e = vec3(d[0], d[1], d[2]);
        let e = self.pose.as_ref().map_or(e, |t| t.dir(e));
        self.add(&format!("DIRECTION('',({:?},{:?},{:?}))", e.x, e.y, e.z))
    }
    pub fn vector(&mut self, d: [f64; 3], length: f64) -> usize {
        let d = self.direction(d);
        self.add(&format!("VECTOR('',#{d},{length:?})"))
    }
    pub fn frame(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let (o, z, x) = (self.point(o), self.direction(z), self.direction(x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }
    pub fn vertex(&mut self, p: [f64; 3]) -> usize {
        let p = self.point(p);
        self.add(&format!("VERTEX_POINT('',#{p})"))
    }
    pub fn line(&mut self, a: [f64; 3], b: [f64; 3]) -> usize {
        let d = [0, 1, 2].map(|i| b[i] - a[i]);
        let n = d.iter().map(|x| x * x).sum::<f64>().sqrt();
        let (p, v) = (self.point(a), self.vector(d.map(|x| x / n), 1.0));
        self.add(&format!("LINE('',#{p},#{v})"))
    }
    /// A spline through its own control points, with the text that follows their list.
    pub fn spline(&mut self, name: &str, degree: usize, points: &[[f64; 3]], rest: &str) -> usize {
        let ids: Vec<_> = points.iter().map(|&p| format!("#{}", self.point(p))).collect();
        self.add(&format!("{name}('',{degree},({}),.UNSPECIFIED.,.F.,.F.{rest})", ids.join(",")))
    }
    pub fn edge(&mut self, from: usize, to: usize, curve: usize) -> usize {
        self.add(&format!("EDGE_CURVE('',#{from},#{to},#{curve},.T.)"))
    }
    pub fn bound(&mut self, uses: &[Use]) -> usize {
        let flag = |x: bool| if x { "T" } else { "F" };
        let one = |u: &Use| self.add(&format!("ORIENTED_EDGE('',*,*,#{},.{}.)", u.0, flag(u.1)));
        let ids: Vec<_> = uses.iter().map(one).map(|i| format!("#{i}")).collect();
        let l = self.add(&format!("EDGE_LOOP('',({}))", ids.join(",")));
        self.add(&format!("FACE_BOUND('',#{l},.T.)"))
    }
    pub fn face(&mut self, bounds: &[usize], surface: usize, same: bool) -> usize {
        let ids: Vec<_> = bounds.iter().map(|i| format!("#{i}")).collect();
        let same = if same { "T" } else { "F" };
        self.add(&format!("ADVANCED_FACE('',({}),#{surface},.{same}.)", ids.join(",")))
    }
    pub fn plane(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let f = self.frame(o, z, x);
        self.add(&format!("PLANE('',#{f})"))
    }
    pub fn shell(&mut self, faces: &[usize]) -> usize {
        let ids: Vec<_> = faces.iter().map(|i| format!("#{i}")).collect();
        self.add(&format!("CLOSED_SHELL('',({}))", ids.join(",")))
    }
    pub fn solid(&mut self, faces: &[usize]) -> usize {
        let s = self.shell(faces);
        self.add(&format!("MANIFOLD_SOLID_BREP('',#{s})"))
    }
    /// The whole file, with these things in one shape in millimetres.
    pub fn text(&mut self, items: &[usize]) -> String {
        let mm = self.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
        let units = self.add(&format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm}))REPRESENTATION_CONTEXT('',''))"
        ));
        let ids: Vec<_> = items.iter().map(|i| format!("#{i}")).collect();
        self.add(&format!("SHAPE_REPRESENTATION('',({}),#{units})", ids.join(",")));
        self.file()
    }
    /// The whole file as it is so far.
    pub fn file(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            self.lines
        )
    }
}

/// Makes a curve at a height.
pub type Curve<'a> = &'a dyn Fn(&mut Hand, f64) -> usize;
/// Corners and straight edges, each of which is in the file once.
#[derive(Default)]
pub struct Frame {
    vertices: Vec<([f64; 3], usize)>,
    edges: Vec<([usize; 2], usize)>,
}

impl Frame {
    pub fn vertex(&mut self, h: &mut Hand, p: [f64; 3]) -> usize {
        if let Some(v) = self.vertices.iter().find(|v| v.0 == p) {
            return v.1;
        }
        let v = h.vertex(p);
        self.vertices.push((p, v));
        v
    }
    /// Uses this edge between two vertices instead of a straight one.
    pub fn join(&mut self, ends: [usize; 2], edge: usize) {
        self.edges.push((ends, edge));
    }
    /// The edges around these corners.
    pub fn around(&mut self, h: &mut Hand, corners: &[[f64; 3]]) -> Vec<Use> {
        let n = corners.len();
        let mut uses = Vec::new();
        for i in 0..n {
            let (p, q) = (corners[i], corners[(i + 1) % n]);
            let (a, b) = (self.vertex(h, p), self.vertex(h, q));
            let old = self.edges.iter().find(|e| e.0 == [a, b] || e.0 == [b, a]);
            uses.push(match old {
                Some((ends, e)) => (*e, *ends == [a, b]),
                None => {
                    let l = h.line(p, q);
                    let e = h.edge(a, b, l);
                    self.edges.push(([a, b], e));
                    (e, true)
                }
            });
        }
        uses
    }
    /// A flat face with corners that run anticlockwise seen from outside, on a plane
    /// whose normal points inwards if it is `turned`.
    pub fn flat(&mut self, h: &mut Hand, corners: &[[f64; 3]], turned: bool) -> usize {
        self.with_hole(h, corners, &[], turned)
    }
    /// The same with a hole, whose corners run clockwise.
    pub fn with_hole(
        &mut self,
        h: &mut Hand,
        corners: &[[f64; 3]],
        hole: &[[f64; 3]],
        turned: bool,
    ) -> usize {
        let less = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] - b[i]);
        let (x, y) = (less(corners[1], corners[0]), less(corners[corners.len() - 1], corners[0]));
        let z = [0, 1, 2].map(|i| {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            x[j] * y[k] - x[k] * y[j]
        });
        let z = if turned { z.map(|z| 0.0 - z) } else { z };
        let mut bounds = Vec::new();
        for l in [corners, hole].into_iter().filter(|l| !l.is_empty()) {
            let uses = self.around(h, l);
            bounds.push(h.bound(&uses));
        }
        let s = h.plane(corners[0], z, x);
        h.face(&bounds, s, !turned)
    }
}

/// The faces of solids with flat sides. The planes of those that `turned` names have
/// their normals inside. See [`Frame::flat`].
pub fn flat(h: &mut Hand, faces: &[Vec<[f64; 3]>], turned: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut frame = Frame::default();
    faces.iter().enumerate().map(|(k, f)| frame.flat(h, f, turned(k))).collect()
}

/// The sides of a box, as [`flat`] wants them.
pub fn sides(lo: [f64; 3], hi: [f64; 3]) -> Vec<Vec<[f64; 3]>> {
    let at = |k: usize| [0, 1, 2].map(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] });
    let all = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    all.map(|f| f.map(at).to_vec()).to_vec()
}

/// A piece of an outline: where it starts, its curve, and the wall over it if that is not
/// the curve moved upwards.
pub type Piece<'a> = ([f64; 2], Curve<'a>, Option<Wall<'a>>);
/// A piece of the outline of a solid of revolution, as [`turned`] wants it.
pub type Turned<'a> = ([f64; 3], &'a dyn Fn(&mut Hand) -> usize, bool);
/// Makes the surface over a curve, and says whether its normal points outwards.
pub type Wall<'a> = &'a dyn Fn(&mut Hand) -> (usize, bool);

pub const X: [f64; 3] = [1.0, 0.0, 0.0];
pub const Y: [f64; 3] = [0.0, 1.0, 0.0];
pub const Z: [f64; 3] = [0.0, 0.0, 1.0];
pub const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

/// The surface that a curve leaves behind on its way up.
pub fn up(h: &mut Hand, curve: Curve) -> (usize, bool) {
    let (c, v) = (curve(h, 0.0), h.vector(Z, 1.0));
    (h.add(&format!("SURFACE_OF_LINEAR_EXTRUSION('',#{c},#{v})")), true)
}

/// A solid between the plane z = 0 and the plane at `height`. Its outline runs
/// anticlockwise. The volume is the area times the
/// height.
pub fn prism(height: f64, pieces: &[Piece]) -> String {
    let mut h = Hand::default();
    let n = pieces.len();
    let at = |i: usize, z: f64| [pieces[i % n].0[0], pieces[i % n].0[1], z];
    let mut layers = Vec::new();
    for z in [0.0, height] {
        let v: Vec<_> = (0..n).map(|i| h.vertex(at(i, z))).collect();
        let e: Vec<_> = (0..n)
            .map(|i| {
                let c = pieces[i].1(&mut h, z);
                h.edge(v[i], v[(i + 1) % n], c)
            })
            .collect();
        layers.push((v, e));
    }
    let posts: Vec<_> = (0..n)
        .map(|i| {
            let c = h.line(at(i, 0.0), at(i, height));
            h.edge(layers[0].0[i], layers[1].0[i], c)
        })
        .collect();
    let mut faces = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let (s, same) = match p.2 {
            Some(wall) => wall(&mut h),
            None => up(&mut h, p.1),
        };
        let j = (i + 1) % n;
        let uses =
            [(layers[0].1[i], true), (posts[j], true), (layers[1].1[i], false), (posts[i], false)];
        let b = h.bound(&uses);
        faces.push(h.face(&[b], s, same));
    }
    let low: Vec<Use> = layers[0].1.iter().rev().map(|&e| (e, false)).collect();
    let high: Vec<Use> = layers[1].1.iter().map(|&e| (e, true)).collect();
    let (b, s) = (h.bound(&low), h.plane([0.0; 3], DOWN, X));
    faces.push(h.face(&[b], s, true));
    let (b, s) = (h.bound(&high), h.plane([0.0, 0.0, height], Z, X));
    faces.push(h.face(&[b], s, true));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

/// A curve in the plane at `z`, as the straight way between two corners.
pub fn straight(a: [f64; 2], b: [f64; 2]) -> impl Fn(&mut Hand, f64) -> usize {
    move |h, z| h.line([a[0], a[1], z], [b[0], b[1], z])
}

/// A solid of revolution about the z axis. The pieces of its outline start at a point
/// (x, y, z), and run anticlockwise seen with the distance from the axis to the right
/// and z up. A corner on the axis gives no edge. The last part of a piece says whether the
/// normal of its surface, which is the way it turns times the profile, points outwards.
pub fn turned(pieces: &[Turned]) -> String {
    turned_with(pieces, &|h, r, z| {
        let f = h.frame([0.0, 0.0, z], Z, X);
        h.add(&format!("CIRCLE('',#{f},{r:?})"))
    })
}

/// The same with other curves in the place of its circles, which have a radius and a height.
pub fn turned_with(pieces: &[Turned], ring: &dyn Fn(&mut Hand, f64, f64) -> usize) -> String {
    let mut h = Hand::default();
    let rings: Vec<Option<usize>> = pieces
        .iter()
        .map(|&(p, _, _)| {
            let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
            (r > 0.0).then(|| {
                let (v, c) = (h.vertex([r, 0.0, p[2]]), ring(&mut h, r, p[2]));
                h.edge(v, v, c)
            })
        })
        .collect();
    let (o, z) = (h.point([0.0; 3]), h.direction(Z));
    let axis = h.add(&format!("AXIS1_PLACEMENT('',#{o},#{z})"));
    let mut faces = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let c = p.1(&mut h);
        let s = h.add(&format!("SURFACE_OF_REVOLUTION('',#{c},#{axis})"));
        let mut bounds = Vec::new();
        for (ring, fwd) in [(rings[i], true), (rings[(i + 1) % pieces.len()], false)] {
            if let Some(e) = ring {
                bounds.push(h.bound(&[(e, fwd)]));
            }
        }
        faces.push(h.face(&bounds, s, p.2));
    }
    let solid = h.solid(&faces);
    h.text(&[solid])
}

/// The only solid of a file without any warning. The audit sees faces that are inside out,
/// and the check does not.
pub fn one(text: &str) -> Body {
    let mut import = read(text.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies.len(), 1);
    let b = import.bodies.remove(0).body().clone();
    check(&b, 1e-6).unwrap();
    audit_body(&b).unwrap();
    b
}

/// The solid of a file, whose volume has to be this to about nine digits.
pub fn with_volume(text: &str, want: f64) -> Body {
    let b = one(text);
    let got = mass(&b).volume;
    assert!((got - want).abs() < 2e-9 * want, "the volume is {got}, not {want}");
    b
}

/// A file from which nothing comes but a warning that has this text in it.
pub fn refused(text: &str, why: &str) -> Import {
    let import = read(text.as_bytes()).unwrap();
    assert!(import.bodies.is_empty(), "{:?}", import.warnings);
    assert!(import.warnings.iter().any(|w| w.message.contains(why)), "{:?}", import.warnings);
    import
}

/// Looks at the shells of a file without any geometry: every edge is used once in each
/// direction, and in every loop an edge starts at the vertex where the one before it ends.
/// Returns how many edges and vertices there are.
pub fn sound(text: &str) -> (usize, usize) {
    let mut all = std::collections::HashMap::new();
    for l in text.lines().filter(|l| l.starts_with('#')) {
        let (id, rest) = l.split_once('=').unwrap();
        all.insert(id, rest);
    }
    let ids = |s: &str| -> Vec<String> {
        s.split(['(', ')', ',']).filter(|x| x.starts_with('#')).map(String::from).collect()
    };
    let mut uses: std::collections::HashMap<String, [usize; 2]> = Default::default();
    let mut vertices = std::collections::HashSet::new();
    for l in all.values().filter(|l| l.starts_with("EDGE_LOOP(")) {
        let ends: Vec<[String; 2]> = ids(l)
            .iter()
            .map(|u| {
                let u = all[&u[..]];
                let (edge, fwd) = (ids(u).remove(0), u.contains(".T."));
                uses.entry(edge.clone()).or_default()[fwd as usize] += 1;
                let e = all[&edge[..]];
                assert!(e.starts_with("EDGE_CURVE("), "{e}");
                let v = ids(e);
                if fwd { [v[0].clone(), v[1].clone()] } else { [v[1].clone(), v[0].clone()] }
            })
            .collect();
        for (i, e) in ends.iter().enumerate() {
            assert_eq!(e[1], ends[(i + 1) % ends.len()][0], "{l}");
            vertices.insert(e[0].clone());
        }
    }
    assert!(uses.values().all(|u| *u == [1, 1]), "{uses:?}");
    (uses.len(), vertices.len())
}

/// What Euler's formula says about a file: V - E + F - H, where H is the number of loops
/// beyond the first one of each face. It is 2 (S - G) for S shells with G handles, if
/// every face is a disc with holes in it. So a face that runs all the way round without a
/// seam changes it, and so does a seam that is not needed.
pub fn euler(text: &str) -> i64 {
    let (edges, vertices) = sound(text);
    let count = |s: &str| text.matches(s).count() as i64;
    let (faces, loops) = (count("=ADVANCED_FACE("), count("=EDGE_LOOP("));
    vertices as i64 - edges as i64 + 2 * faces - loops
}

/// The largest distance between an edge and its face, over all edges on lines and circles
/// whose face is on an exact surface. Works from the numbers in the file, in the unit that
/// it has, with a formula for each surface. The arcs run anticlockwise about their axis.
pub fn off_faces(text: &str) -> f64 {
    let all: std::collections::HashMap<&str, &str> = text
        .lines()
        .filter(|l| l.starts_with('#'))
        .map(|l| l.trim_end_matches(';').split_once('=').unwrap())
        .collect();
    let ids = |s: &str| -> Vec<&str> {
        all[s].split(['(', ')', ',']).filter(|x| x.starts_with('#')).collect()
    };
    let place = |id: &str| {
        let l = all[id].split_once(",(").unwrap().1.trim_end_matches("))");
        let x: Vec<f64> = l.split(',').map(|x| x.parse().unwrap()).collect();
        vec3(x[0], x[1], x[2])
    };
    let sizes = |id: &str| -> Vec<f64> {
        let l = all[id].split_once('(').unwrap().1.trim_end_matches(')');
        l.split(',').skip(2).map(|x| x.parse().unwrap()).collect()
    };
    // Origin and axes of a placement.
    let axes = |id: &str| {
        let f = ids(id);
        let (o, z, x) = (place(f[0]), place(f[1]).unit(), place(f[2]));
        let x = (x - z * x.dot(z)).unit();
        (o, x, z.cross(x), z)
    };
    let mut worst = 0.0f64;
    for face in all.keys().filter(|id| all[**id].starts_with("ADVANCED_FACE(")) {
        let mut bounds = ids(face);
        let surface = bounds.pop().unwrap();
        let kind = all[surface].split('(').next().unwrap();
        if ![
            "PLANE",
            "CYLINDRICAL_SURFACE",
            "CONICAL_SURFACE",
            "SPHERICAL_SURFACE",
            "TOROIDAL_SURFACE",
        ]
        .contains(&kind)
        {
            continue;
        }
        let ((o, _, _, z), s) = (axes(ids(surface)[0]), sizes(surface));
        let off = |p: heartwood::math::Vec3| {
            let h = (p - o).dot(z);
            let r = (p - o - z * h).norm();
            match kind {
                "PLANE" => h.abs(),
                "CYLINDRICAL_SURFACE" => (r - s[0]).abs(),
                "SPHERICAL_SURFACE" => ((p - o).norm() - s[0]).abs(),
                "CONICAL_SURFACE" => (r - s[0] - h * s[1].tan()).abs() * s[1].cos(),
                _ => ((r - s[0]).hypot(h) - s[1]).abs(),
            }
        };
        for u in bounds.iter().flat_map(|b| ids(b)).flat_map(&ids) {
            let e = ids(ids(u)[0]);
            let [a, b] = [e[0], e[1]].map(|v| place(ids(v)[0]));
            for k in 0..=8 {
                let k = k as f64 / 8.0;
                let p = match all[e[2]].split('(').next().unwrap() {
                    "LINE" => a + (b - a) * k,
                    "CIRCLE" => {
                        let (o, x, y, _) = axes(ids(e[2])[0]);
                        let angle = |p: heartwood::math::Vec3| (p - o).dot(y).atan2((p - o).dot(x));
                        let turn = std::f64::consts::TAU;
                        let (from, way) = (angle(a), (angle(b) - angle(a)).rem_euclid(turn));
                        let t = from + if e[0] == e[1] { turn } else { way } * k;
                        let r = sizes(e[2])[0];
                        worst =
                            worst.max(((a - o).norm() - r).abs()).max(((b - o).norm() - r).abs());
                        o + (x * t.cos() + y * t.sin()) * r
                    }
                    _ => continue,
                };
                worst = worst.max(off(p));
            }
        }
    }
    worst
}
