//! Reading STEP files, and changing them line by line.

use crate::findings::{note, report, show, watch};
use heartwood::audit::Rng;
use heartwood::mass::volume;
use heartwood::mesh::MeshOptions;
use heartwood::topo::{Body, check};
use heartwood_step::{ReadOptions, WriteOptions, read_assembly, read_with, write};

pub fn run(data: &[u8]) {
    let got = watch(data, "read a STEP file", || read_assembly(data, &ReadOptions { check: true }));
    let Some(Ok((assembly, warnings))) = got else { return };
    let placed = assembly.placed();
    let faces: usize = placed.iter().map(|p| assembly.solids[p.solid].body.face_count()).sum();
    // The placed bodies may take gigabytes by design.
    if faces > 2000 || placed.len() > 50 {
        return;
    }
    let Some(Ok(import)) =
        watch(data, "read placed solids", || read_with(data, &ReadOptions { check: true }))
    else {
        return;
    };
    let clean = warnings.is_empty();
    for (b, tolerance) in import.bodies.iter().zip(&import.tolerances) {
        body(data, b, *tolerance, clean);
    }
    let bodies: Vec<&Body> = import.bodies.iter().collect();
    // What could be read can be written, and read again.
    let mut out = Vec::new();
    let options = WriteOptions { time: Some("2026-01-01T00:00:00".into()), ..Default::default() };
    match watch(data, "write a STEP file", || write(&bodies, &options, &mut out)) {
        Some(Ok(_)) if clean && !bodies.is_empty() => {
            let again = watch(data, "read what was written", || {
                read_with(&out, &ReadOptions { check: true })
            });
            match again {
                Some(Err(e)) => report(data, "step cannot read what it wrote", &e.to_string()),
                Some(Ok(i)) if !i.warnings.is_empty() => {
                    note(data, "step warns about what it wrote", &i.warnings[0].to_string());
                }
                Some(Ok(i)) => {
                    let sum = |list: &[Body]| list.iter().map(volume).sum::<f64>();
                    let sums = watch(data, "volume of what was read", || {
                        (sum(&import.bodies), sum(&i.bodies))
                    });
                    if let Some((a, b)) = sums
                        && !((a - b).abs() <= 1e-5 * a.abs() + 1e-6)
                    {
                        note(data, "step volume changed on the way", &format!("{a} became {b}"));
                    }
                }
                None => {}
            }
        }
        Some(Err(e)) => report(data, "step cannot write what it read", &e.to_string()),
        _ => {}
    }
}

/// Whether the mesh of a body is closed. The interface allows many millions of points,
/// which take their time, so there is no answer for a body that needs very many.
pub fn mesh_closes(data: &[u8], what: &str, b: &Body) -> Option<bool> {
    let opt = MeshOptions { chord: 0.5, angle: 0.8 };
    let points = watch(data, "estimate the points of a mesh", || heartwood_io::points(b, &opt))?;
    if show() {
        eprintln!("about {points} points");
    }
    // Parameters that are far from lengths make the mesh of a free-form face take minutes.
    let odd = |f: &heartwood::topo::Face| {
        f.surface.free().is_some_and(|s| {
            let ((u0, u1), (v0, v1)) = s.surface().domain();
            let size = s.surface().bounds().diagonal();
            (u1 - u0).max(v1 - v0) > 100.0 * (size + 1.0)
        })
    };
    if !(points <= 1e5) || b.faces().any(|f| odd(f.1)) {
        return None;
    }
    Some(watch(data, what, || heartwood_io::mesh(b, &opt))?.ok()?.is_closed())
}

/// What a caller does with an imported body.
fn body(data: &[u8], b: &Body, tolerance: f64, clean: bool) {
    let Some(found) = watch(data, "check an import", || check(b, 1e-6 + 2.0 * tolerance)) else {
        return;
    };
    if let Err(e) = found {
        if clean {
            report(data, "step import is invalid without a warning", &e.to_string());
        }
        return;
    }
    if b.face_count() > 60 {
        return;
    }
    watch(data, "mass of an import", || volume(b));
    if let Some(false) = mesh_closes(data, "mesh an import", b) {
        report(data, "mesh of an import is open", "");
    }
}

