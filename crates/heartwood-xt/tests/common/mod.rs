//! Puts nodes into files for tests. This is no writer of models: it knows nothing
//! about them, and nobody has checked its files with Parasolid.

#![allow(dead_code)]

use std::f64::consts::TAU;

pub type V3 = [f64; 3];

/// One value of a node, named after its type in the format.
#[derive(Clone, Debug)]
pub enum Val {
    P(u32),
    D(i64),
    N(i64),
    U(i64),
    C(u8),
    L(bool),
    F(f64),
    V(V3),
    /// A number that is missing.
    NoF,
    /// A vector that is missing.
    NoV,
}
use Val::*;

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: u16,
    pub index: u32,
    /// For nodes that end in a list the number of its values.
    pub count: Option<usize>,
    pub values: Vec<Val>,
}

/// A file as a list of nodes.
#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub nodes: Vec<Node>,
    /// Whether the file describes its schema, which is then that of version 13006
    /// with a field more in every `LINE`, and has a node of an unknown type.
    pub carried: bool,
    pub user: usize,
}

impl Doc {
    /// Adds a node and returns its number.
    pub fn add(&mut self, kind: u16, values: Vec<Val>) -> u32 {
        let index = self.nodes.len() as u32 + 2;
        self.nodes.push(Node { kind, index, count: None, values });
        index
    }
    pub fn list(&mut self, kind: u16, count: usize, values: Vec<Val>) -> u32 {
        let i = self.add(kind, values);
        self.nodes.last_mut().unwrap().count = Some(count);
        i
    }
    /// Keeps a number free for a node that comes later.
    pub fn later(&mut self) -> u32 {
        self.add(0, Vec::new())
    }
    pub fn fill(&mut self, index: u32, kind: u16, values: Vec<Val>) {
        self.nodes[index as usize - 2] = Node { kind, index, count: None, values };
    }
    pub fn node(&mut self, index: u32) -> &mut Node {
        self.nodes.iter_mut().find(|n| n.index == index).unwrap()
    }

    fn schema(&self) -> &'static str {
        if self.carried { "SCH_1901315_19008_13006" } else { "SCH_1300000_13006" }
    }

    pub fn text(&self) -> Vec<u8> {
        let mut t = Out { bytes: b"T".to_vec(), binary: false };
        self.write(&mut t);
        let mut out =
            b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ****\n**PARASOLID !****\n**PART1;\n**END_OF_HEADER****\n"
                .to_vec();
        // Lines break anywhere, also within a number.
        for line in t.bytes.chunks(80) {
            out.extend(line);
            out.push(b'\n');
        }
        out
    }

    pub fn binary(&self) -> Vec<u8> {
        let mut t = Out { bytes: b"PS".to_vec(), binary: true };
        self.write(&mut t);
        let mut out =
            b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ****\n**PARASOLID !****\n**END_OF_HEADER****\n".to_vec();
        out.extend(t.bytes);
        out
    }

    fn write(&self, t: &mut Out) {
        let about = b": TRANSMIT FILE created by modeller version 1300000";
        t.put(&D(about.len() as i64));
        t.bytes.extend(about);
        t.put(&D(self.schema().len() as i64));
        t.bytes.extend(self.schema().as_bytes());
        if self.carried {
            t.put(&N(200));
        }
        t.put(&D(self.user as i64));
        let mut seen = Vec::new();
        for n in &self.nodes {
            t.put(&N(n.kind as i64));
            if self.carried && !seen.contains(&n.kind) {
                seen.push(n.kind);
                t.schema(n.kind);
            }
            if let Some(c) = n.count {
                t.put(&D(c as i64));
            }
            t.put(&P(n.index));
            n.values.iter().for_each(|v| t.put(v));
            if self.carried && n.kind == 30 {
                t.put(&F(0.5));
            }
            // Only nodes that Parasolid shows to its users have user fields.
            let hidden = matches!(n.kind, 40 | 41 | 45 | 59 | 74 | 79 | 82..=89 | 91 | 98 | 99
                | 101 | 102 | 121 | 122 | 125..=128 | 135 | 136);
            if !hidden {
                (0..self.user).for_each(|_| t.put(&D(7)));
            }
        }
        t.put(&N(1));
        t.put(&P(0));
    }
}

struct Out {
    bytes: Vec<u8>,
    binary: bool,
}

