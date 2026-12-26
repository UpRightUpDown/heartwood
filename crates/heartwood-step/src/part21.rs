//! The exchange structure of ISO 10303-21: instances, names and parameters.
//!
//! [`File::parse`] walks over the text once and notes where each instance
//! starts. Parameters are read straight from the text when somebody asks for
//! them, so nothing is copied and instances that nobody needs cost nothing.

use crate::names::long;
use crate::error::{ErrorKind, StepError};
use crate::number::parse_real;

pub type Result<T> = std::result::Result<T, StepError>;

const NONE: u32 = u32::MAX;

/// One line `#id = NAME(...)` of the DATA section.
#[derive(Clone, Copy, Debug)]
pub struct Entity {
    pub id: u64,
    /// Offset of the name, or of the bracket that opens a complex instance.
    pub(crate) at: usize,
}

/// A parsed file. Borrows the text.
#[derive(Debug)]
pub struct File<'a> {
    text: &'a [u8],
    entities: Vec<Entity>,
    index: Index,
    /// Ids that appear more than once. The first instance counts.
    pub(crate) duplicates: Vec<u32>,
    header: Vec<Entity>,
}

#[derive(Debug)]
enum Index {
    /// Position of each id in the entity list.
    Dense(Vec<u32>),
    /// Pairs of id and position sorted by id, for files with sparse ids.
    Sorted(Vec<(u64, u32)>),
}

/// Bytes at which [`Cursor::skip_record`] has to stop and look.
const STOP: [bool; 256] = {
    let mut t = [false; 256];
    t[b';' as usize] = true;
    t[b'\'' as usize] = true;
    t[b'"' as usize] = true;
    t[b'/' as usize] = true;
    t
};

