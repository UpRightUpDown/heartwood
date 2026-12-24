//! Which fields each type of node has.
//!
//! A file names the version of its schema. From version 13006 on it may also
//! carry the differences between its own schema and that one, and then nothing
//! has to be known beforehand. Without them the tables here are needed. The
//! layouts of version 13006 are those of the published reference. The others
//! come from the differences that files carry, and those before 13006 were worked
//! out from files that say nothing about their layout.
//! docs/research/21-parasolid-files.md has the details.

use crate::known::KNOWN;

/// How often a field is repeated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Times {
    Once,
    /// A fixed number of times.
    Fixed(u32),
    /// As often as the node says. Only the last field can be like this.
    Any,
}

/// One field of a node: `kind` is the letter of its type in the reference.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    pub name: String,
    pub kind: u8,
    pub times: Times,
}

impl Field {
    /// How many numbers one value of a type takes.
    pub fn width(kind: u8) -> usize {
        match kind {
            b'v' | b'h' => 3,
            b'i' => 2,
            b'b' => 6,
            _ => 1,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    pub name: String,
    pub fields: Vec<Field>,
}

impl Layout {
    pub fn varies(&self) -> bool {
        self.fields.last().is_some_and(|f| f.times == Times::Any)
    }
}

/// A type of node, with the first version of the schema that has each layout.
pub struct Known {
    pub kind: u16,
    pub name: &'static str,
    /// `name:type` for each field, with a number behind it for an array and a
    /// star for one of any length.
    pub layouts: &'static [(u32, &'static str)],
}

/// The schema that files give differences to.
pub const BASE: u32 = 13006;

/// The versions whose layouts have been seen.
const SEEN: [u32; 19] = [
    1012, 3000, 4035, 4039, 5054, 5059, 9008, 10004, BASE, 19008, 20000, 25001, 26105, 28002,
    30000, 31001, 31100, 32001, 35102,
];

pub enum Lookup {
    Found(Layout),
    /// Nothing is known about this type.
    Unknown,
    /// It changed between two versions, and this one lies between them.
    Between(u32, u32),
}

fn parse(name: &str, text: &str) -> Layout {
    let field = |f: &str| {
        let (name, rest) = f.split_once(':').unwrap_or((f, "d"));
        let times = match &rest[1..] {
            "" => Times::Once,
            "*" => Times::Any,
            n => Times::Fixed(n.parse().unwrap_or(1)),
        };
        Field { name: name.into(), kind: rest.as_bytes()[0], times }
    };
    Layout { name: name.into(), fields: text.split(' ').map(field).collect() }
}

/// The name of a type in the reference.
pub fn name_of(kind: u16) -> Option<&'static str> {
    let i = KNOWN.binary_search_by_key(&kind, |k| k.kind).ok()?;
    Some(KNOWN[i].name)
}

/// The layout that a type has in a version of the schema.
pub fn lookup(kind: u16, version: u32) -> Lookup {
    let Ok(i) = KNOWN.binary_search_by_key(&kind, |k| k.kind) else {
        return Lookup::Unknown;
    };
    let known = &KNOWN[i];
    let at = |v: u32| known.layouts.iter().rfind(|l| l.0 <= v).map(|l| l.1);
    let below = SEEN.iter().rfind(|&&v| v <= version).copied();
    let above = SEEN.iter().find(|&&v| v >= version).copied();
    let (Some(below), Some(above)) = (below, above) else {
        return Lookup::Between(below.unwrap_or(0), above.unwrap_or(u32::MAX));
    };
    match (at(below), at(above)) {
        (Some(a), Some(b)) if a == b => Lookup::Found(parse(known.name, a)),
        (None, None) => Lookup::Unknown,
        _ => Lookup::Between(below, above),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_in_order_and_makes_sense() {
        assert!(KNOWN.windows(2).all(|w| w[0].kind < w[1].kind));
        for k in KNOWN {
            assert!(k.layouts.windows(2).all(|w| w[0].0 < w[1].0), "{}", k.name);
            for &(v, text) in k.layouts {
                assert!(SEEN.contains(&v), "{} {v}", k.name);
                let l = parse(k.name, text);
                let last = l.fields.len() - 1;
                for (i, f) in l.fields.iter().enumerate() {
                    assert!(b"pdnufcliwvhb".contains(&f.kind), "{} {}", k.name, f.name);
                    assert!(f.times != Times::Any || i == last);
                    let same = l.fields.iter().filter(|g| g.name == f.name).count();
                    assert_eq!(same, 1, "{} {}", k.name, f.name);
                }
            }
        }
    }

    #[test]
    fn a_version_between_two_others_is_only_known_if_they_agree() {
        assert!(matches!(lookup(50, 27000), Lookup::Found(_)));
        assert!(matches!(lookup(12, 22000), Lookup::Between(20000, 25001)));
        assert!(matches!(lookup(50, 90000), Lookup::Between(35102, _)));
        assert!(matches!(lookup(999, 13006), Lookup::Unknown));
    }
}
