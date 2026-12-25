//! What a second review of the C interface and the command line found, mostly where the
//! work of several builders meets. A test that is ignored fails today, and says why. The
//! report is docs/research/review-interfaces-2.md.

use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{body::*, direct::*, file::*, hole::*, measure::*, sweep::*};
use heartwood_capi::{hw_free, hw_last_error};
use std::f64::consts::PI;
use std::ffi::CStr;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::ptr::null;

fn said() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
}

fn made<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> Result<Handle<T>, String> {
    let mut out = Handle::NULL;
    // SAFETY: a place that lives until the call is over.
    match make(unsafe { OutHandle::new(&mut out) }) {
        HW_OK => Ok(out),
        _ => Err(said()),
    }
}

fn free<T: Object>(h: Handle<T>) {
    assert_eq!(hw_free(Handle::from_number(h.number())), HW_OK);
}

fn v(x: f64, y: f64, z: f64) -> HwVec3 {
    HwVec3 { x, y, z }
}

fn frame(origin: HwVec3, z: HwVec3) -> HwFrame {
    HwFrame { origin, z, x: v(1.0, 0.0, 0.0) }
}

/// A place to read from.
fn at<T: Plain>(x: &T) -> In<T> {
    // SAFETY: a reference can be read, and every caller keeps it for the call.
    unsafe { In::new(x) }
}

fn cylinder(origin: HwVec3, z: HwVec3, radius: f64, height: f64) -> Handle<HwBody> {
    let f = frame(origin, z);
    made(|out| hw_cylinder(at(&f), radius, height, out)).unwrap()
}

fn block(origin: HwVec3, x: f64, y: f64, z: f64) -> Handle<HwBody> {
    let f = frame(origin, v(0.0, 0.0, 1.0));
    made(|out| hw_block(at(&f), x, y, z, out)).unwrap()
}

fn volume(b: Handle<HwBody>) -> f64 {
    let mut out = std::mem::MaybeUninit::uninit();
    // SAFETY: a place that lives until the call is over, and is filled when it is well.
    unsafe {
        assert_eq!(hw_mass(b, Out::new(out.as_mut_ptr())), HW_OK, "{}", said());
        out.assume_init().volume
    }
}

fn text(notes: Handle<HwBytes>) -> String {
    if notes.number() == 0 {
        return String::new();
    }
    let (mut data, mut size) = (null(), 0);
    // SAFETY: two places, and bytes that live until they are freed.
    unsafe {
        assert_eq!(hw_bytes_view(notes, Out::new(&mut data), Out::new(&mut size)), HW_OK);
        String::from_utf8(std::slice::from_raw_parts(data, size).to_vec()).unwrap()
    }
}

/// Cuts all tools at once, and gives the result with its notes, or the error.
fn cut(body: Handle<HwBody>, tools: &[Handle<HwBody>]) -> Result<(Handle<HwBody>, String), String> {
    let mut notes = Handle::NULL;
    // SAFETY: the list and the places live until the call is over.
    let result = made(|out| unsafe {
        let (list, notes) = (List::new(tools.as_ptr()), OutHandle::new(&mut notes));
        hw_boolean_all(body, list, tools.len(), HW_SUBTRACT, out, OutHandle::NULL, notes)
    })?;
    Ok((result, text(notes)))
}

// ------------------------------------------------------------ notes and messages

#[test]
#[ignore = "remark in heartwood-io/src/effect.rs takes two tools with one origin and one radius for \
            the same tool, so one that misses is not named"]
fn a_tool_that_misses_is_named_beside_one_with_the_same_origin() {
    let plate = block(v(-10.0, -10.0, 0.0), 20.0, 20.0, 5.0);
    let up = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 2.0, 5.0);
    let down = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, -1.0), 2.0, 5.0);
    // Alone, the lower one is named.
    let (_, alone) = cut(plate, &[down]).unwrap();
    assert!(alone.contains("changed nothing"), "{alone}");
    let (part, notes) = cut(plate, &[up, down]).unwrap();
    assert!((volume(part) - (2000.0 - 20.0 * PI)).abs() < 1e-9);
    assert!(notes.starts_with("tool 1 of 2"), "{notes:?}");
}

#[test]
#[ignore = "tell in heartwood-capi/src/body.rs names the place of the first tool that comes near the \
            body, whichever tool the kernel refused"]
