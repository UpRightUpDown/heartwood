//! `heartwood`, the kernel for the shell.
//!
//! To add a command, write its function and add an entry to `COMMANDS`.

#![forbid(unsafe_code)]

mod arguments;
mod drawing;
mod report;
mod svg;

use arguments::{Arguments, Opt};
use heartwood::boolean::{Op, intersect, subtract_all, union_all};
use heartwood::hole::{Head, Hole, HoleError};
use heartwood::math::{Aabb, Frame, Vec3};
use heartwood::mesh::MeshOptions;
use heartwood::relate::{self, Clash, Distance, Group};
use heartwood::{Body, Placed, audit, save, topo};
use heartwood_io::image::{View, image};
use heartwood_io::{Contents, Format, effect};
use heartwood_step::given::MAX_GAP;
use heartwood_step::{Assembly, MAX_FACES, Place, Schema, Unit, WriteOptions};
use report::{Amount, CHECK, Report, count, quoted, relation, section, short, within};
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

const VERSION: Opt = Opt {
    names: &["--version"],
    value: "N",
    help: "which version in a file of Heartwood, from 1 on; the last one by default",
};

const RESULT: Opt =
    Opt { names: &["--output", "-o"], value: "FILE", help: "where to write the result" };

const FORCE: Opt = Opt {
    names: &["--force"],
    value: "",
    help: "write the file also when a solid has a fault, or when nothing is left",
};

