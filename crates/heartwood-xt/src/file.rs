//! The nodes of a file, with the numbers in their fields.

use crate::error::{ErrorKind, NodeName, Result, XtError};
use crate::layout::{BASE, Field, Layout, Lookup, Times, lookup, name_of};
use crate::scan::{Scan, place};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

/// A layout with the place of each field among the numbers of a node.
#[derive(Debug)]
struct Placed {
    layout: Layout,
    at: Vec<usize>,
}

impl Placed {
    fn new(layout: Layout) -> Placed {
        let mut next = 0usize;
        let mut at = Vec::with_capacity(layout.fields.len());
        for f in &layout.fields {
            at.push(next);
            let n = match f.times {
                Times::Fixed(n) => n as usize,
                _ => 1,
            };
            next = next.saturating_add(n.saturating_mul(Field::width(f.kind)));
        }
        Placed { layout, at }
    }
}

#[derive(Clone, Copy, Debug)]
struct Start {
    kind: u16,
    index: u32,
    /// Where it starts in the file.
    at: usize,
    /// Its numbers are those from here to the start of the next node.
    from: usize,
}

/// A parsed file. It holds all nodes, also those whose type means nothing to this
/// reader.
#[derive(Debug)]
pub struct File<'a> {
    data: &'a [u8],
    /// The bytes behind `PS`, instead of text.
    pub binary: bool,
    /// The name of the schema, such as `SCH_3000310_30000_13006`.
    pub schema: String,
    layouts: HashMap<u16, Placed>,
    nodes: Vec<Start>,
    /// All numbers of all nodes, one after the other. Letters, truth values and
    /// indices are numbers too, and what is missing is not a number.
    values: Vec<f64>,
    /// The nodes in the order of their indices, as places in `nodes`.
    order: Vec<u32>,
}

/// The header that people can read ends with a line that starts like this.
const END: &[u8] = b"**END_OF_HEADER";
/// It takes about a kilobyte.
const HEADER: usize = 1 << 20;

/// Whether bytes look like the start of a file of Parasolid.
pub fn is_xt(data: &[u8]) -> bool {
    let start = data.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(0);
    let head = &data[start..data.len().min(start + 400)];
    let has = |s: &[u8]| head.windows(s.len()).any(|w| w == s);
    (head.starts_with(b"**") && has(b"**PARASOLID"))
        || (head.first().is_some_and(|b| b"TP".contains(b)) && has(b": TRANSMIT FILE"))
}

