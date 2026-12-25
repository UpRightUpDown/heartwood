//! Heartwood's own file format, written byte by byte from its description. Each test is
//! here because a fault in the reader or writer went unnoticed without it. The report is
//! docs/research/break-step.md.

mod common;

use heartwood::boolean::{intersect, subtract};
use heartwood::convert::to_nurbs;
use heartwood::geom::{Surface, nurbs::NurbsSurface};
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::save::{SaveError, Writer, read};
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Body, EdgeUse, Face, FaceId, check::check};

/// The content of a part. Every floating point number is written in full.
#[derive(Clone, Default)]
struct Raw {
    out: Vec<u8>,
    last: [u64; 11],
}

const NURBS: u8 = 2;
const SECTION: u8 = 3;
const GEOM: u8 = 4;
const LOOP: u8 = 5;
const FACE: u8 = 6;
const FACES: u8 = 7;
const EDGES: u8 = 8;
const VERTICES: u8 = 9;
const BODY: u8 = 10;

impl Raw {
    fn record(mut self, kind: u8) -> Raw {
        self.last = [0; 11];
        self.byte(kind)
    }
    fn byte(mut self, b: u8) -> Raw {
        self.out.push(b);
        self
    }
    fn whole(mut self, mut n: u64) -> Raw {
        while n >= 0x80 {
            self.out.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.byte(n as u8)
    }
    fn nums(mut self, list: &[f64]) -> Raw {
        for x in list {
            self.out.push(0);
            self.out.extend(x.to_le_bytes());
        }
        self
    }
    /// The difference from the last reference of this kind, with its sign and one more bit.
    fn refer(mut self, kind: u8, n: u64, bit: bool) -> Raw {
        let d = n as i64 - self.last[kind as usize] as i64;
        self.last[kind as usize] = n;
        let folded = if d < 0 { (-d * 2 - 1) as u64 } else { d as u64 * 2 };
        self.whole(folded * 2 + bit as u64)
    }
    /// A file with this content as its only part.
    fn file(&self) -> Vec<u8> {
        let mut f = b"HWOOD\r\n\x1a\x01\x00".to_vec();
        f.extend((self.out.len() as u64).to_le_bytes());
        let sum = self
            .out
            .iter()
            .fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
        f.extend(sum.to_le_bytes());
        f.extend(&self.out);
        f
    }
    fn good(&self) {
        read(&self.file()).unwrap();
    }
    fn bad(&self, what: &str) {
        assert_eq!(read(&self.file()).err(), Some(SaveError::Part(10)), "{what}");
    }
}

const WORLD: [f64; 12] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// An edge on a circle.
fn circle(frame: &[f64], r: f64, from: f64, to: f64) -> Raw {
    Raw::default().record(GEOM).nums(&[from, to]).byte(1).nums(frame).nums(&[r])
}

#[test]
fn frames_have_to_be_square_and_numbers_finite() {
    let go = |f: &[f64]| circle(f, 1.0, 0.0, 1.0);
    go(&WORLD).good();
    for axis in 1..4 {
        for i in 0..3 {
            for (by, ok) in
                [(1e-9, true), (-1e-9, true), (1e-4, false), (-1e-4, false), (0.5, false)]
            {
                let mut f = WORLD;
                f[3 * axis + i] += by;
                if ok { go(&f).good() } else { go(&f).bad(&format!("{axis} {i} {by}")) }
            }
        }
    }
    // Unit vectors at an angle, for each pair of axes.
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        let mut f = WORLD;
        (f[3 + 3 * a + a], f[3 + 3 * a + b]) = (0.8, 0.6);
        go(&f).bad(&format!("{a} {b}"));
    }
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for i in 0..12 {
            let mut f = WORLD;
            f[i] = x;
            go(&f).bad(&format!("{x} at {i}"));
        }
        Raw::default()
            .record(GEOM)
            .nums(&[0.0, 1.0])
            .byte(0)
            .nums(&[x, 0.0, 0.0, 1.0, 0.0, 0.0])
            .bad("line");
    }
}