impl Out {
    fn put(&mut self, v: &Val) {
        if self.binary {
            let null = (-3.14158e13f64).to_be_bytes();
            let b = &mut self.bytes;
            match *v {
                P(i) if i < 32766 => b.extend((i as i16 + 1).to_be_bytes()),
                P(i) => {
                    b.extend((-((i % 32767) as i16) - 1).to_be_bytes());
                    b.extend(((i / 32767) as i16).to_be_bytes());
                }
                D(i) => b.extend((i as i32).to_be_bytes()),
                N(i) => b.extend((i as i16).to_be_bytes()),
                U(i) => b.push(i as u8),
                C(c) => b.push(c),
                L(x) => b.push(x as u8),
                F(x) => b.extend(x.to_be_bytes()),
                V(v) => v.iter().for_each(|x| b.extend(x.to_be_bytes())),
                NoF => b.extend(null),
                NoV => (0..3).for_each(|_| b.extend(null)),
            }
            return;
        }
        if let C(c) = *v {
            return self.bytes.push(c);
        }
        let text = match *v {
            P(i) => format!("{i} "),
            D(i) | N(i) | U(i) => format!("{i} "),
            C(_) => String::new(),
            L(x) => if x { "T" } else { "F" }.into(),
            F(x) => format!("{x:e} "),
            V(v) => v.iter().map(|x| format!("{x:e} ")).collect(),
            NoF | NoV => "?".into(),
        };
        self.bytes.extend(text.as_bytes());
    }

    fn word(&mut self, s: &str) {
        self.put(&U(s.len() as i64));
        self.bytes.extend(s.as_bytes());
    }

