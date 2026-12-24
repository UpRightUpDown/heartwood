//! Runs the program the way a shell does.

use heartwood::boolean::subtract;
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::primitives::{block, cylinder, sphere};
use heartwood::{Body, mass};
use heartwood_step::WriteOptions;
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

    fn run(&self, line: &str) -> Ran {
        self.run_with(line, b"")
    }

    fn run_with(&self, line: &str, input: &[u8]) -> Ran {
        let mut child = Command::new(env!("CARGO_BIN_EXE_heartwood"))
            .args(line.split_whitespace())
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
        heartwood_step::read(&data).unwrap().bodies.iter().map(mass::volume).collect()
    }

    fn exists(&self, file: &str) -> bool {
        self.0.join(file).exists()
    }
}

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

    let r = p.run("info --json plate.step broken.step");
    assert_eq!(r.code, 1);
    for part in [
        "[{\"file\":\"plate.step\",\"solids\":[{\"name\":",
        "\"faces\":7,",
        "\"surfaces\":{\"plane\":6,\"cylinder\":1}",
        "\"min\":[0.0,0.0,0.0],\"max\":[80.0,50.0,6.0]",
        "\"valid\":true,\"fault\":null",
        "\"warnings\":[]},\n{\"file\":\"broken.step\"",
        "\"warnings\":[\"line ",
    ] {
        assert!(r.text.contains(part), "{part} is not in\n{}", r.text);
    }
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

    // A face that lies beside its edges.
    let text = std::fs::read_to_string(p.0.join("plate.step")).unwrap();
    let moved = text.replacen("80.,", "80.01,", 1);
    assert_ne!(text, moved);
    std::fs::write(p.0.join("moved.step"), moved).unwrap();
    let r = p.run("check moved.step");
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
    let r = p.run("boolean intersect pair.step pin.step -o none.step");
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("nothing is left") && p.volumes("none.step").is_empty());
}

#[test]
fn mistakes_are_explained() {
    let p = Place::new("mistakes");
    std::fs::write(p.0.join("text.step"), "hello").unwrap();
    for (line, words) in [
        ("", "a command is missing"),
        ("melt plate.step", "no command \"melt\""),
        ("info", "a file is missing"),
        ("info --cord 1 plate.step", "no option --cord"),
        ("info missing.step", "missing.step: "),
        ("info text.step", "text.step: line 1"),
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
    for command in ["info", "check", "convert", "boolean"] {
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
