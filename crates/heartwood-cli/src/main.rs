//! `heartwood`, the kernel for the shell.
//!
//! To add a command, write its function and add an entry to `COMMANDS`.

#![forbid(unsafe_code)]

mod arguments;
mod report;

use arguments::{Arguments, Opt};
use heartwood::boolean::{intersect, subtract_all, union};
use heartwood::mesh::{Mesh, MeshOptions};
use heartwood::{Body, audit, topo};
use heartwood_io::Format;
use heartwood_step::{ReadOptions, Schema, WriteOptions};
use report::{Report, count, quoted, short};
use std::fmt::Write as _;
use std::io::{Read, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::ExitCode;

/// A fault was found, or part of a file could not be read.
const FAULT: u8 = 1;
/// The command could not do its work.
const FAILED: u8 = 2;
/// The kernel itself went wrong.
const PANICKED: u8 = 3;

/// Why a command stopped.
pub struct Failure {
    text: String,
    /// Whether to point to the help.
    usage: bool,
}

impl Failure {
    pub fn usage(text: impl Into<String>) -> Failure {
        Failure { text: text.into(), usage: true }
    }
    fn new(text: impl Into<String>) -> Failure {
        Failure { text: text.into(), usage: false }
    }
}

/// Whether all was well.
type Outcome = Result<bool, Failure>;

struct Command {
    name: &'static str,
    /// What follows the name on the command line.
    form: &'static str,
    help: &'static str,
    options: &'static [&'static [Opt]],
    run: fn(&Arguments) -> Outcome,
}

const TOLERANCE: Opt = Opt {
    names: &["--tolerance"],
    value: "MM",
    help: "accept gaps up to this size, 0.000001 by default",
};

const OUTPUT: &[Opt] = &[
    Opt {
        names: &["--format"],
        value: "NAME",
        help: "step, stl, stl-text, obj, ply or glb, instead of the ending of the file",
    },
    Opt {
        names: &["--chord"],
        value: "MM",
        help: "largest distance between a triangle and the true surface, 0.01 by default",
    },
    Opt {
        names: &["--angle"],
        value: "DEGREES",
        help: "largest turn from one point of an edge to the next, 28.6 by default",
    },
    Opt { names: &["--name"], value: "TEXT", help: "name of the product in a STEP file" },
    Opt { names: &["--schema"], value: "NAME", help: "ap214 (default) or ap242, for STEP files" },
];

const COMMANDS: &[Command] = &[
    Command {
        name: "info",
        form: "FILE...",
        help: "Shows size, volume, area, centroid, inertia and validity of every solid.",
        options: &[&[
            Opt {
                names: &["--json"],
                value: "",
                help: "print JSON, a list with an entry per file",
            },
            TOLERANCE,
        ]],
        run: info,
    },
    Command {
        name: "check",
        form: "FILE...",
        help: "Checks topology and geometry of every solid, and then audits by solid angles,\n\
               independently of how the kernel tells inside from outside.",
        options: &[&[
            TOLERANCE,
            Opt { names: &["--quick"], value: "", help: "leave the audit out" },
        ]],
        run: check,
    },
    Command {
        name: "convert",
        form: "INPUT OUTPUT",
        help: "Writes the solids of a STEP file as another STEP file or as a mesh.",
        options: &[OUTPUT],
        run: convert,
    },
    Command {
        name: "boolean",
        form: "OPERATION FILE FILE... -o OUTPUT",
        help: "Combines files. OPERATION is one of these:\n\
               \x20 union      joins all solids of all files\n\
               \x20 subtract   cuts the other files from every solid of the first one\n\
               \x20 intersect  keeps what all files have in common",
        options: &[
            &[Opt { names: &["--output", "-o"], value: "FILE", help: "where to write the result" }],
            OUTPUT,
        ],
        run: boolean,
    },
];

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let args = args.into_iter().map(|a| a.into_string());
    let Ok(args) = args.collect::<Result<Vec<String>, _>>() else {
        eprintln!("heartwood: an argument is not valid Unicode");
        return FAILED.into();
    };
    // The panic itself says where it happened.
    match catch_unwind(AssertUnwindSafe(|| start(args))) {
        Ok(Ok(true)) => ExitCode::SUCCESS,
        Ok(Ok(false)) => FAULT.into(),
        Ok(Err(e)) => {
            eprintln!("heartwood: {}", e.text);
            if e.usage {
                eprintln!("Run `heartwood help` to see how to use it.");
            }
            FAILED.into()
        }
        Err(_) => {
            eprintln!("heartwood: this is a mistake inside the kernel. Please report it.");
            PANICKED.into()
        }
    }
}

