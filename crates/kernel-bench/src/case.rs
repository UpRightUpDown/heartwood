//! The list of cases and how a kernel carries one out.

use crate::kernel::{Error, Frame, Kernel, Mesh, Res, Shape, Sheet, Vec3};
use crate::measure::aside;
use crate::random::questions;
use crate::sketch::Sketch;
use serde_json::Value;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Copy, Debug)]
enum Op {
    Union,
    Common,
    Cut,
}

/// One step. Numbers stand for solids in the order in which they were made.
enum Step {
    Pair(Op, usize, usize),
    /// Several booleans on one solid, each on the result of the one before.
    Chain(usize, Vec<(Op, usize)>),
    UnionAll(Range<usize>),
    CutAll(usize, Range<usize>),
    Fillet(usize, Vec<Vec3>, f64),
    Chamfer(usize, Vec<Vec3>, f64),
    Shell(usize, Vec<Vec3>, f64),
    Offset(usize, f64),
    OffsetFaces(usize, Vec<Vec3>, f64),
    Draft(usize, Vec<Vec3>, [Vec3; 2], f64),
    /// Makes a solid as part of the work.
    Build(Shape),
    /// Like a chain, but every result stays.
    Versions(usize, Vec<(Op, usize)>),
    Drawing(usize, Vec3, f64),
    Sketch(Sketch),
    PlaceAll(usize, Vec<Frame>),
    Volume(usize),
    VolumeAll(Range<usize>),
    Mesh(usize, f64, f64),
    Points(usize, Vec<Vec3>),
    Rays(usize, Vec<(Vec3, Vec3)>),
    Distance(usize, usize),
    /// The sum of the distances between solids with the same place in two ranges.
    DistanceAll(Range<usize>, Range<usize>),
    Clashes(Range<usize>, f64),
    Section(usize, Vec3, Vec3),
    Split(usize, Vec3, Vec3),
    Cross(Sheet, Sheet),
    Save(usize),
    /// A file that belongs to the cases, or else the one that was saved.
    Load(Option<PathBuf>),
    /// A step that is newer than this program.
    Unknown,
}

pub struct Case {
    pub name: String,
    /// The right volume, and how far the result may be off, as a fraction.
    pub volume: Option<f64>,
    pub tolerance: f64,
    /// Another right volume, where kernels may choose.
    pub also: Vec<f64>,
    /// The right lengths of the hidden lines, where kernels may choose.
    pub hidden: Vec<f64>,
    /// How many points are inside or how many hits there are.
    pub count: Option<u64>,
    /// Whether it also runs on two and four threads.
    pub large: bool,
    make: Vec<Rc<Vec<Shape>>>,
    before: Vec<Step>,
    timed: Vec<Step>,
}

pub struct Cases {
    pub list: Vec<Case>,
}

/// What a step gives.
pub enum Out<S> {
    Solid(S),
    Solids(Vec<S>),
    Mesh(Mesh),
    /// A volume, a distance or an area.
    Volume(f64),
    Count(usize),
    Bytes(usize),
    Curves(Vec<Vec<Vec3>>),
    /// The lengths of the visible and of the hidden lines.
    Lines([f64; 2]),
    /// The area of a sketch, and the rule that it breaks.
    Area(f64, Option<String>),
}

fn num(v: &Value) -> f64 {
    v.as_f64().expect("number in cases.json")
}
fn index(v: &Value) -> usize {
    v.as_u64().expect("number of a solid in cases.json") as usize
}
fn list<T>(v: &Value, f: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().expect("list in cases.json").iter().map(f).collect()
}
fn vec3(v: &Value) -> Vec3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

pub fn frame(v: &Value) -> Frame {
    let axis = |k: &str, or| v.get(k).map_or(or, vec3);
    let (x, z) = (axis("x", [1.0, 0.0, 0.0]), axis("z", [0.0, 0.0, 1.0]));
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    Frame { o: vec3(&v["at"]), x, y, z }
}

