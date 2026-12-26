//! From a file to bodies: units, products, and where each solid is placed.

use crate::error::{ErrorKind, StepError, Warning};
use crate::geometry::Geometry;
use crate::part21::{Entity, File, Result, decode_string};
use crate::solid::{self, Slots};
use crate::tree::{Assembly, Child, MAX_DEPTH, MAX_PLACED, Part, Solid};
use crate::verify::verify;
use heartwood::Placed;
use heartwood::math::{Frame, Transform};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// The solids of a file, each in every place that the assembly gives it.
#[derive(Debug, Default)]
pub struct Import {
    /// One body for each solid in each place. Lengths are millimetres. A solid
    /// with hollows is one body. The places of a solid share it.
    pub bodies: Vec<Placed>,
    /// For each body the name of its solid, or else of its product.
    pub names: Vec<String>,
    /// For each body the largest distance between an edge and one of its faces, or
    /// between a vertex and the end of an edge, in millimetres. It is zero up to
    /// rounding when the file is exact. Each edge states its own distance, see
    /// [`EdgeGeom::gap`].
    ///
    /// [`EdgeGeom::gap`]: heartwood::topo::EdgeGeom::gap
    pub tolerances: Vec<f64>,
    /// Everything that was left out or looks wrong.
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Copy, Debug)]
pub struct ReadOptions {
    /// Run the kernel's checker on every solid and leave out those that do not
    /// pass, each with a warning that says why.
    pub check: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        ReadOptions { check: true }
    }
}

/// How often the reader may go over the text. Solids can share their shells and
/// faces, so a short file can ask for a lot of work. Real files need one pass.
const MAX_PASSES: usize = 16;
/// Nobody reads more warnings than this.
const MAX_WARNINGS: usize = 1000;

/// Reads all solids of a STEP file and puts them where the assembly wants them.
///
/// Fails only when the text is not a STEP file or breaks its syntax. A solid
/// that cannot be read becomes a warning, and the others are still returned.
///
/// Every place of a solid is a copy that shares the solid. [`read_assembly`] gives
/// the parts of the file with their names as well.
pub fn read(text: &[u8]) -> std::result::Result<Import, StepError> {
    read_with(text, &ReadOptions::default())
}

pub fn read_with(text: &[u8], opts: &ReadOptions) -> std::result::Result<Import, StepError> {
    let (assembly, warnings) = read_assembly(text, opts)?;
    Ok(spread(&assembly, warnings, MAX_LETTERS))
}

/// The names of all copies together are not longer than this.
const MAX_LETTERS: usize = 1 << 28;

fn spread(assembly: &Assembly, warnings: Vec<Warning>, most: usize) -> Import {
    let mut out = Import {
        warnings,
        ..Default::default()
    };
    let mut letters = 0;
    for p in assembly.placed() {
        // The copies share their solid, but each has its name.
        let name = assembly.name(&p);
        letters += name.len();
        if letters > most {
            let m = "the names of the placed solids are too long; the rest was left out";
            out.warnings.push(general(m));
            break;
        }
        out.bodies.push(assembly.body(&p));
        out.names.push(name.into());
        out.tolerances.push(assembly.tolerance(&p));
    }
    out
}

/// A warning about the file as a whole.
fn general(m: impl Into<String>) -> Warning {
    StepError::new(ErrorKind::Unsupported, 0, m).into()
}

/// Reads the parts of a STEP file with their names and places. Each solid is
/// there once, however often it is placed.
pub fn read_assembly(
    text: &[u8],
    opts: &ReadOptions,
) -> std::result::Result<(Assembly, Vec<Warning>), StepError> {
    let file = File::parse(text)?;
    let budget = Cell::new(MAX_PASSES * text.len() + (1 << 20));
    let mut r = Reader {
        file: &file,
        opts: *opts,
        slots: Slots::new(file.entities().len()),
        budget: &budget,
        units: HashMap::new(),
        solids: HashMap::new(),
        out: Assembly::default(),
        problems: Vec::new(),
        quiet: 0,
        skipped: BTreeMap::new(),
        unitless: false,
        deep: Vec::new(),
        unread: 0,
        bare: false,
    };
    if !file.duplicates.is_empty() {
        let e = file.entities()[file.duplicates[0] as usize];
        let m = format!(
            "{} instance numbers appear twice; the first one counts",
            file.duplicates.len()
        );
        r.warn(file.error(e, ErrorKind::Value, m));
    }
    r.run();
    let (out, mut problems) = (r.out, r.problems);
    StepError::locate_all(&mut problems, file.text());
    let mut warnings: Vec<Warning> = problems.into_iter().map(Warning::from).collect();
    if r.bare {
        warnings.push(general("the file holds no solids"));
    }
    if r.quiet > 0 {
        warnings.push(general(format!("{} more warnings were left out", r.quiet)));
    }
    if r.unread > 0 {
        let m = "solids were left out, because the solids of this file use the same shapes again and again";
        warnings.push(general(format!("{} {m}", r.unread)));
    }
    let places = out.count();
    if places > MAX_PLACED as u64 {
        warnings.push(general(format!(
            "the file puts its solids in {places} places; only the first {MAX_PLACED} are used"
        )));
    }
    Ok((out, warnings))
}

/// Units of one representation.
#[derive(Clone, Copy)]
struct Units {
    length: f64,
    angle: f64,
    /// How exact the shapes are in millimetres, or zero if the file does not say.
    accuracy: f64,
    /// The file names a unit of length.
    named: bool,
}

const MILLIMETRES: Units = Units {
    length: 1.0,
    angle: 1.0,
    accuracy: 0.0,
    named: false,
};

/// Added to what is wrong with a placement.
const LEFT: &str = "the parts under it are left where they were drawn";
/// The same when the part has other places.
const LOST: &str = "this copy of the part is left out";
const ITSELF: &str = "a part lies in itself";