fn start(args: Vec<String>) -> Outcome {
    let mut args = args.into_iter();
    let first = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let wants_help = |a: &String| a == "--help" || a == "-h";
    match &first[..] {
        "" => {
            print(&overview())?;
            return Err(Failure::new("a command is missing"));
        }
        "help" | "--help" | "-h" => {
            let text = match rest.first() {
                Some(name) => help(find(name)?),
                None => overview(),
            };
            return print(&text);
        }
        "--version" | "-V" => {
            return print(concat!("heartwood ", env!("CARGO_PKG_VERSION"), "\n"));
        }
        _ => {}
    }
    let command = find(&first)?;
    if rest.iter().take_while(|a| *a != "--").any(wants_help) {
        return print(&help(command));
    }
    (command.run)(&Arguments::parse(rest.into_iter(), command.options)?)
}

fn find(name: &str) -> Result<&'static Command, Failure> {
    let known = COMMANDS.iter().find(|c| c.name == name);
    known.ok_or_else(|| Failure::usage(format!("there is no command {name:?}")))
}

fn overview() -> String {
    let mut out = String::from("Solid modelling in the shell.\n\n");
    for c in COMMANDS {
        writeln!(out, "  heartwood {} {}", c.name, c.form).unwrap();
    }
    out + "\nRun `heartwood help COMMAND` for the options of a command.\n\n\
           Input files are STEP files, and - stands for standard input or output.\n\n\
           The program ends with 0 when all is well, 1 when it found a fault or could read\n\
           only part of a file, 2 when it could not do its work, and 3 when the kernel made\n\
           a mistake.\n"
}

fn help(c: &Command) -> String {
    let mut out = format!("heartwood {} {}\n\n{}\n\n", c.name, c.form, c.help);
    for o in c.options.iter().copied().flatten() {
        let names = o.names.iter().rev().copied().collect::<Vec<_>>().join(", ");
        writeln!(out, "  {:<20} {}", format!("{names} {}", o.value), o.help).unwrap();
    }
    out
}

/// Prints to standard output. A reader that has gone away, as in `| head`, is not
/// a failure.
fn print(text: &str) -> Outcome {
    match std::io::stdout().write_all(text.as_bytes()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(Failure::new(format!("cannot print: {e}")))
        }
        _ => Ok(true),
    }
}

// --------------------------------------------------------------------- files

struct Input {
    file: String,
    solids: Vec<(String, Body)>,
    warnings: Vec<String>,
}

impl Input {
    /// Reads a file and prints what is wrong with it.
    fn read(file: &str) -> Result<Input, Failure> {
        let mut data = Vec::new();
        let read = if file == "-" {
            std::io::stdin().lock().read_to_end(&mut data).map(|_| ())
        } else {
            std::fs::read(file).map(|d| data = d)
        };
        read.map_err(|e| Failure::new(format!("{file}: {e}")))?;
        // The commands that need it check the solids themselves.
        let read = heartwood_step::read_with(&data, &ReadOptions { check: false })
            .map_err(|e| Failure::new(format!("{file}: {e}")))?;
        let mut warnings: Vec<String> = read.warnings.iter().map(|w| w.to_string()).collect();
        warnings.extend(read.bodies.iter().filter_map(heartwood_io::reach_warning));
        for w in &warnings {
            eprintln!("{file}: {w}");
        }
        let solids = read.names.into_iter().zip(read.bodies).collect();
        Ok(Input { file: file.to_owned(), solids, warnings })
    }

    /// For commands that would do nothing with an empty file.
    fn read_some(file: &str) -> Result<Input, Failure> {
        let input = Input::read(file)?;
        if input.solids.is_empty() {
            return Err(Failure::new(format!("{file}: there is no solid that can be read")));
        }
        Ok(input)
    }

    /// Something to call a solid.
    fn title(&self, i: usize) -> String {
        match (&self.solids[i].0[..], self.solids.len()) {
            ("", 1) => "solid".into(),
            ("", _) => format!("solid {}", i + 1),
            (name, 1) => format!("solid {name:?}"),
            (name, _) => format!("solid {} {name:?}", i + 1),
        }
    }
}

