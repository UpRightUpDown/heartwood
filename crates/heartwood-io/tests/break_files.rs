//! Formats, limits and files. Each test is here because a fault went unnoticed without
//! it. The report is docs/research/break-step.md.

use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::mesh::{Mesh, MeshOptions};
use heartwood::primitives::*;
use heartwood::topo::FaceId;
use heartwood::{Body, Placed};
use heartwood_io::*;
use heartwood_step::{Assembly, Child, Part};
use std::fs;
use std::path::PathBuf;

/// An empty folder.
fn place(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("break_files").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn cube(at: Vec3, size: f64) -> Body {
    block(&Frame::WORLD.at(at), vec3(size, size, size))
}

#[test]
fn every_ending_has_its_format() {
    for (ending, format) in [
        ("hw", Format::Heartwood),
        ("step", Format::Step),
        ("stp", Format::Step),
        ("p21", Format::Step),
        ("stl", Format::Stl),
        ("obj", Format::Obj),
        ("ply", Format::Ply),
        ("glb", Format::Glb),
    ] {
        assert_eq!(Format::from_path(format!("a.{ending}").as_ref()), Some(format));
        assert_eq!(format.is_mesh(), !["hw", "step", "stp", "p21"].contains(&ending));
    }
}

#[test]
fn a_body_that_is_far_out_on_any_side_gets_a_warning() {
    // Only one corner is beyond 1e7, and only in one direction.
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for side in [1.0, -1.0] {
            let b = |far: f64| cube(axis * (side * far) - vec3(0.5, 0.5, 0.5), 1.0);
            assert!(reach_warning(&b(1.0000001e7)).is_some(), "{axis:?} {side}");
            assert!(reach_warning(&b(0.9999999e7)).is_none(), "{axis:?} {side}");
        }
    }
    let long = block(&Frame::WORLD.at(vec3(-1.5e7, 0.0, 0.0)), vec3(1.5e7, 1.0, 1.0));
    assert!(reach_warning(&long).unwrap().contains("1.5e7"));
}

/// A solid near the origin that is placed three times: close by, far out, and farther.
#[test]
fn the_farthest_place_of_a_solid_is_the_one_to_warn_about() {
    let mut a = Assembly::of("", [("Cube", &cube(Vec3::ZERO, 1.0))]);
    let to =
        |x: f64| Child { part: 0, name: String::new(), motion: Transform::translate(Vec3::X * x) };
    a.parts
        .push(Part { children: vec![to(5.0), to(2e7), to(7e7), to(-3e7)], ..Default::default() });
    a.roots = vec![1];
    let got = far_solids(&a, &a.placed());
    assert_eq!(got.len(), 1);
    assert!(got[0].contains("7.0e7"), "{got:?}");
    a.parts[1].children.truncate(1);
    assert!(far_solids(&a, &a.placed()).is_empty());
}

/// Around a circle of radius `r`, a step of 1e-4 radians has the height r * 1e-8 / 8. A
/// chord that asks for less is refused, and one that is a little larger is not.
#[test]
fn chords_are_refused_where_the_smallest_step_ends() {
    let w = Frame::WORLD;
    let tube = heartwood::convert::to_nurbs(&cylinder(&w, 1.0, 1.0)).unwrap();
    for (name, b, r) in [
        ("cylinder", cylinder(&w, 4.0, 1.0), 4.0),
        ("ball", sphere(&w, 4.0), 4.0),
        ("ring", torus(&w, 3.0, 1.0), 4.0),
        ("cone", cone(&w, 1.0, 4.0, 1.0), 4.0),
    ] {
        let go = |chord: f64| check(&b, &MeshOptions { chord, angle: 0.5 });
        let least = r * 1e-8 / 8.0 / 0.48;
        for k in [0.2, 0.5, 0.99] {
            assert!(matches!(go(k * least), Err(MeshError::TooFine { .. })), "{name} {k}");
        }
        assert!(!matches!(go(1.01 * least), Err(MeshError::TooFine { .. })), "{name}");
    }
    // A cone between two slanted planes has no round edge, so only its side tells how
    // large it is.
    let slant = |z: f64, up: f64| {
        let f = Frame::from_z(vec3(0.0, 0.0, z), vec3(0.3, 0.0, 1.0) * up);
        block(&f.at(f.o - f.x * 40.0 - f.y * 40.0), vec3(80.0, 80.0, 80.0))
    };
    let mut cut = cone(&w, 6.0, 1.0, 10.0);
    for tool in [slant(6.0, 1.0), slant(4.0, -1.0)] {
        cut = heartwood::boolean::subtract(&cut, &tool).unwrap();
    }
    assert!(
        cut.edges().all(|(_, e)| !matches!(e.geom.curve, heartwood::geom::Curve::Circle { .. }))
    );
    let got = check(&cut, &MeshOptions { chord: 5e-9, angle: 0.5 });
    assert!(matches!(got, Err(MeshError::TooFine { .. })), "{got:?}");
    for (angle, ok) in [(1.1e-4, true), (0.9e-4, false), (1e-6, false)] {
        let got = check(&tube, &MeshOptions { chord: 1.0, angle });
        assert_eq!(matches!(got, Err(MeshError::TooFine { .. })), !ok, "{angle}: {got:?}");
    }
}