/// A `SHAPE_REPRESENTATION` of any kind.
struct Shape {
    items: Vec<u64>,
    units: Units,
}

/// A part placed in a larger one: representation numbers and the motion.
struct Link {
    parent: usize,
    child: usize,
    motion: Transform,
    name: String,
}

/// The two representations of a placement, and the name that the product
/// structure gives it.
type Pair = (usize, usize, String);

/// What a group of representations stands for. Several of them can list one solid, and
/// the first in this order has it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    /// A product, or something that is placed or has something placed in it.
    Part,
    /// The file does not say.
    Unknown,
    /// A feature of a part, such as the face that a dimension belongs to. Its
    /// representation repeats solids of the part.
    Feature,
}

/// How far the walk through the parts has come with one of them.
#[derive(Clone, Copy, PartialEq)]
enum State {
    New,
    /// The walk is among the parts in it.
    Open,
    /// The part in [`Assembly::parts`] and the number of levels under it.
    /// `None` when there is nothing in it.
    Done(Option<(usize, usize)>),
}

struct Reader<'f, 'a> {
    file: &'f File<'a>,
    opts: ReadOptions,
    slots: Slots,
    /// Bytes that may still be read. See [`MAX_PASSES`].
    budget: &'f Cell<usize>,
    units: HashMap<u64, Units>,
    /// The solids read so far, by instance and unit.
    solids: HashMap<(u64, u64), Option<usize>>,
    out: Assembly,
    problems: Vec<StepError>,
    /// Number of problems that nobody hears about.
    quiet: usize,
    /// Kinds of shapes that were left out: number and first instance.
    skipped: BTreeMap<String, (usize, Entity)>,
    /// A warning has been given about a unit that the file does not name.
    unitless: bool,
    /// Parts that would lie too deep in others.
    deep: Vec<usize>,
    /// Solids that nobody looked at because the budget was used up.
    unread: usize,
    /// The file has no solids at all.
    bare: bool,
}

fn is_solid(name: &[u8]) -> bool {
    matches!(
        name,
        b"MANIFOLD_SOLID_BREP"
            | b"BREP_WITH_VOIDS"
            | b"FACETED_BREP"
            | b"SHELL_BASED_SURFACE_MODEL"
    ) || solid::has_facets(name)
}

/// Whether this is a `PRODUCT_DEFINITION` of some kind, such as one with documents.
fn is_definition(name: &[u8]) -> bool {
    let other = [
        &b"_SHAPE"[..],
        b"_CONTEXT",
        b"_FORMATION",
        b"_RELATIONSHIP",
        b"_USAGE",
        b"_SOURCE",
    ];
    name.starts_with(b"PRODUCT_DEFINITION") && !other.iter().any(|x| name.ends_with(x))
}