/// Where and how to write a result, taken from the options before any work.
struct Output {
    file: String,
    format: Format,
    mesh: MeshOptions,
    step: WriteOptions,
}

impl Output {
    fn new(file: &str, args: &Arguments) -> Result<Output, Failure> {
        let format = match args.text("--format") {
            Some("step") => Format::Step,
            Some("stl") => Format::Stl,
            Some("stl-text") => Format::StlText,
            Some("obj") => Format::Obj,
            Some("ply") => Format::Ply,
            Some("glb") => Format::Glb,
            Some(f) => return Err(Failure::usage(format!("there is no format {f:?}"))),
            None => Format::from_path(Path::new(file)).ok_or_else(|| {
                Failure::usage(format!("{file}: the ending names no format; use --format"))
            })?,
        };
        let is_mesh = format != Format::Step;
        for (name, for_mesh) in
            [("--chord", true), ("--angle", true), ("--name", false), ("--schema", false)]
        {
            if args.has(name) && for_mesh != is_mesh {
                let kind = if for_mesh { "meshes" } else { "STEP files" };
                return Err(Failure::usage(format!("{name} is for {kind} only")));
            }
        }
        let mut mesh = MeshOptions::default();
        mesh.chord = args.number("--chord", mesh.chord)?;
        mesh.angle = args.number("--angle", mesh.angle.to_degrees())?.to_radians();
        let mut step = WriteOptions::default();
        if let Some(name) = args.text("--name") {
            step.name = name.to_owned();
        }
        step.schema = match args.text("--schema") {
            None | Some("ap214" | "AP214") => Schema::Ap214,
            Some("ap242" | "AP242") => Schema::Ap242,
            Some(s) => return Err(Failure::usage(format!("there is no schema {s:?}"))),
        };
        Ok(Output { file: file.to_owned(), format, mesh, step })
    }

    /// Writes the file in one go, so that a failure leaves an old one alone.
    fn write(&self, bodies: &[Body]) -> Outcome {
        let mut data = Vec::new();
        let mut well = true;
        let about = |e: String| Failure::new(format!("{}: {e}", self.file));
        let what = if self.format == Format::Step {
            let refs: Vec<&Body> = bodies.iter().collect();
            let notes = heartwood_step::write(&refs, &self.step, &mut data);
            for note in notes.map_err(|e| about(e.to_string()))? {
                eprintln!("{}: {note}", self.file);
                well = false;
            }
            count(bodies.iter().map(Body::face_count).sum(), "face")
        } else {
            let meshes = bodies.iter().map(|b| heartwood_io::mesh(b, &self.mesh));
            let meshes: Vec<Mesh> =
                meshes.collect::<Result<_, _>>().map_err(|e| about(e.to_string()))?;
            for m in &meshes {
                if !m.bad_faces.is_empty() {
                    let n = count(m.bad_faces.len(), "face");
                    eprintln!("{}: triangles may overlap in {n}", self.file);
                    well = false;
                }
            }
            heartwood_io::write_meshes(self.format, &meshes, &mut data)
                .map_err(|e| about(e.to_string()))?;
            count(meshes.iter().map(|m| m.triangles.len()).sum(), "triangle")
        };
        let written = if self.file == "-" {
            std::io::stdout().lock().write_all(&data)
        } else {
            std::fs::write(&self.file, &data)
        };
        written.map_err(|e| about(e.to_string()))?;
        eprintln!("{}: {}, {what}", self.file, count(bodies.len(), "solid"));
        Ok(well)
    }
}

fn some_files(args: &Arguments) -> Result<&[String], Failure> {
    if args.files.is_empty() { Err(Failure::usage("a file is missing")) } else { Ok(&args.files) }
}

// ------------------------------------------------------------------ commands

fn info(args: &Arguments) -> Outcome {
    let tolerance = args.number("--tolerance", 1e-6)?;
    let mut well = true;
    let mut entries = Vec::new();
    for file in some_files(args)? {
        let input = Input::read(file)?;
        well &= input.warnings.is_empty();
        let report = |(name, body): &(String, Body)| Report::new(name, body, tolerance);
        let reports: Vec<Report> = input.solids.iter().map(report).collect();
        if args.has("--json") {
            let solids: Vec<_> = reports.iter().map(Report::json).collect();
            let warnings: Vec<_> = input.warnings.iter().map(|w| quoted(w)).collect();
            entries.push(format!(
                "{{\"file\":{},\"solids\":[{}],\"warnings\":[{}]}}",
                quoted(file),
                solids.join(","),
                warnings.join(",")
            ));
            continue;
        }
        let mut text = format!("{file}: {}\n", count(reports.len(), "solid"));
        for (i, r) in reports.iter().enumerate() {
            writeln!(text, "  {}", input.title(i)).unwrap();
            r.text(&mut text);
        }
        print(&text)?;
    }
    if args.has("--json") {
        print(&format!("[{}]\n", entries.join(",\n")))?;
    }
    Ok(well)
}