/// The names that the reader knows, for swapping one for another.
const NAMES: &[&str] = &[
    "ADVANCED_FACE",
    "FACE_SURFACE",
    "ORIENTED_FACE",
    "AXIS1_PLACEMENT",
    "AXIS2_PLACEMENT_3D",
    "BEZIER_CURVE",
    "BEZIER_SURFACE",
    "BREP_WITH_VOIDS",
    "B_SPLINE_CURVE_WITH_KNOTS",
    "B_SPLINE_SURFACE_WITH_KNOTS",
    "CARTESIAN_POINT",
    "CARTESIAN_TRANSFORMATION_OPERATOR_3D",
    "CIRCLE",
    "CLOSED_SHELL",
    "CONICAL_SURFACE",
    "CYLINDRICAL_SURFACE",
    "DEGENERATE_TOROIDAL_SURFACE",
    "DIRECTION",
    "EDGE_CURVE",
    "EDGE_LOOP",
    "ELLIPSE",
    "FACETED_BREP",
    "FACE_BOUND",
    "FACE_OUTER_BOUND",
    "HYPERBOLA",
    "INTERSECTION_CURVE",
    "LINE",
    "MANIFOLD_SOLID_BREP",
    "MAPPED_ITEM",
    "OFFSET_SURFACE",
    "OPEN_SHELL",
    "ORIENTED_CLOSED_SHELL",
    "ORIENTED_EDGE",
    "PARABOLA",
    "PLANE",
    "POLYLINE",
    "POLY_LOOP",
    "QUASI_UNIFORM_CURVE",
    "QUASI_UNIFORM_SURFACE",
    "RECTANGULAR_TRIMMED_SURFACE",
    "REPRESENTATION_MAP",
    "SEAM_CURVE",
    "SHAPE_REPRESENTATION",
    "SHAPE_REPRESENTATION_RELATIONSHIP",
    "SHELL_BASED_SURFACE_MODEL",
    "SPHERICAL_SURFACE",
    "SURFACE_CURVE",
    "SURFACE_OF_LINEAR_EXTRUSION",
    "SURFACE_OF_REVOLUTION",
    "TOROIDAL_SURFACE",
    "TRIMMED_CURVE",
    "UNIFORM_CURVE",
    "UNIFORM_SURFACE",
    "VECTOR",
    "VERTEX_LOOP",
    "VERTEX_POINT",
];

/// Things to put in place of a curve, a surface or another item. `@` stands for a
/// reference to any line of the file.
const ITEMS: &[&str] = &[
    "TRIMMED_CURVE('',@,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.)",
    "TRIMMED_CURVE('',@,(@),(@),.F.,.CARTESIAN.)",
    "POLYLINE('',(@,@,@))",
    "B_SPLINE_CURVE_WITH_KNOTS('',2,(@,@,@),.UNSPECIFIED.,.F.,.F.,(3,3),(0.,1.),.UNSPECIFIED.)",
    "B_SPLINE_CURVE_WITH_KNOTS('',1,(@,@,@,@),.UNSPECIFIED.,.T.,.F.,(2,1,1,2),(0.,1.,2.,3.),.UNSPECIFIED.)",
    "(BOUNDED_CURVE()B_SPLINE_CURVE(2,(@,@,@),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,0.5,1.))REPRESENTATION_ITEM(''))",
    "B_SPLINE_SURFACE_WITH_KNOTS('',1,1,((@,@),(@,@)),.UNSPECIFIED.,.F.,.F.,.F.,(2,2),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.)",
    "BEZIER_CURVE('',3,(@,@,@,@),.UNSPECIFIED.,.F.,.F.)",
    "QUASI_UNIFORM_CURVE('',2,(@,@,@,@),.UNSPECIFIED.,.F.,.F.)",
    "SURFACE_OF_LINEAR_EXTRUSION('',@,@)",
    "SURFACE_OF_REVOLUTION('',@,@)",
    "AXIS1_PLACEMENT('',@,@)",
    "RECTANGULAR_TRIMMED_SURFACE('',@,0.,1.,0.,1.,.T.,.T.)",
    "OFFSET_SURFACE('',@,0.5,.F.)",
    "DEGENERATE_TOROIDAL_SURFACE('',@,1.,2.,.T.)",
    "CONICAL_SURFACE('',@,1.,0.5)",
    "TOROIDAL_SURFACE('',@,2.,1.)",
    "ELLIPSE('',@,2.,1.)",
    "HYPERBOLA('',@,1.,1.)",
    "PARABOLA('',@,1.)",
    "SURFACE_CURVE('',@,(@),.CURVE_3D.)",
    "VERTEX_LOOP('',@)",
    "POLY_LOOP('',(@,@,@))",
    "BREP_WITH_VOIDS('',@,(@,@))",
    "ORIENTED_CLOSED_SHELL('',*,@,.F.)",
    "MAPPED_ITEM('',@,@)",
    "REPRESENTATION_MAP(@,@)",
    "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',$,@,@,@,2.,@)",
    "FACETED_BREP('',@)",
    "SHELL_BASED_SURFACE_MODEL('',(@))",
];