fn shape(v: &Value) -> Shape {
    let at = frame(v);
    let n = |k: &str| num(&v[k]);
    let heights = || list(&v["heights"], |row| list(row, num));
    match v["kind"].as_str().expect("kind of a solid") {
        "block" => Shape::Block { at, size: vec3(&v["size"]) },
        "cylinder" => Shape::Cylinder { at, r: n("r"), h: n("h") },
        "cone" => Shape::Cone { at, r0: n("r0"), r1: n("r1"), h: n("h") },
        "sphere" => Shape::Sphere { at, r: n("r") },
        "torus" => Shape::Torus { at, major: n("major"), minor: n("minor") },
        "prism" => Shape::Prism {
            at,
            outline: list(&v["outline"], |p| [num(&p[0]), num(&p[1])]),
            h: n("h"),
        },
        "slab" => Shape::Slab { at, heights: heights(), depth: n("depth") },
        "field" => Shape::Field { at, heights: heights() },
        "loft" => Shape::Loft {
            at,
            outline: list(&v["outline"], |p| [num(&p[0]), num(&p[1])]),
            scales: list(&v["scales"], num),
            heights: list(&v["heights"], num),
            smooth: v["smooth"].as_bool().expect("smooth or not"),
        },
        "screw" => Shape::Screw {
            at,
            outline: list(&v["outline"], |p| [num(&p[0]), num(&p[1])]),
            rise: n("rise"),
            turns: n("turns"),
        },
        k => panic!("unknown kind of solid: {k}"),
    }
}

/// The solids of an entry: one, or `repeat` of them along x and y, `step` apart. The
/// ones along y come first.
fn shapes(v: &Value) -> Vec<Shape> {
    let Some(times) = v.get("repeat") else { return vec![shape(v)] };
    let (nx, ny, step, at) = (index(&times[0]), index(&times[1]), num(&v["step"]), vec3(&v["at"]));
    let mut one = v.clone();
    let mut all = Vec::with_capacity(nx * ny);
    for i in 0..nx {
        for j in 0..ny {
            one["at"] = [at[0] + i as f64 * step, at[1] + j as f64 * step, at[2]].to_vec().into();
            all.push(shape(&one));
        }
    }
    all
}

fn op(v: &Value) -> Option<Op> {
    match v.as_str() {
        Some("union") => Some(Op::Union),
        Some("common") => Some(Op::Common),
        Some("cut") => Some(Op::Cut),
        _ => None,
    }
}