fn check(args: &Arguments) -> Outcome {
    let tolerance = args.number("--tolerance", 1e-6)?;
    let mut well = true;
    for file in some_files(args)? {
        let input = Input::read_some(file)?;
        well &= input.warnings.is_empty();
        for (i, (_, body)) in input.solids.iter().enumerate() {
            let mut fault = topo::check(body, tolerance).err().map(|e| e.to_string());
            // Broken topology would only confuse the audit, and it takes forever where
            // rounding is worse than its tolerance.
            let audited = !args.has("--quick") && heartwood_io::reach_warning(body).is_none();
            if fault.is_none() && audited {
                fault = audit::audit_body(body).err().map(|e| format!("audit: {e}"));
            }
            well &= fault.is_none();
            let fine = if audited { "valid" } else { "valid, not audited" };
            let verdict = fault.unwrap_or_else(|| fine.into());
            print(&format!("{}: {}: {verdict}\n", input.file, input.title(i)))?;
        }
    }
    Ok(well)
}

fn convert(args: &Arguments) -> Outcome {
    let [from, to] = &args.files[..] else {
        return Err(Failure::usage("convert needs an input and an output file"));
    };
    let output = Output::new(to, args)?;
    let input = Input::read_some(from)?;
    let bodies: Vec<Body> = input.solids.into_iter().map(|s| s.1).collect();
    Ok(output.write(&bodies)? & input.warnings.is_empty())
}

fn boolean(args: &Arguments) -> Outcome {
    let [operation, first, others @ ..] = &args.files[..] else {
        return Err(Failure::usage("boolean needs an operation and files"));
    };
    if !["union", "subtract", "intersect"].contains(&&operation[..]) {
        return Err(Failure::usage(format!("there is no operation {operation:?}")));
    }
    if others.is_empty() && operation != "union" {
        return Err(Failure::usage(format!("{operation} needs two files")));
    }
    let output =
        args.text("--output").ok_or_else(|| Failure::usage("say where to write with -o FILE"))?;
    let output = Output::new(output, args)?;

    let mut well = true;
    let mut read = |file: &String| -> Result<Vec<Body>, Failure> {
        let input = Input::read_some(file)?;
        well &= input.warnings.is_empty();
        Ok(input.solids.into_iter().map(|s| s.1).collect())
    };
    let first = read(first)?;
    let others: Vec<Vec<Body>> = others.iter().map(read).collect::<Result<_, _>>()?;
    let refused = |e: heartwood::boolean::BooleanError| {
        Failure::new(format!("{operation}: the kernel refused: {e}"))
    };
    let join = |bodies: Vec<Body>| -> Result<Body, Failure> {
        let mut bodies = bodies.into_iter();
        let first = bodies.next().unwrap_or_default();
        bodies.try_fold(first, |a, b| union(&a, &b)).map_err(refused)
    };
    let result = match &operation[..] {
        "union" => vec![join(first.into_iter().chain(others.into_iter().flatten()).collect())?],
        "subtract" => {
            let tools: Vec<Body> = others.into_iter().flatten().collect();
            let cut = first.iter().map(|b| subtract_all(b, &tools));
            cut.collect::<Result<_, _>>().map_err(refused)?
        }
        _ => {
            let mut out = join(first)?;
            for other in others {
                out = intersect(&out, &join(other)?).map_err(refused)?;
            }
            vec![out]
        }
    };
    let result: Vec<Body> = result.into_iter().filter(|b| !b.is_empty()).collect();
    if result.is_empty() {
        eprintln!("{operation}: nothing is left");
    }
    for b in &result {
        if let Err(e) = topo::check(b, 1e-6) {
            eprintln!("{operation}: the result has a fault: {e}");
            well = false;
        }
    }
    let volume: f64 = result.iter().map(heartwood::mass::volume).sum();
    eprintln!("{operation}: volume {} mm3", short(volume));
    Ok(output.write(&result)? & well)
}