impl<'a> File<'a> {
    pub fn parse(text: &'a [u8]) -> Result<File<'a>> {
        Self::parse_inner(text).map_err(|e| e.locate(text))
    }

    fn parse_inner(text: &'a [u8]) -> Result<File<'a>> {
        let mut c = Cursor { text, pos: 0 };
        if text.starts_with(&[0xef, 0xbb, 0xbf]) {
            c.pos = 3;
        }
        c.space();
        if !text[c.pos..].starts_with(b"ISO-10303-21") {
            return Err(c.error("this is not a STEP file: it does not start with ISO-10303-21"));
        }
        c.skip_record()?;
        let mut file = File {
            text,
            entities: Vec::with_capacity(text.len() / 48),
            index: Index::Dense(Vec::new()),
            duplicates: Vec::new(),
            header: Vec::new(),
        };
        let (mut seen_data, mut max) = (false, 0);
        loop {
            c.space();
            if c.pos >= text.len() {
                break;
            }
            let from = c.pos;
            let name = c.word();
            match name {
                b"HEADER" => {
                    c.skip_record()?;
                    loop {
                        c.space();
                        let at = c.pos;
                        let name = c.word();
                        if name.is_empty() {
                            return Err(
                                c.error("expected an entry of the HEADER section or ENDSEC")
                            );
                        }
                        c.skip_record()?;
                        if name == b"ENDSEC" {
                            break;
                        }
                        file.header.push(Entity { id: 0, at });
                    }
                }
                b"DATA" => {
                    seen_data = true;
                    c.skip_record()?;
                    max = max.max(file.data(&mut c)?);
                }
                // The word stops at the first dash of END-ISO-10303-21.
                b"END" => break,
                b"" => return Err(c.error("expected a section")),
                _ => {
                    // ANCHOR, REFERENCE and SIGNATURE hold nothing of use here.
                    c.pos = from;
                    loop {
                        c.space();
                        let name = c.word();
                        c.skip_record()?;
                        if name == b"ENDSEC" {
                            break;
                        }
                    }
                }
            }
        }
        if !seen_data {
            return Err(c.error("the file has no DATA section"));
        }
        file.build_index(max);
        Ok(file)
    }

    /// Reads instances up to ENDSEC and returns the largest id.
    fn data(&mut self, c: &mut Cursor<'a>) -> Result<u64> {
        let mut max = 0;
        loop {
            c.space();
            match c.byte() {
                b'#' => {
                    c.pos += 1;
                    let id = c.digits()?;
                    c.space();
                    if c.byte() != b'=' {
                        return Err(c.error(format!("expected = after #{id}")));
                    }
                    c.pos += 1;
                    c.space();
                    let at = c.pos;
                    if c.byte() != b'(' && !is_word(c.byte()) {
                        return Err(c.error("expected the name of an entity").entity(id));
                    }
                    c.skip_record().map_err(|e| e.entity(id))?;
                    if self.entities.len() >= NONE as usize {
                        return Err(c.error("the file has too many instances"));
                    }
                    max = max.max(id);
                    self.entities.push(Entity { id, at });
                }
                0 if c.pos >= self.text.len() => {
                    return Err(c.error("the file ends inside the DATA section"));
                }
                _ => {
                    if c.word() == b"ENDSEC" {
                        c.skip_record()?;
                        return Ok(max);
                    }
                    return Err(c.error("expected an instance such as #1=... or ENDSEC"));
                }
            }
        }
    }

    fn build_index(&mut self, max: u64) {
        let n = self.entities.len();
        if max <= 4 * n as u64 + 1024 {
            let mut table = vec![NONE; max as usize + 1];
            for (i, e) in self.entities.iter().enumerate() {
                let slot = &mut table[e.id as usize];
                if *slot == NONE {
                    *slot = i as u32;
                } else {
                    self.duplicates.push(i as u32);
                }
            }
            self.index = Index::Dense(table);
        } else {
            let mut table: Vec<(u64, u32)> = self
                .entities
                .iter()
                .enumerate()
                .map(|(i, e)| (e.id, i as u32))
                .collect();
            table.sort_unstable();
            table.dedup_by(|b, a| {
                let same = a.0 == b.0;
                if same {
                    self.duplicates.push(b.1);
                }
                same
            });
            self.index = Index::Sorted(table);
        }
    }

    /// A file without a text that has nothing but these numbers, for solids that
    /// come from elsewhere.
    pub(crate) fn bare(mut ids: Vec<u64>) -> File<'static> {
        ids.sort_unstable();
        ids.dedup();
        let index = ids.iter().enumerate().map(|(i, &id)| (id, i as u32)).collect();
        File {
            text: &[],
            entities: ids.into_iter().map(|id| Entity { id, at: 0 }).collect(),
            index: Index::Sorted(index),
            duplicates: Vec::new(),
            header: Vec::new(),
        }
    }

    pub fn text(&self) -> &'a [u8] {
        self.text
    }
    /// All instances, in the order of the file.
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }
    /// Position of an id in [`File::entities`].
    #[inline]
    pub fn position(&self, id: u64) -> Option<usize> {
        let i = match &self.index {
            Index::Dense(t) => *t.get(usize::try_from(id).ok()?)?,
            Index::Sorted(t) => t[t.binary_search_by_key(&id, |x| x.0).ok()?].1,
        };
        (i != NONE).then_some(i as usize)
    }
    /// The instance with this id.
    #[inline]
    pub fn get(&self, id: u64) -> Option<Entity> {
        self.position(id).map(|i| self.entities[i])
    }
    /// The parameters of an entry of the HEADER section, such as
    /// `FILE_SCHEMA`.
    pub fn header(&self, name: &str) -> Option<Cursor<'a>> {
        self.header.iter().find_map(|e| {
            let (n, c) = self.record(*e).ok()?;
            (n == name.as_bytes()).then_some(c)
        })
    }

    /// Name and parameters of an instance, and the long name if it is written with the
    /// short one. The name of a complex instance is empty, and the cursor then stands on
    /// its first part.
    #[inline]
    pub fn record(&self, e: Entity) -> Result<(&'a [u8], Cursor<'a>)> {
        let mut c = Cursor {
            text: self.text,
            pos: e.at,
        };
        let name = long(c.word());
        c.open().map_err(|x| x.entity(e.id))?;
        Ok((name, c))
    }

    /// What to say about an instance that is of another type than its place asks for.
    pub fn wrong(&self, e: Entity, want: &str) -> StepError {
        let found = match self.record(e) {
            Ok((name, _)) if !name.is_empty() => String::from_utf8_lossy(name).into_owned(),
            _ => "a complex instance".into(),
        };
        self.error(e, ErrorKind::Type, format!("expected {want} but found {found}"))
    }

    /// The parameters that an instance has as a `name`. For a complex instance
    /// this is the part with that name.
    pub fn part(&self, e: Entity, name: &[u8]) -> Result<Option<Cursor<'a>>> {
        let (n, mut c) = self.record(e)?;
        if !n.is_empty() {
            return Ok((n == name).then_some(c));
        }
        loop {
            c.space();
            if c.byte() == b')' {
                return Ok(None);
            }
            let n = long(c.word());
            if n.is_empty() {
                return Err(c.error("expected the name of a part").entity(e.id));
            }
            let mut args = c;
            args.open()?;
            if n == name {
                return Ok(Some(args));
            }
            c.space();
            c.brackets()?;
        }
    }

    /// An error at the place where an instance is written.
    pub(crate) fn error(&self, e: Entity, kind: ErrorKind, m: impl Into<String>) -> StepError {
        StepError::new(kind, e.at, m).entity(e.id)
    }
}

