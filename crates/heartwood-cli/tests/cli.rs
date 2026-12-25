//! Runs the program the way a shell does.

use heartwood::Body;
use heartwood::boolean::subtract;
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform};
use heartwood::primitives::{block, cylinder, sphere, torus};
use heartwood_step::{Assembly, Child, Part, WriteOptions, read_assembly, write_assembly};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Place(PathBuf);

struct Ran {
    code: i32,
    out: Vec<u8>,
    text: String,
    err: String,
}

impl Place {
    /// An empty directory with these files:
    ///
    /// - `plate.step`: a block of 80 x 50 x 6 with a hole of radius 5
    /// - `pin.step`: a pin of radius 8 and height 20 beside the hole
    /// - `pair.step`: two balls of radius 3
    /// - `broken.step`: two solids, one of which has a surface that nobody knows
    /// - `kit.step`: an assembly of the plate and two copies of a smaller assembly,
    ///   which has the pin twice
    fn new(name: &str) -> Place {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |x, y, z| Frame::WORLD.at(vec3(x, y, z));
        let place = Place(dir);
        let hole = cylinder(&at(20.0, 25.0, 0.0), 5.0, 6.0);
        let plate = subtract(&block(&Frame::WORLD, vec3(80.0, 50.0, 6.0)), &hole).unwrap();
        let pin = cylinder(&at(50.0, 25.0, 0.0), 8.0, 20.0);
        let balls = [sphere(&Frame::WORLD, 3.0), sphere(&at(9.0, 0.0, 0.0), 3.0)];
        place.step("plate.step", "Plate", &[&plate]);
        place.step("pin.step", "Pin", &[&pin]);
        place.step("pair.step", "Pair", &[&balls[0], &balls[1]]);
        place.step("broken.step", "Broken", &[&pin, &balls[0]]);
        let mut kit = Assembly::of("Kit", [("Plate", &plate), ("Pin", &pin)]);
        let child = |part, name: &str, x, y| Child {
            part,
            name: name.into(),
            motion: Transform { t: vec3(x, y, 0.0), ..Transform::IDENTITY },
        };
        kit.parts.pop();
        for (name, children) in [
            ("Pair", vec![child(1, "left", 0.0, 0.0), child(1, "right", 20.0, 0.0)]),
            ("Kit", vec![child(0, "", 0.0, 0.0), child(2, "", 0.0, 0.0), child(2, "", 0.0, 90.0)]),
        ] {
            kit.parts.push(Part { name: name.into(), solids: vec![], children });
        }
        kit.roots = vec![3];
        place.assembly("kit.step", &kit);
        let text = std::fs::read_to_string(place.0.join("broken.step")).unwrap();
        let text = text.replace("SPHERICAL_SURFACE", "STRANGE_SURFACE");
        std::fs::write(place.0.join("broken.step"), text).unwrap();
        place
    }

    fn step(&self, file: &str, name: &str, bodies: &[&Body]) {
        let options = WriteOptions { name: name.into(), ..Default::default() };
        let file = std::fs::File::create(self.0.join(file)).unwrap();
        heartwood_step::write(bodies, &options, file).unwrap();
    }

    fn assembly(&self, file: &str, a: &Assembly) {
        let file = std::fs::File::create(self.0.join(file)).unwrap();
        write_assembly(a, &Default::default(), file).unwrap();
    }

    fn read(&self, file: &str) -> Assembly {
        read_assembly(&std::fs::read(self.0.join(file)).unwrap(), &Default::default()).unwrap().0
    }

    fn run(&self, line: &str) -> Ran {
        self.run_with(line, b"")
    }