/// Follows links between groups of representations that mean the same thing.
fn find(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// Joins all representations of a product, except those that another one of them places,
/// and gives the group of each product. `tried` holds the placements.
fn join_products(
    up: &mut [usize],
    products: &[(u64, usize, String)],
    tried: &[(usize, usize)],
) -> HashMap<u64, usize> {
    let mut owner: HashMap<usize, u64> = HashMap::new();
    for &(id, i, _) in products {
        owner.entry(find(up, i)).or_insert(id);
    }
    let mut inner: HashSet<usize> = HashSet::new();
    for &(child, parent) in tried {
        let (child, parent) = (find(up, child), find(up, parent));
        if child != parent && owner.get(&child).is_some_and(|x| owner.get(&parent) == Some(x)) {
            inner.insert(child);
        }
    }
    let mut out: HashMap<u64, usize> = HashMap::new();
    for &(id, i, _) in products {
        let i = find(up, i);
        if owner[&i] != id || inner.contains(&i) {
            continue;
        }
        let first = *out.entry(id).or_insert(i);
        let first = find(up, first);
        up[first.max(i)] = first.min(i);
    }
    for &(id, i, _) in products {
        out.entry(id).or_insert(i);
    }
    out
}

impl<'f, 'a> Reader<'f, 'a> {
    fn warn(&mut self, mut e: StepError) {
        if self.problems.len() < MAX_WARNINGS {
            e.place(|id| self.file.get(id).map(|e| e.at));
            self.problems.push(e);
        } else {
            self.quiet += 1;
        }
    }

    fn get(&self, id: u64) -> Result<Entity> {
        self.file
            .get(id)
            .ok_or_else(|| StepError::new(ErrorKind::Missing, 0, format!("#{id} does not exist")))
    }

    fn run(&mut self) {
        let mut solids = Vec::new();
        let mut shapes: Vec<Shape> = Vec::new();
        let mut by_id: HashMap<u64, usize> = HashMap::new();
        let (mut relations, mut definitions, mut uses) = (Vec::new(), Vec::new(), Vec::new());
        let mut copies = Vec::new();
        let (mut colours, mut layers) = (None, None);
        for &e in self.file.entities() {
            let Ok((name, _)) = self.file.record(e) else {
                continue;
            };
            match name {
                n if is_solid(n) => {
                    if !self.repeats(e) {
                        solids.push(e);
                    }
                }
                b"SHAPE_REPRESENTATION_RELATIONSHIP" | b"REPRESENTATION_RELATIONSHIP" => {
                    relations.push(e)
                }
                b"SHAPE_DEFINITION_REPRESENTATION" => definitions.push(e),
                b"CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" => uses.push(e),
                b"NEXT_ASSEMBLY_USAGE_OCCURRENCE" => copies.push(e),
                b"STYLED_ITEM" | b"OVER_RIDING_STYLED_ITEM" => colours = colours.or(Some(e)),
                b"PRESENTATION_LAYER_ASSIGNMENT" => layers = layers.or(Some(e)),
                b"" => {
                    if let Ok(Some(_)) = self.file.part(e, b"REPRESENTATION_RELATIONSHIP") {
                        relations.push(e);
                    }
                }
                // Others hold colours, drawings or curves in the parameters of a
                // surface.
                n if n.ends_with(b"SHAPE_REPRESENTATION") => match self.shape(e) {
                    Ok(Some(s)) => {
                        by_id.insert(e.id, shapes.len());
                        shapes.push(s);
                    }
                    Ok(None) => {}
                    Err(x) => self.warn(x.entity(e.id)),
                },
                _ => {}
            }
        }
        self.not_kept(colours, layers);
        self.bare = solids.is_empty();
        // Assembly and part of each copy in the product structure.
        let mut wanted = Vec::new();
        for e in copies {
            match self.copy(e) {
                Ok((a, p)) => wanted.push((e, a, p)),
                Err(x) => self.warn(x.entity(e.id)),
            }
        }
        // Representations joined without a motion describe the same part.
        let mut up: Vec<usize> = (0..shapes.len()).collect();
        let mut links = Vec::new();
        let mut placed = Vec::new();
        for e in relations {
            match self.relation(e, &by_id) {
                Ok(Some((a, b, None))) => {
                    let (a, b) = (find(&mut up, a), find(&mut up, b));
                    up[a.max(b)] = a.min(b);
                }
                Ok(Some((a, b, Some(t)))) => placed.push((e, a, b, t)),
                Ok(None) => {}
                Err(x) => self.warn(x.entity(e.id)),
            }
        }
        // The representations of each product definition with its name, and those of
        // features.
        let (mut products, mut features) = (Vec::new(), Vec::new());
        for e in definitions {
            let (id, i) = match self.definition(e, &by_id) {
                Ok(Some(x)) => x,
                Ok(None) => continue,
                Err(x) => {
                    self.warn(x.entity(e.id));
                    continue;
                }
            };
            match self.product_name(id) {
                Ok(Some(name)) => products.push((id, i, name)),
                Ok(None) => features.push(i),
                Err(x) => {
                    self.warn(x.entity(e.id));
                    products.push((id, i, String::new()));
                }
            }
        }
        // What went wrong, and with which part.
        let mut failed: Vec<(StepError, Option<usize>)> = Vec::new();
        // The two representations of each placement, whether it can be read or not.
        let mut tried: Vec<(usize, usize)> = placed.iter().map(|x| (x.1, x.2)).collect();
        for (i, s) in shapes.iter().enumerate() {
            for &id in &s.items {
                let mut child = None;
                match self.mapped(id, i, &by_id, &shapes, &mut child) {
                    Ok(Some(l)) => links.push(l),
                    Ok(None) => {}
                    Err(x) => failed.push((x.entity(id), child)),
                }
                tried.extend(child.map(|c| (c, i)));
            }
        }
        let by_product = join_products(&mut up, &products, &tried);
        let mut names: HashMap<usize, String> = HashMap::new();
        let mut roles = vec![Role::Unknown; shapes.len()];
        for i in features {
            roles[find(&mut up, i)] = Role::Feature;
        }
        for (_, i, name) in products {
            let i = find(&mut up, i);
            roles[i] = Role::Part;
            if !name.is_empty() {
                names.entry(i).or_insert(name);
            }
        }
        // The pair of assembly and part behind each placement.
        let mut pairs: HashMap<u64, Pair> = HashMap::new();
        for e in uses {
            let (relation, assembly, part, name) = match self.usage(e) {
                Ok(x) => x,
                Err(x) => {
                    self.warn(x.entity(e.id));
                    continue;
                }
            };
            if let (Some(&a), Some(&p)) = (by_product.get(&assembly), by_product.get(&part)) {
                pairs.insert(relation, (find(&mut up, a), find(&mut up, p), name));
            }
        }
        let mut members: HashSet<(usize, u64)> = HashSet::new();
        if !placed.is_empty() {
            for (i, s) in shapes.iter().enumerate() {
                members.extend(s.items.iter().map(|&id| (i, id)));
            }
        }
        for (e, one, two, t) in placed {
            // The first representation is the part and the second the assembly,
            // unless the product structure says otherwise.
            let order = (find(&mut up, one), find(&mut up, two));
            let (turned, name) = match pairs.remove(&e.id) {
                Some((a, p, name)) => ((a, p) == order, name),
                None => (false, String::new()),
            };
            match self.placed(t, one, two, turned, &shapes, &members) {
                Ok(l) => links.push(Link { name, ..l }),
                Err(x) => {
                    let child = if turned { two } else { one };
                    failed.push((x.entity(e.id), Some(child)));
                }
            }
        }
        let n = shapes.len();
        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut children: Vec<Vec<Link>> = Vec::new();
        children.resize_with(n, Vec::new);
        let mut is_child = vec![false; n];
        for i in 0..n {
            groups[find(&mut up, i)].push(i);
        }
        for mut l in links {
            (l.parent, l.child) = (find(&mut up, l.parent), find(&mut up, l.child));
            // A feature repeats what the part has, so it places nothing.
            if roles[l.parent] == Role::Feature {
                continue;
            }
            if l.parent != l.child {
                is_child[l.child] = true;
                for i in [l.parent, l.child] {
                    if roles[i] == Role::Unknown {
                        roles[i] = Role::Part;
                    }
                }
                children[l.parent].push(l);
            } else if l.motion != Transform::IDENTITY {
                self.warn(StepError::new(ErrorKind::Unsupported, 0, format!("{ITSELF}; {LOST}")));
            }
        }
        let mut lost = self.claim(&roles, &groups, &mut shapes);
        for (x, child) in failed {
            let elsewhere = child.is_some_and(|c| is_child[find(&mut up, c)]);
            self.warn(x.and(if elsewhere { LOST } else { LEFT }));
        }
        let mut seen = HashSet::new();
        let mut state = vec![State::New; n];
        // Parts that lie in no other one, and then those in a circle.
        let tops = (0..n).filter(|&i| !is_child[i]);
        for top in tops.chain((0..n).filter(|&i| is_child[i])) {
            if groups[top].is_empty() || state[top] != State::New {
                continue;
            }
            state[top] = State::Open;
            let mut path = vec![(top, 0)];
            while let Some((i, next)) = path.last_mut() {
                let i = *i;
                if let Some(l) = children[i].get(*next) {
                    *next += 1;
                    if state[l.child] == State::New {
                        state[l.child] = State::Open;
                        path.push((l.child, 0));
                    }
                    continue;
                }
                path.pop();
                let name = names.remove(&i).unwrap_or_default();
                let links = std::mem::take(&mut children[i]);
                let solids = self.solids_of(&groups[i], &shapes, &mut seen);
                state[i] = State::Done(self.part(name, solids, links, &state));
            }
        }
        self.unplaced(&wanted, &by_product, &tried, |i| {
            let i = find(&mut up, i);
            (i, matches!(state[i], State::Done(Some(_))).then_some(is_child[i]))
        });
        // An open shell among them was a part of the drawing and no solid.
        let made = self.solids.iter().filter(|x| x.1.is_some());
        let made: HashSet<u64> = made.map(|x| x.0.0).collect();
        lost.retain(|e| made.contains(&e.id));
        if let Some(&e) = lost.first() {
            let m = match lost.len() {
                1 => "a solid belongs to a feature and to no part; it is left where it was drawn".into(),
                n => format!(
                    "{n} solids belong to features and to no part; they are left where they were drawn"
                ),
            };
            self.warn(self.file.error(e, ErrorKind::Missing, m));
        }
        // Solids in no representation at all. Their units are a guess only if the file
        // has several.
        let units = shapes.first().map_or(MILLIMETRES, |s| s.units);
        let size = |u: &Units| (u.length, u.angle);
        let mixed = shapes.iter().any(|s| size(&s.units) != size(&units));
        solids.retain(|e| !seen.contains(&e.id));
        if mixed && let Some(&e) = solids.first() {
            let m = match solids.len() {
                1 => "1 solid is in no representation".into(),
                n => format!("{n} solids are in no representation"),
            };
            let m = m + ", so its units are not known; those of the first one are assumed";
            self.warn(self.file.error(e, ErrorKind::Missing, m));
        }
        for e in solids {
            if let Some(solid) = self.solid(e, units) {
                self.out.parts.push(Part {
                    solids: vec![solid],
                    ..Default::default()
                });
            }
        }
        let mut inner = vec![false; self.out.parts.len()];
        for c in self.out.parts.iter().flat_map(|p| &p.children) {
            inner[c.part] = true;
        }
        self.out.roots = (0..inner.len()).filter(|&i| !inner[i]).collect();
        for part in std::mem::take(&mut self.deep) {
            let what = if inner[part] { LOST } else { LEFT };
            let m = format!("parts lie in each other more than {MAX_DEPTH} times; {what}");
            self.warn(StepError::new(ErrorKind::Unsupported, 0, m));
        }
        for (name, (n, e)) in std::mem::take(&mut self.skipped) {
            let m = format!("{name} is not supported and was left out ({n} times)");
            self.warn(self.file.error(e, ErrorKind::Unsupported, m));
        }
    }

    /// Says that the colours and layers are gone, and where the first ones are.
    fn not_kept(&mut self, colours: Option<Entity>, layers: Option<Entity>) {
        let what = match (colours, layers) {
            (None, None) => return,
            (Some(_), None) => "colours",
            (None, Some(_)) => "layers",
            _ => "colours and layers",
        };
        if let Some(e) = colours.or(layers) {
            let m = format!("the {what} of this file were left out, as Heartwood does not keep them");
            self.warn(self.file.error(e, ErrorKind::Unsupported, m));
        }
    }

    /// The items and units of a representation. `None` for one that holds no
    /// shape.
    fn shape(&mut self, e: Entity) -> Result<Option<Shape>> {
        let (_, mut c) = self.file.record(e)?;
        c.skip()?;
        // Representations of other things may have other parameters.
        if c.open().is_err() {
            return Ok(None);
        }
        let mut items = Vec::new();
        while c.more() {
            match c.optional_reference() {
                Ok(Some(id)) => items.push(id),
                Ok(None) => {}
                Err(_) => return Ok(None),
            }
        }
        c.close()?;
        let Ok(context) = c.reference() else {
            return Ok(None);
        };
        let units = match self.units.get(&context) {
            Some(u) => *u,
            None => {
                let u = self.context(context).unwrap_or_else(|x| {
                    self.warn(x.entity(context));
                    MILLIMETRES
                });
                self.units.insert(context, u);
                u
            }
        };
        Ok(Some(Shape { items, units }))
    }

    fn context(&self, id: u64) -> Result<Units> {
        let e = self.get(id)?;
        let mut out = MILLIMETRES;
        let (mut length, mut angle) = (None, None);
        let Some(mut c) = self.file.part(e, b"GLOBAL_UNIT_ASSIGNED_CONTEXT")? else {
            let (name, _) = self.file.record(e)?;
            if name.ends_with(b"REPRESENTATION_CONTEXT")
                || name.starts_with(b"GLOBAL_")
                || self.file.part(e, b"REPRESENTATION_CONTEXT")?.is_some()
            {
                return Ok(out);
            }
            return Err(self.file.wrong(e, "a context of representations"));
        };
        c.open()?;
        while c.more() {
            let u = self.get(c.reference()?)?;
            let is = |n: &[u8]| self.file.part(u, n).map(|p| p.is_some());
            let (size, of) = if is(b"LENGTH_UNIT")? {
                (&mut length, "length")
            } else if is(b"PLANE_ANGLE_UNIT")? {
                (&mut angle, "angle")
            } else if !is(b"NAMED_UNIT")? && !self.file.record(u)?.0.ends_with(b"_UNIT") {
                return Err(self.file.wrong(u, "a unit"));
            } else {
                continue;
            };
            let new = self.unit(u, 0)?;
            if size.replace(new).is_some_and(|old| old != new) {
                let m = format!("this is a second unit of {of} for the same shapes");
                return Err(self.file.error(u, ErrorKind::Value, m));
            }
        }
        if let Some(x) = length {
            out.length = 1000.0 * x;
            out.named = true;
        }
        out.angle = angle.unwrap_or(out.angle);
        // Without this a file is read as if it were exact, so a mistake here does no harm.
        out.accuracy = self.accuracy(e).unwrap_or(0.0);
        Ok(out)
    }

    /// The largest distance, in millimetres, up to which a context calls things the same.
    fn accuracy(&self, e: Entity) -> Result<f64> {
        let mut most = 0.0f64;
        let Some(mut c) = self.file.part(e, b"GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT")? else {
            return Ok(most);
        };
        c.open()?;
        while c.more() {
            let m = self.get(c.reference()?)?;
            let part = self.file.part(m, b"MEASURE_WITH_UNIT")?;
            let mut c = part.map_or_else(|| self.file.record(m).map(|x| x.1), Ok)?;
            let x = c.real()?;
            let u = self.get(c.reference()?)?;
            if self.file.part(u, b"LENGTH_UNIT")?.is_some() {
                most = most.max(1000.0 * x * self.unit(u, 0)?);
            }
        }
        Ok(most)
    }

    /// Metres or radians in one unit.
    fn unit(&self, e: Entity, depth: u32) -> Result<f64> {
        let bad = |m: &str| self.file.error(e, ErrorKind::Value, m);
        if let Some(mut c) = self.file.part(e, b"SI_UNIT")? {
            let mut prefix = c;
            let power = match prefix.enumeration() {
                Err(_) => 0,
                Ok(p) => match p {
                    b"EXA" => 18,
                    b"PETA" => 15,
                    b"TERA" => 12,
                    b"GIGA" => 9,
                    b"MEGA" => 6,
                    b"KILO" => 3,
                    b"HECTO" => 2,
                    b"DECA" => 1,
                    b"DECI" => -1,
                    b"CENTI" => -2,
                    b"MILLI" => -3,
                    b"MICRO" => -6,
                    b"NANO" => -9,
                    b"PICO" => -12,
                    b"FEMTO" => -15,
                    b"ATTO" => -18,
                    _ => return Err(bad("this SI prefix does not exist")),
                },
            };
            c.skip()?;
            // Written out, so that a millimetre is exactly 1/1000.
            return Ok(if power < 0 {
                1.0 / format!("1e{}", -power).parse().unwrap_or(1.0)
            } else {
                format!("1e{power}").parse().unwrap_or(1.0)
            });
        }
        if let Some(mut c) = self.file.part(e, b"CONVERSION_BASED_UNIT")? {
            if depth > 8 {
                return Err(bad("this unit refers to itself"));
            }
            c.skip()?;
            let m = self.get(c.reference()?)?;
            let (name, mut c) = self.file.record(m)?;
            if name.is_empty() || !name.ends_with(b"MEASURE_WITH_UNIT") {
                return Err(self.file.wrong(m, "a measure with a unit"));
            }
            let v = c.real()?;
            let v = v * self.unit(self.get(c.reference()?)?, depth + 1)?;
            return if v > 1e-15 && v < 1e15 {
                Ok(v)
            } else {
                Err(bad("impossible size of a unit"))
            };
        }
        Err(bad("this unit is neither an SI unit nor based on one"))
    }

    fn geometry(&self, units: Units) -> Geometry<'f, 'a> {
        let mut new = Geometry::new(self.file, units.length, units.angle, self.budget);
        new.accuracy = units.accuracy;
        new
    }

    /// The two representations of a relationship, and the instance that holds
    /// the motion between them, if any.
    fn relation(
        &self,
        e: Entity,
        by_id: &HashMap<u64, usize>,
    ) -> Result<Option<(usize, usize, Option<Entity>)>> {
        let (name, c) = self.file.record(e)?;
        let part = if name.is_empty() {
            self.file.part(e, b"REPRESENTATION_RELATIONSHIP")?
        } else {
            Some(c)
        };
        let Some(mut c) = part else { return Ok(None) };
        c.skip()?;
        c.skip()?;
        let one = self.representation(c.reference()?, by_id)?;
        let two = self.representation(c.reference()?, by_id)?;
        let (Some(one), Some(two)) = (one, two) else { return Ok(None) };
        let motion = match self
            .file
            .part(e, b"REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")?
        {
            Some(mut t) => Some(self.get(t.reference()?)?),
            None => None,
        };
        Ok(Some((one, two, motion)))
    }

    fn placed(
        &self,
        t: Entity,
        one: usize,
        two: usize,
        turned: bool,
        shapes: &[Shape],
        members: &HashSet<(usize, u64)>,
    ) -> Result<Link> {
        let (name, mut c) = self.file.record(t)?;
        // The motion itself instead of two placements. It leads from the first
        // representation to the second.
        if let Some(motion) = self.geometry(shapes[two].units).operator(t.id)? {
            return Ok(if turned {
                Link {
                    parent: one,
                    child: two,
                    motion: motion.inverse(),
                    name: String::new(),
                }
            } else {
                Link {
                    parent: two,
                    child: one,
                    motion,
                    name: String::new(),
                }
            });
        }
        if name != b"ITEM_DEFINED_TRANSFORMATION" {
            return Err(self.file.wrong(t, "ITEM_DEFINED_TRANSFORMATION"));
        }
        c.skip()?;
        c.skip()?;
        let (mut a, mut b) = (c.reference()?, c.reference()?);
        // Some systems name the two placements the wrong way round.
        let has = |s: usize, id: u64| members.contains(&(s, id));
        if has(one, b) && has(two, a) && !(has(one, a) && has(two, b)) {
            std::mem::swap(&mut a, &mut b);
        }
        let a = self.geometry(shapes[one].units).placement(a)?;
        let b = self.geometry(shapes[two].units).placement(b)?;
        Ok(if turned {
            Link {
                parent: one,
                child: two,
                motion: between(&b, &a),
                name: String::new(),
            }
        } else {
            Link {
                parent: two,
                child: one,
                motion: between(&a, &b),
                name: String::new(),
            }
        })
    }

    /// The product definition and the representation that a
    /// `SHAPE_DEFINITION_REPRESENTATION` ties together.
    fn definition(
        &self,
        e: Entity,
        by_id: &HashMap<u64, usize>,
    ) -> Result<Option<(u64, usize)>> {
        let (_, mut c) = self.file.record(e)?;
        let id = self.property(c.reference()?)?;
        let shape = self.representation(c.reference()?, by_id)?;
        Ok(shape.map(|i| (id, i)))
    }

    /// The assembly and the part of a copy, which have to be in the file.
    fn copy(&self, e: Entity) -> Result<(u64, u64)> {
        let (_, mut c) = self.file.record(e)?;
        for _ in 0..3 {
            c.skip()?;
        }
        let ids = [c.reference()?, c.reference()?];
        for id in ids {
            let Some(part) = self.file.get(id) else {
                let m = format!("an assembly has the part #{id}, which is not in the file");
                return Err(self.file.error(e, ErrorKind::Missing, m));
            };
            if !is_definition(self.file.record(part)?.0) {
                return Err(self.file.wrong(part, "PRODUCT_DEFINITION"));
            }
        }
        Ok((ids[0], ids[1]))
    }

    /// Names the parts that assemblies have more often than the file places them.
    /// `at` gives the group of a representation, and if there is something in it, whether
    /// it has a place.
    fn unplaced(
        &mut self,
        wanted: &[(Entity, u64, u64)],
        by_product: &HashMap<u64, usize>,
        tried: &[(usize, usize)],
        mut at: impl FnMut(usize) -> (usize, Option<bool>),
    ) {
        let mut places: HashMap<(usize, usize), usize> = HashMap::new();
        for &(a, b) in tried {
            let (a, b) = (at(a).0, at(b).0);
            *places.entry((a.min(b), a.max(b))).or_default() += 1;
        }
        let mut said = HashSet::new();
        for &(e, assembly, part) in wanted {
            let Some(&part) = by_product.get(&part) else {
                continue;
            };
            // An assembly without a representation cannot place anything.
            let assembly = by_product.get(&assembly).map_or(usize::MAX, |&i| at(i).0);
            let (part, Some(elsewhere)) = at(part) else {
                continue;
            };
            let left = places.entry((assembly.min(part), assembly.max(part))).or_default();
            if assembly == part {
                continue;
            }
            if *left > 0 {
                *left -= 1;
                continue;
            }
            if !said.insert((assembly, part)) {
                continue;
            }
            let m = format!(
                "the file does not say where the assembly has this part; {}",
                if elsewhere { LOST } else { LEFT }
            );
            self.warn(self.file.error(e, ErrorKind::Missing, m));
        }
    }

    /// The property behind a shape, and what it is a property of.
    fn property(&self, id: u64) -> Result<u64> {
        let e = self.get(id)?;
        let (name, c) = self.file.record(e)?;
        let part = match name {
            b"" => self.file.part(e, b"PROPERTY_DEFINITION")?,
            b"PRODUCT_DEFINITION_SHAPE" => Some(c),
            _ => name.ends_with(b"PROPERTY_DEFINITION").then_some(c),
        };
        let Some(mut c) = part else {
            return Err(self.file.wrong(e, "PRODUCT_DEFINITION_SHAPE"));
        };
        c.skip()?;
        c.skip()?;
        c.reference()
    }

    /// The place of a representation among those that hold shapes. `None` for one that
    /// holds something else.
    fn representation(&self, id: u64, by_id: &HashMap<u64, usize>) -> Result<Option<usize>> {
        if let Some(&i) = by_id.get(&id) {
            return Ok(Some(i));
        }
        let e = self.get(id)?;
        let is = match self.file.record(e)?.0 {
            b"" => self.file.part(e, b"REPRESENTATION")?.is_some(),
            // These two tie a representation to something.
            b"SHAPE_DEFINITION_REPRESENTATION" | b"CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" => false,
            b"DRAUGHTING_MODEL" | b"SHAPE_REPRESENTATION_WITH_PARAMETERS" => true,
            name => name.ends_with(b"REPRESENTATION") || name.starts_with(b"PRESENTATION_"),
        };
        if is { Ok(None) } else { Err(self.file.wrong(e, "a representation")) }
    }

    /// Relationship, assembly, part and name of a placement in the product
    /// structure.
    fn usage(&self, e: Entity) -> Result<(u64, u64, u64, String)> {
        let (_, mut c) = self.file.record(e)?;
        let (relation, property) = (c.reference()?, c.reference()?);
        let link = self.get(relation)?;
        if self.file.part(link, b"REPRESENTATION_RELATIONSHIP")?.is_none()
            && !self.file.record(link)?.0.ends_with(b"REPRESENTATION_RELATIONSHIP")
        {
            return Err(self.file.wrong(link, "a relationship of shapes"));
        }
        let copy = self.get(self.property(property)?)?;
        let (name, c) = self.file.record(copy)?;
        let part = match name {
            // One that also says how many.
            b"" => self.file.part(copy, b"PRODUCT_DEFINITION_RELATIONSHIP")?,
            _ => (name.ends_with(b"USAGE_OCCURRENCE") || name.ends_with(b"USAGE")).then_some(c),
        };
        let Some(mut c) = part else {
            return Err(self.file.wrong(copy, "NEXT_ASSEMBLY_USAGE_OCCURRENCE"));
        };
        c.skip()?;
        let name = decode_string(c.string().unwrap_or(b""));
        c.skip()?;
        Ok((relation, c.reference()?, c.reference()?, name))
    }

    /// A `MAPPED_ITEM`: a copy of another representation. `child` tells which
    /// one, also when its place cannot be read.
    fn mapped(
        &self,
        id: u64,
        parent: usize,
        by_id: &HashMap<u64, usize>,
        shapes: &[Shape],
        child: &mut Option<usize>,
    ) -> Result<Option<Link>> {
        let Some(e) = self.file.get(id) else {
            return Ok(None);
        };
        let (name, mut c) = self.file.record(e)?;
        if name != b"MAPPED_ITEM" {
            return Ok(None);
        }
        let own = decode_string(c.string().unwrap_or(b""));
        let (map, target) = (self.get(c.reference()?)?, c.reference()?);
        let (name, mut c) = self.file.record(map)?;
        if name != b"REPRESENTATION_MAP" {
            return Err(self.file.wrong(map, "REPRESENTATION_MAP"));
        }
        let (origin, shape) = (c.reference()?, c.reference()?);
        let Some(of) = self.representation(shape, by_id)? else {
            let m = "the mapped representation holds no shape";
            return Err(self.file.error(map, ErrorKind::Unsupported, m));
        };
        *child = Some(of);
        let a = self.geometry(shapes[of].units).placement(origin)?;
        let to = self.geometry(shapes[parent].units);
        let motion = match to.operator(target)? {
            Some(t) if a == Frame::WORLD => t,
            Some(t) => t.after(&Transform::to_frame(&a).inverse()),
            None => between(&a, &to.placement(target)?),
        };
        Ok(Some(Link {
            parent,
            child: of,
            motion,
            name: own,
        }))
    }

    /// The name of the product behind a product definition. `None` for something
    /// else that has a shape, such as a feature of a part.
    fn product_name(&self, id: u64) -> Result<Option<String>> {
        let (name, mut c) = self.file.record(self.get(id)?)?;
        if !is_definition(name) {
            return Ok(None);
        }
        for want in ["PRODUCT_DEFINITION_FORMATION", "PRODUCT"] {
            c.skip()?;
            c.skip()?;
            let e = self.get(c.reference()?)?;
            let name;
            (name, c) = self.file.record(e)?;
            // There are formations with a source.
            let kind = want != "PRODUCT" && name.starts_with(want.as_bytes());
            if !kind && name != want.as_bytes() {
                return Err(self.file.wrong(e, want));
            }
        }
        let mut next = || decode_string(c.string().unwrap_or(b""));
        let (short, long) = (next(), next());
        Ok(Some(if long.is_empty() { short } else { long }))
    }

    /// Takes solids that several representations list out of all but one of them. Two
    /// products may share a solid, but a feature or something that belongs to nothing
    /// only repeats it, unless it names another unit.
    /// Returns those that only a feature has.
    fn claim(&self, roles: &[Role], groups: &[Vec<usize>], shapes: &mut [Shape]) -> Vec<Entity> {
        // The solids with the length of the unit that they were first seen in.
        let mut taken: HashMap<u64, f64> = HashMap::new();
        let mut lost = Vec::new();
        for role in [Role::Part, Role::Unknown, Role::Feature] {
            for group in (0..groups.len()).filter(|&i| roles[i] == role).map(|i| &groups[i]) {
                let mut own = Vec::new();
                for &i in group {
                    let units = shapes[i].units;
                    shapes[i].items.retain(|&id| {
                        let e = self.file.get(id);
                        let e = e.filter(|&e| self.file.record(e).is_ok_and(|r| is_solid(r.0)));
                        // Faces and edges of a feature are those of the part.
                        let Some(e) = e else {
                            return role != Role::Feature;
                        };
                        own.push((id, units.length));
                        let other = |&l: &f64| {
                            role == Role::Unknown && units.named && l != units.length
                        };
                        let new = role == Role::Part || taken.get(&id).is_none_or(other);
                        if new && role == Role::Feature {
                            lost.push(e);
                        }
                        new
                    });
                }
                taken.extend(own);
            }
        }
        lost
    }

    /// Whether these are the triangles of a solid that the file also has exactly.
    fn repeats(&self, e: Entity) -> bool {
        let of = |e: Entity| -> Result<Option<u64>> {
            let (name, mut c) = self.file.record(e)?;
            if !solid::has_facets(name) {
                return Ok(None);
            }
            c.skip()?;
            c.skip()?;
            c.optional_reference()
        };
        of(e).is_ok_and(|x| x.is_some_and(|id| self.file.get(id).is_some()))
    }

    /// Reads the solids in some representations of one part.
    fn solids_of(
        &mut self,
        group: &[usize],
        shapes: &[Shape],
        seen: &mut HashSet<u64>,
    ) -> Vec<usize> {
        let mut out = Vec::new();
        let mut own = HashSet::new();
        let kind = |id| self.file.get(id).and_then(|e| Some(self.file.record(e).ok()?.0));
        let mut kinds = group.iter().flat_map(|&k| &shapes[k].items).filter_map(|&id| kind(id));
        let exact = kinds.any(|k| {
            is_solid(k) && !solid::has_facets(k) && k != b"SHELL_BASED_SURFACE_MODEL"
        });
        for s in group.iter().map(|&k| &shapes[k]) {
            for &id in &s.items {
                let Some(e) = self.file.get(id) else {
                    let m = format!("a shape lists #{id}, which does not exist");
                    self.warn(StepError::new(ErrorKind::Missing, 0, m));
                    continue;
                };
                let Ok((kind, _)) = self.file.record(e) else {
                    continue;
                };
                if self.repeats(e) {
                    seen.insert(id);
                } else if exact && solid::has_facets(kind) {
                    seen.insert(id);
                    let m = "this part has an exact solid, so these triangles were left out";
                    self.warn(self.file.error(e, ErrorKind::Unsupported, m));
                } else if is_solid(kind) {
                    seen.insert(id);
                    out.extend(self.solid(e, s.units).filter(|&i| own.insert(i)));
                } else if !kind.starts_with(b"AXIS2_PLACEMENT")
                    && !kind.starts_with(b"CARTESIAN_TRANSFORMATION_OPERATOR")
                    && kind != b"MAPPED_ITEM"
                    // Triangles name it, and it shows nothing by itself.
                    && kind != b"COORDINATES_LIST"
                {
                    let kind = match kind {
                        b"" => "a complex shape".into(),
                        k => String::from_utf8_lossy(k).into_owned(),
                    };
                    self.skipped.entry(kind).or_insert((0, e)).0 += 1;
                }
            }
        }
        out
    }

    /// Adds a part after all parts in it. Returns its number and the number of
    /// levels under it, or `None` when there is nothing in it.
    fn part(
        &mut self,
        name: String,
        solids: Vec<usize>,
        links: Vec<Link>,
        state: &[State],
    ) -> Option<(usize, usize)> {
        let mut children = Vec::with_capacity(links.len());
        let mut levels = 0;
        for l in links {
            match state[l.child] {
                State::Done(Some((part, under))) if under < MAX_DEPTH => {
                    levels = levels.max(under + 1);
                    children.push(Child {
                        part,
                        name: l.name,
                        motion: l.motion,
                    });
                }
                State::Done(Some((part, _))) => self.deep.push(part),
                State::Done(None) => {}
                _ => {
                    let m = format!("{ITSELF}; {LOST}");
                    self.warn(StepError::new(ErrorKind::Unsupported, 0, m));
                }
            }
        }
        if solids.is_empty() && children.is_empty() {
            return None;
        }
        self.out.parts.push(Part {
            name,
            solids,
            children,
        });
        Some((self.out.parts.len() - 1, levels))
    }

    /// The number of a solid in [`Assembly::solids`]. Reads it when nobody has
    /// asked for it before.
    fn solid(&mut self, e: Entity, units: Units) -> Option<usize> {
        let key = (
            e.id,
            units.length.to_bits() ^ units.angle.to_bits().rotate_left(1),
        );
        if let Some(known) = self.solids.get(&key) {
            return *known;
        }
        let new = self.read_solid(e, units).map(|s| {
            self.out.solids.push(s);
            self.out.solids.len() - 1
        });
        self.solids.insert(key, new);
        new
    }

    fn read_solid(&mut self, e: Entity, units: Units) -> Option<Solid> {
        if !units.named && !std::mem::replace(&mut self.unitless, true) {
            let m = "the file names no unit of length; millimetres are assumed";
            self.warn(self.file.error(e, ErrorKind::Missing, m));
        }
        let geo = self.geometry(units);
        let made = match solid::read(&geo, &mut self.slots, e) {
            Ok(x) => x,
            Err(_) if self.budget.get() == 0 => {
                self.unread += 1;
                return None;
            }
            Err(x) => {
                let kind = x.kind();
                let m = format!("solid #{} was left out: {}", e.id, x.message());
                let at = x.instance().and_then(|id| self.file.get(id)).unwrap_or(e);
                self.warn(self.file.error(at, kind, m));
                return None;
            }
        };
        for n in made.notes {
            self.warn(n);
        }
        if self.opts.check
            && let Err(m) = verify(&made.body)
        {
            let m = format!("solid #{} was left out: {m}", e.id);
            self.warn(self.file.error(e, ErrorKind::Topology, m));
            return None;
        }
        if made.off > solid::CHECK_TOL {
            // The factor makes up for the rounding of the number.
            let m = format!(
                "an edge of this solid is up to {:.1e} mm away from its faces, because the file is less exact than usual",
                1.05 * made.off
            );
            self.warn(self.file.error(e, ErrorKind::Accuracy, m));
        }
        // A vertex has a tolerance of its own, with which the solid passes the check.
        if made.gap > solid::MAX_GAP {
            let m = format!(
                "a vertex of this solid is {:.1e} mm away from the end of an edge",
                made.gap
            );
            self.warn(self.file.error(e, ErrorKind::Accuracy, m));
        }
        let name = self
            .file
            .record(e)
            .and_then(|(_, mut c)| c.string())
            .unwrap_or(b"");
        Some(Solid {
            body: Arc::new(made.body),
            name: decode_string(name),
            tolerance: made.off.max(made.gap),
        })
    }
}

/// The motion that carries placement `a` onto placement `b`.
fn between(a: &Frame, b: &Frame) -> Transform {
    if a == b {
        return Transform::IDENTITY;
    }
    Transform::to_frame(b).after(&Transform::to_frame(a).inverse())
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::primitives::sphere;

    #[test]
    fn placed_solids_share_their_body_and_stop_at_too_many_names() {
        let ball = sphere(&Frame::WORLD, 1.0);
        let mut a = Assembly::of("", [("Ball", &ball)]);
        for part in 0..5 {
            let child = |x: f64| Child {
                part,
                name: String::new(),
                motion: Transform::translate(heartwood::math::Vec3::X * x),
            };
            a.parts.push(Part {
                children: vec![child(1.0), child(2.0)],
                ..Default::default()
            });
        }
        a.roots = vec![5];
        assert_eq!(a.count(), 32);
        let all = spread(&a, Vec::new(), 128);
        assert_eq!((all.bodies.len(), all.warnings.len()), (32, 0));
        assert!(all.bodies.iter().all(|b| Arc::ptr_eq(b.original(), &a.solids[0].body)));
        let some = spread(&a, Vec::new(), 80);
        assert_eq!((some.bodies.len(), some.names.len()), (20, 20));
        let m = "the names of the placed solids are too long; the rest was left out";
        assert_eq!(some.warnings[0].message, m);
    }
}