const NUMBERS: &[&str] = &[
    "0.",
    "1.",
    "-1.",
    "2.",
    "0.5",
    "1.E-7",
    "1.1E-7",
    "1.E-6",
    "1.E-5",
    "1.E-3",
    "1.E3",
    "1.E6",
    "1.E7",
    "1.E9",
    "1.E300",
    "1.E-300",
    "-0.",
    "1.E999",
    "3",
    "0",
    "-1",
    "6.283185307179586",
    "3.141592653589793",
    "1.5707963267948966",
    "99999999999999999999",
    "4294967295",
    "2147483648",
    "360.",
];

/// The runs of bytes in a line that mean something. Text in quotes is left out.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Refer,
    Number,
    Flag,
    Open,
    Close,
    Comma,
}

fn tokens(line: &[u8]) -> Vec<(Kind, usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < line.len() {
        let from = i;
        let run = |i: &mut usize, f: fn(u8) -> bool| {
            while *i < line.len() && f(line[*i]) {
                *i += 1;
            }
        };
        match line[i] {
            b'\'' => {
                i += 1;
                run(&mut i, |b| b != b'\'');
                i += 1;
            }
            b'#' => {
                i += 1;
                run(&mut i, |b| b.is_ascii_digit());
                out.push((Kind::Refer, from, i));
            }
            b'-' | b'+' | b'0'..=b'9' => {
                i += 1;
                run(&mut i, |b| {
                    b.is_ascii_digit() || matches!(b, b'.' | b'E' | b'e' | b'-' | b'+')
                });
                out.push((Kind::Number, from, i));
            }
            b'.' => {
                i += 1;
                run(&mut i, |b| b != b'.' && b != b',');
                i = (i + 1).min(line.len());
                out.push((Kind::Flag, from, i));
            }
            b'A'..=b'Z' => run(&mut i, |b| b.is_ascii_alphanumeric() || b == b'_'),
            c => {
                i += 1;
                match c {
                    b'(' => out.push((Kind::Open, from, i)),
                    b')' => out.push((Kind::Close, from, i)),
                    b',' => out.push((Kind::Comma, from, i)),
                    _ => {}
                }
            }
        }
    }
    out
}

struct Pick(Rng);
impl Pick {
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n.max(1) as u64) as usize
    }
    fn of<'a, T>(&mut self, list: &'a [T]) -> Option<&'a T> {
        list.get(self.below(list.len()))
    }
}

/// The name of the entity on a line `#12=NAME(...)`.
fn name(line: &[u8]) -> &[u8] {
    let from = line.iter().position(|&b| b == b'=').map_or(0, |i| i + 1);
    let to = line[from..].iter().position(|&b| b == b'(').map_or(line.len(), |i| from + i);
    &line[from..to]
}
fn id(line: &[u8]) -> &[u8] {
    &line[..line.iter().position(|&b| b == b'=').unwrap_or(0)]
}