fn a_refusal_names_the_place_of_the_tool_that_was_refused() {
    let shaft = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 5.0, 20.0);
    let notch = block(v(-0.5, -0.5, 19.5), 1.0, 1.0, 1.0);
    // A little thicker than the shaft and a little askew. This one is refused.
    let skin = cylinder(v(0.0, 0.0, 2.0), v(1e-7, 0.0, 1.0), 5.0000003, 20.0);
    cut(shaft, &[notch]).unwrap();
    let Err(alone) = cut(shaft, &[skin]) else { return };
    let both = cut(shaft, &[notch, skin]).err().unwrap();
    assert!(alone.contains("(-5, -5, 2)"), "{alone}");
    assert!(!both.contains("(-0.5, -0.5, 19.5)"), "{both}");
}

#[test]
#[ignore = "every boolean and hw_hole refuse a place for a report, although the start of the header \
            and the comments at hw_boolean promise one"]
fn a_boolean_gives_the_report_that_the_header_promises() {
    let (a, b) = (block(v(0.0, 0.0, 0.0), 4.0, 4.0, 4.0), block(v(3.0, 3.0, 3.0), 4.0, 4.0, 4.0));
    let mut report = Handle::NULL;
    // SAFETY: a place that lives until the call is over.
    let result =
        made(|out| hw_boolean(a, b, HW_SUBTRACT, out, unsafe { OutHandle::new(&mut report) }));
    assert!(result.is_ok(), "{result:?}", result = result.err());
    free(report);
}

// ------------------------------------------------------- numbers that are wrong

#[test]
#[ignore = "hw_path_length gives -0 and HW_OK for a path whose corners have no room for the radius"]
fn a_path_that_cannot_be_has_no_length() {
    let points = [v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(1.0, 1.0, 0.0)];
    // SAFETY: the array has three points.
    let path = made(|out| hw_path_rounded(unsafe { List::new(points.as_ptr()) }, 3, 5.0, out));
    let Ok(path) = path else { return };
    let mut length = f64::NAN;
    // SAFETY: a place that lives until the call is over.
    let status = hw_path_length(path, unsafe { Out::new(&mut length) });
    assert_ne!(status, HW_OK, "the length is {length}");
}

#[test]
#[ignore = "only hw_rotate and hw_revolve refuse more than a full turn. The start of hw_round_points \
            and the tilt of a polygon or an ellipse take 45 for radians"]
fn degrees_are_refused_wherever_an_angle_is_a_turn() {
    let body = block(v(0.0, 0.0, 0.0), 1.0, 1.0, 1.0);
    let axis = HwAxis { origin: v(0.0, 0.0, 0.0), direction: v(0.0, 0.0, 1.0) };
    assert!(made(|out| hw_rotate(body, at(&axis), 45.0, out)).is_err());

    let mut points = [v(0.0, 0.0, 0.0); 4];
    let center = v(0.0, 0.0, 0.0);
    // SAFETY: the array has room for four points.
    let list = unsafe { OutList::new(points.as_mut_ptr()) };
    assert_ne!(hw_round_points(at(&center), 10.0, 45.0, 4, list), HW_OK, "round_points");
    let polygon = [0.0, 0.0, 6.0, 10.0, 0.0, 45.0, 0.0];
    let ellipse = [0.0, 0.0, 4.0, 2.0, 45.0, 0.0, 0.0];
    for (kind, v) in [(HW_DRAW_REGULAR_POLYGON, polygon), (HW_DRAW_ELLIPSE, ellipse)] {
        let step = HwDraw { kind, turn: 0, v };
        // SAFETY: null is the world frame, and the list has one step.
        let made = made(|out| unsafe { hw_profile(In::new(null()), List::new(&step), 1, out) });
        assert!(made.is_err(), "the drawing step {kind}");
    }
}

#[test]
#[ignore = "HwMeshView has a new field at its end, and HW_ABI_VERSION is still 4. hw_mesh_view then \
            writes past the structure of a program that was built with the header before"]
fn a_larger_structure_has_a_new_version() {
    // Before the field `deviation` it had six pointers and four counts.
    let before = 10 * size_of::<usize>();
    assert!(size_of::<HwMeshView>() == before || heartwood_capi::ABI_VERSION > 4);
}

// ------------------------------------------------------------------------ files

/// A new folder that goes away with the value.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("heartwood-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
#[test]
#[ignore = "save in heartwood-io/src/save.rs makes the new file for everybody to read, and gives it \
            the rights of the old one only when it is complete"]