impl<'a> File<'a> {
    pub fn parse(data: &'a [u8]) -> Result<File<'a>> {
        let head = &data[..data.len().min(HEADER)];
        let start = match head.windows(END.len()).position(|w| w == END) {
            Some(i) => {
                let line = data[i..].iter().position(|&b| b == b'\n');
                line.map_or(data.len(), |n| i + n + 1)
            }
            None => 0,
        };
        let start = start + data[start..].iter().take_while(|b| b.is_ascii_whitespace()).count();
        let wrong = |m: &str| XtError {
            place: place(data, false, start),
            ..XtError::new(ErrorKind::Syntax, m)
        };
        let (binary, skip) = match data.get(start..) {
            Some([b'T', ..]) => (false, 1),
            Some([b'P', b'S', ..]) => (true, 2),
            Some([b'B', ..]) => {
                let m = "this binary file is in the form of one kind of machine; only the neutral one is supported";
                return Err(XtError { kind: ErrorKind::Unsupported, ..wrong(m) });
            }
            _ => return Err(wrong("this is not a file of Parasolid")),
        };
        let mut s = Scan::new(data, start + skip, binary);
        let n = s.int()?;
        let about = s.letters(n)?;
        if !about.starts_with(b": TRANSMIT FILE") {
            return Err(s.error("this is not a file with parts in it"));
        }
        let n = s.int()?;
        let schema = String::from_utf8_lossy(&s.letters(n)?).into_owned();
        // SCH_<modeller>_<schema>, and _13006 when the differences to that one
        // are in the file.
        let mut parts = schema.split('_').skip(2);
        let number = parts.next().and_then(|v| v.parse::<u32>().ok());
        let version = number.ok_or_else(|| s.error(format!("{schema:?} is no schema")))?;
        let carried = match parts.next().map(str::parse::<u32>) {
            None => false,
            Some(Ok(BASE)) => true,
            Some(_) => {
                let m = format!("the schema {schema} has a base that this reader does not know");
                return Err(XtError { kind: ErrorKind::Unsupported, ..s.error(m) });
            }
        };
        if carried {
            // The largest number of a type.
            s.short()?;
        }
        let user = s.int()?;
        if !(0..=16).contains(&user) {
            return Err(s.error("the size of the user fields makes no sense"));
        }
        let mut file = File {
            data,
            binary,
            schema,
            layouts: HashMap::new(),
            nodes: Vec::new(),
            values: Vec::with_capacity(s.left() / 4),
            order: Vec::new(),
        };
        while file.node_from(&mut s, version, carried, user)? {}
        file.sort(&s)?;
        Ok(file)
    }

    /// Reads one node. Returns false for the one that ends the file.
    fn node_from(&mut self, s: &mut Scan, version: u32, carried: bool, user: i64) -> Result<bool> {
        let at = s.pos;
        let kind = s.short()?;
        if kind == 1 {
            // The last node is a one and a zero. A file that was cut off can end with
            // the first digit of a larger number.
            return match s.pointer()? {
                0 => Ok(false),
                _ => Err(s.error("the file does not end the way it should")),
            };
        }
        let kind = u16::try_from(kind).map_err(|_| s.error("this is no type of a node"))?;
        let layout = match self.layouts.entry(kind) {
            Entry::Occupied(l) => l.into_mut(),
            Entry::Vacant(l) => l.insert(Placed::new(match carried {
                true => carried_layout(s, kind)?,
                false => known_layout(s, kind, version)?,
            })),
        };
        let layout = &layout.layout;
        let count = if layout.varies() { s.int()? } else { 0 };
        if count < 0 || count as usize > s.left() {
            return Err(s.error("a list is longer than the file"));
        }
        let index = s.pointer()?;
        let from = self.values.len();
        for f in &layout.fields {
            let n = match f.times {
                Times::Once => 1,
                Times::Fixed(n) => n as usize,
                Times::Any => count as usize,
            };
            for _ in 0..n {
                read_value(s, f.kind, &mut self.values).map_err(|mut e| {
                    e.node.get_or_insert(Box::new(NodeName { kind: layout.name.clone(), index }));
                    e
                })?;
            }
        }
        if user > 0 {
            let Some(shown) = shown(kind) else {
                let m = "whether nodes of this type have user fields is not known";
                return Err(XtError { kind: ErrorKind::Unsupported, ..s.error(m) });
            };
            for _ in 0..if shown { user } else { 0 } {
                s.int()?;
            }
        }
        self.nodes.push(Start { kind, index, at, from });
        Ok(true)
    }

    fn sort(&mut self, s: &Scan) -> Result<()> {
        if self.nodes.len() > u32::MAX as usize {
            return Err(XtError::new(ErrorKind::Unsupported, "the file has too many nodes"));
        }
        let mut order: Vec<u32> = (0..self.nodes.len() as u32).collect();
        order.sort_unstable_by_key(|&i| (self.nodes[i as usize].index, i));
        for w in order.windows(2) {
            let (a, b) = (self.nodes[w[0] as usize], self.nodes[w[1] as usize]);
            if a.index == b.index {
                let m = format!("two nodes have the number {}", b.index);
                return Err(s.locate(XtError::new(ErrorKind::Value, m), b.at));
            }
        }
        self.order = order;
        Ok(())
    }

    /// All nodes, in the order of the file.
    pub fn nodes(&self) -> impl Iterator<Item = Node<'_>> {
        (0..self.nodes.len()).map(|i| Node { file: self, i })
    }

    /// The node with this index.
    pub fn get(&self, index: u32) -> Option<Node<'_>> {
        let key = |&i: &u32| self.nodes[i as usize].index;
        let i = self.order.binary_search_by_key(&index, key).ok()?;
        Some(Node { file: self, i: self.order[i] as usize })
    }

    /// How many bytes the file has.
    pub fn size(&self) -> usize {
        self.data.len()
    }

    /// Gives errors about nodes their place in the file. One walk over the text
    /// does for all of them.
    pub(crate) fn locate(&self, errors: &mut [XtError]) {
        use crate::error::Place;
        let mut todo: Vec<(usize, &mut XtError)> = Vec::new();
        for e in errors {
            let at = e.node.as_ref().and_then(|n| self.get(n.index)).map(|n| self.nodes[n.i].at);
            if let (Place::File, Some(at)) = (e.place, at) {
                todo.push((at, e));
            }
        }
        todo.sort_by_key(|t| t.0);
        let (mut from, mut line) = (0, 1);
        for (at, e) in todo {
            line += self.data[from..at].iter().filter(|&&b| b == b'\n').count();
            from = at;
            e.place = if self.binary { Place::Byte(at) } else { Place::Line(line) };
        }
    }
}