/// One parameter, as [`Cursor::value`] returns it.
#[derive(Clone, Copy, Debug)]
pub enum Value<'a> {
    /// `$`
    Omitted,
    /// `*`
    Derived,
    Integer(i64),
    Real(f64),
    /// Text as it stands in the file. [`decode_string`] turns it into a string.
    String(&'a [u8]),
    /// The name between the dots.
    Enum(&'a [u8]),
    Binary(&'a [u8]),
    Reference(u64),
    /// A cursor inside the list.
    List(Cursor<'a>),
    /// A name with one parameter in brackets.
    Typed(&'a [u8], Cursor<'a>),
}

/// Reads parameters one after the other. Each reading method also steps over
/// the comma behind the parameter.
#[derive(Clone, Copy, Debug)]
pub struct Cursor<'a> {
    text: &'a [u8],
    pos: usize,
}

#[inline]
fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'!'
}

impl<'a> Cursor<'a> {
    #[cold]
    pub(crate) fn error(&self, m: impl Into<String>) -> StepError {
        StepError::new(ErrorKind::Syntax, self.pos, m)
    }
    #[cold]
    pub(crate) fn error_kind(&self, kind: ErrorKind, m: impl Into<String>) -> StepError {
        StepError::new(kind, self.pos, m)
    }
    #[cold]
    fn expected(&self, what: &str) -> StepError {
        let found = match self.text.get(self.pos) {
            Some(&b) if b.is_ascii_graphic() => format!("found '{}'", b as char),
            Some(_) => "found something else".into(),
            None => "the file ends".into(),
        };
        self.error(format!("expected {what} but {found}"))
    }

    #[inline]
    fn byte(&self) -> u8 {
        self.text.get(self.pos).copied().unwrap_or(0)
    }

    /// Steps over blanks and comments.
    #[inline]
    fn space(&mut self) {
        while let Some(&b) = self.text.get(self.pos) {
            if b <= b' ' {
                self.pos += 1;
            } else if (b != b'/' && b != b'\\') || !self.comment() {
                break;
            }
        }
    }

    /// Steps over a comment or a print directive, if one starts here.
    fn comment(&mut self) -> bool {
        let rest = &self.text[self.pos..];
        if rest.starts_with(b"/*") {
            let end = rest[2..].windows(2).position(|w| w == b"*/");
            self.pos = end.map_or(self.text.len(), |e| self.pos + e + 4);
            true
        } else if rest.starts_with(b"\\N\\") || rest.starts_with(b"\\F\\") {
            self.pos += 3;
            true
        } else {
            false
        }
    }

    /// A name made of letters, digits and underscores. May be empty.
    #[inline]
    fn word(&mut self) -> &'a [u8] {
        let from = self.pos;
        while is_word(self.byte()) {
            self.pos += 1;
        }
        &self.text[from..self.pos]
    }

    #[inline]
    fn digits(&mut self) -> Result<u64> {
        let from = self.pos;
        let mut n = 0u64;
        while self.byte().is_ascii_digit() {
            let d = (self.byte() - b'0') as u64;
            n = match n.checked_mul(10).and_then(|n| n.checked_add(d)) {
                Some(n) => n,
                None => return Err(self.error("this instance number is too large")),
            };
            self.pos += 1;
        }
        if self.pos == from {
            Err(self.expected("an instance number"))
        } else {
            Ok(n)
        }
    }

    /// Steps over a string or binary that starts here, up to its closing quote.
    fn quoted(&mut self) -> Result<&'a [u8]> {
        let quote = self.byte();
        let from = self.pos + 1;
        let mut i = from;
        loop {
            match self.text.get(i) {
                Some(&b) if b == quote => {
                    if self.text.get(i + 1) == Some(&quote) {
                        i += 2;
                        continue;
                    }
                    self.pos = i + 1;
                    return Ok(&self.text[from..i]);
                }
                Some(_) => i += 1,
                None => return Err(self.error("this string never ends")),
            }
        }
    }

    /// Steps over everything up to and including the next semicolon.
    fn skip_record(&mut self) -> Result<()> {
        let from = self.pos;
        loop {
            while self.text.get(self.pos).is_some_and(|&b| !STOP[b as usize]) {
                self.pos += 1;
            }
            match self.text.get(self.pos) {
                Some(b';') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(b'/') => {
                    if !self.comment() {
                        self.pos += 1;
                    }
                }
                Some(_) => {
                    self.quoted()?;
                }
                None => {
                    self.pos = from;
                    return Err(self.error("no semicolon ends this statement"));
                }
            }
        }
    }

    /// Steps over a bracket that opens here and everything inside it.
    fn brackets(&mut self) -> Result<()> {
        if self.byte() != b'(' {
            return Err(self.expected("("));
        }
        let mut depth = 0usize;
        loop {
            self.space();
            match self.byte() {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += 1;
                        return Ok(());
                    }
                }
                b'\'' | b'"' => {
                    self.quoted()?;
                    continue;
                }
                b';' => return Err(self.expected(")")),
                0 if self.pos >= self.text.len() => return Err(self.expected(")")),
                _ => {}
            }
            self.pos += 1;
        }
    }

    /// Steps over the comma behind a parameter, or stops at the bracket that
    /// closes the list.
    #[inline]
    fn separator(&mut self) -> Result<()> {
        self.space();
        match self.byte() {
            b',' => {
                self.pos += 1;
                Ok(())
            }
            b')' => Ok(()),
            _ => Err(self.expected("a comma or )")),
        }
    }

    /// Steps into a list.
    #[inline]
    pub fn open(&mut self) -> Result<()> {
        self.space();
        if self.byte() != b'(' {
            return Err(self.expected("("));
        }
        self.pos += 1;
        Ok(())
    }
    /// Whether the list has another parameter.
    #[inline]
    pub fn more(&mut self) -> bool {
        self.space();
        self.pos < self.text.len() && self.byte() != b')'
    }
    /// Steps out of a list whose parameters have all been read.
    pub fn close(&mut self) -> Result<()> {
        self.space();
        if self.byte() != b')' {
            return Err(self.expected(")"));
        }
        self.pos += 1;
        self.separator()
    }

    pub fn real(&mut self) -> Result<f64> {
        self.space();
        // LENGTH_MEASURE(1.) counts as 1.
        if is_word(self.byte()) && !self.byte().is_ascii_digit() {
            self.word();
            self.open()?;
            self.space();
            let v = self.plain_real()?;
            self.space();
            if self.byte() != b')' {
                return Err(self.expected(")"));
            }
            self.pos += 1;
            self.separator()?;
            return Ok(v);
        }
        let v = self.plain_real()?;
        self.separator()?;
        Ok(v)
    }
    #[inline]
    fn plain_real(&mut self) -> Result<f64> {
        let Some((v, end)) = parse_real(self.text, self.pos) else {
            return Err(self.expected("a number"));
        };
        self.pos = end;
        Ok(v)
    }
    pub fn integer(&mut self) -> Result<i64> {
        let v = self.real()?;
        if v.fract() != 0.0 || v.abs() > 9e15 {
            return Err(self.error("expected an integer"));
        }
        Ok(v as i64)
    }
    #[inline]
    pub fn reference(&mut self) -> Result<u64> {
        self.space();
        if self.byte() != b'#' {
            return Err(self.expected("a reference such as #1"));
        }
        self.pos += 1;
        let id = self.digits()?;
        self.separator()?;
        Ok(id)
    }
    /// A reference, or `None` for `$` and `*`.
    pub fn optional_reference(&mut self) -> Result<Option<u64>> {
        self.space();
        if matches!(self.byte(), b'$' | b'*') {
            self.pos += 1;
            self.separator()?;
            return Ok(None);
        }
        self.reference().map(Some)
    }
    /// The name of an enumeration value, without its dots.
    pub fn enumeration(&mut self) -> Result<&'a [u8]> {
        self.space();
        if self.byte() != b'.' {
            return Err(self.expected("a value such as .T."));
        }
        self.pos += 1;
        let w = self.word();
        if self.byte() != b'.' {
            return Err(self.expected("the closing dot"));
        }
        self.pos += 1;
        self.separator()?;
        Ok(w)
    }
    pub fn boolean(&mut self) -> Result<bool> {
        match self.enumeration()? {
            b"T" => Ok(true),
            b"F" => Ok(false),
            _ => Err(self.error("expected .T. or .F.")),
        }
    }
    /// The text between the quotes, not yet decoded.
    pub fn string(&mut self) -> Result<&'a [u8]> {
        self.space();
        if self.byte() == b'$' {
            self.pos += 1;
            self.separator()?;
            return Ok(b"");
        }
        if self.byte() != b'\'' {
            return Err(self.expected("a string"));
        }
        let s = self.quoted()?;
        self.separator()?;
        Ok(s)
    }
    /// Steps over one parameter of any kind.
    #[inline]
    pub fn skip(&mut self) -> Result<()> {
        self.space();
        match self.byte() {
            b'\'' | b'"' => {
                self.quoted()?;
            }
            b'(' => self.brackets()?,
            b'$' | b'*' => self.pos += 1,
            b'#' | b'.' | b'+' | b'-' => self.atom(),
            b if is_word(b) => {
                self.atom();
                self.space();
                if self.byte() == b'(' {
                    self.brackets()?;
                }
            }
            _ => return Err(self.expected("a parameter")),
        }
        self.separator()
    }
    fn atom(&mut self) {
        self.pos += 1;
        while is_word(self.byte()) || matches!(self.byte(), b'.' | b'+' | b'-') {
            self.pos += 1;
        }
    }
    /// One parameter of any kind.
    pub fn value(&mut self) -> Result<Value<'a>> {
        self.space();
        let start = *self;
        Ok(match self.byte() {
            b'$' => {
                self.skip()?;
                Value::Omitted
            }
            b'*' => {
                self.skip()?;
                Value::Derived
            }
            b'#' => Value::Reference(self.reference()?),
            b'\'' => Value::String(self.string()?),
            b'"' => {
                let b = self.quoted()?;
                self.separator()?;
                Value::Binary(b)
            }
            b'.' if !self.text.get(self.pos + 1).is_some_and(u8::is_ascii_digit) => {
                Value::Enum(self.enumeration()?)
            }
            b'(' => {
                self.skip()?;
                Value::List(Cursor {
                    pos: start.pos + 1,
                    ..start
                })
            }
            b if is_word(b) && !b.is_ascii_digit() => {
                self.skip()?;
                let mut inner = start;
                let name = inner.word();
                inner.open()?;
                Value::Typed(name, inner)
            }
            _ => {
                let v = self.real()?;
                let digits = &self.text[start.pos..self.pos];
                let whole = !digits.iter().any(|b| matches!(b, b'.' | b'E' | b'e'));
                if whole && v.abs() < 9e15 {
                    Value::Integer(v as i64)
                } else {
                    Value::Real(v)
                }
            }
        })
    }
}

