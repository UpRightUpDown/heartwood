//! Parts from OpenCASCADE whose numbers have been rounded to 4 to 7 decimals, so
//! that their faces are a little off their edges. `tools/loose_parts.py` makes the
//! files.

use heartwood::Body;
use heartwood::audit::audit_body;
use heartwood::boolean::{Op, boolean};
use heartwood::mass::mass;
use heartwood::math::{Frame, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::primitives::*;
use heartwood::topo::check;
use heartwood_step::{ErrorKind, Import, Warning, read};

/// The files with their decimals and faces.
const FILES: [(&str, i32, usize); 6] = [
    ("fillets", 4, 26),
    ("fillets", 6, 26),
    ("chamfers", 5, 13),
    ("bosses", 4, 18),
    ("bosses", 7, 18),
    ("lofts", 5, 7),
];

fn text(name: &str) -> String {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn load(part: &str, decimals: i32) -> Import {
    let name = format!("loose_{part}_{decimals}.step");
    let import = read(text(&name).as_bytes()).unwrap();
    // OpenCASCADE writes the rings at the foot of a boss the wrong way round.
    let fine =
        |w: &Warning| w.kind == ErrorKind::Accuracy || w.message.ends_with("have been turned");
    assert!(import.warnings.iter().all(fine), "{name}: {:?}", import.warnings);
    assert_eq!(import.bodies.len(), 1, "{name}");
    import
}

/// Each edge says how far it is off, and by that the part is sound.
#[test]
fn a_rounded_part_is_sound_for_its_precision() {
    for (name, decimals, faces) in FILES {
        let import = load(name, decimals);
        let (b, digit) = (&import.bodies[0], 0.1f64.powi(decimals));
        assert_eq!(b.face_count(), faces, "{name}");
        // Half a digit in each number, on both sides of the edge. Less than 1e-8 is
        // not worth a gap.
        let gap = b.edges().map(|(_, e)| e.geom.gap).fold(0.0, f64::max);
        assert!((0.2 * digit..4.0 * digit).contains(&gap), "{name} {decimals}: {gap:e}");
        assert!(import.tolerances[0] >= gap && b.gap() < 8.0 * digit, "{name}: {:e}", b.gap());
        check(b, 1e-8).unwrap_or_else(|e| panic!("{name} {decimals}: {e}"));
        audit_body(b).unwrap_or_else(|e| panic!("{name} {decimals}: {e}"));
        for chord in [0.1, 0.01] {
            let m = mesh(b, &MeshOptions { chord, ..MeshOptions::default() });
            assert!(m.bad_faces.is_empty() && m.is_closed(), "{name} {decimals} {chord}");
        }
    }
}

/// Cuts through the rounded parts change the volume as cuts through the parts with
/// all digits do, which OpenCASCADE has measured.
#[test]
fn cuts_through_rounded_parts_are_right() {
    let parts = FILES.map(|(name, decimals, _)| (name, decimals, load(name, decimals)));
    let list = text("loose.txt");
    let mut cuts = 0;
    for line in list.lines().filter(|l| !l.starts_with('#')) {
        let w: Vec<&str> = line.split(' ').collect();
        let v: Vec<f64> = w[3..].iter().map(|x| x.parse().unwrap()).collect();
        let f = Frame::from_z(vec3(v[0], v[1], v[2]), vec3(v[3], v[4], v[5]));
        let tool = match w[1] {
            "rod" => cylinder(&f, v[6], v[7]),
            "box" => block(&f, vec3(v[6], v[7], v[8])),
            "ball" => sphere(&f, v[6]),
            _ => cone(&f, v[6], v[7], v[8]),
        };
        let op = match w[2] {
            "cut" => Op::Subtract,
            "fuse" => Op::Union,
            _ => Op::Intersect,
        };
        for (_, decimals, import) in parts.iter().filter(|p| p.0 == w[0]) {
            let part = &import.bodies[0];
            let got =
                boolean(part, &tool, op).unwrap_or_else(|e| panic!("{decimals}, {line}: {e}"));
            check(&got, 1e-7).unwrap_or_else(|e| panic!("{decimals}, {line}: {e}"));
            let before = if op == Op::Intersect { 0.0 } else { mass(part).volume };
            let off = mass(&got).volume - before - v[9];
            let room = 0.01 + 0.1f64.powi(*decimals) * (50.0 + 2.0 * v[10]);
            assert!(off.abs() < room, "{decimals}, {line}: {off} mm³ off");
            cuts += 1;
        }
    }
    assert_eq!(cuts, 24 * FILES.len());
}

/// A part that is worse than rounding explains does not pass in silence.
#[test]
fn an_edge_that_is_too_far_off_is_reported() {
    let file = text("loose_fillets_6.step");
    let at = file.find("CYLINDRICAL_SURFACE(").expect("a cylinder");
    let end = at + file[at..].find(";").unwrap();
    let worse = |r: &str| {
        let line = file[at..end].replace(",3.)", r);
        assert_ne!(line, file[at..end]);
        read(format!("{}{line}{}", &file[..at], &file[end..]).as_bytes()).unwrap()
    };
    let kinds = |i: &Import| i.warnings.iter().map(|w| w.kind).collect::<Vec<_>>();
    let slightly = worse(",3.002)");
    assert_eq!(kinds(&slightly), [ErrorKind::Accuracy], "{:?}", slightly.warnings);
    assert!((slightly.bodies[0].gap() - 2e-3).abs() < 1e-4);
    let badly = worse(",3.03)");
    assert_eq!(kinds(&badly), [ErrorKind::Topology], "{:?}", badly.warnings);
    assert!(
        badly.warnings[0].to_string().contains("away from the surface of its face"),
        "{}",
        badly.warnings[0]
    );
}

/// The gaps belong to the lengths of the file, whatever their unit is.
#[test]
fn gaps_follow_the_unit_of_the_file() {
    let gaps = |b: &Body| b.edges().map(|(_, e)| e.geom.gap).fold(0.0, f64::max);
    let file = text("loose_fillets_4.step");
    let small = gaps(&load("fillets", 4).bodies[0]);
    let large = file.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT(.CENTI.,.METRE.)");
    assert_ne!(large, file);
    let large = read(large.as_bytes()).unwrap();
    assert!((gaps(&large.bodies[0]) / small - 10.0).abs() < 1e-3);
}
