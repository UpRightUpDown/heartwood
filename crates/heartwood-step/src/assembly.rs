//! From a file to bodies: units, products, and where each solid is placed.

use crate::error::{ErrorKind, StepError, Warning};
use crate::geometry::Geometry;
use crate::part21::{Entity, File, Result, decode_string};
use crate::solid::{self, Slots};
use crate::verify::verify;
use heartwood::Body;
use heartwood::math::{Frame, Transform};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a file holds.
#[derive(Debug, Default)]
pub struct Import {
    /// One body for each solid, placed where the assembly puts it. Lengths are
    /// millimetres. A solid with hollows is one body.
    pub bodies: Vec<Body>,
    /// For each body the name of its solid, or else of its product.
    pub names: Vec<String>,
    /// For each body the largest distance between an edge and one of its faces,
    /// in millimetres. It is zero up to rounding unless a file is not exact
    /// where two free-form faces touch.
    pub tolerances: Vec<f64>,
    /// Everything that was left out or looks wrong.
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Copy, Debug)]
pub struct ReadOptions {
    /// Run the kernel's checker on every body and report what it finds.
    pub check: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        ReadOptions { check: true }
    }
}

/// Placed parts beyond this number are left out, with a warning. A short file
/// can ask for billions of copies.
const MAX_PARTS: usize = 1 << 18;
const MAX_DEPTH: usize = 64;
/// Nobody reads more warnings than this.
const MAX_WARNINGS: usize = 1000;

/// Reads all solids of a STEP file.
///
/// Fails only when the text is not a STEP file or breaks its syntax. A solid
/// that cannot be read becomes a warning, and the others are still returned.
pub fn read(text: &[u8]) -> std::result::Result<Import, StepError> {
    read_with(text, &ReadOptions::default())
}

pub fn read_with(text: &[u8], opts: &ReadOptions) -> std::result::Result<Import, StepError> {
    let file = File::parse(text)?;
    let mut r = Reader {
        file: &file,
        opts: *opts,
        slots: Slots::new(file.entities().len()),
        units: HashMap::new(),
        solids: HashMap::new(),
        out: Import::default(),
        problems: Vec::new(),
        quiet: 0,
        skipped: BTreeMap::new(),
        unitless: false,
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
    let (mut out, mut problems) = (r.out, r.problems);
    StepError::locate_all(&mut problems, file.text());
    out.warnings = problems.into_iter().map(Warning::from).collect();
    if r.quiet > 0 {
        let m = format!("{} more warnings were left out", r.quiet);
        let e = StepError::new(ErrorKind::Unsupported, 0, m).locate(&[]);
        out.warnings.push(e.into());
    }
    Ok(out)
}

/// Units of one representation.
#[derive(Clone, Copy)]
struct Units {
    length: f64,
    angle: f64,
    /// The file names a unit of length.
    named: bool,
}

const MILLIMETRES: Units = Units {
    length: 1.0,
    angle: 1.0,
    named: false,
};

/// Added to what is wrong with a placement.
const LEFT: &str = "the parts under it are left where they were drawn";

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
}

/// A solid before it is placed.
struct Part {
    body: Body,
    name: String,
    off: f64,
}

struct Reader<'f, 'a> {
    file: &'f File<'a>,
    opts: ReadOptions,
    slots: Slots,
    units: HashMap<u64, Units>,
    /// The solids read so far, by instance and unit.
    solids: HashMap<(u64, u64), Option<Part>>,
    out: Import,
    problems: Vec<StepError>,
    /// Number of problems that nobody hears about.
    quiet: usize,
    /// Kinds of shapes that were left out: number and first instance.
    skipped: BTreeMap<String, (usize, Entity)>,
    /// A warning has been given about a unit that the file does not name.
    unitless: bool,
}

fn is_solid(name: &[u8]) -> bool {
    matches!(
        name,
        b"MANIFOLD_SOLID_BREP"
            | b"BREP_WITH_VOIDS"
            | b"FACETED_BREP"
            | b"SHELL_BASED_SURFACE_MODEL"
    )
}

