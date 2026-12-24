//! Writes STEP files entry by entry, so that a test does not depend on the writer. The
//! volumes of the solids here follow from formulas.
#![allow(dead_code)]

use heartwood::Body;
use heartwood::mass::mass;
use heartwood::topo::check;
use heartwood_step::{Import, read};

/// The instances of a file.
#[derive(Default)]
pub struct Hand {
    lines: String,
    next: usize,
}

/// An edge and whether a loop runs along it.
pub type Use = (usize, bool);

impl Hand {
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
        self.add(&format!("CARTESIAN_POINT('',({:?},{:?},{:?}))", p[0], p[1], p[2]))
    }
    pub fn direction(&mut self, d: [f64; 3]) -> usize {
        self.add(&format!("DIRECTION('',({:?},{:?},{:?}))", d[0], d[1], d[2]))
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
/// The faces of solids with flat sides. Each is a list of corners that run anticlockwise
/// seen from outside. Corners and edges with the same places are in the file once. The
/// planes of the faces that `turned` names have their normals inside.
pub fn flat(h: &mut Hand, faces: &[Vec<[f64; 3]>], turned: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut vertices: Vec<([f64; 3], usize)> = Vec::new();
    let mut edges: Vec<([usize; 2], usize)> = Vec::new();
    let mut out = Vec::new();
    for (k, f) in faces.iter().enumerate() {
        let n = f.len();
        let v: Vec<usize> = f
            .iter()
            .map(|p| match vertices.iter().find(|v| v.0 == *p) {
                Some(v) => v.1,
                None => {
                    let v = h.vertex(*p);
                    vertices.push((*p, v));
                    v
                }
            })
            .collect();
        let mut uses = Vec::new();
        for i in 0..n {
            let (a, b) = (v[i], v[(i + 1) % n]);
            let old = edges.iter().find(|e| e.0 == [a, b] || e.0 == [b, a]).copied();
            uses.push(match old {
                Some((ends, e)) => (e, ends == [a, b]),
                None => {
                    let l = h.line(f[i], f[(i + 1) % n]);
                    let e = h.edge(a, b, l);
                    edges.push(([a, b], e));
                    (e, true)
                }
            });
        }
        let less = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] - b[i]);
        let (x, y) = (less(f[1], f[0]), less(f[n - 1], f[0]));
        let z = [0, 1, 2].map(|i| {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            x[j] * y[k] - x[k] * y[j]
        });
        let z = if turned(k) { z.map(|z| 0.0 - z) } else { z };
        let (b, s) = (h.bound(&uses), h.plane(f[0], z, x));
        out.push(h.face(&[b], s, !turned(k)));
    }
    out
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
    let mut h = Hand::default();
    let rings: Vec<Option<usize>> = pieces
        .iter()
        .map(|&(p, _, _)| {
            let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
            (r > 0.0).then(|| {
                let (v, f) = (h.vertex([r, 0.0, p[2]]), h.frame([0.0, 0.0, p[2]], Z, X));
                let c = h.add(&format!("CIRCLE('',#{f},{r:?})"));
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

/// The only solid of a file without any warning.
pub fn one(text: &str) -> Body {
    let mut import = read(text.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies.len(), 1);
    let b = import.bodies.remove(0);
    check(&b, 1e-6).unwrap();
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
