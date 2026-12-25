//! One body of a file, turned into a solid of the kernel.

use crate::error::{ErrorKind, Result, XtError};
use crate::file::{File, Node};
use crate::surface::{Geometry, Shape};
use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Aabb, Point, Vec3};
use heartwood_step::given::{Given, GivenEdge, GivenFace, GivenShell, Sewn, SurfaceIn, sew};
use heartwood_step::{ErrorKind as StepKind, StepError};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// The numbers of the types that hold the shape together.
const SHELL: u16 = 13;
const FACE: u16 = 14;
const LOOP: u16 = 15;
const EDGE: u16 = 16;
const FIN: u16 = 17;
const VERTEX: u16 = 18;
const REGION: u16 = 19;
const POINT: u16 = 29;

/// What became of a body.
pub struct Made {
    pub body: Body,
    pub notes: Vec<XtError>,
    /// The largest distance of an edge from one of its faces.
    pub off: f64,
    /// For each face of the body the index of its `FACE` node.
    pub from: Vec<u32>,
}

/// The faces around one piece of the boundary.
struct Piece<'f> {
    faces: Vec<Node<'f>>,
    /// Which piece of material it belongs to, if the file says so.
    region: Option<usize>,
}

struct Reader<'g, 'f> {
    geo: &'g Geometry<'f>,
    given: Given,
    corners: HashMap<u32, u32>,
    edges: HashMap<u32, u32>,
    /// Nodes that belong to one place only and have been there.
    seen: HashSet<u32>,
    notes: Vec<XtError>,
    /// The largest distance of a surface from the one in the file.
    off: f64,
    /// The surfaces that were approximated.
    followed: Vec<u32>,
}

pub fn read<'f>(geo: &Geometry<'f>, n: Node<'f>) -> Result<Made> {
    match n.int("body_type") {
        1 => {}
        2 => return Err(n.error(ErrorKind::Unsupported, "this body is a wire and no solid")),
        3 => return Err(n.error(ErrorKind::Unsupported, "this body is a sheet and no solid")),
        _ => {
            let m = "this body mixes solids with sheets or wires, which is not supported";
            return Err(n.error(ErrorKind::Unsupported, m));
        }
    }
    if n.pointer("mesh") != 0 || n.pointer("lattice") != 0 || n.pointer("boundary_mesh") != 0 {
        return Err(n.error(ErrorKind::Unsupported, "bodies made of facets are not supported"));
    }
    let mut r = Reader {
        geo,
        given: Given { id: n.index() as u64, ..Given::default() },
        corners: HashMap::new(),
        edges: HashMap::new(),
        seen: HashSet::new(),
        notes: Vec::new(),
        off: 0.0,
        followed: Vec::new(),
    };
    let pieces = r.pieces(n)?;
    if pieces.is_empty() {
        return Err(n.error(ErrorKind::Topology, "this body has no faces"));
    }
    let mut regions = Vec::with_capacity(pieces.len());
    for p in pieces {
        let mut shell = GivenShell::default();
        for f in p.faces {
            shell.faces.push(r.face(f)?);
        }
        regions.push(p.region);
        r.given.shells.push(shell);
    }
    r.name_hollows(&regions)?;
    if let Some(s) = r.followed.first().and_then(|&i| geo.file.get(i)) {
        let m = format!(
            "{} surfaces of the body {}, of which this is the first, have no formula and were approximated within {:.1e} mm",
            r.followed.len(),
            n.index(),
            r.off.max(1e-12)
        );
        r.notes.push(s.error(ErrorKind::Accuracy, m));
    }
    let Sewn { body, notes, off, from } = sew(&r.given).map_err(|e| from_step(geo.file, n, &e))?;
    r.notes.extend(notes.iter().map(|e| from_step(geo.file, n, e)));
    let from = from.into_iter().map(|i| i as u32).collect();
    Ok(Made { body, notes: r.notes, off: off.max(r.off), from })
}

