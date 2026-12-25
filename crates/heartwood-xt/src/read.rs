//! From a file to solids, their names and colours, and where they are placed.

use crate::attributes::{colour, name};
use crate::body;
use crate::curve::RESOLUTION;
use crate::error::{ErrorKind, Place, Result, Warning, XtError};
use crate::file::{File, Node};
use crate::surface::Geometry;
use heartwood::math::Transform;
use heartwood::math::vec::vec3;
use heartwood_step::given::{CHECK_TOL, verify};
use heartwood_step::{Assembly, Child, Part, Solid};
use std::collections::{HashMap, HashSet};

const ASSEMBLY: u16 = 10;
const INSTANCE: u16 = 11;
const BODY: u16 = 12;
/// Parts may lie in each other this many times.
const MAX_DEPTH: usize = 64;
/// Nobody reads more warnings than this.
const MAX_WARNINGS: usize = 1000;

#[derive(Clone, Copy, Debug)]
pub struct ReadOptions {
    /// Run the kernel's checker on every solid and leave out those that do not
    /// pass.
    pub check: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        ReadOptions { check: true }
    }
}

/// Red, green and blue between 0 and 1.
pub type Colour = [f64; 3];

/// The colours of one solid, as far as the file has any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Colours {
    pub body: Option<Colour>,
    /// For each face of the body, in the order of its faces.
    pub faces: Vec<Option<Colour>>,
}

/// What a file holds. Lengths are millimetres.
#[derive(Clone, Debug, Default)]
pub struct Import {
    /// The solids, each once, and how they are put together.
    pub assembly: Assembly,
    /// For each solid of the assembly its colours.
    pub colours: Vec<Colours>,
    /// Everything that was left out or looks wrong.
    pub warnings: Vec<Warning>,
    /// How many bodies the file has, with those that were left out.
    pub bodies: usize,
}

/// Reads all solids of a Parasolid file, text or binary.
///
/// Fails only when the bytes are no such file, break its rules, or follow a schema
/// that this reader does not know. A body that cannot be read becomes a warning,
/// and the others are still returned.
pub fn read(data: &[u8]) -> Result<Import> {
    read_with(data, &ReadOptions::default())
}

pub fn read_with(data: &[u8], opts: &ReadOptions) -> Result<Import> {
    let file = File::parse(data)?;
    let mut r = Reader {
        geo: Geometry::new(&file),
        file: &file,
        out: Import::default(),
        parts: HashMap::new(),
        quiet: 0,
        opts: *opts,
    };
    r.run();
    let (mut out, quiet) = (r.out, r.quiet);
    file.locate(&mut out.warnings);
    if out.bodies == 0 {
        out.warnings.push(XtError::new(ErrorKind::Missing, "the file holds no bodies"));
    }
    if quiet > 0 {
        let m = format!("{quiet} more warnings were left out");
        out.warnings.push(XtError::new(ErrorKind::Unsupported, m));
    }
    Ok(out)
}

/// How far the walk through the parts has come with one of them.
#[derive(Clone, Copy)]
enum State {
    /// The walk is among the parts in it.
    Open,
    /// The part in [`Assembly::parts`] and the number of levels under it, or
    /// nothing if the part is empty.
    Done(Option<(usize, usize)>),
}

struct Reader<'f> {
    file: &'f File<'f>,
    geo: Geometry<'f>,
    out: Import,
    parts: HashMap<u32, State>,
    quiet: usize,
    opts: ReadOptions,
}

impl<'f> Reader<'f> {
    fn warn(&mut self, e: XtError) {
        if self.out.warnings.len() < MAX_WARNINGS {
            self.out.warnings.push(e);
        } else {
            self.quiet += 1;
        }
    }

