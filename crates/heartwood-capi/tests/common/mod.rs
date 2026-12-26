//! Finds the shared library, C compilers and Python for the tests that need
//! them.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// A directory of its own for the files of one test.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Says why a test does nothing. Where the tools must be there, as on the build
/// servers, that is a failure.
pub fn skip(why: &str) {
    assert!(std::env::var_os("HEARTWOOD_ALL_TESTS").is_none(), "{why}");
    eprintln!("SKIPPED: {why}");
}

/// The profile that these tests were built with. Another one would compile the whole kernel
/// again. Cargo puts the tests in a directory with the name of the profile.
fn profile() -> String {
    let program = std::env::current_exe().unwrap();
    let names: Vec<_> = program.iter().map(|n| n.to_str().unwrap()).collect();
    let inside = names.iter().rposition(|n| ["build", "deps"].contains(n)).unwrap();
    match names[inside - 1] {
        "debug" => "test",
        name => name,
    }
    .to_owned()
}

/// The files that cargo makes of this crate: the shared library, its import
/// library on Windows, and the static library.
pub fn libraries() -> Vec<PathBuf> {
    // Tests are linked with the library, but only cargo knows where it is.
    let profile = profile();
    let out = Command::new(env!("CARGO"))
        .args(["build", "-p", "heartwood-capi", "--lib", "--message-format=json", "--profile"])
        .arg(profile)
        .current_dir(root())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().rfind(|l| l.contains(r#""name":"heartwood_capi""#)).unwrap();
    let list = line.split_once(r#""filenames":["#).unwrap().1.split_once(']').unwrap().0;
    list.split(',').map(|s| s.trim_matches('"').replace("\\\\", "\\").into()).collect()
}

pub fn ending(files: &[PathBuf], endings: &[&str]) -> PathBuf {
    let ends = |f: &&PathBuf| endings.iter().any(|e| f.to_str().unwrap().ends_with(e));
    files.iter().find(ends).unwrap_or_else(|| panic!("no {endings:?} in {files:?}")).clone()
}

/// The library that programs load.
pub fn shared(files: &[PathBuf]) -> PathBuf {
    ending(files, &[".dll", ".so", ".dylib"])
}

/// A C compiler and the variables it needs.
pub struct Compiler {
    program: PathBuf,
    microsoft: bool,
    variables: Vec<(String, String)>,
}

impl Compiler {
    pub fn find() -> Option<Compiler> {
        let works = |p: &str, arg: &str| Command::new(p).arg(arg).output().is_ok();
        let plain =
            |p: &str, microsoft| Compiler { program: p.into(), microsoft, variables: Vec::new() };
        if let Ok(cc) = std::env::var("CC") {
            let microsoft = Path::new(&cc).file_stem().is_some_and(|s| s == "cl");
            return Some(plain(&cc, microsoft));
        }
        if cfg!(target_env = "msvc") {
            return if works("cl", "/?") { Some(plain("cl", true)) } else { Self::visual_studio() };
        }
        let found = ["cc", "gcc", "clang"].into_iter().find(|p| works(p, "--version"))?;
        Some(plain(found, false))
    }

    /// Asks the installer of Visual Studio where it is, and its setup script which
    /// variables the compiler needs.
    fn visual_studio() -> Option<Compiler> {
        let programs = std::env::var("ProgramFiles(x86)").ok()?;
        let found = Command::new(
            Path::new(&programs).join("Microsoft Visual Studio/Installer/vswhere.exe"),
        )
        .args(["-latest", "-products", "*", "-property", "installationPath", "-requires"])
        .arg("Microsoft.VisualStudio.Component.VC.Tools.x86.x64")
        .output()
        .ok()?;
        let place = String::from_utf8(found.stdout).ok()?;
        let script = Path::new(place.trim()).join("VC/Auxiliary/Build/vcvars64.bat");
        let file = scratch("compiler").join("variables.bat");
        let text = format!("@call \"{}\" >nul\r\n@set\r\n", script.display());
        std::fs::write(&file, text.replace('/', "\\")).ok()?;
        let out = Command::new("cmd").arg("/c").arg(&file).output().ok()?;
        let variables: Vec<(String, String)> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let path = &variables.iter().find(|v| v.0.eq_ignore_ascii_case("path"))?.1;
        let program = std::env::split_paths(path).map(|p| p.join("cl.exe")).find(|p| p.exists())?;
        Some(Compiler { program, microsoft: true, variables })
    }

    fn command(&self, dir: &Path) -> Command {
        let mut c = Command::new(&self.program);
        c.envs(self.variables.iter().map(|(k, v)| (k, v))).current_dir(dir);
        c
    }

    /// Compiles one file with warnings as errors, and links it with a library.
    pub fn build(&self, source: &Path, library: &Path, dir: &Path, shared: bool) -> PathBuf {
        let name = format!(
            "{}_{}",
            source.file_stem().unwrap().to_str().unwrap(),
            if shared { "shared" } else { "static" }
        );
        let program = dir.join(name).with_extension(std::env::consts::EXE_EXTENSION);
        let include = root().join("include");
        let mut c = self.command(dir);
        let cpp = source.extension().is_some_and(|e| e == "cpp");
        if self.microsoft {
            if cpp {
                c.arg("/EHsc");
            }
            // NAN is computed from constants that overflow in Microsoft's header.
            c.args(["/nologo", "/W4", "/WX", "/wd4756", "/MD", "/D_CRT_SECURE_NO_WARNINGS"]);
            if shared {
                c.arg("/DHEARTWOOD_DLL");
            }
            c.arg("/I").arg(include).arg(source).arg(library);
            if !shared {
                c.args(["ntdll.lib", "userenv.lib", "ws2_32.lib", "dbghelp.lib"]);
                c.arg("synchronization.lib");
            }
            c.arg(format!("/Fe:{}", program.display()));
        } else {
            c.arg(if cpp { "-std=c++11" } else { "-std=c99" });
            c.args(["-Wall", "-Wextra", "-Wpedantic", "-Werror", "-o"]).arg(&program);
            c.arg("-I").arg(include).arg(source).arg(library);
            c.args(["-lm", "-lpthread", "-ldl"]);
            if cpp {
                // The compiler for C knows the language, but not its library.
                c.arg(if cfg!(target_vendor = "apple") { "-lc++" } else { "-lstdc++" });
            }
            if shared {
                c.arg(format!("-Wl,-rpath,{}", library.parent().unwrap().display()));
            }
        }
        run(&mut c);
        program
    }

    /// Checks that a file is valid C++ as well.
    pub fn check_cpp(&self, source: &Path, dir: &Path) {
        let include = root().join("include");
        let mut c = self.command(dir);
        if self.microsoft {
            c.args(["/nologo", "/W4", "/WX", "/Zs", "/TP", "/D_CRT_SECURE_NO_WARNINGS", "/I"]);
        } else {
            c.args(["-x", "c++", "-Wall", "-Wextra", "-Werror", "-fsyntax-only", "-I"]);
        }
        run(c.arg(include).arg(source));
    }
}

/// Runs a program that must succeed, and returns what it prints.
pub fn run(c: &mut Command) -> String {
    let out = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{c:?} gave {}\n{text}\n{errors}", out.status);
    text
}
