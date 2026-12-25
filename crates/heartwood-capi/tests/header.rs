//! Compares the header with the sources: every function with its arguments, every
//! constant, and the layout of every structure.

use heartwood_capi::args::REACH;
use heartwood_capi::{ABI_VERSION, types};
use std::collections::BTreeMap;
use std::path::Path;

fn read(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
}

/// The header without comments, with single spaces.
fn header() -> String {
    let mut text = read("include/heartwood.h");
    while let Some(from) = text.find("/*") {
        let to = from + text[from..].find("*/").unwrap() + 2;
        text.replace_range(from..to, " ");
    }
    text
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A C type or parameter as the Rust types that may stand for it.
fn rust_types(c: &str) -> Vec<String> {
    let c = squeeze(c);
    // Without the name of the parameter.
    let c = match c.rfind([' ', '*']) {
        Some(i) if !c.ends_with('*') && c[..i].trim() != "const" => c[..=i].trim().to_owned(),
        _ => c,
    };
    let plain = |t: &str| match t {
        "double" => "f64".to_owned(),
        "int32_t" => "i32".to_owned(),
        "uint8_t" => "u8".to_owned(),
        "uint32_t" => "u32".to_owned(),
        "uint64_t" => "u64".to_owned(),
        "size_t" => "usize".to_owned(),
        "char" => "c_char".to_owned(),
        t => t.to_owned(),
    };
    let constant = c.starts_with("const ");
    let base = c.trim_start_matches("const ").trim_end_matches(['*', ' ']);
    let base = base.trim_end_matches("const").trim_end_matches(['*', ' ']);
    // An object is a structure that the header names and never describes.
    let object =
        include_str!("../include/heartwood.h").contains(&format!("typedef struct {base} {base};"));
    let t = plain(base);
    match (constant, c.matches('*').count()) {
        (false, 0) => vec![t],
        (true, 1) if base == "void" => vec!["Handle<HwBody>".into()],
        (true, 1) if base == "char" => vec!["Text".into(), "*constc_char".into()],
        (true, 1) if object => vec![format!("Handle<{t}>")],
        (true, 1) => vec![format!("In<{t}>"), format!("List<{t}>")],
        (true, 2) if object => vec![format!("List<Handle<{t}>>")],
        (true, 2) if c.contains("*const") => vec!["List<Text>".into()],
        (true, 2) => vec![format!("Out<*const{t}>")],
        (false, 2) if object => vec![format!("OutHandle<{t}>")],
        (false, 1) if !object => vec![format!("Out<{t}>"), format!("OutList<{t}>")],
        _ => panic!("{c} is not a type that this interface uses"),
    }
}

/// Everything between two marks, for each place where they occur.
fn between<'a>(text: &'a str, from: &'a str, to: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(from).skip(1).filter_map(move |s| Some(s.split_once(to)?.0))
}

#[test]
fn functions_have_the_same_arguments() {
    let mut rust = BTreeMap::new();
    let mut files: Vec<_> = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    files.retain(|f| f != "web.rs");
    for f in files {
        let text = read(&format!("src/{f}"));
        for s in between(&text, "#[unsafe(no_mangle)]\npub extern \"C\" fn ", " {\n") {
            let (name, rest) = s.split_once('(').unwrap();
            let (args, result) = rest.rsplit_once(") -> ").unwrap();
            let args: String = args.split_whitespace().collect();
            let args: Vec<String> = args
                .split(',')
                .filter(|a| !a.is_empty())
                .map(|a| a.split_once(':').unwrap().1.to_owned())
                .collect();
            rust.insert(name.to_owned(), (args, result.replace(' ', "")));
        }
    }
    let header = header();
    let code: Vec<&str> = header.lines().filter(|l| !l.starts_with('#')).collect();
    let code = code.join("\n");
    let mut count = 0;
    for s in between(&code, "HW_API ", ";") {
        count += 1;
        let (start, args) = s.trim_end().trim_end_matches(')').split_once('(').unwrap();
        let name = start.split([' ', '*']).next_back().unwrap();
        let result = rust_types(start);
        let Some((have, returns)) = rust.remove(name) else {
            panic!("{name} is not in the sources")
        };
        assert!(result.contains(returns.as_str()), "{name} returns {returns}, not {result:?}");
        let want: Vec<_> = args.split(',').filter(|a| *a != "void").map(rust_types).collect();
        assert_eq!(want.len(), have.len(), "number of arguments of {name}");
        for (i, (want, have)) in want.iter().zip(&have).enumerate() {
            assert!(want.contains(have), "argument {i} of {name}: {have}, not {want:?}");
        }
    }
    assert!(rust.is_empty(), "not in the header: {:?}", rust.keys());
    assert!(count > 60, "found only {count} functions");
}