fn a_private_file_is_private_while_it_is_written() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Folder::new("private");
    let path = dir.0.join("part.step");
    std::fs::write(&path, "old").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    heartwood_io::save(&path, |out| {
        out.write_all(b"secret")?;
        for file in std::fs::read_dir(&dir.0)? {
            let mode = file?.metadata()?.permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "somebody else can read it: {mode:o}");
        }
        Ok(())
    })
    .unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "save replaces a link whose target does not exist yet, against its comment that a link \
            stays a link"]
fn a_link_to_a_file_that_is_not_there_yet_stays_a_link() {
    let dir = Folder::new("link");
    let link = dir.0.join("latest.step");
    std::os::unix::fs::symlink("today.step", &link).unwrap();
    heartwood_io::save(&link, |out| out.write_all(b"text")).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(dir.0.join("today.step").exists());
}

// ------------------------------------------------------------- the command line

/// Runs the program, which has to be built with the same profile before:
/// `cargo build --profile quick -p heartwood-cli`.
fn run(dir: &Folder, line: &str) -> Output {
    let test = std::env::current_exe().unwrap();
    let program = test.parent().unwrap().parent().unwrap().join("heartwood");
    let mut run = Command::new(program);
    run.current_dir(&dir.0).args(line.split(' ')).output().expect("build heartwood-cli first")
}

/// A folder with a plate that has a step: 40 x 20 x 5, and 20 high for the first 10 mm.
fn with_a_step(name: &str) -> Folder {
    let dir = Folder::new(name);
    let zero = v(0.0, 0.0, 0.0);
    let (low, high) = (block(zero, 40.0, 20.0, 5.0), block(zero, 10.0, 20.0, 20.0));
    let part = made(|out| hw_union(low, high, out)).unwrap();
    let path = std::ffi::CString::new(dir.0.join("part.step").to_str().unwrap()).unwrap();
    // SAFETY: one body, no options, and a string that lives until the call is over.
    let status = unsafe {
        let (list, path) = (List::new(&part), Text::new(path.as_ptr()));
        hw_step_save(list, 1, In::new(null()), path, OutHandle::NULL)
    };
    assert_eq!(status, HW_OK, "{}", said());
    dir
}

#[test]
#[ignore = "cut in heartwood-cli/src/main.rs makes a file with the name -, although the readme says \
            that a - stands for standard output"]
fn a_section_goes_to_standard_output() {
    let dir = with_a_step("dash");
    let out = run(&dir, "section part.step --at 0,0,3 -o -");
    assert!(!dir.0.join("-").exists());
    assert!(String::from_utf8_lossy(&out.stdout).contains("<svg"));
}

#[test]
#[ignore = "section writes SVG and image writes PNG whatever the ending is, and both end with 0"]
fn an_ending_that_stands_for_another_format_is_refused() {
    let dir = with_a_step("ending");
    for line in ["section part.step --at 0,0,3 -o cut.dxf", "image part.step -o part.jpg"] {
        assert_eq!(run(&dir, line).status.code(), Some(2), "{line}");
    }
}

#[test]
#[ignore = "hole in heartwood-cli/src/main.rs starts at the top of the box around all solids, so the \
            room for the head is cut into the air above a lower face, without a word"]
fn a_counterbore_in_the_air_is_noticed() {
    let dir = with_a_step("air");
    let line = "hole part.step --at 30,10 --diameter 4 --counterbore 8,3 -o out.step";
    let out = run(&dir, line);
    let bytes = std::fs::read(dir.0.join("out.step")).unwrap();
    let file = heartwood_io::read(&bytes, true).unwrap();
    let left = heartwood::mass::volume(&file.assembly.solids[0].body);
    // The hole starts on the face that it meets first, or the program says something.
    let whole = 4000.0 + 3000.0 - PI * (16.0 * 3.0 + 4.0 * 2.0);
    let told = String::from_utf8_lossy(&out.stderr).contains("hole:");
    assert!(told || (left - whole).abs() < 1e-6, "{left} instead of {whole}");
}

/// A cube of 5 as another program could write it, with one plane beside its edges, and its
/// name.
fn beside_its_edges(dir: &Folder, off: &str, name: &str) {
    let cube = block(v(0.0, 0.0, 0.0), 5.0, 5.0, 5.0);
    // SAFETY: one body, no options and no place for notes.
    let bytes = made(|out| unsafe {
        hw_step_bytes(List::new(&cube), 1, In::new(null()), out, OutHandle::NULL)
    });
    let file = text(bytes.unwrap()).replacen("(5.,0.,0.)", &format!("(5.,0.,{off})"), 1);
    std::fs::write(dir.0.join("cube.step"), file.replace("'Part'", name)).unwrap();
}