/// Turns the text of a string parameter into characters: doubled quotes, and
/// the `\S\`, `\X\`, `\X2\` and `\X4\` escapes.
pub fn decode_string(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len());
    let hex = |b: &[u8]| {
        std::str::from_utf8(b)
            .ok()
            .filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|s| u32::from_str_radix(s, 16).ok())
    };
    let mut i = 0;
    while i < raw.len() {
        let rest = &raw[i..];
        if rest.starts_with(b"''") {
            out.push('\'');
            i += 2;
        } else if rest.starts_with(b"\\\\") {
            out.push('\\');
            i += 2;
        } else if rest.starts_with(b"\\S\\") && rest.len() > 3 {
            out.push((rest[3] | 0x80) as char);
            i += 4;
        } else if rest.starts_with(b"\\X\\") && rest.len() > 4 && hex(&rest[3..5]).is_some() {
            out.push(hex(&rest[3..5]).unwrap_or(0) as u8 as char);
            i += 5;
        } else if rest.starts_with(b"\\X2\\") || rest.starts_with(b"\\X4\\") {
            let n = if rest[2] == b'2' { 4 } else { 8 };
            let body = &rest[4..];
            let end = body
                .windows(4)
                .position(|w| w == b"\\X0\\")
                .unwrap_or(body.len());
            let units: Vec<u32> = body[..end].chunks(n).filter_map(hex).collect();
            if n == 4 {
                let units = units.iter().map(|&u| u as u16);
                out.extend(char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')));
            } else {
                out.extend(
                    units
                        .iter()
                        .map(|&u| char::from_u32(u).unwrap_or('\u{fffd}')),
                );
            }
            i += (4 + end + 4).min(rest.len());
        } else if rest[0] < 0x80 {
            out.push(rest[0] as char);
            i += 1;
        } else {
            // Not allowed by the standard, but many systems write UTF-8.
            let n = rest.iter().position(|&b| b < 0x80).unwrap_or(rest.len());
            out.push_str(&String::from_utf8_lossy(&rest[..n]));
            i += n;
        }
    }
    out
}