#[test]
fn sizes_are_larger_than_zero() {
    let geom = |code: u8, sizes: &[f64]| {
        Raw::default().record(GEOM).nums(&[0.0, 1.0]).byte(code).nums(&WORLD).nums(sizes)
    };
    let face = |code: u8, sizes: &[f64]| {
        Raw::default().record(FACE).byte(code).nums(&WORLD).nums(sizes).byte(1).whole(0).whole(0)
    };
    // Circle, ellipse, parabola and hyperbola, and then cylinder, sphere and torus.
    for (code, n) in [(1, 1), (2, 2), (3, 1), (4, 2)] {
        geom(code, &vec![2.0; n]).good();
        for i in 0..n {
            for x in [0.0, -0.0, -2.0] {
                let mut sizes = vec![2.0; n];
                sizes[i] = x;
                geom(code, &sizes).bad(&format!("curve {code}, size {i} is {x}"));
            }
        }
    }
    for (code, n) in [(1, 1), (3, 1), (4, 2)] {
        face(code, &vec![2.0; n]).good();
        for i in 0..n {
            for x in [0.0, -2.0] {
                let mut sizes = vec![2.0; n];
                sizes[i] = x;
                face(code, &sizes).bad(&format!("surface {code}, size {i} is {x}"));
            }
        }
    }
    // The sine and cosine of a cone.
    face(2, &[1.0, 0.6, 0.8]).good();
    face(2, &[1.0, 0.6, 0.6]).bad("a cone");
    face(2, &[1.0, 0.6, 0.8001]).bad("a cone");
}

#[test]
fn the_range_of_an_edge_rises_and_is_no_longer_than_its_curve() {
    let turn = std::f64::consts::TAU;
    for (from, to, ok) in [
        (0.0, turn, true),
        (5.0, 5.0 + turn, true),
        (0.0, turn + 1e-3, false),
        (1.0, 1.0, false),
        (1.0, 0.0, false),
    ] {
        let g = circle(&WORLD, 1.0, from, to);
        if ok { g.good() } else { g.bad(&format!("{from} {to}")) }
    }
    // A spline over the range from 0 to 2, and pieces of it.
    let spline = |from: f64, to: f64| {
        let c =
            Raw::default().record(NURBS).byte(0).whole(1).whole(5).nums(&[0.0, 0.0, 1.0, 2.0, 2.0]);
        let c = c.nums(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0]);
        c.record(GEOM).nums(&[from, to]).byte(6).whole(0)
    };
    spline(0.0, 2.0).good();
    spline(0.0, 2.1).bad("a spline");
    spline(0.0, 1e9).bad("a spline");
    // A curve in which two planes meet, along x from 0 to 3.
    let section = |nodes: &[f64], to: f64| {
        let up = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0];
        let c = Raw::default().record(SECTION).byte(0).nums(&WORLD).byte(0).nums(&up);
        let c = c.byte(0).whole(nodes.len() as u64);
        let c = nodes.iter().fold(c, |c, &t| c.nums(&[t, t, 0.0, 0.0, 1.0, 0.0, 0.0]));
        c.record(GEOM).nums(&[0.0, to]).byte(5).whole(0)
    };
    section(&[0.0, 1.0, 3.0], 3.0).good();
    section(&[0.0, 1.0, 3.0], 3.1).bad("longer than its nodes");
    section(&[0.5, 1.0, 3.0], 3.0).bad("starts at a half");
    section(&[0.0, 2.0, 1.0, 3.0], 3.0).bad("goes back");
    section(&[0.0, 1.0, 1.0, 3.0], 3.0).bad("stands still");
    section(&[0.0], 0.0).bad("one node");
}

