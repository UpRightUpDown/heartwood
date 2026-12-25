//! Names and colours, which files attach to parts and faces.

use crate::file::Node;
use crate::read::Colour;

/// A node can have this many attributes that this reader looks at.
const MOST: usize = 1000;

/// The values of the attribute with this name.
fn find<'f>(n: Node<'f>, name: &str) -> Option<Node<'f>> {
    let mut at = n.follow("attributes");
    for _ in 0..MOST {
        // The next one on the same node is its `next`.
        let a = at.filter(|a| a.name() == "ATTRIBUTE")?;
        let string = a.follow("definition").and_then(|d| d.follow("identifier"));
        let string = string.map(|s| s.list("string")).unwrap_or(&[]);
        if string.len() == name.len()
            && string.iter().zip(name.bytes()).all(|(&a, b)| a == b as f64)
        {
            return Some(a);
        }
        at = a.follow("next");
    }
    None
}

/// The first field of an attribute that is a node of this type.
fn value<'f>(n: Node<'f>, attribute: &str, kind: &str) -> Option<&'f [f64]> {
    let a = find(n, attribute)?;
    let nodes = a.list("fields").iter().take(16).filter_map(|&i| a.file().get(i as u32));
    let field = match kind {
        "ATT_DEF_ID" => "string",
        _ => "values",
    };
    nodes.filter(|v| v.name() == kind).map(|v| v.list(field)).next()
}

/// The name of a part, a body or an instance.
pub fn name(n: Node) -> Option<String> {
    if let Some(wide) = value(n, "SDL/TYSA_UNAME", "UNICODE_VALUES") {
        let units: Vec<u16> = wide.iter().map(|&x| x as u16).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    if let Some(text) = value(n, "SDL/TYSA_NAME", "CHAR_VALUES") {
        return Some(string(text));
    }
    // The oldest files give a body a key instead.
    let key = n.follow("key").filter(|k| k.name() == "KEY")?;
    Some(string(key.list("string")))
}

/// Letters of the file. They are UTF-8 at best, and else one byte each.
fn string(text: &[f64]) -> String {
    let bytes: Vec<u8> = text.iter().map(|&x| x as u8).collect();
    let name = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => e.as_bytes().iter().map(|&b| b as char).collect(),
    };
    name.trim_end_matches('\0').into()
}

/// The colour of a body or a face.
pub fn colour(n: Node) -> Option<Colour> {
    let find = |name| value(n, name, "REAL_VALUES")?.first_chunk::<3>().copied();
    let c: Colour = find("SDL/TYSA_COLOUR").or_else(|| find("SDL/TYSA_COLOUR_2"))?;
    c.iter().all(|x| (0.0..=1.0).contains(x)).then_some(c)
}