/// Follows links between groups of representations that mean the same thing.
fn find(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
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
        for &e in self.file.entities() {
            let Ok((name, _)) = self.file.record(e) else {
                continue;
            };
            match name {
                n if is_solid(n) => solids.push(e),
                b"SHAPE_REPRESENTATION_RELATIONSHIP" | b"REPRESENTATION_RELATIONSHIP" => {
                    relations.push(e)
                }
                b"SHAPE_DEFINITION_REPRESENTATION" => definitions.push(e),
                b"CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" => uses.push(e),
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
        // The representation of each product definition, and the pair of
        // assembly and part behind each placement.
        let mut by_product: HashMap<u64, usize> = HashMap::new();
        for &e in &definitions {
            if let Ok((id, shape)) = self.definition(e)
                && let Some(&i) = by_id.get(&shape)
            {
                by_product.entry(id).or_insert(i);
            }
        }
        let mut pairs: HashMap<u64, (usize, usize)> = HashMap::new();
        for e in uses {
            if let Ok((relation, assembly, part)) = self.usage(e)
                && let (Some(&a), Some(&p)) = (by_product.get(&assembly), by_product.get(&part))
            {
                pairs.insert(relation, (find(&mut up, a), find(&mut up, p)));
            }
        }
        for (e, one, two, t) in placed {
            // The first representation is the part and the second the assembly,
            // unless the product structure says otherwise.
            let order = (find(&mut up, one), find(&mut up, two));
            let turned = pairs.get(&e.id) == Some(&order);
            match self.placed(t, one, two, turned, &shapes) {
                Ok(l) => links.push(l),
                Err(x) => self.warn(x.entity(e.id).and(LEFT)),
            }
        }
        for i in 0..shapes.len() {
            for id in shapes[i].items.clone() {
                match self.mapped(id, i, &by_id, &shapes) {
                    Ok(Some(l)) => links.push(l),
                    Ok(None) => {}
                    Err(x) => self.warn(x.entity(id).and(LEFT)),
                }
            }
        }
        let mut names: HashMap<usize, String> = HashMap::new();
        for e in definitions {
            if let Ok((id, name)) = self.product_name(e)
                && let Some(&i) = by_id.get(&id)
            {
                names.entry(find(&mut up, i)).or_insert(name);
            }
        }
        let n = shapes.len();
        let mut parts: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut children: Vec<Vec<(usize, Transform)>> = vec![Vec::new(); n];
        let mut is_child = vec![false; n];
        for i in 0..n {
            parts[find(&mut up, i)].push(i);
        }
        for l in links {
            let (p, c) = (find(&mut up, l.parent), find(&mut up, l.child));
            if p != c {
                children[p].push((c, l.motion));
                is_child[c] = true;
            }
        }
        let mut seen = HashSet::new();
        let visits = MAX_PARTS;
        let mut tree = Tree {
            parts,
            children,
            names,
            shapes,
            seen: &mut seen,
            path: Vec::new(),
            visits,
        };
        for i in 0..n {
            if !tree.parts[i].is_empty() && !is_child[i] {
                self.place(&mut tree, i, &Transform::IDENTITY);
            }
        }
        if tree.visits == 0 {
            let m = "the assembly places too many parts; the rest was left out";
            self.warn(StepError::new(ErrorKind::Unsupported, 0, m));
        }
        // Solids in a circle of parts, or in no representation at all.
        let units = tree.shapes.first().map_or(MILLIMETRES, |s| s.units);
        solids.retain(|e| !seen.contains(&e.id));
        if units.named && let Some(&e) = solids.first() {
            let m = match solids.len() {
                1 => "1 solid is in no representation".into(),
                n => format!("{n} solids are in no representation"),
            };
            let m = m + ", so its units are not known; those of the first one are assumed";
            self.warn(self.file.error(e, ErrorKind::Missing, m));
        }
        for e in solids {
            self.add(e, units, &Transform::IDENTITY, "");
        }
        for (name, (n, e)) in std::mem::take(&mut self.skipped) {
            let m = format!("{name} is not supported and was left out ({n} times)");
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
        let Some(mut c) = self.file.part(e, b"GLOBAL_UNIT_ASSIGNED_CONTEXT")? else {
            return Ok(out);
        };
        c.open()?;
        while c.more() {
            let u = self.get(c.reference()?)?;
            let is = |n: &[u8]| self.file.part(u, n).map(|p| p.is_some());
            if is(b"LENGTH_UNIT")? {
                out.length = 1000.0 * self.unit(u, 0)?;
                out.named = true;
            } else if is(b"PLANE_ANGLE_UNIT")? {
                out.angle = self.unit(u, 0)?;
            }
        }
        Ok(out)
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
                return Err(self
                    .file
                    .error(m, ErrorKind::Type, "expected a measure with a unit"));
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
        Geometry::new(self.file, units.length, units.angle)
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
        let (Some(&one), Some(&two)) = (by_id.get(&c.reference()?), by_id.get(&c.reference()?))
        else {
            return Ok(None);
        };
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
                }
            } else {
                Link {
                    parent: two,
                    child: one,
                    motion,
                }
            });
        }
        if name != b"ITEM_DEFINED_TRANSFORMATION" {
            let m = "only ITEM_DEFINED_TRANSFORMATION is supported as a placement";
            return Err(self.file.error(t, ErrorKind::Unsupported, m));
        }
        c.skip()?;
        c.skip()?;
        let (mut a, mut b) = (c.reference()?, c.reference()?);
        // Some systems name the two placements the wrong way round.
        let has = |s: usize, id: u64| shapes[s].items.contains(&id);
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
            }
        } else {
            Link {
                parent: two,
                child: one,
                motion: between(&a, &b),
            }
        })
    }

    /// The product definition and the representation that a
    /// `SHAPE_DEFINITION_REPRESENTATION` ties together.
    fn definition(&self, e: Entity) -> Result<(u64, u64)> {
        let (_, mut c) = self.file.record(e)?;
        let (property, shape) = (self.get(c.reference()?)?, c.reference()?);
        let (_, mut c) = self.file.record(property)?;
        c.skip()?;
        c.skip()?;
        Ok((c.reference()?, shape))
    }

    /// Relationship, assembly and part of a placement in the product structure.
    fn usage(&self, e: Entity) -> Result<(u64, u64, u64)> {
        let (_, mut c) = self.file.record(e)?;
        let (relation, property) = (c.reference()?, self.get(c.reference()?)?);
        let (_, mut c) = self.file.record(property)?;
        c.skip()?;
        c.skip()?;
        let (_, mut c) = self.file.record(self.get(c.reference()?)?)?;
        for _ in 0..3 {
            c.skip()?;
        }
        Ok((relation, c.reference()?, c.reference()?))
    }

    /// A `MAPPED_ITEM`: a copy of another representation.
    fn mapped(
        &self,
        id: u64,
        parent: usize,
        by_id: &HashMap<u64, usize>,
        shapes: &[Shape],
    ) -> Result<Option<Link>> {
        let Some(e) = self.file.get(id) else {
            return Ok(None);
        };
        let (name, mut c) = self.file.record(e)?;
        if name != b"MAPPED_ITEM" {
            return Ok(None);
        }
        c.skip()?;
        let (map, target) = (self.get(c.reference()?)?, c.reference()?);
        let (name, mut c) = self.file.record(map)?;
        if name != b"REPRESENTATION_MAP" {
            return Err(self
                .file
                .error(map, ErrorKind::Type, "expected a REPRESENTATION_MAP"));
        }
        let (origin, shape) = (c.reference()?, c.reference()?);
        let Some(&child) = by_id.get(&shape) else {
            return Err(self.file.error(
                map,
                ErrorKind::Missing,
                "the mapped shape does not exist",
            ));
        };
        let a = self.geometry(shapes[child].units).placement(origin)?;
        let to = self.geometry(shapes[parent].units);
        let motion = match to.operator(target)? {
            Some(t) if a == Frame::WORLD => t,
            Some(t) => t.after(&Transform::to_frame(&a).inverse()),
            None => between(&a, &to.placement(target)?),
        };
        Ok(Some(Link {
            parent,
            child,
            motion,
        }))
    }

    /// Representation and product name behind a
    /// `SHAPE_DEFINITION_REPRESENTATION`.
    fn product_name(&self, e: Entity) -> Result<(u64, String)> {
        let (_, mut c) = self.file.record(e)?;
        let (mut id, shape) = (c.reference()?, c.reference()?);
        // Property, definition and formation each lead to the next one.
        for _ in 0..4 {
            let e = self.get(id)?;
            let (name, mut c) = self.file.record(e)?;
            if name == b"PRODUCT" {
                let short = decode_string(c.string()?);
                let long = decode_string(c.string()?);
                return Ok((shape, if long.is_empty() { short } else { long }));
            }
            c.skip()?;
            c.skip()?;
            id = c.reference()?;
        }
        Err(self
            .file
            .error(e, ErrorKind::Type, "no product behind this shape"))
    }

    /// Adds the solids of a part and of all parts in it.
    fn place(&mut self, tree: &mut Tree, i: usize, motion: &Transform) {
        if tree.path.contains(&i) || tree.path.len() > MAX_DEPTH || tree.visits == 0 {
            return;
        }
        tree.visits -= 1;
        tree.path.push(i);
        let name = tree.names.get(&i).cloned().unwrap_or_default();
        for k in tree.parts[i].clone() {
            let units = tree.shapes[k].units;
            for id in tree.shapes[k].items.clone() {
                let Some(e) = self.file.get(id) else {
                    let m = format!("a shape lists #{id}, which does not exist");
                    self.warn(StepError::new(ErrorKind::Missing, 0, m));
                    continue;
                };
                let Ok((kind, _)) = self.file.record(e) else {
                    continue;
                };
                if is_solid(kind) {
                    tree.seen.insert(id);
                    self.add(e, units, motion, &name);
                } else if !kind.starts_with(b"AXIS2_PLACEMENT") && kind != b"MAPPED_ITEM" {
                    let kind = match kind {
                        b"" => "a complex shape".into(),
                        k => String::from_utf8_lossy(k).into_owned(),
                    };
                    self.skipped.entry(kind).or_insert((0, e)).0 += 1;
                }
            }
        }
        for k in 0..tree.children[i].len() {
            let (c, m) = tree.children[i][k];
            self.place(tree, c, &motion.after(&m));
        }
        tree.path.pop();
    }

    fn add(&mut self, e: Entity, units: Units, motion: &Transform, product: &str) {
        let key = (
            e.id,
            units.length.to_bits() ^ units.angle.to_bits().rotate_left(1),
        );
        if !self.solids.contains_key(&key) {
            let got = self.solid(e, units);
            self.solids.insert(key, got);
        }
        let Some(Some(Part { body, name, off })) = self.solids.get(&key) else {
            return;
        };
        let still = *motion == Transform::IDENTITY;
        self.out.tolerances.push(off * motion.scale);
        self.out.bodies.push(if still {
            body.clone()
        } else {
            body.transformed(motion)
        });
        self.out.names.push(if name.is_empty() {
            product.into()
        } else {
            name.clone()
        });
    }

    fn solid(&mut self, e: Entity, units: Units) -> Option<Part> {
        if !units.named && !std::mem::replace(&mut self.unitless, true) {
            let m = "the file names no unit of length; millimetres are assumed";
            self.warn(self.file.error(e, ErrorKind::Missing, m));
        }
        let geo = self.geometry(units);
        let made = match solid::read(&geo, &mut self.slots, e) {
            Ok(x) => x,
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
            && let Err(m) = verify(&made.body, made.off)
        {
            self.warn(self.file.error(e, ErrorKind::Topology, m));
        }
        let name = self
            .file
            .record(e)
            .and_then(|(_, mut c)| c.string())
            .unwrap_or(b"");
        Some(Part {
            body: made.body,
            name: decode_string(name),
            off: made.off,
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

struct Tree<'s> {
    /// For each part, the representations that describe it.
    parts: Vec<Vec<usize>>,
    children: Vec<Vec<(usize, Transform)>>,
    names: HashMap<usize, String>,
    shapes: Vec<Shape>,
    seen: &'s mut HashSet<u64>,
    path: Vec<usize>,
    /// Parts that may still be placed.
    visits: usize,
}