#[test]
#[ignore = "draw and image in heartwood-cli never check a solid, and end with 0 where the other \
            commands name a fault"]
fn a_picture_of_a_faulty_solid_ends_with_1() {
    let dir = Folder::new("faulty");
    beside_its_edges(&dir, "0.5", "'Part'");
    assert_eq!(run(&dir, "info cube.step").status.code(), Some(1));
    for line in ["image cube.step -o cube.png", "draw cube.step cube.svg"] {
        assert_eq!(run(&dir, line).status.code(), Some(1), "{line}");
    }
}

#[test]
#[ignore = "quoted in heartwood-cli/src/report.rs escapes only what is below the space, and some \
            terminals take the character 9B for the start of a command"]
fn no_control_character_of_a_name_reaches_the_terminal() {
    let dir = Folder::new("control");
    beside_its_edges(&dir, "0.", "'\\X\\9B31m'");
    let out = String::from_utf8(run(&dir, "info --json cube.step").stdout).unwrap();
    assert!(out.contains("31m"), "{out}");
    assert!(!out.chars().any(|c| c.is_control() && c != '\n'), "{out:?}");
}

#[test]
#[ignore = "it passes, but needs heartwood-cli to be built before with the same profile"]
fn the_drawing_of_a_section_is_close_to_the_circle() {
    let dir = Folder::new("round");
    let disc = cylinder(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), 50.0, 5.0);
    let path = std::ffi::CString::new(dir.0.join("disc.step").to_str().unwrap()).unwrap();
    // SAFETY: one body, no options, and a string that lives until the call is over.
    let status = unsafe {
        let (list, path) = (List::new(&disc), Text::new(path.as_ptr()));
        hw_step_save(list, 1, In::new(null()), path, OutHandle::NULL)
    };
    assert_eq!(status, HW_OK, "{}", said());
    run(&dir, "section disc.step --at 0,0,2 -o disc.svg");
    let svg = std::fs::read_to_string(dir.0.join("disc.svg")).unwrap();
    let path = svg.split("<path d=\"M").nth(1).unwrap().split('Z').next().unwrap();
    let points: Vec<[f64; 2]> = path
        .split('L')
        .map(|p| p.split(' ').map(|x| x.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap())
        .collect();
    assert!(points.len() > 20);
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let middle = (0.5 * (a[0] + b[0])).hypot(0.5 * (a[1] + b[1]));
        // A ten-thousandth of the size, and the four digits in the file.
        assert!((middle - 50.0).abs() < 0.0142 + 1e-4, "{middle} between {a:?} and {b:?}");
    }
}

/// The length of a turned axis is 1 up to rounding, and a turn is no change of size.
#[test]
fn faces_can_be_turned_by_any_whole_degree() {
    let b = block(v(0.0, 0.0, 0.0), 2.0, 3.0, 4.0);
    let all = [0u32, 1, 2, 3, 4, 5];
    for (x, y, z) in [(1.0, 1.0, 0.0), (1.0, 0.0, 1.0), (1.0, 1.0, 1.0), (1.0, 2.0, 3.0)] {
        let n = f64::sqrt(x * x + y * y + z * z);
        let (x, y, z) = (x / n, y / n, z / n);
        for degrees in 0..180 {
            let (s, c) = f64::from(degrees).to_radians().sin_cos();
            let k = 1.0 - c;
            let turn = HwTransform {
                m: [
                    [c + x * x * k, x * y * k - z * s, x * z * k + y * s, 0.0],
                    [y * x * k + z * s, c + y * y * k, y * z * k - x * s, 0.0],
                    [z * x * k - y * s, z * y * k + x * s, c + z * z * k, 0.0],
                ],
            };
            // SAFETY: the array lives until the call is over.
            let faces = unsafe { List::new(all.as_ptr()) };
            let turned = made(|out| hw_move_faces(b, faces, all.len(), at(&turn), out))
                .unwrap_or_else(|e| panic!("{degrees} degrees: {e}"));
            assert!((volume(turned) - 24.0).abs() < 1e-9);
            free(turned);
        }
    }
    free(b);
}