/// What went wrong while the faces were sewn, with the node that is at fault.
fn from_step(file: &File, body: Node, e: &StepError) -> XtError {
    let kind = match e.kind() {
        StepKind::Syntax | StepKind::Value | StepKind::Type => ErrorKind::Value,
        StepKind::Missing => ErrorKind::Missing,
        StepKind::Unsupported => ErrorKind::Unsupported,
        StepKind::Topology => ErrorKind::Topology,
        StepKind::Accuracy => ErrorKind::Accuracy,
    };
    let at = e.instance().and_then(|i| file.get(i as u32)).unwrap_or(body);
    at.error(kind, e.message())
}

impl<'f> Reader<'_, 'f> {
    /// The nodes of a list in which each one leads to the next.
    fn chain(&mut self, n: Node<'f>, first: &str, next: &str, kind: u16) -> Result<Vec<Node<'f>>> {
        let mut out = Vec::new();
        let mut at = if n.pointer(first) == 0 { None } else { Some(n.need(first)?) };
        while let Some(x) = at {
            self.claim(x, kind)?;
            out.push(x);
            at = if x.pointer(next) == 0 { None } else { Some(x.need(next)?) };
        }
        Ok(out)
    }

    /// Checks the type of a node and that nothing else has it.
    fn claim(&mut self, n: Node, kind: u16) -> Result<()> {
        expect(n, kind)?;
        if self.seen.insert(n.index()) {
            return Ok(());
        }
        Err(n.error(ErrorKind::Value, "a list in the file leads to this node twice"))
    }

    fn pieces(&mut self, n: Node<'f>) -> Result<Vec<Piece<'f>>> {
        let mut out = Vec::new();
        if !n.has("region") {
            for s in self.chain(n, "shell", "next", SHELL)? {
                let faces = self.chain(s, "face", "next", FACE)?;
                out.push(Piece { faces, region: None });
            }
            return Ok(out);
        }
        for (i, r) in self.chain(n, "region", "next", REGION)?.into_iter().enumerate() {
            if r.letter("type") != b'S' {
                continue;
            }
            for s in self.chain(r, "shell", "next", SHELL)? {
                let loose = s.pointer("edge") != 0 || s.pointer("vertex") != 0;
                if loose || s.pointer("front_face") != 0 {
                    let m = "faces, edges or points inside of the material are not supported";
                    return Err(s.error(ErrorKind::Unsupported, m));
                }
                let faces = self.chain(s, "face", "next", FACE)?;
                out.push(Piece { faces, region: Some(i) });
            }
        }
        Ok(out)
    }

    fn face(&mut self, n: Node<'f>) -> Result<GivenFace> {
        let surface = n.need("surface")?;
        let mut loops = Vec::new();
        for l in self.chain(n, "loop", "next", LOOP)? {
            if let Some(l) = self.fins(l)? {
                loops.push(l);
            }
        }
        let shape = self.geo.surface(surface, 0)?;
        let points = match &*shape {
            Shape::Offset { .. } | Shape::Blend(_) => self.points(&loops),
            _ => Vec::new(),
        };
        let fitted = shape.fitted(&points);
        let fitted = fitted.map_err(|m| surface.error(ErrorKind::Unsupported, m))?;
        if fitted.off > 0.0 {
            self.off = self.off.max(fitted.off);
            self.followed.push(surface.index());
        }
        let along = (sense(n)? == sense(surface)?) == fitted.same;
        Ok(GivenFace { id: n.index() as u64, surface: fitted.surface, outward: along, loops })
    }

    /// The edges around a loop. A loop that is a single point bounds nothing.
    fn fins(&mut self, l: Node<'f>) -> Result<Option<Vec<(u32, bool)>>> {
        let first = l.need("fin")?;
        let mut fins = Vec::new();
        let mut at = first;
        loop {
            self.claim(at, FIN)?;
            fins.push(at);
            at = at.need("forward")?;
            if at.index() == first.index() {
                break;
            }
        }
        if fins.len() == 1 && first.pointer("edge") == 0 {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(fins.len());
        for (i, &f) in fins.iter().enumerate() {
            // Each fin names the vertex that it runs to.
            let before = fins[(i + fins.len() - 1) % fins.len()];
            out.push(self.fin(f, before)?);
        }
        Ok(Some(out))
    }

    fn fin(&mut self, f: Node<'f>, before: Node<'f>) -> Result<(u32, bool)> {
        let e = f.need("edge")?;
        expect(e, EDGE)?;
        // Before version 9 an edge names the one that runs along it.
        let fwd = if f.has("sense") { sense(f)? } else { e.pointer("fin") == f.index() };
        let corner = |r: &mut Self, f: Node<'f>| match f.pointer("vertex") {
            0 => Ok(None),
            _ => r.corner(f.need("vertex")?).map(Some),
        };
        let ends = match (corner(self, before)?, corner(self, f)?) {
            (Some(a), Some(b)) => Some(if fwd { [a, b] } else { [b, a] }),
            (None, None) => None,
            _ => return Err(f.error(ErrorKind::Topology, "this edge has a vertex at one end only")),
        };
        if let Some(&i) = self.edges.get(&e.index()) {
            if ends.is_some_and(|x| x != self.given.edges[i as usize].ends) {
                let m = "the two sides of this edge have different vertices";
                return Err(e.error(ErrorKind::Topology, m));
            }
            return Ok((i, fwd));
        }
        let (curve, node) = self.edge_curve(e)?;
        let mut along = sense(node)?;
        let ends = match ends {
            Some(x) => x,
            None if matches!(
                curve,
                Curve::Circle { .. } | Curve::Ellipse { .. } | Curve::Nurbs(_)
            ) =>
            {
                let p = curve.eval(if let Curve::Nurbs(c) = &curve { c.domain().0 } else { 0.0 });
                self.given.corners.push(p);
                [self.given.corners.len() as u32 - 1; 2]
            }
            None => return Err(e.error(ErrorKind::Topology, "this edge has no ends")),
        };
        if let Curve::Nurbs(c) = &curve
            && ends[0] != ends[1]
        {
            // The vertices know the direction better than any flag.
            let [a, b] = ends.map(|i| self.given.corners[i as usize]);
            let (p, q) = (c.eval(c.domain().0), c.eval(c.domain().1));
            let (with, against) = (a.dist(p).max(b.dist(q)), a.dist(q).max(b.dist(p)));
            if with.min(against) < 1e-3 && with.max(against) > 1e-2 {
                along = with < against;
            }
        }
        let i = self.given.edges.len() as u32;
        self.given.edges.push(GivenEdge { id: e.index() as u64, curve, along, ends });
        self.edges.insert(e.index(), i);
        Ok((i, fwd))
    }

    fn corner(&mut self, v: Node<'f>) -> Result<u32> {
        if let Some(&i) = self.corners.get(&v.index()) {
            return Ok(i);
        }
        expect(v, VERTEX)?;
        let p = v.need("point")?;
        expect(p, POINT)?;
        let i = self.given.corners.len() as u32;
        self.given.corners.push(self.geo.point(p, "pvec")?);
        self.corners.insert(v.index(), i);
        Ok(i)
    }

    /// The curve of an edge and the node with its sense. An edge with a tolerance
    /// has none of its own, but its fins have one each, in the surfaces of their
    /// faces.
    fn edge_curve(&mut self, e: Node<'f>) -> Result<(Curve, Node<'f>)> {
        if e.pointer("curve") != 0 {
            let c = e.need("curve")?;
            return Ok((self.geo.curve(c, 0)?, c));
        }
        let first = e.need("fin")?;
        expect(first, FIN)?;
        let mut why = None;
        for f in
            [Some(first), first.follow("other").filter(|o| o.kind() == FIN)].into_iter().flatten()
        {
            if f.pointer("curve") == 0 {
                continue;
            }
            let c = f.need("curve")?;
            match self.geo.curve(c, 0) {
                Ok(x) => return Ok((x, c)),
                Err(x) => why = why.or(Some(x)),
            }
        }
        Err(why.unwrap_or_else(|| e.error(ErrorKind::Missing, "this edge has no curve")))
    }

    /// Points along the edges of some loops, and beyond the ends of those that
    /// are parts of circles.
    fn points(&self, loops: &[Vec<(u32, bool)>]) -> Vec<Point> {
        let mut out = Vec::new();
        for &(i, _) in loops.iter().flatten() {
            let e = &self.given.edges[i as usize];
            out.extend(e.ends.map(|i| self.given.corners[i as usize]));
            sample(&e.curve, &mut out);
        }
        out
    }

    /// Says which pieces of the boundary lie around hollows.
    fn name_hollows(&mut self, regions: &[Option<usize>]) -> Result<()> {
        if regions.len() < 2 {
            return Ok(());
        }
        if regions[0].is_none() {
            // Old files do not say it. A shell around a hollow looks inwards, so by
            // itself it bounds everything but its inside.
            for i in 0..regions.len() {
                self.given.shells[i].hollow = self.looks_inwards(i)?;
            }
            return Ok(());
        }
        let size = |s: &GivenShell| self.size(s);
        let sizes: Vec<f64> = self.given.shells.iter().map(size).collect();
        for i in 0..regions.len() {
            let mut same = (0..regions.len()).filter(|&j| regions[j] == regions[i]);
            let hollow = same.any(|j| (sizes[j], i) > (sizes[i], j) && j != i);
            self.given.shells[i].hollow = hollow;
        }
        Ok(())
    }

    fn looks_inwards(&mut self, i: usize) -> Result<bool> {
        let shell = std::mem::take(&mut self.given.shells[i]);
        let face = &shell.faces[0];
        let (id, outward) = (face.id as u32, face.outward);
        let same = matches!(face.surface, SurfaceIn::Exact { same: true, .. });
        let alone = Given {
            id: self.given.id,
            corners: self.given.corners.clone(),
            edges: self.given.edges.clone(),
            shells: vec![shell],
        };
        let made = sew(&alone);
        self.given.shells[i] = alone.shells.into_iter().next().unwrap_or_default();
        let file = self.geo.file;
        let body = file
            .get(self.given.id as u32)
            .ok_or_else(|| XtError::new(ErrorKind::Missing, "the body is gone"))?;
        let made = made.map_err(|e| from_step(file, body, &e))?;
        let at = made.from.iter().position(|&f| f == id as u64).unwrap_or(0);
        let sense = made.body.faces().nth(at).is_some_and(|f| f.1.sense);
        Ok(sense != (outward == same))
    }

    /// How large the box around a shell is, roughly.
    fn size(&self, s: &GivenShell) -> f64 {
        let mut points = Vec::new();
        for f in &s.faces {
            points.extend(self.points(&f.loops));
            let SurfaceIn::Exact { surface, .. } = &f.surface else { continue };
            let (o, r) = match surface {
                Surface::Sphere { f, r } => (f.o, *r),
                Surface::Torus { f, major, minor } => (f.o, major + minor),
                _ => continue,
            };
            if f.loops.is_empty() {
                let d = Vec3::new(r, r, r);
                points.extend([o - d, o + d]);
            }
        }
        Aabb::from_points(points).diagonal()
    }
}

fn expect(n: Node, kind: u16) -> Result<()> {
    if n.kind() == kind {
        return Ok(());
    }
    let want = crate::layout::name_of(kind).unwrap_or("another type");
    Err(n.error(ErrorKind::Missing, format!("expected a node of the type {want} here")))
}

/// Whether a face, a curve or a surface runs the way that its shape does.
pub fn sense(n: Node) -> Result<bool> {
    match n.letter("sense") {
        b'+' => Ok(true),
        b'-' => Ok(false),
        _ => Err(n.error(ErrorKind::Value, "its sense is neither + nor -")),
    }
}

fn sample(c: &Curve, out: &mut Vec<Point>) {
    match c {
        Curve::Nurbs(s) => {
            for w in s.breaks().windows(2) {
                out.extend((0..=2).map(|i| s.eval(w[0] + (w[1] - w[0]) * i as f64 / 2.0)));
            }
        }
        Curve::Circle { .. } | Curve::Ellipse { .. } => {
            out.extend((0..16).map(|i| c.eval(TAU * i as f64 / 16.0)));
        }
        _ => {}
    }
}