/// Bodies that are small enough one by one and too large together.
#[test]
fn many_bodies_share_one_limit() {
    let ball = sphere(&Frame::WORLD, 10.0);
    let opt = MeshOptions { chord: 1e-4, angle: 0.5 };
    let one = points(&ball, &opt);
    assert!(one < MOST_POINTS);
    let n = (MOST_POINTS / one) as usize + 1;
    let ball = Placed::from(ball);
    let many = vec![ball.clone(); n];
    assert!(matches!(mesh_all(&many, &opt), Err(MeshError::TooLarge(x)) if x > MOST_POINTS));
    let few = mesh_all(&[ball.clone(), ball.clone(), ball], &MeshOptions::default()).unwrap();
    assert_eq!(few.len(), 3);
}

/// One triangle in the plane z = `z`, with more points than normals.
fn triangle(z: f64, face: u32) -> Mesh {
    Mesh {
        positions: vec![[0.0, 0.0, z], [1.0, 0.0, z], [0.0, 1.0, z]],
        normals: vec![[0.0, 0.0, 1.0]],
        triangles: vec![[0, 1, 2]],
        triangle_normals: vec![[0, 0, 0]],
        face_of_triangle: vec![FaceId(face)],
        bad_faces: vec![FaceId(face)],
        deviation: 0.1 * f64::from(face),
    }
}

#[test]
fn joined_meshes_keep_points_normals_and_faces_apart() {
    let all = join(&[triangle(0.0, 4), triangle(1.0, 0), triangle(2.0, 2)]);
    assert_eq!(all.triangles, [[0, 1, 2], [3, 4, 5], [6, 7, 8]]);
    assert_eq!(all.triangle_normals, [[0; 3], [1; 3], [2; 3]]);
    assert_eq!(all.face_of_triangle, [4, 5, 8].map(FaceId));
    assert_eq!(all.bad_faces, [4, 5, 8].map(FaceId));
    assert_eq!(all.deviation, 0.4, "the largest of the three");
    assert_eq!((all.positions.len(), all.normals.len()), (9, 3));
}

#[test]
fn a_file_of_meshes_has_its_own_form() {
    let pair = [triangle(0.0, 0), triangle(1.0, 0)];
    let go = |f: Format, m: &[Mesh]| {
        let mut out = Vec::new();
        write_meshes(f, m, &mut out).unwrap();
        out
    };
    let text = String::from_utf8(go(Format::StlText, &pair)).unwrap();
    assert_eq!((text.matches("facet normal").count(), text.matches("endfacet").count()), (2, 2));
    // Two objects in one scene, and one object in the other formats.
    let glb = go(Format::Glb, &pair);
    let json = String::from_utf8_lossy(&glb).into_owned();
    assert_eq!(json.matches("\"POSITION\"").count(), 2, "{json}");
    let obj = String::from_utf8(go(Format::Obj, &pair)).unwrap();
    assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 2);
}

/// A small cap of a large ball has few points inside, whatever the ball would have.
#[test]
fn the_estimate_for_a_small_cap_is_small() {
    let f = Frame::WORLD;
    let cap = heartwood::boolean::intersect(
        &sphere(&f, 100.0),
        &cylinder(&f.at(vec3(0.0, 0.0, 50.0)), 2.0, 90.0),
    );
    let cap = cap.unwrap();
    let opt = MeshOptions { chord: 1e-3, angle: 0.5 };
    let (guess, real) = (points(&cap, &opt), mesh(&cap, &opt).unwrap().positions.len() as f64);
    assert!((0.5..8.0).contains(&(guess / real)), "{guess} for {real}");
}