/// Changes a file in a way that a STEP reader has to think about. Gives `None` when
/// the text has no lines to work on.
pub fn mutate(data: &[u8], seed: u64) -> Option<Vec<u8>> {
    let mut r = Pick(Rng::new(seed));
    // Records end at a semicolon. Those in quotes do no harm here.
    let mut lines: Vec<Vec<u8>> =
        data.split(|&b| b == b';').map(|l| l.trim_ascii().to_vec()).collect();
    let work = |lines: &[Vec<u8>]| -> Vec<usize> {
        (0..lines.len())
            .filter(|&i| lines[i].first() == Some(&b'#') && lines[i].contains(&b'='))
            .collect()
    };
    for _ in 0..1 + r.below(4) {
        let all = work(&lines);
        let at = *r.of(&all)?;
        let found = tokens(&lines[at]);
        // The first token is the number of the line itself.
        let of = |k: Kind| -> Vec<(usize, usize)> {
            found.iter().skip(1).filter(|t| t.0 == k).map(|t| (t.1, t.2)).collect()
        };
        match r.below(16) {
            0..=3 => {
                // Another reference, mostly to a line of the same kind.
                let Some(&(a, b)) = r.of(&of(Kind::Refer)) else { continue };
                let old = lines[at][a..b].to_vec();
                let kind =
                    all.iter().find(|&&i| id(&lines[i]) == old).map(|&i| name(&lines[i]).to_vec());
                let same: Vec<usize> = all
                    .iter()
                    .copied()
                    .filter(|&i| Some(name(&lines[i])) == kind.as_deref())
                    .collect();
                let to =
                    if same.len() > 1 && r.below(4) > 0 { *r.of(&same)? } else { *r.of(&all)? };
                let new = id(&lines[to]).to_vec();
                lines[at].splice(a..b, new);
            }
            4..=6 => {
                let Some(&(a, b)) = r.of(&of(Kind::Number)) else { continue };
                let old =
                    std::str::from_utf8(&lines[at][a..b]).ok().and_then(|t| t.parse::<f64>().ok());
                let real = lines[at][a..b].contains(&b'.');
                let new = match (r.below(4), old) {
                    (0, Some(x)) if real => {
                        let off = [1e-7, -1e-7, 1e-6, 1e-5, 1e-3, 0.1, 1.0][r.below(7)];
                        format!("{:?}", x + off).to_uppercase()
                    }
                    (1, Some(x)) if real => {
                        format!("{:?}", x * [-1.0, 0.5, 2.0, 1.000001, 10.0][r.below(5)])
                            .to_uppercase()
                    }
                    (0 | 1, Some(x)) => {
                        format!("{}", (x as i64).saturating_add(r.below(5) as i64 - 2))
                    }
                    (2, _) => {
                        // A number of another line.
                        let from = *r.of(&all)?;
                        let list = tokens(&lines[from]);
                        let list: Vec<_> =
                            list.iter().skip(1).filter(|t| t.0 == Kind::Number).collect();
                        let Some(t) = r.of(&list) else { continue };
                        String::from_utf8_lossy(&lines[from][t.1..t.2]).into_owned()
                    }
                    _ => r.of(NUMBERS)?.to_string(),
                };
                lines[at].splice(a..b, new.into_bytes());
            }
            7 | 8 => {
                // An entry of a list goes, comes twice, or changes places.
                let mut lists = Vec::new();
                let mut open: Vec<Vec<usize>> = Vec::new();
                for &(k, a, b) in found.iter().skip(1) {
                    match k {
                        Kind::Open => open.push(vec![b]),
                        Kind::Comma => {
                            if let Some(l) = open.last_mut() {
                                l.push(b);
                            }
                        }
                        Kind::Close => {
                            if let Some(mut l) = open.pop() {
                                l.push(b);
                                if a > l[0] {
                                    lists.push(l);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let Some(l) = r.of(&lists) else { continue };
                // Entry i runs from l[i] to one before l[i + 1].
                let line = lines[at].clone();
                let mut items: Vec<&[u8]> = l.windows(2).map(|w| &line[w[0]..w[1] - 1]).collect();
                let (i, k) = (r.below(items.len()), r.below(items.len()));
                match r.below(5) {
                    0 => _ = items.remove(i),
                    1 => items.insert(k, items[i]),
                    2 => items.swap(i, k),
                    3 => items.reverse(),
                    _ => items.rotate_left(i),
                }
                let new = items.join(&b',');
                lines[at].splice(l[0]..l[l.len() - 1] - 1, new);
            }
            9 | 10 => {
                let Some(&(a, b)) = r.of(&of(Kind::Flag)) else { continue };
                let new: &[u8] = match &lines[at][a..b] {
                    b".T." => b".F.",
                    b".F." => b".T.",
                    _ => [&b".MILLI."[..], b".METRE.", b".RADIAN.", b".U.", b"$", b".PARAMETER."]
                        [r.below(6)],
                };
                lines[at].splice(a..b, new.iter().copied());
            }
            11 => {
                let old = name(&lines[at]).to_vec();
                if old.is_empty() {
                    continue;
                }
                let from = id(&lines[at]).len() + 1;
                let new = r.of(NAMES)?.bytes();
                lines[at].splice(from..from + old.len(), new);
            }
            12 | 13 => {
                // A line gets a copy of its own, and one user of it uses the copy.
                let Some(&(a, b)) = r.of(&of(Kind::Refer)) else { continue };
                let old = lines[at][a..b].to_vec();
                let Some(&from) = all.iter().find(|&&i| id(&lines[i]) == old) else { continue };
                let new = format!("#{}", 1000 + r.below(9000));
                let copy = [new.as_bytes(), &lines[from][old.len()..]].concat();
                lines[at].splice(a..b, new.bytes());
                lines.insert(at, copy);
            }
            14 => {
                // Another item in the place of this one.
                let mut text = [id(&lines[at]), b"="].concat();
                for b in r.of(ITEMS)?.bytes() {
                    if b == b'@' {
                        let to = *r.of(&all)?;
                        text.extend(id(&lines[to]));
                    } else {
                        text.push(b);
                    }
                }
                lines[at] = text;
            }
            _ => _ = lines.remove(at),
        }
    }
    Some(lines.join(&b";\n"[..]))
}