fn step(v: &Value, folder: &Path) -> Step {
    let range = |v: &Value| index(&v[0])..index(&v[1]);
    let asked = |v: &Value| {
        questions(v["seed"].as_u64().unwrap(), index(&v["n"]), vec3(&v["lo"]), vec3(&v["hi"]))
    };
    let sheet =
        |v: &Value| Sheet { at: frame(v), heights: list(&v["heights"], |row| list(row, num)) };
    let booleans = |v: &Value| list(v, |s| (op(&s[0]).expect("a boolean"), index(&s[1])));
    match v[0].as_str().expect("name of a step") {
        "distance" => Step::Distance(index(&v[1]), index(&v[2])),
        "distance_all" => Step::DistanceAll(range(&v[1]), range(&v[2])),
        "clashes" => Step::Clashes(range(&v[1]), num(&v[2])),
        "section" => Step::Section(index(&v[1]), vec3(&v[2]), vec3(&v[3])),
        "split" => Step::Split(index(&v[1]), vec3(&v[2]), vec3(&v[3])),
        "cross" => Step::Cross(sheet(&v[1]), sheet(&v[2])),
        "chain" => Step::Chain(index(&v[1]), booleans(&v[2])),
        "versions" => Step::Versions(index(&v[1]), booleans(&v[2])),
        "offset" => Step::Offset(index(&v[1]), num(&v[2])),
        "offset_faces" => Step::OffsetFaces(index(&v[1]), list(&v[2], vec3), num(&v[3])),
        "draft" => {
            Step::Draft(index(&v[1]), list(&v[2], vec3), [vec3(&v[3]), vec3(&v[4])], num(&v[5]))
        }
        "build" => Step::Build(shape(&v[1])),
        "sketch" => Step::Sketch(Sketch::read(&v[1])),
        "drawing" => Step::Drawing(index(&v[1]), vec3(&v[2]), num(&v[3])),
        "union_all" => Step::UnionAll(range(&v[1])),
        "cut_all" => Step::CutAll(index(&v[1]), range(&v[2])),
        "fillet" => Step::Fillet(index(&v[1]), list(&v[2], vec3), num(&v[3])),
        "chamfer" => Step::Chamfer(index(&v[1]), list(&v[2], vec3), num(&v[3])),
        "shell" => Step::Shell(index(&v[1]), list(&v[2], vec3), num(&v[3])),
        "move_all" => Step::PlaceAll(index(&v[1]), list(&v[2], frame)),
        "volume" => Step::Volume(index(&v[1])),
        "volume_all" => Step::VolumeAll(range(&v[1])),
        "mesh" => Step::Mesh(index(&v[1]), num(&v[2]), num(&v[3])),
        "points" => Step::Points(index(&v[1]), asked(&v[2]).into_iter().map(|q| q.0).collect()),
        "rays" => Step::Rays(index(&v[1]), asked(&v[2])),
        "save" => Step::Save(index(&v[1])),
        "load" => Step::Load(v.get(1).map(|f| folder.join(f.as_str().expect("name of a file")))),
        _ => op(&v[0]).map_or(Step::Unknown, |op| Step::Pair(op, index(&v[1]), index(&v[2]))),
    }
}

impl Cases {
    pub fn load(folder: &Path) -> Cases {
        let path = folder.join("cases.json");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let v: Value = serde_json::from_str(&text).expect("cases.json");
        let groups: HashMap<&str, Rc<Vec<Shape>>> = v["groups"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, g)| (k.as_str(), Rc::new(list(g, shapes).into_iter().flatten().collect())))
            .collect();
        let case = |c: &Value| Case {
            name: c["name"].as_str().unwrap().into(),
            volume: c["volume"].as_f64(),
            tolerance: num(&c["tol"]),
            also: c.get("also").map_or(Vec::new(), |a| list(a, num)),
            hidden: c.get("hidden").map_or(Vec::new(), |a| list(a, num)),
            count: ["inside", "hits", "curves", "close"]
                .iter()
                .find_map(|k| c.get(k))
                .and_then(Value::as_u64),
            large: c["large"].as_bool().unwrap_or(false),
            make: list(&c["make"], |g| groups[g.as_str().unwrap()].clone()),
            before: list(&c["before"], |s| step(s, folder)),
            timed: list(&c["timed"], |s| step(s, folder)),
        };
        Cases { list: list(&v["cases"], case) }
    }
}

/// The file that `save` writes and `load` reads.
fn scratch() -> PathBuf {
    // WebAssembly knows no folder for such files. `bench/web/wasi.mjs` gives it this one.
    if cfg!(target_family = "wasm") {
        return "/scratch/kernel-bench.step".into();
    }
    std::env::temp_dir().join(format!("kernel-bench-{}.step", std::process::id()))
}

/// Solids by number. Those of the case come first and are not owned by a run.
struct Shelf<'a, S> {
    old: &'a [S],
    new: Vec<S>,
}

impl<S> Shelf<'_, S> {
    fn at(&self, i: usize) -> &S {
        self.old.get(i).unwrap_or_else(|| &self.new[i - self.old.len()])
    }
    fn many(&self, r: &Range<usize>) -> Vec<&S> {
        r.clone().map(|i| self.at(i)).collect()
    }
}