/// Writes a string parameter, quotes included.
pub(crate) fn encode_string(buf: &mut Vec<u8>, s: &str) {
    buf.push(b'\'');
    for ch in s.chars() {
        match ch {
            '\'' => buf.extend_from_slice(b"''"),
            '\\' => buf.extend_from_slice(b"\\\\"),
            ' '..='~' => buf.push(ch as u8),
            _ if (ch as u32) < 0x10000 => {
                buf.extend_from_slice(format!("\\X2\\{:04X}\\X0\\", ch as u32).as_bytes())
            }
            _ => buf.extend_from_slice(format!("\\X4\\{:08X}\\X0\\", ch as u32).as_bytes()),
        }
    }
    buf.push(b'\'');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(data: &str) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP214'));\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    #[test]
    fn every_kind_of_parameter() {
        let t = wrap(
            "#1 = THING( 'it''s; #2=(', $ , *, .TRUE. , 12, -1.5E+1, (1,(2,3)), /* , ) */ #18446744073709551615,\n  LENGTH_MEASURE(2.5), \"0FF\");",
        );
        let f = File::parse(t.as_bytes()).unwrap();
        let (name, mut c) = f.record(f.get(1).unwrap()).unwrap();
        assert_eq!(name, b"THING");
        let Value::String(s) = c.value().unwrap() else {
            panic!()
        };
        assert_eq!(decode_string(s), "it's; #2=(");
        assert!(matches!(c.value().unwrap(), Value::Omitted));
        assert!(matches!(c.value().unwrap(), Value::Derived));
        assert!(matches!(c.value().unwrap(), Value::Enum(b"TRUE")));
        assert!(matches!(c.value().unwrap(), Value::Integer(12)));
        assert!(matches!(c.value().unwrap(), Value::Real(-15.0)));
        let Value::List(mut l) = c.value().unwrap() else {
            panic!()
        };
        assert_eq!(l.integer().unwrap(), 1);
        l.open().unwrap();
        assert_eq!(
            (l.integer().unwrap(), l.integer().unwrap(), l.more()),
            (2, 3, false)
        );
        l.close().unwrap();
        assert!(!l.more());
        assert!(matches!(c.value().unwrap(), Value::Reference(u64::MAX)));
        let mut d = c;
        assert_eq!(d.real().unwrap(), 2.5);
        let Value::Typed(b"LENGTH_MEASURE", mut m) = c.value().unwrap() else {
            panic!()
        };
        assert_eq!(m.real().unwrap(), 2.5);
        assert!(matches!(c.value().unwrap(), Value::Binary(b"0FF")));
        assert!(!c.more());
    }

    #[test]
    fn complex_instances_and_sparse_ids() {
        let t = wrap(
            "#900000000000=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n#5=A();#5=B();",
        );
        let f = File::parse(t.as_bytes()).unwrap();
        let e = f.get(900000000000).unwrap();
        assert_eq!(
            f.part(e, b"SI_UNIT")
                .unwrap()
                .unwrap()
                .enumeration()
                .unwrap(),
            b"MILLI"
        );
        assert!(f.part(e, b"SI").unwrap().is_none());
        assert_eq!(f.record(f.get(5).unwrap()).unwrap().0, b"A");
        assert_eq!(f.duplicates.len(), 1);
        assert!(f.get(6).is_none());
    }

    #[test]
    fn errors_name_the_line() {
        let line = |t: &str| File::parse(t.as_bytes()).unwrap_err().line();
        assert_eq!(line(&wrap("#1=A();\n#2 B();")), 7);
        assert_eq!(line(&wrap("#1=A();\n#2=B('x);")), 7);
        assert_eq!(line(&wrap("#1=A();\nrubbish")), 7);
        assert_eq!(line("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=A();\n"), 6);
        assert_eq!(line("\n\nsolid x"), 3);
        assert!(File::parse(b"").is_err());
    }

    #[test]
    fn strings_with_escapes() {
        assert_eq!(
            decode_string(b"\\X2\\00E900DF\\X0\\ \\S\\d \\X\\E9 a\\\\b"),
            "éß ä é a\\b"
        );
        for s in ["Größe 5'' \\ 漢字 🦀", "", "\n\t"] {
            let mut b = Vec::new();
            encode_string(&mut b, s);
            assert_eq!(decode_string(&b[1..b.len() - 1]), s);
        }
    }
}