const OUTPUT: &[Opt] = &[
    FORCE,
    Opt {
        names: &["--format"],
        value: "NAME",
        help: "hw, step, stl, stl-text, obj, ply or glb, instead of the ending of the file",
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
            VERSION,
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
            VERSION,
        ]],
        run: check,
    },
    Command {
        name: "convert",
        form: "INPUT OUTPUT",
        help: "Writes a STEP file or a file of Heartwood (.hw) as another one of these, or as a\n\
               mesh. STEP files keep their names and their assembly. INPUT -o OUTPUT means\n\
               the same. A file with a faulty solid is not written, and the program ends with 1.",
        options: &[&[RESULT, VERSION], OUTPUT],
        run: convert,
    },
    Command {
        name: "versions",
        form: "FILE...",
        help: "Lists the versions in files of Heartwood.",
        options: &[],
        run: versions,
    },
    Command {
        name: "distance",
        form: "FILE FILE",
        help: "Shows the least distance between the solids of two files, and where it is.",
        options: &[],
        run: distance,
    },
    Command {
        name: "clash",
        form: "FILE...",
        help: "Lists all solids that touch or overlap, in one file or in several. The program\n\
               ends with 1 when two solids overlap, or come closer than the clearance.",
        options: &[&[Opt {
            names: &["--clearance"],
            value: "MM",
            help: "list solids that are closer than this as well",
        }]],
        run: clash,
    },
    Command {
        name: "section",
        form: "FILE",
        help: "Cuts the solids of a file with a plane, and shows the area and the curves of the\n\
               cut, or draws it.",
        options: &[&[
            Opt {
                names: &["--at"],
                value: "X,Y,Z",
                help: "a point of the plane, the centre of the solids by default",
            },
            Opt { names: &["--normal"], value: "X,Y,Z", help: "its normal, 0,0,1 by default" },
            Opt { names: &["--output", "-o"], value: "FILE", help: "an SVG file for the drawing" },
            VERSION,
        ]],
        run: cut,
    },
    Command {
        name: "draw",
        form: "FILE DRAWING",
        help: "Draws the solids of a file as visible and hidden lines, into an SVG or a DXF file.\n\
               `heartwood part.step drawing.svg` means the same.",
        options: &[drawing::OPTIONS, &[RESULT, VERSION]],
        run: drawing::draw,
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
    Command {
        name: "hole",
        form: "FILE --at X,Y --diameter MM -o OUTPUT",
        help: "Drills the same hole at one place or many into the solids of a file. A hole goes\n\
               down from its place, or against --normal, and through everything there unless it\n\
               has a depth.",
        options: &[
            &[
                Opt {
                    names: &["--at"],
                    value: "X,Y,Z",
                    help: "where the hole starts; X,Y is on the top. Put ; between several",
                },
                Opt { names: &["--diameter"], value: "MM", help: "the diameter of the hole" },
                Opt {
                    names: &["--depth"],
                    value: "MM",
                    help: "how deep it is; through by default",
                },
                Opt {
                    names: &["--counterbore"],
                    value: "MM,MM",
                    help: "diameter and depth of the room for a cylindrical head",
                },
                Opt {
                    names: &["--countersink"],
                    value: "MM,DEGREES",
                    help: "diameter and whole angle of the room for a flat head",
                },
                Opt {
                    names: &["--normal"],
                    value: "X,Y,Z",
                    help: "what the drilled face looks to, 0,0,1 by default",
                },
                RESULT,
                VERSION,
            ],
            OUTPUT,
        ],
        run: hole,
    },
    Command {
        name: "image",
        form: "FILE -o IMAGE.png",
        help: "Draws the solids of a file as a PNG image.",
        options: &[&[
            RESULT,
            Opt {
                names: &["--from"],
                value: "X,Y,Z",
                help: "the direction to the eye, 1,-1.6,1.1 by default",
            },
            Opt { names: &["--size"], value: "W,H", help: "in pixels, 640,480 by default" },
            VERSION,
        ]],
        run: draw,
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
    // Two files say enough when the second one can only be a drawing.
    let drawn = find(&first).is_err() && rest.first().is_some_and(|to| drawing::kind(to).is_some());
    if drawn {
        let all = std::iter::once(first).chain(rest);
        return drawing::draw(&Arguments::parse(all, find("draw")?.options)?);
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
           Input files are STEP files, Parasolid files (.x_t, .x_b) or files of Heartwood.\n\
           - stands for standard input or output.\n\n\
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

/// A file with each solid once, however often it is placed.
struct Input {
    file: String,
    assembly: Assembly,
    placed: Vec<Place>,
    warnings: Vec<String>,
    /// Whether the file is all there and nothing about it was a guess.
    well: bool,
}

fn bytes(file: &str) -> Result<Vec<u8>, Failure> {
    let mut data = Vec::new();
    let read = if file == "-" {
        io::stdin().lock().read_to_end(&mut data).map(|_| data)
    } else {
        heartwood_io::load(Path::new(file))
    };
    read.map_err(|e| Failure::new(format!("{file}: {e}")))
}

/// The versions in a file, which must be one of Heartwood.
fn saved(file: &str, data: &[u8]) -> Result<save::Saved, Failure> {
    save::read(data).map_err(|e| Failure::new(format!("{file}: {e}")))
}

impl Input {
    /// Reads a file, or one version of it, and prints what is wrong with it.
    fn read(file: &str, version: Option<usize>) -> Result<Input, Failure> {
        let data = bytes(file)?;
        // The commands that need it check the solids themselves. Only for a file of
        // Heartwood that has to come from here, because it does not say how exact it is.
        let read = match version {
            None => heartwood_io::read(&data, heartwood_io::is_native(&data)),
            Some(v) => {
                let saved = saved(file, &data)?;
                let have = saved.versions();
                if v >= have {
                    let have = count(have, "version");
                    return Err(Failure::new(format!("{file}: the file has only {have}")));
                }
                heartwood_io::version(&saved, v, data.len(), true)
            }
        };
        let Contents { assembly, placed, warnings, well } =
            read.map_err(|e| Failure::new(format!("{file}: {e}")))?;
        for w in &warnings {
            eprintln!("{file}: {w}");
        }
        Ok(Input { file: file.to_owned(), assembly, placed, warnings, well })
    }

    /// For commands that would do nothing with an empty file.
    fn read_some(file: &str, version: Option<usize>) -> Result<Input, Failure> {
        let input = Input::read(file, version)?;
        if input.placed.is_empty() {
            return Err(Failure::new(format!("{file}: there is no solid to work with")));
        }
        Ok(input)
    }

    /// Each solid in its first place, with the number of its places.
    fn solids(&self) -> Vec<(Place, usize)> {
        let mut out: Vec<(Place, usize)> = Vec::new();
        let mut at = vec![None; self.assembly.solids.len()];
        for p in &self.placed {
            match at[p.solid] {
                Some(i) => {
                    let first: &mut (Place, usize) = &mut out[i];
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

    /// Whether every solid passes the check. Says what is wrong with those that do not.
    fn check(&self) -> bool {
        sound(&self.file, &self.assembly, |p| self.tolerance(p))
    }

    /// Something to call the solid with number `i` of `n`.
    fn title(&self, p: &Place, i: usize, n: usize) -> String {
        title(&self.assembly, p, i, n)
    }

    /// The tolerance that a solid is checked with, unless the user says another. What is
    /// off by more than the limit is no rounding, but a fault of the file.
    fn tolerance(&self, p: &Place) -> f64 {
        self.assembly.tolerance(p).clamp(CHECK, MAX_GAP)
    }
}

fn title(a: &Assembly, p: &Place, i: usize, n: usize) -> String {
    match (a.name(p), n) {
        ("", 1) => "solid".into(),
        ("", _) => format!("solid {}", i + 1),
        (name, 1) => format!("solid {name:?}"),
        (name, _) => format!("solid {} {name:?}", i + 1),
    }
}

/// Checks each solid in its first place, and prints its fault under the name of a file.
fn sound(file: &str, a: &Assembly, tolerance: impl Fn(&Place) -> f64) -> bool {
    let placed = a.placed();
    let (mut seen, mut well) = (vec![false; a.solids.len()], true);
    for (i, p) in placed.iter().enumerate() {
        if std::mem::replace(&mut seen[p.solid], true) {
            continue;
        }
        let (copy, tolerance) = (a.body(p), tolerance(p));
        if let Err(e) = topo::check(&copy, tolerance) {
            let name = title(a, p, i, placed.len());
            eprintln!("{file}: {name} has a fault: {}", effect::fault(&copy, &e, tolerance));
            well = false;
        }
    }
    well
}

/// Every solid in every place, as copies that share the solids.
fn copies(a: &Assembly) -> Vec<Placed> {
    a.placed().iter().map(|p| a.body(p)).collect()
}

/// The same with their faces where they stand.
fn bodies(a: &Assembly) -> Result<Vec<Body>, Failure> {
    let copies = copies(a);
    let faces: usize = copies.iter().map(|c| c.original().face_count()).sum();
    if faces > MAX_FACES {
        return Err(Failure::new(format!(
            "the placed solids have {faces} faces together, and {MAX_FACES} are the most that \
             can be here at once"
        )));
    }
    Ok(copies.iter().map(|c| c.body().clone()).collect())
}

/// Where and how to write a result, taken from the options before any work.
struct Output {
    file: String,
    format: Format,
    mesh: MeshOptions,
    step: WriteOptions,
    /// The name that the user wants for the whole.
    name: Option<String>,
    /// Whether to write what has a fault.
    force: bool,
}

impl Output {
    fn new(file: &str, args: &Arguments) -> Result<Output, Failure> {
        let format = match args.text("--format") {
            Some("hw") => Format::Heartwood,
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
        let options = [
            (format.is_mesh(), "meshes", &["--chord", "--angle"][..]),
            (format == Format::Step, "STEP files", &["--name", "--schema", "--unit"]),
        ];
        for (_, kind, names) in options.into_iter().filter(|o| !o.0) {
            if let Some(name) = names.iter().find(|name| args.has(name)) {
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
        let force = args.has("--force");
        Ok(Output { file: file.to_owned(), format, mesh, step, name, force })
    }

    /// Writes the file, unless a solid has a fault or there is none. A failure leaves an
    /// old one alone. `tolerance` is what the solids are checked with.
    fn write(&self, mut a: Assembly, tolerance: impl Fn(&Assembly, &Place) -> f64) -> Outcome {
        let some = a.placed().iter().any(|p| !a.solids[p.solid].body.is_empty());
        if !some {
            eprintln!("{}: there is no solid to write", self.file);
        }
        if !(sound(&self.file, &a, |p| tolerance(&a, p)) && some || self.force) {
            eprintln!("{}: not written. --force writes it anyway", self.file);
            return Ok(false);
        }
        let about = |e: &dyn std::fmt::Display| Failure::new(format!("{}: {e}", self.file));
        let placed = a.placed();
        let (mut notes, mut meshes) = (Vec::new(), Vec::new());
        let what = if !self.format.is_mesh() {
            count(placed.iter().map(|p| a.solids[p.solid].body.face_count()).sum(), "face")
        } else {
            meshes = heartwood_io::mesh_all(&copies(&a), &self.mesh).map_err(|e| about(&e))?;
            for m in meshes.iter().filter(|m| !m.bad_faces.is_empty()) {
                let n = count(m.bad_faces.len(), "face");
                notes.push(format!("triangles may overlap in {n}"));
            }
            count(meshes.iter().map(|m| m.triangles.len()).sum(), "triangle")
        };
        let mut native = Vec::new();
        if self.format == Format::Heartwood {
            // The places are gone, and every copy of a part is a body of its own.
            let all = bodies(&a)?;
            native = heartwood_io::native(all.iter().zip(placed.iter().map(|p| a.name(p))));
        }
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
            match self.format {
                Format::Heartwood => return out.write_all(&native),
                Format::Step => notes = heartwood_step::write_assembly(&a, &step, out)?,
                _ => return heartwood_io::write_meshes(self.format, &meshes, &mut out),
            }
            Ok(())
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
    let version = args.version()?;
    let mut well = true;
    let mut entries = Vec::new();
    for file in some_files(args)? {
        let input = Input::read(file, version)?;
        well &= input.well;
        let solids = input.solids();
        let report = |(p, places): &(Place, usize)| {
            let (a, tolerance) = (&input.assembly, tolerance.unwrap_or(input.tolerance(p)));
            Report::new(a.name(p), &a.body(p), *places, tolerance, density)
        };
        let reports: Vec<Report> = solids.iter().map(report).collect();
        well &= reports.iter().all(Report::is_valid);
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
    let (tolerance, version) = (args.number("--tolerance")?, args.version()?);
    let mut well = true;
    for file in some_files(args)? {
        let input = Input::read_some(file, version)?;
        well &= input.well;
        let solids = input.solids();
        for (i, (p, _)) in solids.iter().enumerate() {
            let body = &input.assembly.body(p);
            let tolerance = tolerance.unwrap_or(input.tolerance(p));
            let mut fault = report::fault(body, tolerance);
            // Broken topology would only confuse the audit, and it takes forever where
            // rounding is worse than its tolerance.
            let audited = !args.has("--quick") && heartwood_io::reach_warning(body).is_none();
            if fault.is_none() && audited {
                fault = audit::audit_body(body).err().map(|e| format!("audit: {e}"));
            }
            well &= fault.is_none();
            let verdict = fault.unwrap_or_else(|| {
                let audit = if audited { "" } else { ", not audited" };
                format!("valid{}{audit}", within(tolerance))
            });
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
    let input = Input::read_some(from, args.version()?)?;
    let well = input.well;
    Ok(output.write(input.assembly, |a, p| a.tolerance(p).max(CHECK))? & well)
}

fn versions(args: &Arguments) -> Outcome {
    let mut well = true;
    for file in some_files(args)? {
        let data = bytes(file)?;
        let saved = saved(file, &data)?;
        let mut text = format!("{file}: {}\n", count(saved.versions(), "version"));
        for v in 0..saved.versions() {
            let bodies = saved.version(v);
            let mut names: Vec<String> = Vec::new();
            for i in bodies.clone() {
                let name = format!("{:?}", saved.name(i));
                if !saved.name(i).is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
            // A long list says no more than its start.
            let more = if names.len() > 5 { ", ..." } else { "" };
            names.truncate(5);
            let (n, names) = (count(bodies.len(), "solid"), names.join(", "));
            writeln!(text, "{}", format!("  {:<4} {n:<10} {names}{more}", v + 1).trim_end())
                .unwrap();
        }
        print(&text)?;
        if saved.end() < data.len() {
            let rest = data.len() - saved.end();
            eprintln!("{file}: the last {rest} bytes are damaged or not complete");
            well = false;
        }
    }
    Ok(well)
}

/// The solids of some files in all their places, and what to call each of them.
fn gather(files: &[String], well: &mut bool) -> Result<(Vec<Placed>, Vec<String>), Failure> {
    let (mut all, mut names) = (Vec::new(), Vec::new());
    for file in files {
        let input = Input::read_some(file, None)?;
        *well &= input.check() & input.well;
        let n = input.placed.len();
        let title = |(i, p)| format!("{file}: {}", input.title(p, i, n));
        names.extend(input.placed.iter().enumerate().map(title));
        all.extend(copies(&input.assembly));
    }
    Ok((all, names))
}

fn refused(e: relate::RelateError) -> Failure {
    Failure::new(format!("the kernel refused: {e}"))
}

fn distance(args: &Arguments) -> Outcome {
    let [a, b] = &args.files[..] else {
        return Err(Failure::usage("distance needs two files"));
    };
    let mut well = true;
    let (first, first_names) = gather(std::slice::from_ref(a), &mut well)?;
    let (second, second_names) = gather(std::slice::from_ref(b), &mut well)?;
    let group = Group::of_copies(first).map_err(refused)?;
    // Of several with no distance, one that overlaps says more than one that touches.
    let rank = |d: &Distance| (d.dist, d.clash != Clash::Overlap);
    let mut best: Option<(usize, usize, Distance)> = None;
    for (j, body) in second.iter().enumerate() {
        if let Some((i, d)) = group.nearest(body).map_err(refused)?
            && best.is_none_or(|b| rank(&d) < rank(&b.2))
        {
            best = Some((i, j, d));
        }
    }
    if let Some((i, j, d)) = best {
        print(&format!("{} and {}: {}\n", first_names[i], second_names[j], relation(&d)))?;
    }
    Ok(well)
}

fn clash(args: &Arguments) -> Outcome {
    let clearance = args.number("--clearance")?;
    let mut well = true;
    let (all, names) = gather(some_files(args)?, &mut well)?;
    let n = all.len();
    let found =
        Group::of_copies(all).and_then(|g| g.clashes(clearance.unwrap_or(0.0))).map_err(refused)?;
    let mut text = String::new();
    let mut kinds = [0; 3];
    for c in &found.pairs {
        let kind = c.distance.clash;
        kinds[kind as usize] += 1;
        well &= clearance.is_none() && kind != Clash::Overlap;
        let relation = relation(&c.distance);
        writeln!(text, "{} and {}: {relation}", names[c.a], names[c.b]).unwrap();
    }
    for (a, b, e) in &found.unclear {
        writeln!(text, "{} and {}: not clear: {e}", names[*a], names[*b]).unwrap();
        well = false;
    }
    let [near, touch, overlap] = kinds;
    write!(
        text,
        "{}: {} that overlap, {touch} that touch",
        count(n, "solid"),
        count(overlap, "pair")
    )
    .unwrap();
    if let Some(c) = clearance {
        write!(text, ", {near} that are closer than {} mm", short(c)).unwrap();
    }
    print(&(text + "\n"))?;
    Ok(well)
}

fn cut(args: &Arguments) -> Outcome {
    let [file] = &args.files[..] else { return Err(Failure::usage("section needs one file")) };
    let (at, normal) = (args.vector("--at")?, args.vector("--normal")?.unwrap_or(Vec3::Z));
    let input = Input::read_some(file, args.version()?)?;
    let well = input.check() & input.well;
    let all = bodies(&input.assembly)?;
    let whole = all.iter().fold(heartwood::math::Aabb::EMPTY, |b, x| b.union(x.bbox()));
    let at = at.unwrap_or(whole.center());
    let sections = all.iter().map(|b| relate::section(b, at, normal));
    let sections = sections.collect::<Result<Vec<_>, _>>().map_err(refused)?;
    let mut text = String::new();
    for (i, s) in sections.iter().enumerate().filter(|s| !s.1.is_empty()) {
        writeln!(text, "{file}: {}", input.title(&input.placed[i], i, all.len())).unwrap();
        section(s, &mut text);
    }
    if text.is_empty() {
        text = format!("{file}: the plane misses all solids\n");
    }
    print(&text)?;
    if let Some(to) = args.text("--output") {
        let about = |e: &dyn std::fmt::Display| Failure::new(format!("{to}: {e}"));
        // Fine enough for any size of paper.
        let chord = (1e-4 * whole.diagonal()).max(1e-6);
        let opt = MeshOptions { chord, ..Default::default() };
        let picture = svg::svg(&sections, &opt).map_err(|e| about(&e))?;
        heartwood_io::save(Path::new(to), |out| out.write_all(picture.as_bytes()))
            .map_err(|e| about(&e))?;
    }
    Ok(well)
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
        let input = Input::read_some(file, None)?;
        well &= input.check() & input.well;
        tolerance = input.placed.iter().map(|p| input.tolerance(p)).fold(tolerance, f64::max);
        let bodies = bodies(&input.assembly)?;
        Ok((input, bodies))
    };
    let (input, first) = read(first)?;
    let others = others.iter().map(|f| Ok(read(f)?.1)).collect::<Result<Vec<_>, _>>()?;
    let refused = |e: heartwood::boolean::BooleanError| {
        Failure::new(format!("{operation}: the kernel refused: {e}"))
    };
    let mut notes = Vec::new();
    let result = match &operation[..] {
        "union" => vec![union_all(&[first, others.concat()].concat()).map_err(refused)?],
        "subtract" => {
            let tools = others.concat();
            let cut = first.iter().map(|b| subtract_all(b, &tools));
            let cut: Vec<Body> = cut.collect::<Result<_, _>>().map_err(refused)?;
            notes.extend(remark(&first, &tools, &cut, "tool"));
            cut
        }
        _ => {
            let mut out = union_all(&first).map_err(refused)?;
            for other in others {
                let other = union_all(&other).map_err(refused)?;
                let new = intersect(&out, &other).map_err(refused)?;
                notes.extend(effect::remark(&out, &[other], Op::Intersect, &new, "file"));
                out = new;
            }
            vec![out]
        }
    };
    // What is left of a solid keeps its name.
    let name = |p| Some(input.assembly.name(p)).filter(|n| !n.is_empty()).unwrap_or("Part");
    let names = input.placed.iter().map(name);
    let result: Vec<(&str, Body)> = names.zip(result).filter(|r| !r.1.is_empty()).collect();
    for note in notes {
        eprintln!("{operation}: {note}");
    }
    let volume: f64 = result.iter().map(|r| heartwood::mass::volume(&r.1)).sum();
    if !result.is_empty() {
        eprintln!("{operation}: volume {} mm3", short(volume));
    }
    let whole = match &input.assembly.roots[..] {
        &[root] => &input.assembly.parts[root].name,
        _ => &output.step.name,
    };
    let result = Assembly::of(whole, result.iter().map(|(name, b)| (*name, b)));
    Ok(output.write(result, |_, _| tolerance)? & well)
}

/// Says when tools cut nothing from any solid, or when nothing is left of all of them. With
/// several solids it is usual that a tool misses some.
fn remark(before: &[Body], tools: &[Body], after: &[Body], what: &str) -> Option<String> {
    let said =
        before.iter().zip(after).map(|(a, r)| effect::remark(a, tools, Op::Subtract, r, what));
    let said: Vec<Option<String>> = said.collect();
    match &said[..] {
        [one] => one.clone(),
        all => {
            let same = |a: &Body, b: &Body| b.shared_chunks(a) == a.shared_chunks(a);
            let idle = before.iter().zip(after).all(|(a, b)| !b.is_empty() && same(a, b));
            if after.iter().all(Body::is_empty) {
                Some(format!("nothing is left of the {} solids", all.len()))
            } else {
                idle.then(|| format!("no {what} cut anything from the {} solids", all.len()))
            }
        }
    }
}

fn hole(args: &Arguments) -> Outcome {
    let [file] = &args.files[..] else { return Err(Failure::usage("hole needs one file")) };
    let output =
        args.text("--output").ok_or_else(|| Failure::usage("say where to write with -o FILE"))?;
    let output = Output::new(output, args)?;
    let radius =
        args.number("--diameter")?.ok_or_else(|| Failure::usage("--diameter is missing"))?;
    let head = match (args.numbers("--counterbore", 2)?, args.numbers("--countersink", 1)?) {
        (Some(_), Some(_)) => {
            return Err(Failure::usage("a hole has a counterbore or a countersink, and not both"));
        }
        (Some(c), None) => Some(Head::Counterbore { radius: 0.5 * c[0], depth: c[1] }),
        (None, Some(c)) => {
            let angle = c.get(1).map_or(90.0, |a| *a);
            if angle >= 180.0 {
                let text =
                    format!("the angle of a countersink is {angle} degrees, but must be below 180");
                return Err(Failure::usage(text));
            }
            let angle = angle.to_radians();
            Some(Head::Countersink { radius: 0.5 * c[0], angle })
        }
        (None, None) => None,
    };
    let form = Hole { radius: 0.5 * radius, depth: args.number("--depth")?, head };
    let normal = args.vector("--normal")?.unwrap_or(Vec3::Z);
    let normal = normal.try_unit().ok_or_else(|| Failure::usage("--normal has no direction"))?;

    let input = Input::read_some(file, args.version()?)?;
    let well = input.check() & input.well;
    let all = bodies(&input.assembly)?;
    let top = all.iter().fold(Aabb::EMPTY, |b, x| b.union(x.bbox())).max.z;
    let mut places = Vec::new();
    for p in args.points("--at")?.ok_or_else(|| Failure::usage("--at is missing"))? {
        let p = Vec3 { z: p.2.unwrap_or(top), x: p.0, y: p.1 };
        places.push(Frame::from_z(p, normal));
    }
    let refused = |e: HoleError| Failure::new(format!("hole: {e}"));
    let (mut cut, mut tools) = (Vec::with_capacity(all.len()), Vec::new());
    for b in &all {
        tools = form.tools(b, &places).map_err(refused)?;
        cut.push(subtract_all(b, &tools).map_err(|e| refused(e.into()))?);
    }
    if let Some(note) = remark(&all, &tools, &cut, "hole") {
        eprintln!("hole: {note}");
    }
    let name = |p| Some(input.assembly.name(p)).filter(|n| !n.is_empty()).unwrap_or("Part");
    let names = input.placed.iter().map(name);
    let cut: Vec<(&str, Body)> = names.zip(cut).filter(|r| !r.1.is_empty()).collect();
    let whole = match &input.assembly.roots[..] {
        &[root] => &input.assembly.parts[root].name,
        _ => &output.step.name,
    };
    let tolerance = input.placed.iter().map(|p| input.tolerance(p)).fold(CHECK, f64::max);
    let result = Assembly::of(whole, cut.iter().map(|(name, b)| (*name, b)));
    Ok(output.write(result, |_, _| tolerance)? & well)
}

fn draw(args: &Arguments) -> Outcome {
    let [file] = &args.files[..] else { return Err(Failure::usage("image needs one file")) };
    let to =
        args.text("--output").ok_or_else(|| Failure::usage("say where to write with -o FILE"))?;
    let mut view = View::default();
    if let Some(size) = args.numbers("--size", 2)? {
        (view.width, view.height) = (size[0] as u32, size[1] as u32);
    }
    if let Some(from) = args.vector("--from")? {
        view.from = from;
        if from.cross(view.up).norm() <= 1e-9 * from.norm() {
            view.up = Vec3::Y;
        }
    }
    let input = Input::read_some(file, args.version()?)?;
    let about = |e: &dyn std::fmt::Display| Failure::new(format!("{to}: {e}"));
    let data = image(&copies(&input.assembly), &view).map_err(|e| about(&e))?;
    let data = data.ok_or_else(|| {
        let most = heartwood_io::image::LARGEST;
        Failure::usage(format!("--from needs a direction, and --size from 1 to {most} pixels"))
    })?;
    let done = match to {
        "-" => io::stdout().lock().write_all(&data),
        to => heartwood_io::save(Path::new(to), |out| out.write_all(&data)),
    };
    done.map_err(|e| about(&e))?;
    Ok(input.well)
}
