//! Runs the tests of the Python package with the library of this build.

mod common;
use common::*;
use std::process::Command;

/// Python 3.10 or later, or the one that the variable `PYTHON` names.
fn python() -> Option<String> {
    let chosen = std::env::var("PYTHON").ok();
    let names = chosen.map_or(vec!["python3".into(), "python".into()], |p| vec![p]);
    names.into_iter().find(|p| {
        let check = "import sys; sys.exit(sys.version_info < (3, 10))";
        Command::new(p).args(["-c", check]).output().is_ok_and(|o| o.status.success())
    })
}

#[test]
fn the_python_package_works() {
    let Some(python) = python() else { return skip("no Python 3.10 or later found") };
    let out = Command::new(python)
        .args(["-X", "faulthandler", "-m", "unittest", "discover", "-s", "tests", "-t", "."])
        .current_dir(root().join("../../python"))
        .env("HEARTWOOD_LIBRARY", shared(&libraries()))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    println!("{text}");
    assert!(out.status.success());
}
