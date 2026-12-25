//! Files of either format, and files that grow by a version at a time.

use heartwood::boolean::subtract;
use heartwood::math::{Frame, vec::vec3};
use heartwood::primitives::{block, cylinder};
use heartwood::topo::Body;
use heartwood_io::{ReadError, Versions, native, read};
use std::fs;
use std::path::PathBuf;

/// An empty folder.
fn place(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("versions").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn plate() -> Body {
    block(&Frame::WORLD, vec3(90.0, 90.0, 5.0))
}

fn drilled(b: &Body, i: usize) -> Body {
    let at = vec3(9.0 + 8.0 * (i % 10) as f64, 9.0 + 8.0 * (i / 10) as f64, 0.0);
    subtract(b, &cylinder(&Frame::WORLD.at(at), 2.0, 5.0)).unwrap()
}

fn one(name: &str, b: &Body) -> Vec<(String, Body)> {
    vec![(name.into(), b.clone())]
}

fn faces(v: &Versions, i: usize) -> Vec<usize> {
    let c = v.get(i, true).unwrap();
    assert!(c.well && c.warnings.is_empty(), "{:?}", c.warnings);
    c.assembly.solids.iter().map(|s| s.body.face_count()).collect()
}

#[test]
fn the_first_bytes_tell_the_format() {
    let (a, b) = (plate(), drilled(&plate(), 0));
    let mut step = Vec::new();
    heartwood_step::write(&[&a, &b], &Default::default(), &mut step).unwrap();
    for data in [step, native([(&a, "a"), (&b, "b")]), native([(&a, ""), (&b, "")])] {
        let c = read(&data, true).unwrap();
        assert!(c.well && c.warnings.is_empty(), "{:?}", c.warnings);
        let faces: Vec<_> = c.placed.iter().map(|p| c.assembly.body(p).face_count()).collect();
        assert_eq!(faces, [6, 7]);
    }
    let names = |data: &[u8]| {
        let c = read(data, true).unwrap();
        c.placed.iter().map(|p| c.assembly.name(p).to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(names(&native([(&a, "a"), (&b, "")])), ["a", ""]);
    assert_eq!(names(&native([(&a, ""), (&b, "")])), ["", ""]);
    // A file without a version, and one that a program took for text.
    let whole = native([(&a, "a")]);
    let text = |e: Result<heartwood_io::Contents, ReadError>| e.unwrap_err().to_string();
    assert_eq!(text(read(&whole[..10], true)), "the file holds no version");
    let mangled = [&whole[..5], &whole[6..]].concat();
    assert_eq!(text(read(&mangled, true)), "this is not a file of Heartwood");
}

#[test]
fn versions_are_added_and_read_again() {
    let path = place("grow").join("model.hw");
    let mut v = Versions::open(&path).unwrap();
    assert!(v.is_empty() && !path.exists());
    assert_eq!(v.get(0, true).unwrap_err().to_string(), "the file holds no version");
    let mut b = plate();
    for i in 0..60 {
        v.append(one("plate", &b)).unwrap();
        b = drilled(&b, i);
    }
    let size = || fs::metadata(&path).unwrap().len();
    let before = size();
    v.append(one("plate", &b)).unwrap();
    let step = size() - before;
    assert_eq!((v.len(), faces(&v, 60), faces(&v, 3)), (61, vec![66], vec![9]));
    drop(v);

    // The next program goes on, and writes no more than the first one would.
    let mut v = Versions::open(&path).unwrap();
    assert_eq!((v.len(), faces(&v, 60)), (61, vec![66]));
    let last = v.get(60, true).unwrap().assembly.solids.remove(0).body;
    let before = size();
    let next = drilled(&last, 60);
    v.append(vec![("plate".into(), next.clone()), ("pin".into(), plate())]).unwrap();
    assert!(size() - before < 4 * step, "{} {step}", size() - before);
    assert_eq!((v.len(), faces(&v, 61)), (62, vec![67, 6]));
    // All of it is there again.
    let v = Versions::open(&path).unwrap();
    assert_eq!((v.len(), faces(&v, 61), faces(&v, 0)), (62, vec![67, 6], vec![6]));
    assert_eq!(
        v.get(62, true).unwrap_err().to_string(),
        "there is no version 62, only 62, counted from 0"
    );
    // A reader who wants one thing gets the last version.
    let c = read(&fs::read(&path).unwrap(), true).unwrap();
    assert_eq!(c.assembly.solids.len(), 2);
}

#[test]
fn a_damaged_end_is_named_and_then_written_over() {
    let path = place("damage").join("model.hw");
    let mut v = Versions::open(&path).unwrap();
    for i in 0..3 {
        v.append(one("plate", &drilled(&plate(), i))).unwrap();
    }
    let whole = fs::read(&path).unwrap();
    // The power failed in the middle of a write, and some of the file is only zeros.
    let zeros = [&whole[..], &[0; 40]].concat();
    for (data, left) in [(&whole[..whole.len() - 7], 2), (&zeros[..], 3)] {
        fs::write(&path, data).unwrap();
        let mut v = Versions::open(&path).unwrap();
        assert_eq!(v.len(), left);
        let c = v.get(left - 1, true).unwrap();
        assert!(!c.well && c.warnings[0].contains("damaged or not complete"), "{:?}", c.warnings);
        v.append(one("plate", &plate())).unwrap();
        let v = Versions::open(&path).unwrap();
        assert_eq!((v.len(), faces(&v, left)), (left + 1, vec![6]));
    }
}

#[test]
fn nothing_is_written_when_another_program_was_there() {
    let dir = place("others");
    let path = dir.join("model.hw");
    let mut v = Versions::open(&path).unwrap();
    v.append(one("plate", &plate())).unwrap();
    let mut other = Versions::open(&path).unwrap();
    other.append(one("plate", &drilled(&plate(), 0))).unwrap();
    let before = fs::read(&path).unwrap();
    let e = v.append(one("plate", &plate())).unwrap_err().to_string();
    assert!(e.contains("has changed since it was opened"), "{e}");
    assert!(fs::read(&path).unwrap() == before && v.len() == 1);
    // While somebody else writes.
    let lock = fs::OpenOptions::new().write(true).open(&path).unwrap();
    lock.lock().unwrap();
    let e = other.append(one("plate", &plate())).unwrap_err().to_string();
    assert!(e.contains("another program is writing"), "{e}");
    drop(lock);
    other.append(one("plate", &plate())).unwrap();
    assert_eq!(faces(&Versions::open(&path).unwrap(), 2), [6]);

    // Two that both start the same new file.
    let new = dir.join("new.hw");
    let (mut a, mut b) = (Versions::open(&new).unwrap(), Versions::open(&new).unwrap());
    a.append(one("plate", &plate())).unwrap();
    assert!(b.append(one("plate", &plate())).is_err());
    // A STEP file is not written over, whatever its name is.
    let step = dir.join("part.hw");
    fs::write(&step, "ISO-10303-21;").unwrap();
    let e = Versions::open(&step).unwrap_err().to_string();
    assert_eq!(e, "this is not a file of Heartwood");
}

/// The versions from before a file was opened are as whole after it has grown, and what
/// was damaged at its end is gone then.
#[test]
fn versions_from_before_stay_whole_when_the_file_grows() {
    let path = place("older").join("model.hw");
    Versions::open(&path).unwrap().append(one("plate", &plate())).unwrap();
    for torn in [0, 25] {
        let mut data = fs::read(&path).unwrap();
        data.extend(vec![7; torn]);
        fs::write(&path, data).unwrap();
        let mut v = Versions::open(&path).unwrap();
        let old = v.get(0, true).unwrap();
        assert_eq!((old.well, old.warnings.len()), (torn == 0, (torn > 0) as usize));
        v.append(one("drilled", &drilled(&plate(), torn))).unwrap();
        for i in 0..v.len() {
            assert_eq!(faces(&v, i), [if i == 0 { 6 } else { 7 }]);
        }
    }
}
