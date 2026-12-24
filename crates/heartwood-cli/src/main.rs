//! `heartwood`, the kernel for the shell.
//!
//! To add a command, write its function and add an entry to `COMMANDS`.

#![forbid(unsafe_code)]

mod arguments;
mod report;

use arguments::{Arguments, Opt};
use heartwood::boolean::{intersect, subtract_all, union_all};
use heartwood::mesh::MeshOptions;
use heartwood::{Body, audit, topo};
use heartwood_io::Format;
use heartwood_step::{
    Assembly, ErrorKind, MAX_FACES, Placed, ReadOptions, Schema, Unit, WriteOptions,
};
use report::{Amount, CHECK, Report, count, quoted, short, within};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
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
    help: "accept gaps up to this size, by default 0.000001 or what the file asks for",
};

const RESULT: Opt =
    Opt { names: &["--output", "-o"], value: "FILE", help: "where to write the result" };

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
    Opt { names: &["--unit"], value: "NAME", help: "mm (default), cm, m or in, for STEP files" },
];

const COMMANDS: &[Command] = &[
    Command {
        name: "info",
        form: "FILE...",
        help: "Shows size, volume, area, centroid, inertia and validity of every solid. A solid\n\
               that is placed more than once is shown in its first place.",
        options: &[&[
            Opt {
                names: &["--json"],
                value: "",
                help: "print JSON, a list with an entry per file",
            },
            TOLERANCE,
            Opt {
                names: &["--density"],
                value: "KG/M3",
                help: "show the mass for this density, such as 7850 for steel",
            },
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
        help: "Writes a STEP file as another STEP file, with its names and its assembly, or as a\n\
               mesh. INPUT -o OUTPUT means the same.",
        options: &[&[RESULT], OUTPUT],
        run: convert,
    },
    Command {
        name: "boolean",
        form: "OPERATION FILE FILE... -o OUTPUT",
        help: "Combines files. OPERATION is one of these:\n\
               \x20 union      joins all solids of all files\n\
               \x20 subtract   cuts the other files from every solid of the first one\n\
               \x20 intersect  keeps what all files have in common",
        options: &[&[RESULT], OUTPUT],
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

/// A STEP file with each solid once, however often it is placed.
struct Input {
    file: String,
    assembly: Assembly,
    placed: Vec<Placed>,
    warnings: Vec<String>,
    /// Whether the file is all there and nothing about it was a guess.
    well: bool,
}

impl Input {
    /// Reads a file and prints what is wrong with it.
    fn read(file: &str) -> Result<Input, Failure> {
        let about = |e: &dyn std::fmt::Display| Failure::new(format!("{file}: {e}"));
        let mut data = Vec::new();
        if file == "-" {
            io::stdin().lock().read_to_end(&mut data).map_err(|e| about(&e))?;
        } else {
            data = heartwood_io::load(Path::new(file)).map_err(|e| about(&e))?;
        }
        // The commands that need it check the solids themselves.
        let (assembly, found) = heartwood_step::read_assembly(&data, &ReadOptions { check: false })
            .map_err(|e| about(&e))?;
        let placed = assembly.placed();
        let far = heartwood_io::far_solids(&assembly, &placed);
        let well = far.is_empty() && found.iter().all(|w| w.kind == ErrorKind::Accuracy);
        let mut warnings: Vec<String> = found.iter().map(|w| w.to_string()).collect();
        warnings.extend(far);
        for w in &warnings {
            eprintln!("{file}: {w}");
        }
        Ok(Input { file: file.to_owned(), assembly, placed, warnings, well })
    }

    /// For commands that would do nothing with an empty file.
    fn read_some(file: &str) -> Result<Input, Failure> {
        let input = Input::read(file)?;
        if input.placed.is_empty() {
            return Err(Failure::new(format!("{file}: there is no solid to work with")));
        }
        Ok(input)
    }

    /// Each solid in its first place, with the number of its places.
    fn solids(&self) -> Vec<(Placed, usize)> {
        let mut out: Vec<(Placed, usize)> = Vec::new();
        let mut at = vec![None; self.assembly.solids.len()];
        for p in &self.placed {
            match at[p.solid] {
                Some(i) => {
                    let first: &mut (Placed, usize) = &mut out[i];
                    first.1 += 1;
                }
                None => {
                    at[p.solid] = Some(out.len());
                    out.push((*p, 1));
                }
            }
        }
        out
    }

    /// Something to call the solid with number `i` of `n`.
    fn title(&self, p: &Placed, i: usize, n: usize) -> String {
        match (self.assembly.name(p), n) {
            ("", 1) => "solid".into(),
            ("", _) => format!("solid {}", i + 1),
            (name, 1) => format!("solid {name:?}"),
            (name, _) => format!("solid {} {name:?}", i + 1),
        }
    }

    /// The tolerance that a solid is checked with, unless the user says another.
    fn tolerance(&self, p: &Placed) -> f64 {
        self.assembly.tolerance(p).max(CHECK)
    }
}

/// Every solid in every place, one after the other.
fn bodies(a: &Assembly) -> Result<impl Iterator<Item = Body> + Clone + '_, Failure> {
    let placed = a.placed();
    let faces: usize = placed.iter().map(|p| a.solids[p.solid].body.face_count()).sum();
    if faces > MAX_FACES {
        return Err(Failure::new(format!(
            "the placed solids have {faces} faces together, and {MAX_FACES} are the most that \
             can be here at once"
        )));
    }
    Ok(placed.into_iter().map(|p| a.body(&p)))
}

/// Where and how to write a result, taken from the options before any work.
struct Output {
    file: String,
    format: Format,
    mesh: MeshOptions,
    step: WriteOptions,
    /// The name that the user wants for the whole.
    name: Option<String>,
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
        let for_meshes = ["--chord", "--angle"].map(|name| (name, true));
        let for_step = ["--name", "--schema", "--unit"].map(|name| (name, false));
        for (name, for_mesh) in for_meshes.into_iter().chain(for_step) {
            if args.has(name) && for_mesh != is_mesh {
                let kind = if for_mesh { "meshes" } else { "STEP files" };
                return Err(Failure::usage(format!("{name} is for {kind} only")));
            }
        }
        let mut mesh = MeshOptions::default();
        mesh.chord = args.number("--chord")?.unwrap_or(mesh.chord);
        mesh.angle = args.number("--angle")?.map_or(mesh.angle, f64::to_radians);
        let schema = match args.text("--schema") {
            None | Some("ap214" | "AP214") => Schema::Ap214,
            Some("ap242" | "AP242") => Schema::Ap242,
            Some(s) => return Err(Failure::usage(format!("there is no schema {s:?}"))),
        };
        let unit = match args.text("--unit") {
            None | Some("mm") => Unit::Millimetre,
            Some("cm") => Unit::Centimetre,
            Some("m") => Unit::Metre,
            Some("in") => Unit::Inch,
            Some(u) => return Err(Failure::usage(format!("there is no unit {u:?}"))),
        };
        let step = WriteOptions { schema, unit, ..Default::default() };
        let name = args.text("--name").map(str::to_owned);
        Ok(Output { file: file.to_owned(), format, mesh, step, name })
    }

    /// Writes the file. A failure leaves an old one alone.
    fn write(&self, mut a: Assembly) -> Outcome {
        let about = |e: &dyn std::fmt::Display| Failure::new(format!("{}: {e}", self.file));
        let placed = a.placed();
        let (mut notes, mut meshes) = (Vec::new(), Vec::new());
        let what = if self.format == Format::Step {
            count(placed.iter().map(|p| a.solids[p.solid].body.face_count()).sum(), "face")
        } else {
            meshes = heartwood_io::mesh_all(bodies(&a)?, &self.mesh).map_err(|e| about(&e))?;
            for m in meshes.iter().filter(|m| !m.bad_faces.is_empty()) {
                let n = count(m.bad_faces.len(), "face");
                notes.push(format!("triangles may overlap in {n}"));
            }
            count(meshes.iter().map(|m| m.triangles.len()).sum(), "triangle")
        };
        let mut step = self.step.clone();
        match (&self.name, &a.roots[..]) {
            (Some(name), &[root]) => {
                let old = std::mem::replace(&mut a.parts[root].name, name.clone());
                // A solid that is called like its part goes with it.
                for &s in &a.parts[root].solids {
                    if a.solids[s].name == old {
                        a.solids[s].name = name.clone();
                    }
                }
            }
            (Some(name), _) => a.gather(name),
            _ => {}
        }
        if let &[root] = &a.roots[..] {
            step.name = a.parts[root].name.clone();
        }
        let mut contents = |mut out: &mut dyn Write| -> io::Result<()> {
            if self.format == Format::Step {
                notes = heartwood_step::write_assembly(&a, &step, out)?;
                Ok(())
            } else {
                heartwood_io::write_meshes(self.format, &meshes, &mut out)
            }
        };
        let done = if self.file == "-" {
            let mut data = Vec::new();
            contents(&mut data).and_then(|()| io::stdout().lock().write_all(&data))
        } else {
            heartwood_io::save(Path::new(&self.file), contents)
        };
        done.map_err(|e| about(&e))?;
        for note in &notes {
            eprintln!("{}: {note}", self.file);
        }
        eprintln!("{}: {}, {what}", self.file, count(placed.len(), "solid"));
        Ok(notes.is_empty())
    }
}

fn some_files(args: &Arguments) -> Result<&[String], Failure> {
    if args.files.is_empty() { Err(Failure::usage("a file is missing")) } else { Ok(&args.files) }
}

// ------------------------------------------------------------------ commands

fn info(args: &Arguments) -> Outcome {
    let (tolerance, density) = (args.number("--tolerance")?, args.number("--density")?);
    let mut well = true;
    let mut entries = Vec::new();
    for file in some_files(args)? {
        let input = Input::read(file)?;
        well &= input.well;
        let solids = input.solids();
        let report = |(p, places): &(Placed, usize)| {
            let (a, tolerance) = (&input.assembly, tolerance.unwrap_or(input.tolerance(p)));
            Report::new(a.name(p), &a.body(p), *places, tolerance, density)
        };
        let reports: Vec<Report> = solids.iter().map(report).collect();
        let mut total = Amount::default();
        let first: HashMap<usize, usize> =
            solids.iter().enumerate().map(|(i, s)| (s.0.solid, i)).collect();
        for p in &input.placed {
            let i = first[&p.solid];
            total.add(reports[i].amount, p.motion.scale / solids[i].0.motion.scale);
        }
        if args.has("--json") {
            let solids: Vec<_> = reports.iter().map(Report::json).collect();
            let warnings: Vec<_> = input.warnings.iter().map(|w| quoted(w)).collect();
            entries.push(format!(
                "{{\"file\":{},\"solids\":[{}],\"total\":{{{}}},\"warnings\":[{}]}}",
                quoted(file),
                solids.join(","),
                total.json(density),
                warnings.join(",")
            ));
            continue;
        }
        let (all, n) = (input.placed.len(), reports.len());
        let mut text = format!("{file}: {}", count(all, "solid"));
        if n < all {
            write!(text, ", {n} different").unwrap();
        }
        text.push('\n');
        for (i, r) in reports.iter().enumerate() {
            writeln!(text, "  {}", input.title(&solids[i].0, i, n)).unwrap();
            r.text(&mut text);
        }
        if all > 1 {
            writeln!(text, "  all {all} solids").unwrap();
            total.text(density, &mut text);
        }
        print(&text)?;
    }
    if args.has("--json") {
        print(&format!("[{}]\n", entries.join(",\n")))?;
    }
    Ok(well)
}

fn check(args: &Arguments) -> Outcome {
    let tolerance = args.number("--tolerance")?;
    let mut well = true;
    for file in some_files(args)? {
        let input = Input::read_some(file)?;
        well &= input.well;
        let solids = input.solids();
        for (i, (p, _)) in solids.iter().enumerate() {
            let body = &input.assembly.body(p);
            let tolerance = tolerance.unwrap_or(input.tolerance(p));
            let mut fault = topo::check(body, tolerance).err().map(|e| e.to_string());
            // Broken topology would only confuse the audit, and it takes forever where
            // rounding is worse than its tolerance.
            let audited = !args.has("--quick") && heartwood_io::reach_warning(body).is_none();
            let mut audit = String::from(if audited { "" } else { ", not audited" });
            if fault.is_none() && audited {
                match audit::audit_body(body) {
                    Ok(0) => {}
                    Ok(1) => audit = ", 1 face too narrow to audit".into(),
                    Ok(n) => audit = format!(", {n} faces too narrow to audit"),
                    Err(e) => fault = Some(format!("audit: {e}")),
                }
            }
            well &= fault.is_none();
            let verdict = fault.unwrap_or_else(|| format!("valid{}{audit}", within(tolerance)));
            let title = input.title(p, i, solids.len());
            print(&format!("{}: {title}: {verdict}\n", input.file))?;
        }
    }
    Ok(well)
}

fn convert(args: &Arguments) -> Outcome {
    let (from, to) = match (&args.files[..], args.text("--output")) {
        ([from, to], None) => (from, &to[..]),
        ([from], Some(to)) => (from, to),
        _ => return Err(Failure::usage("convert needs an input and an output file")),
    };
    let output = Output::new(to, args)?;
    let input = Input::read_some(from)?;
    Ok(output.write(input.assembly)? & input.well)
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

    let (mut well, mut tolerance) = (true, CHECK);
    let mut read = |file: &String| -> Result<(Input, Vec<Body>), Failure> {
        let input = Input::read_some(file)?;
        well &= input.well;
        tolerance = input.placed.iter().map(|p| input.tolerance(p)).fold(tolerance, f64::max);
        let bodies = bodies(&input.assembly)?.collect();
        Ok((input, bodies))
    };
    let (input, first) = read(first)?;
    let others = others.iter().map(|f| Ok(read(f)?.1)).collect::<Result<Vec<_>, _>>()?;
    let refused = |e: heartwood::boolean::BooleanError| {
        Failure::new(format!("{operation}: the kernel refused: {e}"))
    };
    let result = match &operation[..] {
        "union" => vec![union_all(&[first, others.concat()].concat()).map_err(refused)?],
        "subtract" => {
            let tools = others.concat();
            let cut = first.iter().map(|b| subtract_all(b, &tools));
            cut.collect::<Result<_, _>>().map_err(refused)?
        }
        _ => {
            let mut out = union_all(&first).map_err(refused)?;
            for other in others {
                let other = union_all(&other).map_err(refused)?;
                out = intersect(&out, &other).map_err(refused)?;
            }
            vec![out]
        }
    };
    // What is left of a solid keeps its name.
    let name = |p| Some(input.assembly.name(p)).filter(|n| !n.is_empty()).unwrap_or("Part");
    let names = input.placed.iter().map(name);
    let result: Vec<(&str, Body)> = names.zip(result).filter(|r| !r.1.is_empty()).collect();
    if result.is_empty() {
        eprintln!("{operation}: nothing is left");
    }
    for (_, b) in &result {
        if let Err(e) = topo::check(b, tolerance) {
            eprintln!("{operation}: the result has a fault: {e}");
            well = false;
        }
    }
    let volume: f64 = result.iter().map(|r| heartwood::mass::volume(&r.1)).sum();
    eprintln!("{operation}: volume {} mm3", short(volume));
    let whole = match &input.assembly.roots[..] {
        &[root] => &input.assembly.parts[root].name,
        _ => &output.step.name,
    };
    let result = Assembly::of(whole, result.iter().map(|(name, b)| (*name, b)));
    Ok(output.write(result)? & well)
}