fn step(b: &Body) -> Vec<u8> {
    let mut out = Vec::new();
    heartwood_step::write(&[b], &Default::default(), &mut out).unwrap();
    out
}

#[test]
fn a_file_is_well_if_nothing_about_it_is_a_guess() {
    let good = step(&cube(Vec3::ZERO, 1.0));
    assert!(read(&good, true).unwrap().well);
    // A solid without one of its faces is left out.
    let t = String::from_utf8(good.clone()).unwrap();
    let at = t.find("=CLOSED_SHELL('',(").unwrap() + 18;
    let cut = at + t[at..].find(',').unwrap() + 1;
    let c = read(format!("{}{}", &t[..at], &t[cut..]).as_bytes(), true).unwrap();
    assert!(!c.well && c.warnings.len() == 1, "{:?}", c.warnings);
    // A solid that is less exact than usual is still a good one.
    let loose = concat!(env!("CARGO_MANIFEST_DIR"), "/../heartwood-step/tests/data/loose.step");
    let c = read(&fs::read(loose).unwrap(), true).unwrap();
    assert!(c.well && c.warnings.len() == 1, "{:?}", c.warnings);
    assert!(c.assembly.solids[0].tolerance > 1e-6);
    // The same body in a file of Heartwood. The checker of the kernel looks at
    // other places of its edges than the reader, so the two numbers are only about the same.
    let b = &c.assembly.solids[0].body;
    let off = c.assembly.solids[0].tolerance;
    let c = read(&native([(&**b, "loose")]), true).unwrap();
    let told = c.assembly.solids[0].tolerance;
    assert!(c.well && off < 2.0 * told && told < 20.0 * off, "{told} for {off}");
    assert!(c.warnings[0].contains("less exact"), "{:?}", c.warnings);
    // Nobody has asked.
    let c = read(&native([(&**b, "loose")]), false).unwrap();
    assert!(c.well && c.warnings.is_empty());
    // Far out, in either format.
    let far = cube(vec3(2e7, 0.0, 0.0), 10.0);
    for data in [step(&far), native([(&far, "")])] {
        let c = read(&data, true).unwrap();
        assert!(
            !c.well && c.warnings.iter().any(|w| w.contains("from the origin")),
            "{:?}",
            c.warnings
        );
    }
    // A body that is open.
    let mut open = cube(Vec3::ZERO, 1.0);
    let first = open.faces().next().unwrap().0;
    open.remove_face(first).unwrap();
    let c = read(&native([(&open, "")]), true).unwrap();
    assert!(!c.well && c.warnings[0].starts_with("body 0: "), "{:?}", c.warnings);
}

fn one(name: &str, b: &Body) -> Vec<(String, Body)> {
    vec![(name.into(), b.clone())]
}

#[test]
fn a_file_that_changed_is_not_written_over() {
    let path = place("changed").join("a.hw");
    let mut v = Versions::open(&path).unwrap();
    v.append(one("a", &cube(Vec3::ZERO, 1.0))).unwrap();
    // Another program made it longer, and then shorter.
    let whole = fs::read(&path).unwrap();
    for data in [[&whole[..], b"more"].concat(), whole[..whole.len() - 1].to_vec()] {
        fs::write(&path, &data).unwrap();
        let e = v.append(one("b", &cube(Vec3::ZERO, 2.0))).unwrap_err().to_string();
        assert!(e.contains("has changed since it was opened"), "{e}");
        assert_eq!(fs::read(&path).unwrap(), data);
    }
    // After a failure the file as it is now counts.
    fs::write(&path, &whole).unwrap();
    v.append(one("b", &cube(Vec3::ZERO, 2.0))).unwrap();
    assert_eq!(Versions::open(&path).unwrap().len(), 2);
    // A file that appeared after a new one was begun.
    let new = place("appeared").join("a.hw");
    let mut v = Versions::open(&new).unwrap();
    fs::write(&new, "something").unwrap();
    v.append(one("a", &cube(Vec3::ZERO, 1.0))).unwrap_err();
    assert_eq!(fs::read(&new).unwrap(), b"something");
}