fn boolean<K: Kernel>(k: &mut K, op: Op, a: &K::Solid, b: &K::Solid) -> Res<K::Solid> {
    match op {
        Op::Union => k.union(a, b),
        Op::Common => k.common(a, b),
        Op::Cut => k.cut(a, b),
    }
}

fn go<K: Kernel>(k: &mut K, s: &Step, on: &Shelf<K::Solid>) -> Res<Out<K::Solid>> {
    Ok(Out::Solid(match s {
        Step::Pair(op, a, b) => boolean(k, *op, on.at(*a), on.at(*b))?,
        Step::Chain(a, more) => {
            let ((op, b), more) = more.split_first().expect("a chain has steps");
            let mut now = boolean(k, *op, on.at(*a), on.at(*b))?;
            for (op, b) in more {
                now = boolean(k, *op, &now, on.at(*b))?;
            }
            now
        }
        Step::UnionAll(all) => k.union_all(&on.many(all))?,
        Step::CutAll(a, tools) => k.cut_all(on.at(*a), &on.many(tools))?,
        Step::Fillet(a, edges, r) => k.fillet(on.at(*a), edges, *r)?,
        Step::Chamfer(a, edges, d) => k.chamfer(on.at(*a), edges, *d)?,
        Step::Shell(a, open, t) => k.shell(on.at(*a), open, *t)?,
        Step::Offset(a, d) => k.offset(on.at(*a), *d)?,
        Step::OffsetFaces(a, faces, d) => k.offset_faces(on.at(*a), faces, *d)?,
        Step::Draft(a, faces, [o, pull], angle) => k.draft(on.at(*a), faces, *o, *pull, *angle)?,
        Step::Build(shape) => k.make(shape)?,
        Step::Versions(a, more) => {
            let mut all: Vec<K::Solid> = Vec::with_capacity(more.len());
            for (op, b) in more {
                let next = boolean(k, *op, all.last().unwrap_or(on.at(*a)), on.at(*b))?;
                all.push(next);
            }
            return Ok(Out::Solids(all));
        }
        Step::Drawing(a, way, chord) => {
            return k.drawing(on.at(*a), *way, *chord).map(Out::Lines);
        }
        Step::Sketch(s) => {
            let solved = k.sketch(s)?;
            return Ok(aside(|| Out::Area(s.area(&solved), s.broken(&solved))));
        }
        Step::Load(file) => {
            let text = std::fs::read(file.as_ref().unwrap_or(&scratch()))?;
            k.read_step(&text)?
        }
        Step::PlaceAll(a, to) => {
            return to.iter().map(|f| k.place(on.at(*a), f)).collect::<Res<_>>().map(Out::Solids);
        }
        Step::Volume(a) => return k.volume(on.at(*a)).map(Out::Volume),
        Step::VolumeAll(all) => {
            return on
                .many(all)
                .into_iter()
                .map(|a| k.volume(a))
                .sum::<Res<f64>>()
                .map(Out::Volume);
        }
        Step::Mesh(a, chord, angle) => return k.mesh(on.at(*a), *chord, *angle).map(Out::Mesh),
        Step::Points(a, p) => return k.inside(on.at(*a), p).map(Out::Count),
        Step::Rays(a, r) => return k.hits(on.at(*a), r).map(Out::Count),
        Step::Distance(a, b) => return k.distance(on.at(*a), on.at(*b)).map(Out::Volume),
        Step::DistanceAll(a, b) => {
            let each = a.clone().zip(b.clone()).map(|(a, b)| k.distance(on.at(a), on.at(b)));
            return each.sum::<Res<f64>>().map(Out::Volume);
        }
        Step::Clashes(all, d) => return k.clashes(&on.many(all), *d).map(Out::Count),
        Step::Section(a, o, n) => return k.section(on.at(*a), *o, *n).map(Out::Volume),
        Step::Split(a, o, n) => {
            return k.split(on.at(*a), *o, *n).map(|two| Out::Solids(two.into()));
        }
        Step::Unknown => return Err(Error::Unsupported),
        Step::Cross(a, b) => return k.cross(a, b).map(Out::Curves),
        Step::Save(a) => {
            let text = k.write_step(on.at(*a))?;
            std::fs::write(scratch(), &text)?;
            return Ok(Out::Bytes(text.len()));
        }
    }))
}