    fn run_with(&self, line: &str, input: &[u8]) -> Ran {
        let mut child = Command::new(env!("CARGO_BIN_EXE_heartwood"))
            .args(line.split_whitespace().map(|w| w.trim_matches('"')))
            .current_dir(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A program that stops early does not read all of it.
        let _ = child.stdin.take().unwrap().write_all(input);
        let out = child.wait_with_output().unwrap();
        Ran {
            code: out.status.code().unwrap(),
            text: String::from_utf8_lossy(&out.stdout).into_owned(),
            out: out.stdout,
            err: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn volumes(&self, file: &str) -> Vec<f64> {
        let data = std::fs::read(self.0.join(file)).unwrap();
        heartwood_step::read(&data).unwrap().bodies.iter().map(|b| b.mass().volume).collect()
    }

    fn exists(&self, file: &str) -> bool {
        self.0.join(file).exists()
    }
}

/// A solid with free-form faces, and one with an edge beside its faces.
const FAN: &[u8] = include_bytes!("../../heartwood-step/tests/data/fan.step");
const LOOSE: &[u8] = include_bytes!("../../heartwood-step/tests/data/loose.step");

const PI: f64 = std::f64::consts::PI;
const PLATE: f64 = 24000.0 - 150.0 * PI;
const PIN: f64 = 1280.0 * PI;

fn near(got: &[f64], want: &[f64]) {
    let close = got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6 * b);
    assert!(got.len() == want.len() && close, "{got:?} is not {want:?}");
}

#[test]
fn info_tells_the_numbers() {
    let p = Place::new("info");
    let r = p.run("info plate.step pair.step");
    assert_eq!((r.code, &r.err[..]), (0, ""));
    for part in [
        "plate.step: 1 solid\n",
        "7 faces, 14 edges, 8 vertices, 1 shell\n",
        "6 planes, 1 cylinder",
        "0 0 0 to 80 50 6",
        "volume    23528.7611 mm3",
        "valid     yes",
        "pair.step: 2 solids\n",
        "1 sphere",
    ] {
        assert!(r.text.contains(part), "{part} is not in\n{}", r.text);
    }

    // Kinds of surfaces have a name for many.
    p.step("ring.step", "Ring", &[&torus(&Frame::WORLD, 9.0, 2.0)]);
    std::fs::write(p.0.join("fan.step"), FAN).unwrap();
    let r = p.run("info ring.step fan.step");
    for part in
        [" 1 torus\n", " 3 free-form surfaces\n", "    centroid  0 0 0\n", " 0 0 -4.5 to 5 5 3.2\n"]
    {
        assert!(r.text.contains(part), "{part} is not in\n{}", r.text);
    }

    let r = p.run("info --json plate.step broken.step");
    assert_eq!(r.code, 1);
    for part in [
        "[{\"file\":\"plate.step\",\"solids\":[{\"name\":",
        "\"faces\":7,",
        "\"surfaces\":{\"plane\":6,\"cylinder\":1}",
        "\"min\":[0.0,0.0,0.0],\"max\":[80.0,50.0,6.0]",
        "\"valid\":true,\"tolerance\":1e-6,\"fault\":null",
        "\"warnings\":[]},\n{\"file\":\"broken.step\"",
        "\"warnings\":[\"line ",
    ] {
        assert!(r.text.contains(part), "{part} is not in\n{}", r.text);
    }
}

/// A solid that is placed often is shown once, and the total counts all places.
#[test]
fn info_adds_up_an_assembly() {
    let p = Place::new("total");
    let r = p.run("info kit.step --density 7850");
    assert_eq!((r.code, &r.err[..]), (0, ""));
    for part in [
        "kit.step: 5 solids, 2 different\n",
        "  solid 1 \"Plate\"\n    counts    7 faces",
        "  solid 2 \"Pin\"\n    places    4, and this is the first\n",
        "    mass      0.184700775 kg\n",
        "  all 5 solids\n    volume    39613.7155 mm3\n",
        "    mass      0.310967667 kg\n",
    ] {
        assert!(r.text.contains(part), "{part} is not in\n{}", r.text);
    }
    assert!(!p.run("info kit.step").text.contains("mass"));
    let r = p.run("info --json --density 7850 kit.step");
    for part in
        ["\"name\":\"Pin\",\"places\":4,", "\"total\":{\"volume\":39613.71", "\"mass\":0.31096"]
    {
        assert!(r.text.contains(part), "{part} is not in\n{}", r.text);
    }

    // The same part at twice its size has eight times the volume.
    let mut a = p.read("pin.step");
    let twice = Transform { scale: 2.0, ..Transform::IDENTITY };
    let children =
        [Transform::IDENTITY, twice].map(|motion| Child { part: 0, name: "".into(), motion });
    a.parts.push(Part { name: "Both".into(), solids: vec![], children: children.into() });
    a.roots = vec![1];
    p.assembly("both.step", &a);
    let r = p.run("info both.step");
    let total = format!("  all 2 solids\n    volume    {:.4} mm3\n", 9.0 * PIN);
    assert!(r.text.contains(&total), "{total} is not in\n{}", r.text);
}

/// An edge of this solid lies up to 0.00001 mm from its faces. The checker
/// refuses that unless it is told, and so the program tells it.
#[test]
fn a_solid_that_is_less_exact_is_checked_with_its_own_tolerance() {
    let p = Place::new("loose");
    std::fs::write(p.0.join("loose.step"), LOOSE).unwrap();
    let r = p.run("check --quick loose.step");
    assert_eq!(r.code, 0, "{}{}", r.text, r.err);
    let off = r.text.split_once(" valid within ").unwrap().1.split_once(" mm").unwrap().0;
    let off: f64 = off.parse().unwrap();
    assert!(off > 1e-6 && off < 3e-5, "{}", r.text);
    assert!(r.err.contains("away from its faces"), "{}", r.err);
    let r = p.run("info loose.step");
    assert!(r.code == 0 && r.text.contains("valid     yes within "), "{}", r.text);
    // A user who asks for more gets the answer to that.
    assert_eq!(p.run("check --quick --tolerance 1e-6 loose.step").code, 1);
    // The solid is no less exact in a file of Heartwood, and that says so as well.
    p.run("convert loose.step loose.hw");
    let r = p.run("check --quick loose.hw");
    assert_eq!(r.code, 0, "{}{}", r.text, r.err);
    let own = r.text.split_once(" valid within ").unwrap().1.split_once(" mm").unwrap().0;
    let own: f64 = own.parse().unwrap();
    assert!(own >= off && own < 1.1 * off, "{off:e} and {own:e}");
    assert_eq!(p.run("check --quick --tolerance 1e-6 loose.hw").code, 1);
}

#[test]
fn check_has_exit_codes() {
    let p = Place::new("check");
    let r = p.run("check plate.step pair.step");
    assert_eq!((r.code, r.text.matches(": valid\n").count()), (0, 3), "{}{}", r.text, r.err);
    assert_eq!(p.run("check --quick --tolerance 1e-3 plate.step").code, 0);
    let r = p.run("check broken.step");
    assert_eq!((r.code, r.text.lines().count()), (1, 1));
    assert!(r.err.starts_with("broken.step: line "));
    assert_eq!(p.run("check plate.step missing.step").code, 2);

    // A face that lies beside its edges. The solid says how far, and passes with that only.
    let text = std::fs::read_to_string(p.0.join("plate.step")).unwrap();
    let moved = text.replacen("80.,", "80.005,", 1);
    assert_ne!(text, moved);
    std::fs::write(p.0.join("moved.step"), moved).unwrap();
    let r = p.run("check --tolerance 1e-3 moved.step");
    assert_eq!(r.code, 1, "{}{}", r.text, r.err);

    // Far bodies are not audited, because that would not end.
    p.step(
        "far.step",
        "Far",
        &[&block(&Frame::WORLD.at(vec3(1e9, 0.0, 0.0)), vec3(9.0, 9.0, 9.0))],
    );
    let r = p.run("check far.step");
    assert_eq!(r.code, 1);
    assert!(r.text.contains("not audited") && r.err.contains("from the origin"), "{}", r.text);
}

#[test]
fn convert_writes_every_format() {
    let p = Place::new("convert");
    for (line, start) in [
        ("plate.step a.stl", &b""[..]),
        ("plate.step a.obj", b""),
        ("plate.step a.ply", b"ply"),
        ("plate.step a.glb", b"glTF"),
        ("plate.step text --format stl-text", b"solid"),
        ("plate.step b.step --name Other --schema ap242", b"ISO-10303-21"),
    ] {
        let r = p.run(&format!("convert {line}"));
        assert_eq!((r.code, &r.text[..]), (0, ""), "{line}: {}", r.err);
        let file = line.split(' ').nth(1).unwrap();
        assert!(std::fs::read(p.0.join(file)).unwrap().starts_with(start), "{line}");
    }
    near(&p.volumes("b.step"), &[PLATE]);
    let text = std::fs::read_to_string(p.0.join("b.step")).unwrap();
    assert!(text.contains("'Other'") && text.contains("AP242"));

    let size = |line: &str| p.run(&format!("convert plate.step - --format stl {line}")).out.len();
    assert!(size("--chord 0.0001") > size("--chord=1"));
    assert!(size("--chord 1 --angle 1") > size("--chord 1 --angle 45"));

    // Two solids stay two solids.
    assert_eq!(p.run("convert pair.step c.step").code, 0);
    near(&p.volumes("c.step"), &[36.0 * PI; 2]);

    // The rest of a broken file is written, but not in silence.
    let r = p.run("convert broken.step d.step");
    assert_eq!(r.code, 1);
    near(&p.volumes("d.step"), &[PIN]);
}

/// Names, the tree and the places stay, and a part that is placed four times is
/// in the file once.
#[test]
fn convert_keeps_an_assembly() {
    let p = Place::new("assembly");
    // `boolean` takes its result with -o, and so does this.
    let r = p.run("convert kit.step -o again.step --unit in");
    assert_eq!((r.code, &r.err[..]), (0, "again.step: 5 solids, 19 faces\n"));
    let (a, b) = (p.read("kit.step"), p.read("again.step"));
    let names = |a: &Assembly| a.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!((names(&b), b.solids.len()), (names(&a), 2));
    assert_eq!(names(&a), ["Plate", "Pin", "Pair", "Kit"]);
    let places = |a: &Assembly| a.placed().iter().map(|p| p.motion.t).collect::<Vec<_>>();
    for (x, y) in places(&a).into_iter().zip(places(&b)) {
        assert!(x.dist(y) < 1e-9, "{x:?} {y:?}");
    }
    assert!(std::fs::read_to_string(p.0.join("again.step")).unwrap().contains("INCH"));

    // A name is for the whole.
    assert_eq!(p.run("convert kit.step b.step --name Set").code, 0);
    assert_eq!(names(&p.read("b.step")), ["Plate", "Pin", "Pair", "Set"]);
    // A mesh has every copy.
    let r = p.run("convert kit.step kit.glb --chord 0.1");
    assert!(r.code == 0 && r.err.starts_with("kit.glb: 5 solids, "), "{}", r.err);

    // Eighteen levels that each place the one below twice. A list of the solids needs
    // little memory, but a mesh of all of them would need far too much.
    let mut a = p.read("plate.step");
    for i in 0..12 {
        let at = Frame::WORLD.at(vec3(5.0 + 6.0 * i as f64, 5.0, 0.0));
        let drilled = subtract(&a.solids[0].body, &cylinder(&at, 2.0, 6.0)).unwrap();
        a.solids[0].body = drilled.into();
    }
    for part in 0..18 {
        let child = Child { part, name: String::new(), motion: Transform::IDENTITY };
        let children = vec![child.clone(), child];
        a.parts.push(Part { name: String::new(), solids: vec![], children });
    }
    a.roots = vec![18];
    p.assembly("many.step", &a);
    let r = p.run("info many.step");
    assert!(r.code == 0 && r.text.contains("places    262144"), "{}{}", r.text, r.err);
    let r = p.run("convert many.step many.stl");
    assert!(r.code == 2 && r.err.contains("million points"), "{}", r.err);
    let r = p.run("convert many.step many.hw");
    assert!(r.code == 2 && r.err.contains("have 4980736 faces together"), "{}", r.err);
}

/// Everything comes back from a file of Heartwood, and a version can be chosen.
#[test]
fn files_of_heartwood_go_in_and_out() {
    let p = Place::new("native");
    let r = p.run("convert kit.step kit.hw");
    assert_eq!((r.code, &r.err[..]), (0, "kit.hw: 5 solids, 19 faces\n"));
    let r = p.run("info kit.hw --density 7850");
    assert!(r.code == 0 && r.text.contains("mass      0.310967667 kg\n"), "{}{}", r.text, r.err);
    let r = p.run("convert kit.hw back.step");
    assert_eq!(r.code, 0, "{}", r.err);
    let a = p.read("back.step");
    let names: Vec<&str> = a.solids.iter().map(|s| &s.name[..]).collect();
    assert_eq!(names, ["Plate", "Pin", "Pin", "Pin", "Pin"]);
    // The format shows in the first bytes, not only in the name.
    std::fs::copy(p.0.join("kit.hw"), p.0.join("odd.step")).unwrap();
    assert_eq!(p.run("check odd.step").text.matches(": valid\n").count(), 5);
    assert_eq!(p.run("boolean subtract plate.step pin.step -o part.hw").code, 0);

    let mut model = heartwood_io::Versions::open(&p.0.join("model.hw")).unwrap();
    let mut b = block(&Frame::WORLD, vec3(40.0, 10.0, 5.0));
    for i in 0..3 {
        model.append(vec![("Bar".into(), b.clone())]).unwrap();
        let at = Frame::WORLD.at(vec3(10.0 + 10.0 * i as f64, 5.0, 0.0));
        b = subtract(&b, &cylinder(&at, 2.0, 5.0)).unwrap();
    }
    model.append(vec![("Bar".into(), b.clone()), (String::new(), b)]).unwrap();
    let r = p.run("versions model.hw kit.hw");
    let want = "model.hw: 4 versions\n  1    1 solid    \"Bar\"\n  2    1 solid    \"Bar\"\n  \
                3    1 solid    \"Bar\"\n  4    2 solids   \"Bar\"\n\
                kit.hw: 1 version\n  1    5 solids   \"Plate\", \"Pin\"\n";
    assert_eq!((r.code, &r.text[..]), (0, want));
    assert!(p.run("info model.hw").text.starts_with("model.hw: 2 solids\n"));
    let r = p.run("info model.hw --version 2");
    assert!(r.text.contains("    counts    7 faces"), "{}", r.text);
    assert_eq!(p.run("convert model.hw first.step --version 1").code, 0);
    near(&p.volumes("first.step"), &[2000.0]);

    // A file that was cut off keeps what is whole, and says so.
    let data = std::fs::read(p.0.join("model.hw")).unwrap();
    std::fs::write(p.0.join("model.hw"), &data[..data.len() - 5]).unwrap();
    for line in ["versions model.hw", "info model.hw", "check model.hw"] {
        let r = p.run(line);
        assert!(r.code == 1 && r.err.contains("damaged or not complete"), "{line}: {}", r.err);
    }
}

#[test]
fn distances_and_clashes_name_the_solids() {
    let p = Place::new("relate");
    let ball = sphere(&Frame::WORLD.at(vec3(40.0, 10.0, 11.0)), 3.0);
    p.step("ball.step", "Ball", &[&ball]);
    let r = p.run("distance plate.step ball.step");
    let want = "plate.step: solid \"Plate\" and ball.step: solid \"Ball\": 2 mm apart, from 40 10 6 to \
                40 10 8\n";
    assert_eq!((r.code, &r.text[..]), (0, want));
    assert!(
        p.run("distance ball.step kit.step").text.contains("kit.step: solid 1 \"Plate\": 2 mm")
    );
    assert!(p.run("distance plate.step pin.step").text.ends_with("\"Pin\": overlap\n"));

    let r = p.run("clash plate.step ball.step");
    assert_eq!((r.code, &r.text[..]), (0, "2 solids: 0 pairs that overlap, 0 that touch\n"));
    let r = p.run("clash plate.step ball.step --clearance 2.5");
    assert!(r.code == 1 && r.text.contains("2 mm apart"), "{}", r.text);
    assert!(r.text.ends_with(", 1 that are closer than 2.5 mm\n"), "{}", r.text);
    let r = p.run("clash plate.step pin.step ball.step");
    assert_eq!(r.code, 1);
    assert!(r.text.contains("\"Plate\" and pin.step: solid \"Pin\": overlap\n"), "{}", r.text);
    // Parts that touch are how an assembly is meant to be.
    p.step(
        "lid.step",
        "Lid",
        &[&block(&Frame::WORLD.at(vec3(0.0, 0.0, 6.0)), vec3(80.0, 9.0, 1.0))],
    );
    let r = p.run("clash plate.step lid.step");
    assert!(r.code == 0 && r.text.contains(": touch at "), "{}", r.text);
}

#[test]
fn a_section_has_an_area_and_a_drawing() {
    let p = Place::new("section");
    let r = p.run("section plate.step -o cut.svg");
    let want = "plate.step: solid \"Plate\"\n    area      3921.46018 mm2\n    \
                outlines  1 outline, 1 hole\n    curves    4 lines, 1 circle\n";
    assert_eq!((r.code, &r.text[..], &r.err[..]), (0, want, ""));
    let picture = std::fs::read_to_string(p.0.join("cut.svg")).unwrap();
    assert!(picture.starts_with("<svg ") && picture.ends_with("</svg>\n"));
    assert!(picture.contains("width=\"83.2000mm\" height=\"53.2000mm\""), "{picture}");
    assert_eq!((picture.matches('M').count(), picture.matches('Z').count()), (2, 2));
    let r = p.run("section plate.step --at 20,25,3 --normal 0,-1,0");
    assert!(r.text.contains("area      420 mm2\n    outlines  2 outlines, 0 holes"), "{}", r.text);
    assert!(p.run("section plate.step --at 0,0,9").text.contains("misses all solids"));
    for (line, words) in [
        ("section plate.step --at 1,2", "must be like 0,0,2.5"),
        ("section plate.step --at 1,2,x", "must be like 0,0,2.5"),
        ("section plate.step --normal 0,0,0", "no normal"),
        ("section plate.step pin.step", "needs one file"),
        ("distance plate.step", "needs two files"),
        ("clash", "a file is missing"),
        ("versions plate.step", "not a file of Heartwood"),
        ("info plate.step --version 1", "not a file of Heartwood"),
        ("info plate.step --version 0", "must be 1 or more"),
        ("convert plate.step a.hw --chord 1", "for meshes only"),
        ("convert plate.step a.hw --unit mm", "for STEP files only"),
    ] {
        let r = p.run(line);
        assert!(r.code == 2 && r.err.contains(words), "{line}: {}", r.err);
    }
}

#[test]
fn a_drawing_has_visible_and_hidden_lines() {
    let p = Place::new("drawing");
    // From above the plate is a rectangle and a circle, and what lies below them is not
    // drawn a second time.
    let r = p.run("draw plate.step top.svg --view top");
    assert_eq!((r.code, &r.err[..]), (0, "top.svg: 5 lines, 0 of them hidden\n"));
    let picture = std::fs::read_to_string(p.0.join("top.svg")).unwrap();
    assert!(picture.starts_with("<svg ") && picture.ends_with("</svg>\n"), "{picture}");
    // Two file names are enough, and an assembly is drawn in its place.
    let r = p.run("kit.step kit.dxf");
    assert_eq!(r.code, 0, "{}", r.err);
    let drawing = std::fs::read_to_string(p.0.join("kit.dxf")).unwrap();
    assert!(drawing.contains("HIDDEN-SHARP") && drawing.trim_end().ends_with("EOF"));
    let front = p.run("draw pin.step -o front.svg --view 0,1,0 --up 0,0,1");
    assert_eq!(&front.err[..], "front.svg: 4 lines, 0 of them hidden\n");
    let slanted = |more: &str| p.run(&format!("draw pin.step pin.svg {more}")).err;
    assert_eq!(slanted(""), "pin.svg: 5 lines, 1 of them hidden\n");
    assert_eq!(slanted("--visible --sharp"), "pin.svg: 4 lines, 0 of them hidden\n");
    for (line, words) in [
        ("draw plate.step", "an input file and a drawing"),
        ("draw plate.step a.png", ".svg or .dxf"),
        ("draw plate.step a.svg --view above", "must be like"),
        ("draw plate.step a.svg --view 0,0,0", "direction"),
        ("missing.step a.svg", "missing.step: "),
    ] {
        let r = p.run(line);
        assert!(r.code == 2 && r.err.contains(words), "{line}: {}", r.err);
    }
    assert!(!p.exists("a.svg"));
}

#[test]
fn results_keep_their_names() {
    let p = Place::new("names");
    for (line, want) in [
        ("subtract kit.step pair.step", &["Plate", "Pin", "Pin", "Pin", "Pin", "Kit"][..]),
        ("subtract plate.step pin.step", &["Plate"]),
        ("subtract plate.step pin.step --name Base", &["Base"]),
        ("union plate.step pin.step", &["Plate"]),
        ("intersect pin.step plate.step", &["Pin"]),
    ] {
        let r = p.run(&format!("boolean {line} -o out.step"));
        assert_eq!(r.code, 0, "{line}: {}", r.err);
        let a = p.read("out.step");
        let names: Vec<&str> = a.parts.iter().map(|p| &p.name[..]).collect();
        assert_eq!(names, want, "{line}");
        assert!(a.solids.iter().zip(want).all(|(s, want)| s.name == *want), "{line}");
    }
}

#[test]
fn a_failed_save_leaves_the_old_file_alone() {
    let p = Place::new("save");
    let file = p.0.join("old.stl");
    std::fs::write(&file, "old").unwrap();
    let count = || std::fs::read_dir(&p.0).unwrap().count();
    let before = count();
    assert_eq!(p.run("convert plate.step old.stl --chord 1e-12").code, 2);
    let mut rights = std::fs::metadata(&file).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(&file, rights.clone()).unwrap();
    let r = p.run("convert plate.step old.stl");
    #[allow(clippy::permissions_set_readonly_false, reason = "the file goes away")]
    rights.set_readonly(false);
    std::fs::set_permissions(&file, rights).unwrap();
    assert!(r.code == 2 && r.err.contains("old.stl: this file is read-only"), "{}", r.err);
    assert_eq!((&std::fs::read_to_string(&file).unwrap()[..], count()), ("old", before));
    assert_eq!(p.run("convert plate.step old.stl").code, 0);
    assert!(std::fs::read(&file).unwrap().len() > 84 && count() == before);
}

#[test]
fn files_can_come_and_go_through_pipes() {
    let p = Place::new("pipes");
    let plate = std::fs::read(p.0.join("plate.step")).unwrap();
    let stl = p.run_with("convert - - --format stl", &plate);
    assert_eq!(stl.code, 0, "{}", stl.err);
    let count = u32::from_le_bytes(stl.out[80..84].try_into().unwrap()) as usize;
    assert_eq!(stl.out.len(), 84 + 50 * count);
    let step = p.run_with("boolean subtract - pin.step -o - --format step", &plate);
    let check = p.run_with("check -", &step.out);
    assert_eq!(check.code, 0, "{}{}", check.text, check.err);
}

#[test]
fn booleans_have_the_right_volume() {
    let p = Place::new("boolean");
    let common = 384.0 * PI;
    for (line, want) in [
        ("union plate.step pin.step", &[PLATE + PIN - common][..]),
        ("subtract plate.step pin.step", &[PLATE - common]),
        ("subtract pin.step plate.step pair.step", &[PIN - common]),
        ("intersect plate.step pin.step", &[common]),
        ("union pair.step", &[72.0 * PI]),
    ] {
        let r = p.run(&format!("boolean {line} -o out.step"));
        assert_eq!(r.code, 0, "{line}: {}", r.err);
        // Reading splits a body with two lumps.
        near(&[p.volumes("out.step").iter().sum()], want);
    }
    let r = p.run("boolean subtract pair.step pin.step --output=out.stl");
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("out.stl: 2 solids"));
    // `check` refuses a file without a solid, so none is written.
    let r = p.run("boolean intersect pair.step pin.step -o none.step");
    assert!(r.code == 1 && r.err.contains("the intersection left nothing"), "{}", r.err);
    assert!(r.err.contains("none.step: not written. --force writes it anyway"), "{}", r.err);
    assert!(!p.exists("none.step"));
    let r = p.run("boolean intersect pair.step pin.step -o none.step --force");
    assert!(r.code == 0 && p.volumes("none.step").is_empty(), "{}", r.err);
}

/// A cut that does nothing is well, but somebody should know.
#[test]
fn cuts_that_do_nothing_are_named() {
    let p = Place::new("idle");
    let r = p.run("boolean subtract plate.step pair.step -o a.step");
    assert_eq!(r.code, 0, "{}", r.err);
    // One of the balls cuts a corner of the plate, and the other one its side.
    assert!(!r.err.contains("nothing"), "{}", r.err);
    p.step("far.step", "Far", &[&sphere(&Frame::WORLD.at(vec3(0.0, 0.0, 99.0)), 3.0)]);
    let r = p.run("boolean subtract plate.step far.step -o b.step");
    assert!(r.code == 0 && r.err.contains("the cut changed nothing: the tool, from (-3, -3, 96)"));
    let r = p.run("boolean subtract pair.step far.step -o c.step");
    assert!(r.err.contains("no tool cut anything from the 2 solids"), "{}", r.err);
    let r = p.run("boolean subtract plate.step far.step pin.step -o d.step");
    assert!(r.err.contains("tool 0 of 2, counted from 0, cut nothing"), "{}", r.err);
}

/// A solid with a face that lies 3 mm beside its edges.
fn faulty() -> Body {
    let cube = block(&Frame::WORLD, vec3(5.0, 5.0, 5.0));
    let mut out = Body::new();
    for (_, v) in cube.vertices() {
        out.add_vertex(v.p);
    }
    for (_, e) in cube.edges() {
        out.add_edge(e.geom.clone(), e.v);
    }
    for (i, (_, f)) in cube.faces().enumerate() {
        let by = if i == 0 { f.normal(vec3(0.0, 0.0, 0.0)) * 3.0 } else { vec3(0.0, 0.0, 0.0) };
        let (surface, _) = f.surface.transformed(&Transform::translate(by));
        let loops = f.loops.iter().cloned();
        out.add_face(heartwood::topo::Face::with_loops(surface, f.sense, loops));
    }
    out
}

#[test]
fn what_the_checker_refuses_is_not_written() {
    let p = Place::new("faulty");
    let bad = heartwood_io::native([(&faulty(), "Cube")]);
    std::fs::write(p.0.join("bad.hw"), bad).unwrap();
    let good = block(&Frame::WORLD.at(vec3(9.0, 0.0, 0.0)), vec3(1.0, 1.0, 1.0));
    p.step("good.step", "Good", &[&good]);
    for line in [
        "convert bad.hw out.step",
        "convert bad.hw out.stl",
        "convert bad.hw out.hw",
        "boolean union bad.hw good.step -o out.step",
        "boolean subtract bad.hw good.step -o out.step",
    ] {
        let r = p.run(line);
        assert_eq!(r.code, 1, "{line}: {}", r.err);
        assert!(r.err.contains("\"Cube\" has a fault: edge "), "{line}: {}", r.err);
        assert!(r.err.contains(" is 3.0e0 off face 0, and 4.0e-6 is allowed, near ("), "{}", r.err);
        let out = line.split(' ').find(|w| w.starts_with("out.")).unwrap();
        assert!(!p.exists(out), "{line} wrote a file");
    }
    // The user who insists gets the file, and is told all the same.
    let r = p.run("convert bad.hw out.hw --force");
    assert!(p.exists("out.hw") && r.err.contains("has a fault"), "{}", r.err);
    // Commands that write nothing do their work and end with 1.
    for line in
        ["distance bad.hw good.step", "clash bad.hw good.step", "section bad.hw", "info bad.hw"]
    {
        let r = p.run(line);
        assert!(r.code == 1 && !r.text.is_empty(), "{line}: {}{}", r.text, r.err);
    }
    // A file as other programs write it, with one plane beside the edges.
    let text = std::fs::read_to_string(p.0.join("plate.step")).unwrap();
    std::fs::write(p.0.join("moved.step"), text.replacen("80.,", "83.,", 1)).unwrap();
    let r = p.run("convert moved.step out.step");
    assert!(r.code != 0 && !p.exists("out.step"), "{}", r.err);
}

#[test]
fn holes_go_through_or_to_a_depth() {
    let p = Place::new("hole");
    let blank = 24000.0 - 150.0 * PI;
    for (line, gone) in [
        ("plate.step --at 60,20 --diameter 6", 54.0 * PI),
        ("plate.step --at 60,20,6 --diameter 6 --depth 2", 18.0 * PI),
        ("plate.step --at 60,20;70,40 --diameter 6", 108.0 * PI),
        ("plate.step --at 60,20 --diameter 6 --counterbore 10,2", (50.0 + 36.0) * PI),
        ("plate.step --at 60,20 --diameter 6 --countersink 10", (98.0 / 3.0 + 36.0) * PI),
        ("plate.step --at 60,20 --diameter 6 --countersink 10,90", (98.0 / 3.0 + 36.0) * PI),
        ("plate.step --at 80,10,3 --normal 1,0,0 --diameter 2 --depth 10", 10.0 * PI),
    ] {
        let r = p.run(&format!("hole {line} -o out.step"));
        assert_eq!(r.code, 0, "{line}: {}", r.err);
        near(&p.volumes("out.step"), &[blank - gone]);
        assert_eq!(p.read("out.step").parts[0].name, "Plate");
    }
    let r = p.run("hole plate.step --at 60,20,0 --diameter 6 -o out.step");
    assert!(r.code == 0 && r.err.contains("the cut changed nothing: the hole, "), "{}", r.err);
    for (line, words) in [
        ("--diameter 5", "--at is missing"),
        ("--at 5,5", "--diameter is missing"),
        ("--at 5 --diameter 5", "must be like 10,5 or 10,5,2"),
        ("--at 5,5;x,2 --diameter 5", "must be like 10,5 or 10,5,2"),
        ("--at 5,5 --diameter 5 --counterbore 9", "must be like 10,5, not"),
        ("--at 5,5 --diameter 5 --countersink 9,180", "is 180 degrees, but must be below 180"),
        ("--at 5,5 --diameter 5 --counterbore 9,2 --countersink 9", "and not both"),
        ("--at 5,5 --diameter 5 --counterbore 4,2", "must be wider than the hole with 5"),
        ("--at 5,5 --diameter 5 --normal 0,0,0", "--normal has no direction"),
    ] {
        let r = p.run(&format!("hole plate.step {line} -o out.step"));
        assert!(r.code == 2 && r.err.contains(words), "{line}: {}", r.err);
    }
}

#[test]
fn images_are_png_files() {
    let p = Place::new("image");
    let r = p.run("image kit.step -o kit.png --size 200,100 --from 0,0,1");
    assert_eq!((r.code, &r.err[..]), (0, ""));
    let data = std::fs::read(p.0.join("kit.png")).unwrap();
    assert!(data.starts_with(b"\x89PNG") && data[16..24] == [0, 0, 0, 200, 0, 0, 0, 100]);
    assert_eq!(p.run("image plate.step -o -").out[..4], *b"\x89PNG");
    for line in ["--size 5000,10", "--size 0.5,10", "--from 0,0,0", "--size 5"] {
        let r = p.run(&format!("image plate.step -o x.png {line}"));
        assert_eq!(r.code, 2, "{line}: {}", r.err);
    }
}

#[test]
fn mistakes_are_explained() {
    let p = Place::new("mistakes");
    std::fs::write(p.0.join("text.step"), "hello").unwrap();
    std::fs::create_dir(p.0.join("folder.step")).unwrap();
    p.step("empty.step", "Empty", &[]);
    std::fs::write(p.0.join("plate.stl"), "solid x\n facet normal 0 0 1\n").unwrap();
    for (line, words) in [
        ("", "a command is missing"),
        ("melt plate.step", "no command \"melt\""),
        ("info", "a file is missing"),
        ("info --cord 1 plate.step", "no option --cord"),
        ("info missing.step", "missing.step: "),
        ("info text.step", "text.step: line 1"),
        ("info .", ".: this is a folder"),
        ("info --density 0 plate.step", "above 0"),
        ("check empty.step", "empty.step: the file holds no solids"),
        ("convert plate.step folder.step", "folder.step: this is a folder"),
        ("convert plate.step a.step -o b.step", "an input and an output"),
        ("convert plate.step -o a.dwg", "names no format"),
        ("convert plate.step a.step --unit ell", "no unit \"ell\""),
        ("convert plate.step a.stl --unit cm", "for STEP files only"),
        ("check --tolerance 0 plate.step", "above 0"),
        ("check --tolerance nan plate.step", "above 0"),
        ("check --tolerance", "needs a value"),
        ("check --quick=1 plate.step", "takes no value"),
        ("check --quick --quick plate.step", "twice"),
        ("convert plate.step", "an input and an output"),
        ("convert plate.step a.dwg", "names no format"),
        ("convert plate.step a.stl --format gif", "no format \"gif\""),
        ("convert plate.step a.stl --schema ap214", "for STEP files only"),
        ("convert plate.step a.step --chord 1", "for meshes only"),
        ("convert plate.step a.step --schema ap203", "no schema"),
        ("convert plate.step a.stl --chord 1e-12", "too fine"),
        ("convert plate.step no/such/place.stl", "no/such/place.stl: "),
        ("boolean plate.step pin.step -o a.step", "no operation \"plate.step\""),
        ("boolean union plate.step pin.step", "-o FILE"),
        ("boolean subtract plate.step -o a.step", "two files"),
        ("info plate.stl", "plate.stl: this is an STL file, which holds triangles"),
    ] {
        let r = p.run(line);
        assert_eq!(r.code, 2, "{line}: {}{}", r.text, r.err);
        assert!(r.err.contains(words), "{line}: {}", r.err);
    }
    assert!(!p.exists("a.step") && !p.exists("a.stl"));
    // Two dashes end the options.
    assert!(p.run("info -- --json").err.contains("--json: "));
}

#[test]
fn help_names_every_option() {
    let p = Place::new("help");
    let r = p.run("help");
    assert_eq!((r.code, &r.err[..]), (0, ""));
    for command in [
        "info", "check", "convert", "versions", "distance", "clash", "section", "draw", "boolean",
        "hole", "image",
    ] {
        assert!(r.text.contains(&format!("heartwood {command} ")));
        let help = p.run(&format!("help {command}")).text;
        assert_eq!(p.run(&format!("{command} --help")).text, help);
        assert_eq!(p.run(&format!("{command} plate.step -h")).text, help);
    }
    assert!(p.run("help boolean").text.contains("-o, --output FILE"));
    assert_eq!(p.run("--version").text, concat!("heartwood ", env!("CARGO_PKG_VERSION"), "\n"));
    assert_eq!(p.run("help melt").code, 2);
}

/// Every line of the README that starts with a dollar gives what follows it.
#[test]
fn the_readme_is_right() {
    let p = Place::new("readme");
    let text = include_str!("../README.md").replace("\r\n", "\n");
    let mut lines = 0;
    for block in text.split("```console\n").skip(1) {
        let block = block.split("```").next().unwrap();
        for step in block.split("$ heartwood ").skip(1) {
            let (line, want) = step.split_once('\n').unwrap();
            let r = p.run(line);
            assert_eq!(r.code, 0, "{line}: {}", r.err);
            assert_eq!(r.text + &r.err, want, "{line}");
            lines += 1;
        }
    }
    assert!(lines >= 4);
}