/// The damaged end is longer than the version that takes its place.
#[test]
fn nothing_of_a_damaged_end_stays() {
    let path = place("end").join("a.hw");
    let mut v = Versions::open(&path).unwrap();
    v.append(one("a", &cube(Vec3::ZERO, 1.0))).unwrap();
    let whole = fs::read(&path).unwrap();
    fs::write(&path, [&whole[..], &[7; 100_000]].concat()).unwrap();
    let mut v = Versions::open(&path).unwrap();
    v.append(one("a", &cube(Vec3::ZERO, 1.0))).unwrap();
    assert!(fs::metadata(&path).unwrap().len() < 3 * whole.len() as u64);
    let v = Versions::open(&path).unwrap();
    assert_eq!(v.len(), 2);
    assert!(v.get(1, true).unwrap().well);
}

#[cfg(unix)]
fn put(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    save(path, |out| out.write_all(text.as_bytes()))
}

#[cfg(unix)]
#[test]
fn a_link_stays_a_link_and_rights_stay_as_they_are() {
    use std::os::unix::fs::PermissionsExt;
    let dir = place("links");
    let (file, link) = (dir.join("file.stl"), dir.join("link.stl"));
    put(&file, "one").unwrap();
    std::os::unix::fs::symlink(&file, &link).unwrap();
    for mode in [0o600, 0o640, 0o755] {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        put(&link, &format!("{mode:o}")).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&file).unwrap(), format!("{mode:o}"));
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, mode);
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
}

/// A pipe cannot be replaced by a file. Somebody reads from it while it is written.
#[cfg(unix)]
#[test]
fn a_pipe_stays_a_pipe() {
    use std::os::unix::fs::FileTypeExt;
    let pipe = place("pipe").join("pipe.stl");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    if !made.is_ok_and(|s| s.success()) {
        return;
    }
    // Opened for both, so that nothing here waits for the other side.
    let mut both = fs::OpenOptions::new().read(true).write(true).open(&pipe).unwrap();
    put(&pipe, "through").unwrap();
    assert!(fs::metadata(&pipe).unwrap().file_type().is_fifo());
    let mut got = [0; 7];
    std::io::Read::read_exact(&mut both, &mut got).unwrap();
    assert_eq!(&got, b"through");
}

/// The same body again adds next to nothing to a file.
#[test]
fn a_version_adds_only_what_is_new() {
    let path = place("small").join("a.hw");
    let mut b = cube(Vec3::ZERO, 9.0);
    for i in 0..9 {
        let at = Frame::WORLD.at(vec3(1.5 + 3.0 * (i % 3) as f64, 1.5 + 3.0 * (i / 3) as f64, 0.0));
        b = heartwood::boolean::subtract(&b, &cylinder(&at, 1.0, 9.0)).unwrap();
    }
    let mut v = Versions::open(&path).unwrap();
    let size = || fs::metadata(&path).unwrap().len();
    v.append(one("a", &b)).unwrap();
    let first = size();
    for _ in 0..3 {
        let before = size();
        v.append(one("a", &b)).unwrap();
        assert!(size() - before < 100 && first > 1000, "{} {first}", size() - before);
    }
}

/// The test runs itself once more in a shell that lets no file grow beyond some thousand
/// bytes. There the second version does not fit, and nothing of it stays.
#[cfg(unix)]
#[test]
fn a_version_that_does_not_fit_leaves_nothing_behind() {
    const NAME: &str = "a_version_that_does_not_fit_leaves_nothing_behind";
    const PLACE: &str = "HEARTWOOD_BREAK_FILES";
    let balls = |n: usize| -> Vec<(String, Body)> {
        let ball = |i: usize| sphere(&Frame::WORLD.at(vec3(3.0 * i as f64, 0.1, 0.2)), 1.3);
        (0..n).map(|i| (format!("ball {i}"), ball(i))).collect()
    };
    if let Some(path) = std::env::var_os(PLACE) {
        let mut v = Versions::open(&PathBuf::from(path)).unwrap();
        assert!(v.append(balls(900)).is_err());
        return;
    }
    let path = place("full").join("a.hw");
    Versions::open(&path).unwrap().append(balls(1)).unwrap();
    let before = fs::read(&path).unwrap();
    let done = std::process::Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 16; exec \"$0\" --exact \"$1\""])
        .arg(std::env::current_exe().unwrap())
        .arg(NAME)
        .env(PLACE, &path)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(done.status.success() && said.contains("1 passed"), "{said}");
    assert!(fs::read(&path).unwrap() == before);
}