#[test]
fn weights_are_larger_than_zero() {
    let arc = |w: f64| {
        let c = Raw::default()
            .record(NURBS)
            .byte(1)
            .whole(2)
            .whole(6)
            .nums(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        c.nums(&[1.0, 0.0, 0.0, 1.0, w, w, 0.0, w, 0.0, 1.0, 0.0, 1.0])
    };
    arc(0.7).good();
    for w in [0.0, -0.7] {
        arc(w).bad(&format!("{w}"));
    }
    // A curve may bring its Bezier points along, which nothing looks at later.
    let arc = |w: f64| {
        let c = Raw::default()
            .record(NURBS)
            .byte(3)
            .whole(2)
            .whole(6)
            .nums(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        let c = c.nums(&[1.0, 0.0, 0.0, 1.0, 0.7, 0.7, 0.0, 0.7, 0.0, 1.0, 0.0, 1.0]);
        c.nums(&[1.0, 0.0, 0.0, 1.0, w, w, 0.0, w, 0.0, 1.0, 0.0, 1.0])
    };
    arc(0.7).good();
    for w in [0.0, -0.7] {
        arc(w).bad(&format!("{w} in a Bezier point"));
    }
}

#[test]
fn lists_are_as_long_as_they_say() {
    let l = |n: u64, fins: u64| {
        (0..fins).fold(Raw::default().record(LOOP).whole(n), |l, i| l.refer(EDGES, i, true))
    };
    l(2, 2).good();
    // A loop of one edge is written in its face, and one of none is no loop.
    for (n, fins) in [(0, 0), (1, 1), (3, 2), (u64::MAX, 2)] {
        l(n, fins).bad(&format!("{n} {fins}"));
    }
    // A number with more than 64 bits.
    let tag = |bytes: &[u8]| {
        let f = Raw::default().record(FACE).byte(0).nums(&WORLD).byte(1);
        bytes.iter().fold(f, |f, &b| f.byte(b)).whole(0)
    };
    let mut most = [0xFF; 10];
    most[9] = 0x01;
    tag(&most).good();
    most[9] = 0x02;
    tag(&most).bad("65 bits");
    // The degree of a curve.
    let c = |p: u64| {
        Raw::default()
            .record(NURBS)
            .byte(0)
            .whole(p)
            .whole(4)
            .nums(&[0.0, 0.0, 1.0, 1.0])
            .nums(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    };
    c(1).good();
    for p in [u64::MAX, u64::MAX - 1, 1 << 40, 0] {
        c(p).bad(&format!("degree {p}"));
    }
    // A chunk that holds nothing is not written.
    let mut none = Raw::default().record(VERTICES);
    none.out.extend([0; 4]);
    none.bad("an empty chunk");
}

/// Two round faces back to back with one closed edge between them.
#[derive(Clone)]
struct Coin {
    /// Face and direction of each use of the edge.
    uses: Vec<(u64, bool)>,
    /// The direction of the edge in the loops of each face. There are no more than 32.
    fins: Vec<Vec<bool>>,
    /// The first free numbers of edges and faces.
    next: [u64; 2],
}

impl Coin {
    fn new() -> Coin {
        Coin {
            uses: vec![(0, true), (1, false)],
            fins: vec![vec![true], vec![false]],
            next: [1, 2],
        }
    }
    fn raw(&self) -> Raw {
        let mut r = circle(&WORLD, 1.0, 0.0, std::f64::consts::TAU);
        for (sense, fins) in self.fins.iter().enumerate() {
            r = r
                .record(FACE)
                .byte(0)
                .nums(&WORLD)
                .byte((sense == 0) as u8)
                .whole(0)
                .whole(fins.len() as u64);
            for &fwd in fins {
                r = r.byte(0).refer(EDGES, 0, fwd);
            }
        }
        r = r.record(EDGES);
        r.out.extend(1u32.to_le_bytes());
        r = r
            .refer(GEOM, 0, false)
            .refer(VERTICES, 0, false)
            .refer(VERTICES, 0, false)
            .whole(self.uses.len() as u64);
        for &(f, fwd) in &self.uses {
            r = r.refer(FACES, f, fwd);
        }
        r = r.record(FACES);
        let n = self.fins.len();
        r.out.extend(((1u64 << n) - 1).to_le_bytes()[..4].iter());
        r = (0..n as u64).fold(r, |r, i| r.refer(FACE, i, false));
        // No table of vertices, and one chunk for each of the other two.
        r.record(BODY)
            .whole(0)
            .whole(0)
            .whole(self.next[0])
            .byte(0x10)
            .whole(self.next[1])
            .byte(0x10)
    }
    fn body(&self) -> Result<Body, SaveError> {
        read(&self.raw().file()).unwrap().body(0)
    }
}

#[test]
fn edges_and_faces_have_to_agree() {
    let good = Coin::new();
    let b = good.body().unwrap();
    check(&b, 1e-9).unwrap();
    let e = b.edges().next().unwrap().1;
    assert_eq!(e.uses[0], EdgeUse { face: FaceId(0), fwd: true });
    let bad = |what: &str, change: &dyn Fn(&mut Coin)| {
        let mut c = good.clone();
        change(&mut c);
        assert_eq!(c.body().err(), Some(SaveError::Body(0)), "{what}");
    };
    bad("a face has the edge the other way", &|c| c.fins[1] = vec![true]);
    bad("the edge names a face the other way", &|c| c.uses[1] = (1, true));
    bad("the edge names a face that does not have it", &|c| c.fins[1] = vec![]);
    bad("a use of the edge is missing", &|c| c.uses.truncate(1));
    bad("a use comes twice and a face has it once", &|c| c.uses.push((0, true)));
    bad("a use comes twice, and so it is in the face", &|c| {
        c.uses.push((0, true));
        c.fins[0].push(true);
    });
    bad("the edge names a face that is not there", &|c| c.uses[1] = (2, false));
    // Each face has the edge as it says, and still there may be no more than 16 of them.
    let many = |n: u64| {
        let mut c = good.clone();
        c.uses = (0..n).map(|i| (i, i % 2 == 0)).collect();
        c.fins = (0..n).map(|i| vec![i % 2 == 0]).collect();
        c.next[1] = n;
        c.body()
    };
    many(16).unwrap();
    assert_eq!(many(17).err(), Some(SaveError::Body(0)));
    // One of the two numbers would be given out again.
    bad("the next face gets the number of an old one", &|c| c.next[1] = 1);
}

/// The list of chunks has room for as many entries as the table says and no more.
#[test]
fn a_table_has_as_many_chunks_as_it_needs() {
    let mut r = Coin::new().raw();
    let end = r.out.len();
    r.good();
    // Two chunks for a table of two faces, the second one empty or the same again.
    for more in [0x11, 0x01] {
        r.out[end - 1] = more;
        r.bad(&format!("{more:x}"));
    }
}

#[test]
fn a_format_from_the_future_is_not_read() {
    let mut f = Coin::new().raw().file();
    for version in [3u8, 4, 255] {
        f[8] = version;
        assert_eq!(read(&f).err(), Some(SaveError::Newer(version as u16)));
    }
    f[8] = 1;
    let whole = read(&f).unwrap();
    assert_eq!((whole.end(), whole.len()), (f.len(), 1));
    // One bit of the content or of the check value.
    for i in 18..f.len() {
        let mut g = f.clone();
        g[i] ^= 4;
        assert_eq!(read(&g).unwrap().end(), 10, "{i}");
    }
}

fn plate(i: usize) -> Body {
    let s = 1.0 + i as f64;
    let b = block(&Frame::WORLD, vec3(9.0 + s, 9.0, 1.0));
    subtract(&b, &cylinder(&Frame::WORLD.at(vec3(4.0, 4.0, 0.0)), 1.0 + 0.01 * s, 1.0)).unwrap()
}

/// The writer tells shared parts by their address. Memory that a body gave back is
/// used again for the next one, so the writer must hold on to what it has seen.
#[test]
fn bodies_that_are_gone_are_not_mistaken_for_new_ones() {
    let alone = |b: &Body| Writer::new().add(b, "");
    let free = |i: usize| to_nurbs(&plate(i)).unwrap();
    let mut w = Writer::new();
    let mut bytes = Vec::new();
    for i in 0..40 {
        bytes.extend(w.add(&plate(i), ""));
        bytes.extend(w.add(&free(i), ""));
    }
    let saved = read(&bytes).unwrap();
    for i in 0..40 {
        assert!(alone(&saved.body(2 * i).unwrap()) == alone(&plate(i)), "{i}");
        assert!(alone(&saved.body(2 * i + 1).unwrap()) == alone(&free(i)), "{i}");
    }
    // The same for a writer that goes on with a file, when what was read is gone.
    let mut w = saved.writer();
    drop(saved);
    for i in 40..80 {
        bytes.extend(w.add(&plate(i), ""));
    }
    let saved = read(&bytes).unwrap();
    for i in 40..80 {
        assert!(alone(&saved.body(40 + i).unwrap()) == alone(&plate(i)), "{i}");
    }
}

/// Everything that the kernel shows of a body, with every bit of its numbers.
fn shown(b: &Body) -> String {
    let faces: Vec<_> = b
        .faces()
        .map(|(i, f)| (i, f.surface.clone(), f.sense, f.tag, f.fins().collect::<Vec<_>>()))
        .collect();
    let edges: Vec<_> = b.edges().map(|(i, e)| (i, e.v, e.uses.clone(), e.geom.clone())).collect();
    let vertices: Vec<_> = b.vertices().collect();
    format!("{faces:?} {edges:?} {vertices:?}")
}

#[test]
fn every_number_comes_back() {
    let mut rng = heartwood::audit::Rng::new(3);
    let mut list: Vec<(String, Body)> = Vec::new();
    for (name, b) in common::parts() {
        let free = to_nurbs(&b).unwrap();
        let moved = free.transformed(&common::any_move(&mut rng));
        let mirrored = free.transformed(&Transform::mirror(Vec3::ZERO, vec3(0.1, 0.2, 1.0)));
        for (what, b) in [("", b), ("free", free), ("moved", moved), ("mirrored", mirrored)] {
            list.push((format!("{name} {what}"), b));
        }
    }
    let mut odd = Body::new();
    odd.add_vertex_tol(vec3(-0.0, 5e-324, 9.9e69), 3e-5);
    odd.add_vertex(vec3(0.0, -0.0, 0.0));
    list.push(("odd".into(), odd));
    // A patch with knots inside of it, whose pieces are moved one by one. What comes out
    // is not to the last bit what the moved points would give.
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0].to_vec();
    let at = [0.0, 1.0 / 3.0, 1.0, 2.0, 3.0, 11.0 / 3.0, 4.0];
    let net = (0..49).map(|k| vec3(at[k % 7], at[k / 7], 0.3 * rng.unit())).collect();
    let wavy = NurbsSurface::new(3, 3, knots.clone(), knots, net, None).unwrap();
    let wavy = extrude_surface(&wavy, vec3(0.0, 0.0, -2.0)).unwrap();
    for i in 0..5 {
        list.push((format!("wavy {i}"), wavy.transformed(&common::any_move(&mut rng))));
    }
    // A quarter of a ball whose poles are at the ends of u.
    let ball = to_nurbs(&sphere(&Frame::WORLD, 2.0)).unwrap();
    let ball = ball.faces().next().unwrap().1.surface.free().unwrap().surface().clone();
    let ((p, q), (n, m)) = (ball.degrees(), ball.counts());
    let net = (0..n * m).map(|k| ball.control_points()[k / m + k % m * n]).collect();
    let (ku, kv) = (ball.knots().0.to_vec(), ball.knots().1.to_vec());
    let turned = NurbsSurface::from_homogeneous(q, p, kv, ku, net).unwrap();
    let (u, v) = turned.domain();
    let turned = turned.trimmed(u, (v.0, v.0 + 0.25 * (v.1 - v.0))).unwrap();
    let mut b = Body::new();
    b.add_face(Face::new(Surface::nurbs(&turned).unwrap(), false, []));
    assert!(shown(&b).contains("sideways: true"));
    list.push(("turned ball".into(), b));
    // A cylinder that touches a ball from inside. Half of their common curve starts where
    // they touch and ends where they cross.
    let ball = sphere(&Frame::WORLD, 2.0);
    let rod = cylinder(&Frame::WORLD.at(vec3(1.0, 0.0, -3.0)), 1.0, 6.0);
    let half = block(&Frame::WORLD.at(vec3(-5.0, 0.0, -5.0)), vec3(10.0, 5.0, 10.0));
    let b = intersect(&intersect(&ball, &half).unwrap(), &rod).unwrap();
    // The piece of the curve next to that place is listed.
    let shown_curves = shown(&b);
    let lists = |text| shown_curves.matches(text).count();
    assert!(lists("held: [") > lists("held: []"));
    list.push(("touching".into(), b));
    for (name, b) in &list {
        let c = read(&Writer::new().add(b, name)).and_then(|s| s.body(0));
        let c = c.unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(shown(b) == shown(&c), "{name}");
    }
}

/// The number of ends at a vertex follows from the edges, whatever the file says.
#[test]
fn a_wrong_number_of_ends_is_put_right() {
    let b = block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    let mut f = Writer::new().add(&b, "");
    // The first record has the vertices: its kind, a mask, and for each vertex its place,
    // its tolerance and its three ends.
    assert_eq!(f[26], VERTICES);
    let mut at = 31;
    for _ in 0..8 {
        for _ in 0..4 {
            at += if f[at] == 0 { 9 } else { 1 };
        }
        assert_eq!(f[at], 3);
        f[at] = 1;
        at += 1;
    }
    let content = Raw { out: f[26..].to_vec(), last: [0; 11] };
    let c = read(&content.file()).unwrap().body(0).unwrap();
    assert!(shown(&b) == shown(&c), "{}", shown(&c));
}

/// The next face, edge and vertex get the numbers that they would have got.
#[test]
fn the_next_number_is_kept() {
    let mut b = plate(0);
    let last = b.faces().map(|f| f.0).max().unwrap();
    b.remove_face(last).unwrap();
    let mut c = read(&Writer::new().add(&b, "")).unwrap().body(0).unwrap();
    let new = |b: &mut Body| {
        let f = b.faces().next().unwrap().1.clone();
        let plain = Face::new(f.surface.clone(), true, []);
        let v = b.add_vertex(Vec3::ZERO);
        (b.add_face(plain), b.add_line(v, v), v)
    };
    assert_eq!(new(&mut c), new(&mut b));
}