/// Whether Parasolid shows nodes of a type to its users. Only these have user fields.
/// Types that came after the published reference are not known.
fn shown(kind: u16) -> Option<bool> {
    match kind {
        10..=19
        | 29..=32
        | 38
        | 50..=54
        | 56
        | 60
        | 67
        | 68
        | 70
        | 80
        | 81
        | 90
        | 100
        | 120
        | 124
        | 130
        | 133
        | 134
        | 137 => Some(true),
        40
        | 41
        | 45
        | 59
        | 74
        | 79
        | 82..=89
        | 91
        | 98
        | 99
        | 101
        | 102
        | 121
        | 122
        | 125..=128
        | 135
        | 136 => Some(false),
        _ => None,
    }
}

fn read_value(s: &mut Scan, kind: u8, out: &mut Vec<f64>) -> Result<()> {
    match kind {
        b'p' => out.push(s.pointer()? as f64),
        b'd' => out.push(s.int()? as f64),
        b'n' => out.push(s.short()? as f64),
        b'u' => out.push(s.byte()? as f64),
        b'w' => out.push(s.wide()? as f64),
        b'c' => out.push(s.char()? as f64),
        b'l' => out.push(s.logical()? as u8 as f64),
        b'f' => out.push(s.real()?),
        b'i' => out.extend([s.real()?, s.real()?]),
        b'v' | b'h' => out.extend(s.vector()?),
        b'b' => {
            for _ in 0..6 {
                out.push(s.real()?);
            }
        }
        _ => return Err(s.error("the schema has a type of value that does not exist")),
    }
    Ok(())
}

fn known_layout(s: &Scan, kind: u16, version: u32) -> Result<Layout> {
    let m = match lookup(kind, version) {
        Lookup::Found(l) => return Ok(l),
        Lookup::Unknown => {
            format!(
                "nodes of type {kind} are not known in version {version} of the schema, and the file does not describe them"
            )
        }
        Lookup::Between => {
            let name = name_of(kind).unwrap_or("this type");
            format!(
                "how version {version} of the schema stores {name} is not known, and the file does not say"
            )
        }
    };
    Err(XtError { kind: ErrorKind::Unsupported, ..s.error(m) })
}

/// Reads how the layout of a type differs from that in the base schema, or the
/// whole layout of a new type.
fn carried_layout(s: &mut Scan, kind: u16) -> Result<Layout> {
    let base = match lookup(kind, BASE) {
        Lookup::Found(l) => Some(l),
        _ => None,
    };
    let count = s.byte()?;
    let unknown = |s: &Scan| {
        let m = format!("nodes of type {kind} are not known, and the file does not describe them");
        XtError { kind: ErrorKind::Unsupported, ..s.error(m) }
    };
    if count == 255 {
        return base.ok_or_else(|| unknown(s));
    }
    if !s.at_instruction() {
        // A type that the base schema does not have.
        let n = s.byte()?;
        let name = String::from_utf8_lossy(&s.letters(n)?).into_owned();
        let n = s.byte()?;
        s.letters(n)?;
        let fields = (0..count).map(|_| new_field(s)).collect::<Result<Vec<_>>>()?;
        return whole(s, Layout { name, fields }, count);
    }
    let base = base.ok_or_else(|| unknown(s))?;
    let mut old = base.fields.into_iter();
    let mut fields = Vec::new();
    loop {
        match s.char()? {
            b'C' => match old.next() {
                Some(f) => fields.push(f),
                None => return Err(s.error("the schema copies a field that does not exist")),
            },
            b'D' => {
                if old.next().is_none() {
                    return Err(s.error("the schema takes away a field that does not exist"));
                }
            }
            b'I' | b'A' => fields.push(new_field(s)?),
            b'Z' => break,
            c => return Err(s.error(format!("{:?} does not change a schema", c as char))),
        }
    }
    whole(s, Layout { name: base.name, fields }, count)
}

fn new_field(s: &mut Scan) -> Result<Field> {
    let n = s.byte()?;
    let name = String::from_utf8_lossy(&s.letters(n)?).into_owned();
    // The class of nodes that a pointer may lead to.
    let class = s.short()?;
    let times = match s.pointer()? {
        0 => Times::Once,
        1 => Times::Any,
        n => Times::Fixed(n),
    };
    let kind = if class != 0 {
        b'p'
    } else {
        let n = s.byte()?;
        match s.letters(n)?[..] {
            [k] => k,
            _ => return Err(s.error("a field has a type that does not exist")),
        }
    };
    // Only a list says whether its values are written. Other fields that are not
    // written do not appear in the schema of a file.
    if times == Times::Any && !s.logical()? {
        let m = format!("the values of the list {name} are left out of the file");
        return Err(XtError { kind: ErrorKind::Unsupported, ..s.error(m) });
    }
    Ok(Field { name, kind, times })
}