    /// How the layout of a type differs from the base schema.
    fn schema(&mut self, kind: u16) {
        match kind {
            30 => {
                self.put(&U(10));
                self.bytes.extend(b"CCCCCCCCCA");
                self.word("more");
                self.put(&N(0));
                self.put(&P(0));
                self.word("f");
                self.bytes.push(b'Z');
            }
            999 => {
                self.put(&U(2));
                self.word("NEWS");
                self.word("Something new");
                for (name, class, times, kind) in [("where", 12, 0, ""), ("what", 0, 1, "f")] {
                    self.word(name);
                    self.put(&N(class));
                    self.put(&P(times));
                    if class == 0 {
                        self.word(kind);
                    }
                }
                self.put(&L(true));
            }
            998 => {
                self.put(&U(1));
                self.word("PLAIN");
                self.word("Something new without a list");
                self.word("where");
                self.put(&N(12));
                self.put(&P(0));
            }
            _ => self.put(&U(255)),
        }
    }
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn by(a: V3, s: f64) -> V3 {
    a.map(|x| x * s)
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn unit(a: V3) -> V3 {
    by(a, 1.0 / dot(a, a).sqrt())
}

/// Where the model is: an origin in millimetres and three axes.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

impl Pose {
    pub const HOME: Pose =
        Pose { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };
    pub fn new(o: V3, z: V3, x: V3) -> Pose {
        let z = unit(z);
        let x = unit(add(x, by(z, -dot(x, z))));
        Pose { o, x, y: cross(z, x), z }
    }
    /// At home, turned, and turned far away.
    pub fn some() -> [Pose; 3] {
        [
            Pose::HOME,
            Pose::new([3.0, -7.0, 1.0], [1.0, 2.0, 3.0], [0.3, 1.0, 0.0]),
            Pose::new([4e5, -2e5, 1e5], [-1.0, 0.4, 0.2], [0.0, 1.0, 5.0]),
        ]
    }
    pub fn dir(&self, d: V3) -> V3 {
        add(add(by(self.x, d[0]), by(self.y, d[1])), by(self.z, d[2]))
    }
    /// A point in metres.
    pub fn at(&self, p: V3) -> V3 {
        by(add(self.o, self.dir(p)), 1e-3)
    }
}

/// An edge with a curve of its own, in the direction of that curve.
#[derive(Clone)]
pub struct Edge {
    pub curve: u32,
    /// Its vertices, or none for a ring.
    pub ends: Option<[usize; 2]>,
}

#[derive(Clone)]
pub struct Face {
    pub surface: u32,
    /// The outward normal is that of the surface.
    pub outward: bool,
    pub loops: Vec<Vec<(usize, bool)>>,
}

/// A body in the making.
pub struct Model {
    pub doc: Doc,
    pub pose: Pose,
    /// Vertices in the coordinates of the pose, in millimetres.
    pub points: Vec<V3>,
    pub edges: Vec<Edge>,
    /// For each piece of the boundary its faces, and the number of the lump.
    pub shells: Vec<(usize, Vec<Face>)>,
    pub body_type: i64,
    pub attributes: u32,
}

impl Model {
    pub fn new(pose: Pose) -> Model {
        Model {
            doc: Doc::default(),
            pose,
            points: Vec::new(),
            edges: Vec::new(),
            shells: vec![(0, Vec::new())],
            body_type: 1,
            attributes: 0,
        }
    }

    /// The fields that all curves and surfaces start with.
    pub fn shape(&mut self, kind: u16, rest: Vec<Val>) -> u32 {
        let mut v = vec![D(0), P(0), P(0), P(0), P(0), P(0), C(b'+')];
        v.extend(rest);
        self.doc.add(kind, v)
    }

    pub fn plane(&mut self, o: V3, n: V3, x: V3) -> u32 {
        let p = self.pose;
        self.shape(50, vec![V(p.at(o)), V(p.dir(n)), V(p.dir(x))])
    }
    pub fn cylinder(&mut self, o: V3, axis: V3, x: V3, r: f64) -> u32 {
        let p = self.pose;
        self.shape(51, vec![V(p.at(o)), V(p.dir(axis)), F(r * 1e-3), V(p.dir(x))])
    }
    pub fn line(&mut self, a: V3, b: V3) -> u32 {
        let p = self.pose;
        self.shape(30, vec![V(p.at(a)), V(p.dir(unit(add(b, by(a, -1.0)))))])
    }
    pub fn circle(&mut self, o: V3, n: V3, x: V3, r: f64) -> u32 {
        let p = self.pose;
        self.shape(31, vec![V(p.at(o)), V(p.dir(n)), V(p.dir(x)), F(r * 1e-3)])
    }
    pub fn ellipse(&mut self, o: V3, n: V3, x: V3, a: f64, b: f64) -> u32 {
        let p = self.pose;
        self.shape(32, vec![V(p.at(o)), V(p.dir(n)), V(p.dir(x)), F(a * 1e-3), F(b * 1e-3)])
    }
    /// A closed intersection curve through points, of which the last is the first.
    pub fn ring_between(&mut self, a: u32, b: u32, points: &[V3]) -> u32 {
        let p = self.pose;
        let mut v = vec![F(0.0), F(1.0), D(points.len() as i64), F(1e-5), F(0.1), NoF, NoF];
        v.extend(points.iter().map(|&q| V(p.at(q))));
        let chart = self.doc.list(40, points.len(), v);
        let limit = self.doc.list(41, 1, vec![C(b'H'), V(p.at(points[0]))]);
        self.shape(38, vec![P(a), P(b), P(chart), P(limit), P(limit)])
    }
    pub fn straight(&mut self, a: usize, b: usize) -> usize {
        let curve = self.line(self.points[a], self.points[b]);
        self.edges.push(Edge { curve, ends: Some([a, b]) });
        self.edges.len() - 1
    }
    pub fn ring(&mut self, curve: u32) -> usize {
        self.edges.push(Edge { curve, ends: None });
        self.edges.len() - 1
    }
    pub fn face(&mut self, surface: u32, outward: bool, loops: Vec<Vec<(usize, bool)>>) {
        self.shells.last_mut().unwrap().1.push(Face { surface, outward, loops });
    }

    /// A block between two corners. With `inside` it is a hollow.
    pub fn block(&mut self, lo: V3, hi: V3, inside: bool) {
        let first = self.points.len();
        for i in 0..8 {
            let pick = |k: usize| if i >> k & 1 == 1 { hi[k] } else { lo[k] };
            self.points.push([pick(0), pick(1), pick(2)]);
        }
        let mut edge = std::collections::HashMap::new();
        // The corners of each side, seen from outside to the left.
        let sides =
            [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for s in sides {
            let at = |i: usize| self.points[first + s[i]];
            let (o, x, y) = (at(0), at(1), at(2));
            let x = unit(add(x, by(o, -1.0)));
            let n = unit(cross(x, add(y, by(o, -1.0))));
            let plane = self.plane(o, n, x);
            let mut l: Vec<(usize, bool)> = Vec::new();
            for k in 0..4 {
                let (a, b) = (s[k], s[(k + 1) % 4]);
                let e = *edge
                    .entry((a.min(b), a.max(b)))
                    .or_insert_with(|| self.straight(first + a.min(b), first + a.max(b)));
                l.push((e, a < b));
            }
            if inside {
                l = l.into_iter().rev().map(|(e, f)| (e, !f)).collect();
            }
            self.face(plane, !inside, vec![l]);
        }
    }

    /// Writes the topology and returns the file.
    pub fn finish(mut self) -> Doc {
        self.body();
        self.doc
    }

    /// Writes the topology and returns the number of the body.
    pub fn body(&mut self) -> u32 {
        let d = &mut self.doc;
        let body = d.later();
        let points: Vec<u32> = self.points.iter().map(|_| d.later()).collect();
        for (i, &p) in self.points.iter().enumerate() {
            let q = d.add(29, vec![D(0), P(0), P(0), P(0), P(0), V(self.pose.at(p))]);
            let v = vec![D(0), P(0), P(0), P(0), P(0), P(q), NoF, P(body)];
            d.fill(points[i], 18, v);
        }
        let edges: Vec<u32> = self.edges.iter().map(|_| d.later()).collect();
        let mut sides: Vec<Vec<(u32, bool)>> = vec![Vec::new(); edges.len()];
        let lumps = 1 + self.shells.iter().map(|s| s.0).max().unwrap_or(0);
        let regions: Vec<u32> = (0..=lumps).map(|_| d.later()).collect();
        let shells: Vec<u32> = self.shells.iter().map(|_| d.later()).collect();
        let mut fins: Vec<(u32, Vec<Val>)> = Vec::new();
        for (k, (lump, faces)) in self.shells.iter().enumerate() {
            let list: Vec<u32> = faces.iter().map(|_| d.later()).collect();
            for (i, f) in faces.iter().enumerate() {
                let loops: Vec<u32> = f.loops.iter().map(|_| d.later()).collect();
                for (j, l) in f.loops.iter().enumerate() {
                    let own: Vec<u32> = l.iter().map(|_| d.later()).collect();
                    let n = own.len();
                    for (m, &(e, fwd)) in l.iter().enumerate() {
                        let end = self.edges[e].ends.map_or(0, |x| points[x[fwd as usize]]);
                        let v = vec![
                            P(0),
                            P(loops[j]),
                            P(own[(m + 1) % n]),
                            P(own[(m + n - 1) % n]),
                            P(end),
                            P(0),
                            P(edges[e]),
                            P(0),
                            P(0),
                            C(if fwd { b'+' } else { b'-' }),
                        ];
                        fins.push((own[m], v));
                        sides[e].push((own[m], fwd));
                    }
                    let next = loops.get(j + 1).copied().unwrap_or(0);
                    d.fill(loops[j], 15, vec![D(0), P(0), P(own[0]), P(list[i]), P(next)]);
                }
                let (next, back) = (list.get(i + 1), i.checked_sub(1).map(|i| &list[i]));
                let (next, back) = (*next.unwrap_or(&0), *back.unwrap_or(&0));
                let first = loops.first().copied().unwrap_or(0);
                let sense = C(if f.outward { b'+' } else { b'-' });
                let v = vec![
                    D(0),
                    P(0),
                    NoF,
                    P(next),
                    P(back),
                    P(first),
                    P(shells[k]),
                    P(f.surface),
                    sense,
                    P(0),
                    P(0),
                    P(0),
                    P(0),
                    P(0),
                ];
                d.fill(list[i], 14, v);
            }
            let next = (k + 1..self.shells.len()).find(|&j| self.shells[j].0 == *lump);
            let next = next.map_or(0, |j| shells[j]);
            let (face, region) = (list.first().copied().unwrap_or(0), regions[lump + 1]);
            let v = vec![D(0), P(0), P(body), P(next), P(face), P(0), P(0), P(region), P(0)];
            d.fill(shells[k], 13, v);
        }
        for (i, mut v) in fins {
            if let P(e) = v[6]
                && let Some(s) = edges.iter().position(|&x| x == e)
            {
                let other = sides[s].iter().find(|o| o.0 != i).map_or(0, |o| o.0);
                v[5] = P(other);
            }
            d.fill(i, 17, v);
        }
        for (i, &e) in edges.iter().enumerate() {
            let fin = sides[i].iter().find(|s| s.1).or(sides[i].first()).map_or(0, |s| s.0);
            let curve = self.edges[i].curve;
            let v = vec![D(0), P(0), NoF, P(fin), P(0), P(0), P(curve), P(0), P(0), P(body)];
            d.fill(e, 16, v);
        }
        for (i, &r) in regions.iter().enumerate() {
            // The first region is all that is outside.
            let shell = self.shells.iter().position(|s| i > 0 && s.0 == i - 1);
            let shell = shell.map_or(0, |k| shells[k]);
            let next = regions.get(i + 1).copied().unwrap_or(0);
            let kind = C(if i == 0 { b'V' } else { b'S' });
            d.fill(r, 19, vec![D(0), P(0), P(body), P(next), P(0), P(shell), kind]);
        }
        let v = vec![
            D(1),
            P(self.attributes),
            P(0),
            P(0),
            P(0),
            P(0),
            P(0),
            F(1e3),
            F(1e-8),
            P(0),
            P(0),
            P(0),
            U(1),
            P(0),
            U(self.body_type),
            U(1),
            P(0),
            P(0),
            P(0),
            P(0),
            P(regions[0]),
            P(edges.first().copied().unwrap_or(0)),
            P(0),
        ];
        d.fill(body, 12, v);
        body
    }
}

/// The length of an ellipse, by a rule that doubles its digits with its points.
pub fn round_ellipse(a: f64, b: f64) -> f64 {
    let n = 400;
    let speed = |i: usize| {
        let t = TAU * i as f64 / n as f64;
        (a * a * t.sin().powi(2) + b * b * t.cos().powi(2)).sqrt()
    };
    (0..n).map(speed).sum::<f64>() * TAU / n as f64
}