    fn run(&mut self) {
        let mut inner = HashSet::new();
        for n in self.file.nodes().filter(|n| n.kind() == INSTANCE) {
            inner.insert(n.pointer("part"));
        }
        let is_part = |n: &Node| matches!(n.kind(), ASSEMBLY | BODY);
        let parts: Vec<Node> = self.file.nodes().filter(is_part).collect();
        self.out.bodies = parts.iter().filter(|n| n.kind() == BODY).count();
        // Those that lie in no other one come first, and then those in a circle, from
        // which everything in them is reached.
        let (tops, mut rest): (Vec<Node>, Vec<Node>) =
            parts.into_iter().partition(|n| !inner.contains(&n.index()));
        rest.sort_by_key(|n| n.kind());
        for n in tops.into_iter().chain(rest) {
            if self.parts.contains_key(&n.index()) {
                continue;
            }
            if let Some((i, _)) = self.part(n) {
                self.out.assembly.roots.push(i);
            }
        }
    }

    /// Makes a part and all parts in it.
    fn part(&mut self, top: Node<'f>) -> Option<(usize, usize)> {
        struct Step<'f> {
            n: Node<'f>,
            instances: Vec<Node<'f>>,
            next: usize,
            children: Vec<Child>,
            depth: usize,
        }
        let open = |r: &mut Self, n: Node<'f>| {
            r.parts.insert(n.index(), State::Open);
            let instances = r.instances(n);
            Step { n, instances, next: 0, children: Vec::new(), depth: 0 }
        };
        let mut path = vec![open(self, top)];
        loop {
            let step = path.last_mut()?;
            if let Some(&i) = step.instances.get(step.next) {
                let part = i.follow("part").filter(|p| matches!(p.kind(), ASSEMBLY | BODY));
                let Some(part) = part else {
                    step.next += 1;
                    self.warn(
                        i.error(ErrorKind::Missing, "the part of this instance is not in the file"),
                    );
                    continue;
                };
                match self.parts.get(&part.index()).copied() {
                    None => {
                        let new = open(self, part);
                        path.push(new);
                    }
                    Some(State::Open) => {
                        step.next += 1;
                        self.warn(i.error(ErrorKind::Value, "this part lies in itself"));
                    }
                    Some(State::Done(got)) => {
                        step.next += 1;
                        let Some((part, depth)) = got else { continue };
                        if depth >= MAX_DEPTH {
                            let m = format!("parts lie in each other more than {MAX_DEPTH} times");
                            self.warn(i.error(ErrorKind::Unsupported, m));
                            continue;
                        }
                        match motion(i) {
                            Ok(motion) => {
                                step.depth = step.depth.max(depth + 1);
                                let name = name(i).unwrap_or_default();
                                step.children.push(Child { part, name, motion });
                            }
                            Err(e) => self.warn(e),
                        }
                    }
                }
                continue;
            }
            let step = path.pop()?;
            let name = name(step.n).unwrap_or_default();
            let solids: Vec<usize> = match step.n.kind() {
                BODY => self.solid(step.n, &name).into_iter().collect(),
                _ => Vec::new(),
            };
            let done = if solids.is_empty() && step.children.is_empty() {
                None
            } else {
                let parts = &mut self.out.assembly.parts;
                parts.push(Part { name, solids, children: step.children });
                Some((parts.len() - 1, step.depth))
            };
            self.parts.insert(step.n.index(), State::Done(done));
            if path.is_empty() {
                return done;
            }
        }
    }

    /// The instances of an assembly.
    fn instances(&mut self, n: Node<'f>) -> Vec<Node<'f>> {
        let mut out = Vec::new();
        if n.kind() != ASSEMBLY {
            return out;
        }
        let mut at = n.follow("sub_instance");
        let mut seen = HashSet::new();
        while let Some(i) = at {
            // An instance belongs to one assembly only.
            let mine = i.kind() == INSTANCE && i.pointer("assembly") == n.index();
            if !mine || !seen.insert(i.index()) {
                self.warn(n.error(ErrorKind::Value, "the list of its instances is damaged"));
                break;
            }
            out.push(i);
            at = i.follow("next_in_part");
        }
        out
    }

    fn solid(&mut self, n: Node<'f>, name: &str) -> Option<usize> {
        let made = match body::read(&self.geo, n) {
            Ok(m) => m,
            Err(mut e) => {
                let kind = std::mem::take(&mut e.message);
                e.message = format!("the body {} was left out: {kind}", n.index());
                self.warn(e);
                return None;
            }
        };
        for e in made.notes {
            self.warn(e);
        }
        let mut off = made.off;
        if self.opts.check
            && let Err(m) = verify(&made.body, off)
        {
            // Parasolid takes things that are this close for one, so a file can be
            // no more exact than that.
            off = off.max(2.0 * RESOLUTION);
            if verify(&made.body, off).is_err() {
                let m = format!("the body {} was left out: {m}", n.index());
                self.warn(n.error(ErrorKind::Topology, m));
                return None;
            }
        }
        if off > CHECK_TOL {
            // The factor makes up for the rounding of the number.
            let m = format!(
                "an edge of this solid is up to {:.1e} mm away from its faces, so check it with that tolerance",
                1.05 * off
            );
            self.warn(n.error(ErrorKind::Accuracy, m));
        }
        let face = |&i: &u32| self.file.get(i).and_then(colour);
        self.out
            .colours
            .push(Colours { body: colour(n), faces: made.from.iter().map(face).collect() });
        self.out.assembly.solids.push(Solid { body: made.body.into(), name: name.into(), tolerance: off });
        Some(self.out.assembly.solids.len() - 1)
    }
}