fn whole(s: &Scan, l: Layout, count: i64) -> Result<Layout> {
    if l.fields.len() as i64 != count {
        return Err(s.error(format!("the schema of {} has the wrong number of fields", l.name)));
    }
    let last = l.fields.len().saturating_sub(1);
    if l.fields[..last].iter().any(|f| f.times == Times::Any) {
        return Err(s.error(format!("a list in {} is not the last field", l.name)));
    }
    Ok(l)
}

/// A node of a file. A field that this version of the schema does not have reads
/// as missing.
#[derive(Clone, Copy)]
pub struct Node<'f> {
    file: &'f File<'f>,
    i: usize,
}

impl<'f> Node<'f> {
    fn entry(&self) -> Start {
        self.file.nodes[self.i]
    }
    pub fn file(&self) -> &'f File<'f> {
        self.file
    }
    /// The number of its type.
    pub fn kind(&self) -> u16 {
        self.entry().kind
    }
    pub fn index(&self) -> u32 {
        self.entry().index
    }
    pub fn name(&self) -> &'f str {
        &self.file.layouts[&self.kind()].layout.name
    }
    /// How errors call it.
    pub fn label(&self) -> NodeName {
        NodeName { kind: self.name().into(), index: self.index() }
    }

    /// All numbers of a field. Vectors take three each.
    pub fn list(&self, field: &str) -> &'f [f64] {
        let l = &self.file.layouts[&self.kind()];
        let Some(i) = l.layout.fields.iter().position(|f| f.name == field) else {
            return &[];
        };
        let from = self.entry().from;
        let to = self.file.nodes.get(self.i + 1).map_or(self.file.values.len(), |n| n.from);
        let at = from + l.at[i];
        let end = l.at.get(i + 1).map_or(to, |n| from + n);
        self.file.values.get(at..end).unwrap_or(&[])
    }

    /// All fields with their numbers.
    pub fn fields(&self) -> impl Iterator<Item = (&'f str, &'f [f64])> {
        let node = *self;
        let l = &self.file.layouts[&self.kind()].layout;
        l.fields.iter().map(move |f| (&f.name[..], node.list(&f.name)))
    }

    pub fn has(&self, field: &str) -> bool {
        self.file.layouts[&self.kind()].layout.fields.iter().any(|f| f.name == field)
    }

    /// A number, unless it is missing.
    pub fn real(&self, field: &str) -> Option<f64> {
        self.list(field).first().copied().filter(|x| !x.is_nan())
    }
    /// A whole number, or 0.
    pub fn int(&self, field: &str) -> i64 {
        self.real(field).unwrap_or(0.0) as i64
    }
    /// The index of another node, or 0.
    pub fn pointer(&self, field: &str) -> u32 {
        self.real(field).unwrap_or(0.0) as u32
    }
    /// A letter, or 0.
    pub fn letter(&self, field: &str) -> u8 {
        self.real(field).unwrap_or(0.0) as u8
    }
    pub fn logical(&self, field: &str) -> bool {
        self.real(field) == Some(1.0)
    }
    pub fn vector(&self, field: &str) -> Option<[f64; 3]> {
        let v = self.list(field).first_chunk::<3>()?;
        v.iter().all(|x| !x.is_nan()).then_some(*v)
    }

    /// The node that a field leads to.
    pub fn follow(&self, field: &str) -> Option<Node<'f>> {
        self.file.get(self.pointer(field))
    }

    pub(crate) fn error(&self, kind: ErrorKind, m: impl Into<String>) -> XtError {
        XtError { node: Some(Box::new(self.label())), ..XtError::new(kind, m) }
    }

    /// The node that a field has to lead to.
    pub(crate) fn need(&self, field: &str) -> Result<Node<'f>> {
        self.need_at(field, 0)
    }
    /// The same for a list of pointers.
    pub(crate) fn need_at(&self, field: &str, i: usize) -> Result<Node<'f>> {
        let p = self.list(field).get(i).copied().unwrap_or(0.0) as u32;
        self.file.get(p).ok_or_else(|| {
            let m = match p {
                0 => format!("it has no {field}"),
                p => format!("its {field} is node {p}, which does not exist"),
            };
            self.error(ErrorKind::Missing, m)
        })
    }
    pub(crate) fn need_real(&self, field: &str) -> Result<f64> {
        self.real(field)
            .ok_or_else(|| self.error(ErrorKind::Missing, format!("its {field} is missing")))
    }
}