/// The solids that some steps made, and what the last step gave.
pub type Done<S> = Res<(Vec<S>, Out<S>)>;

fn steps<K: Kernel>(k: &mut K, steps: &[Step], old: &[K::Solid]) -> Done<K::Solid> {
    let mut on = Shelf { old, new: Vec::new() };
    let (last, first) = steps.split_last().expect("a case has steps");
    for s in first {
        match go(k, s, &on)? {
            Out::Solid(s) => on.new.push(s),
            Out::Solids(s) => on.new.extend(s),
            _ => {}
        }
    }
    let out = go(k, last, &on)?;
    Ok((on.new, out))
}

impl Case {
    /// Whether the case has this name or is in this section: `C4` has `C4/N10/seq`.
    pub fn is(&self, name: &str) -> bool {
        self.name.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Makes new solids for one run, which is not timed.
    pub fn prepare<K: Kernel>(&self, k: &mut K) -> Res<Vec<K::Solid>> {
        let mut made = Vec::new();
        for s in self.make.iter().flat_map(|g| g.iter()) {
            made.push(k.make(s)?);
        }
        if !self.before.is_empty() {
            let (more, last) = steps(k, &self.before, &made)?;
            made.extend(more);
            match last {
                Out::Solid(s) => made.push(s),
                Out::Solids(s) => made.extend(s),
                _ => {}
            }
        }
        Ok(made)
    }

    /// The part that is timed. Solids between the first and the last step come
    /// along, so that freeing them does not count.
    pub fn perform<K: Kernel>(&self, k: &mut K, on: &[K::Solid]) -> Done<K::Solid> {
        steps(k, &self.timed, on)
    }

    /// Removes the file that a run may have left.
    pub fn tidy(&self) {
        std::fs::remove_file(scratch()).ok();
    }
}

/// How far `v` is from the closest right volume, as a fraction of it.
pub fn off(case: &Case, v: f64) -> Option<f64> {
    let far = |right: &f64| (v / right - 1.0).abs();
    case.volume.iter().chain(&case.also).map(far).min_by(f64::total_cmp)
}

/// The same for a drawing, where the worse of both lengths counts.
pub fn off_lines(case: &Case, [visible, hidden]: [f64; 2]) -> Option<f64> {
    // Where nothing is hidden, what is there is compared with the visible lines.
    let far = |right: &f64| {
        if *right > 0.0 { (hidden / right - 1.0).abs() } else { hidden / visible }
    };
    let behind = case.hidden.iter().map(far).min_by(f64::total_cmp);
    Some(off(case, visible)?.max(behind?))
}

/// Turns a panic of the kernel into an error.
pub fn guard<T>(f: impl FnOnce() -> Res<T>) -> Res<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|e| {
        let said = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
        Err(Error::Refused(format!("panic: {}", said.unwrap_or_default())))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_has_a_name_of_its_own_and_known_steps() {
        let cases = Cases::load(&crate::folder()).list;
        let mut names: Vec<_> = cases.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        let all = names.len();
        names.dedup();
        assert_eq!(names.len(), all);
        for c in &cases {
            assert!(
                !c.before.iter().chain(&c.timed).any(|s| matches!(s, Step::Unknown)),
                "{}",
                c.name
            );
            assert!(!c.timed.is_empty(), "{}", c.name);
        }
    }

    #[test]
    fn a_name_selects_itself_and_its_section() {
        let cases = Cases::load(&crate::folder()).list;
        let count = |name: &str| cases.iter().filter(|c| c.is(name)).count();
        assert_eq!((count("C1"), count("C4"), count("C4/N10"), count("C4/N1")), (1, 7, 2, 0));
    }
}
