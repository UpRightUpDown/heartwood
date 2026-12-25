//! Compiles the C example and the C tests, and runs them.

mod common;
use common::*;
use std::process::Command;

#[test]
fn c_programs_work() {
    let Some(cc) = Compiler::find() else { return skip("no C compiler found") };
    let files = libraries();
    let dir = scratch("c_programs");
    let import =
        if cfg!(target_env = "msvc") { ending(&files, &[".dll.lib"]) } else { shared(&files) };
    let place = shared(&files).parent().unwrap().to_owned();
    // Windows finds the library through the path.
    let mut path = vec![place];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let path = std::env::join_paths(path).unwrap();
    let start = |program| run(Command::new(program).env("PATH", &path).current_dir(&dir));

    let example = root().join("examples/plate.c");
    cc.check_cpp(&example, &dir);
    let text = start(cc.build(&example, &import, &dir, true));
    assert_eq!(text.trim(), "volume 22991.788 mm3, area 9593.911 mm2");
    let step = std::fs::read(dir.join("plate.step")).unwrap();
    let back = heartwood_step::read(&step).unwrap();
    assert!((heartwood::mass::volume(&back.bodies[0]) - 22991.788).abs() < 1e-3);
    assert!(dir.join("plate.stl").exists());

    let statics = files.iter().find(|f| {
        let f = f.to_str().unwrap();
        f.ends_with(".a") || f.ends_with(".lib") && !f.ends_with(".dll.lib")
    });
    assert_eq!(start(cc.build(&example, statics.unwrap(), &dir, false)), text);

    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    let code = readme.split_once("```c\n").unwrap().1.split_once("```").unwrap().0;
    let file = dir.join("readme.c");
    std::fs::write(&file, code).unwrap();
    let text = start(cc.build(&file, &import, &dir, true));
    assert!(readme.contains(&format!("It prints `{}`", text.trim())), "it prints {text}");

    let api = root().join("tests/api.c");
    print!("{}", start(cc.build(&api, &import, &dir, true)));

    let owning = root().join("tests/owning.cpp");
    print!("{}", start(cc.build(&owning, &import, &dir, true)));
}