trait Contains {
    fn contains(&self, s: &str) -> bool;
}
impl Contains for Vec<String> {
    fn contains(&self, s: &str) -> bool {
        self.iter().any(|x| x == s)
    }
}

#[test]
fn constants_are_the_same() {
    let mut rust: BTreeMap<String, String> = BTreeMap::new();
    for line in read("src/types.rs").lines() {
        if let Some((name, value)) = line.trim().trim_end_matches(',').split_once(" = ")
            && name.starts_with("HW_")
        {
            rust.insert(name.to_owned(), value.to_owned());
        }
    }
    rust.insert("HW_ABI_VERSION".into(), ABI_VERSION.to_string());
    rust.insert("HW_NONE".into(), "0xFFFFFFFFu".into());
    rust.insert("HW_TOLERANCE".into(), format!("{:e}", heartwood::TOL));
    rust.insert("HW_REACH".into(), format!("{REACH:e}"));
    assert_eq!(types::HW_NONE, 0xFFFF_FFFF);
    for line in header().lines() {
        let mut words = line.split_whitespace();
        if let (Some("#define"), Some(name), Some(value)) =
            (words.next(), words.next(), words.next())
            && name != "HW_API"
        {
            assert_eq!(rust.remove(name).as_deref(), Some(value), "{name}");
        }
    }
    assert!(rust.is_empty(), "not in the header: {:?}", rust.keys());
}

#[test]
fn structures_have_the_same_layout() {
    /// Size and alignment of the types seen so far.
    type Known = BTreeMap<String, (usize, usize)>;
    let pointer = (size_of::<usize>(), align_of::<usize>());
    let mut known: Known = [("double", 8), ("float", 4), ("int32_t", 4), ("uint32_t", 4)]
        .map(|(n, s)| (n.to_owned(), (s, s)))
        .into();
    known.insert("uint64_t".into(), (8, align_of::<u64>()));
    known.insert("size_t".into(), pointer);
    let mut rust: BTreeMap<_, _> =
        types::layouts().into_iter().map(|(name, size, fields)| (name, (size, fields))).collect();
    let header = header();
    for s in between(&header, "typedef struct ", "} Hw") {
        let (name, fields) = s.split_once('{').unwrap();
        let name = name.trim();
        let (mut at, mut most) = (0, 1);
        let (want_size, want) = rust.remove(name).unwrap_or_else(|| panic!("no {name} in Rust"));
        let mut want = want.into_iter();
        for line in fields.split(';').map(squeeze).filter(|l| !l.is_empty()) {
            let line = line.trim_start_matches("const ");
            let (t, names) = line.split_once(' ').unwrap();
            for field in names.split(',').map(str::trim) {
                let (mut size, align) = if field.starts_with('*') { pointer } else { known[t] };
                // Such as `*const *names`.
                let field = field.rsplit(['*', ' ']).next().unwrap();
                let mut parts = field.split('[');
                let field = parts.next().unwrap();
                for n in parts {
                    size *= n.trim_end_matches(']').parse::<usize>().unwrap();
                }
                at = usize::next_multiple_of(at, align);
                assert_eq!(
                    want.next().map(|w| (w.0.trim_start_matches("r#"), w.1, w.2)),
                    Some((field, at, size)),
                    "{name}"
                );
                at += size;
                most = most.max(align);
            }
        }
        let size = usize::next_multiple_of(at, most);
        assert_eq!((want_size, want.next()), (size, None), "{name}");
        known.insert(name.to_owned(), (size, most));
    }
    assert!(rust.is_empty(), "not in the header: {:?}", rust.keys());
}
