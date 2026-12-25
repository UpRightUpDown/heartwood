//! `heartwood draw`: the solids of a file as visible and hidden lines.

use crate::arguments::{Arguments, Opt};
use crate::{Failure, Input, Outcome, count};
use heartwood::Placed;
use heartwood::math::Vec3;
use heartwood::view::{self, Options, View};

use std::path::Path;
use std::sync::Arc;

pub const OPTIONS: &[Opt] = &[
    Opt {
        names: &["--view"],
        value: "NAME",
        help: "front, back, left, right, top, bottom or iso (default), or a direction to look \
               along, like -1,1,-1",
    },
    Opt {
        names: &["--up"],
        value: "X,Y,Z",
        help: "what is upwards in the picture, z by default, and y from the top and bottom",
    },
    Opt { names: &["--visible"], value: "", help: "leave hidden lines out" },
    Opt {
        names: &["--sharp"],
        value: "",
        help: "leave out edges between faces that go on smoothly",
    },
];

/// What a file with this name can hold.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Svg,
    Dxf,
}

pub fn kind(file: &str) -> Option<Kind> {
    let ending = Path::new(file).extension()?.to_str()?.to_ascii_lowercase();
    match &ending[..] {
        "svg" => Some(Kind::Svg),
        "dxf" => Some(Kind::Dxf),
        _ => None,
    }
}

fn direction(args: &Arguments) -> Result<View, Failure> {
    let mut v = match args.text("--view").unwrap_or("iso") {
        "front" => View::FRONT,
        "back" => View::BACK,
        "left" => View::LEFT,
        "right" => View::RIGHT,
        "top" => View::TOP,
        "bottom" => View::BOTTOM,
        "iso" => View::ISO,
        _ => View::along(args.vector("--view")?.unwrap_or(Vec3::ZERO)),
    };
    v.up = args.vector("--up")?.unwrap_or(v.up);
    Ok(v)
}

pub fn draw(args: &Arguments) -> Outcome {
    let (from, to) = match (&args.files[..], args.text("--output")) {
        ([from, to], None) => (from, &to[..]),
        ([from], Some(to)) => (from, to),
        _ => return Err(Failure::usage("draw needs an input file and a drawing to write")),
    };
    let kind = kind(to)
        .ok_or_else(|| Failure::usage(format!("{to}: a drawing has to end in .svg or .dxf")))?;
    let view = direction(args)?;
    let input = Input::read_some(from, args.version()?)?;
    // Equal parts share their body.
    let shared: Vec<Arc<heartwood::Body>> =
        input.assembly.solids.iter().map(|s| Arc::new(s.body.clone())).collect();
    let bodies: Vec<Placed> =
        input.placed.iter().map(|p| Placed::new(shared[p.solid].clone(), p.motion)).collect();
    let size: f64 =
        bodies.iter().fold(heartwood::math::Aabb::EMPTY, |b, p| b.union(p.around())).diagonal();
    // Fine enough for any size of paper.
    let tolerance = (1e-4 * size).max(1e-6);
    let opt = Options { tolerance, hidden: !args.has("--visible"), smooth: !args.has("--sharp") };
    let drawing = view::draw(&bodies, &view, &opt)
        .map_err(|e| Failure::new(format!("{from}: the kernel refused: {e}")))?;
    let text = match kind {
        Kind::Svg => view::svg(&drawing),
        Kind::Dxf => view::dxf(&drawing, tolerance),
    };
    let about = |e: &dyn std::fmt::Display| Failure::new(format!("{to}: {e}"));
    heartwood_io::save(Path::new(to), |out| out.write_all(text.as_bytes()))
        .map_err(|e| about(&e))?;
    let hidden = drawing.lines.iter().filter(|l| !l.visible).count();
    eprintln!("{to}: {}, {hidden} of them hidden", count(drawing.lines.len(), "line"));
    Ok(input.well)
}