/// Where an instance puts its part.
fn motion(i: Node) -> Result<Transform> {
    if i.pointer("transform") == 0 {
        return Ok(Transform::IDENTITY);
    }
    let n = i.need("transform")?;
    let wrong = |m: &str| Err(n.error(ErrorKind::Value, m));
    let (m, t) = (n.list("rotation_matrix"), n.vector("translation_vector"));
    let (Some(m), Some(t)) = (m.first_chunk::<9>(), t) else {
        return wrong("this motion is not complete");
    };
    let scale = n.real("scale").unwrap_or(1.0);
    if !(1e-6..1e6).contains(&scale) || t.iter().any(|x| x.abs() > 1e9) {
        return wrong("this motion makes no sense");
    }
    if n.vector("perspective_vector").is_some_and(|p| p != [0.0; 3]) {
        return Err(n.error(ErrorKind::Unsupported, "a view in perspective is no motion"));
    }
    // The matrix is there row by row.
    let [x, y, z] = [0, 1, 2].map(|c| vec3(m[c], m[c + 3], m[c + 6]));
    let skew = [x.dot(y), y.dot(z), z.dot(x), x.norm() - 1.0, y.norm() - 1.0, z.norm() - 1.0];
    if skew.iter().any(|s| !(s.abs() < 1e-6)) {
        return Err(n.error(ErrorKind::Unsupported, "this motion changes the shape of its part"));
    }
    // Rounding in the file is taken out, so that the axes are square to each other.
    let x = x.unit();
    let y = y.reject(x).unit();
    let up = x.cross(y);
    let z = if up.dot(z) > 0.0 { up } else { -up };
    // The file shifts first and scales then.
    Ok(Transform { cols: [x, y, z], t: vec3(t[0], t[1], t[2]) * (1e3 * scale), scale })
}

/// Whether nothing in the file was left out or changed. A solid that is less exact
/// than usual is a warning, but it is well.
impl Import {
    pub fn is_well(&self) -> bool {
        self.warnings.iter().all(|w| w.kind == ErrorKind::Accuracy)
    }

    /// Whether a warning is about the file as a whole.
    pub fn is_general(w: &Warning) -> bool {
        w.place == Place::File && w.node.is_none()
    }
}
