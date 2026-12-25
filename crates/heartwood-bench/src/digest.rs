//! Fingerprints of what the kernel returns, to compare machines, systems and
//! numbers of threads. The results have to be the same bits everywhere, so the
//! lines that this prints have to be the same, too.

use crate::fuzz::{pairs, solid};
use crate::kernel::Heartwood;
use heartwood::boolean::{Op, boolean};
use heartwood::convert::to_nurbs;
use heartwood::mass::mass;
use heartwood::math::vec::vec3;
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::relate::{distance, section};
use heartwood::save::Writer;
use heartwood::topo::Body;
use heartwood::view::{Options, View, draw, svg};
use heartwood_step::WriteOptions;
use kernel_bench::{Cases, Error, Out, folder};
use std::collections::BTreeMap;
use std::fmt::Debug;

struct Digest {
    each: bool,
    kinds: BTreeMap<&'static str, (usize, u64)>,
}

fn fold(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}
const START: u64 = 0xCBF2_9CE4_8422_2325;

impl Digest {
    fn add(&mut self, kind: &'static str, name: &str, bytes: &[u8]) {
        let one = fold(START, bytes);
        if self.each {
            println!("{kind} {name} {one:016x}");
        }
        let (n, all) = self.kinds.entry(kind).or_insert((0, START));
        (*n, *all) = (*n + 1, fold(*all, &one.to_le_bytes()));
    }
    /// A value as text. Rust writes a number with as many digits as it takes to tell
    /// it from its neighbours, so different bits give different text.
    fn text(&mut self, kind: &'static str, name: &str, value: impl Debug) {
        self.add(kind, name, format!("{value:?}").as_bytes());
    }
    /// Everything there is to know about a body.
    fn body<E: Debug>(&mut self, name: &str, body: Result<Body, E>) {
        let b = match body {
            Ok(b) => b,
            Err(e) => return self.text("refusals", name, e),
        };
        self.add("bodies", name, &Writer::new().add(&b, ""));
        if b.is_empty() {
            return;
        }
        self.text("masses", name, mass(&b));
        let size = b.bbox().diagonal();
        self.text("meshes", name, mesh(&b, &MeshOptions { chord: 1e-3 * size, angle: 0.5 }));
        let cut = section(&b, b.bbox().center(), vec3(0.2, 0.3, 1.0));
        self.text("sections", name, cut.map(|s| s.area()));
        for (side, view) in [("iso", View::ISO), ("top", View::TOP)] {
            let drawing = draw(&[b.clone().into()], &view, &Options::default());
            let lines = drawing.map(|d| {
                let ends = |l: &heartwood::view::Line| (l.visible, l.from, l.t0, l.t1);
                (d.lines.iter().map(ends).collect::<Vec<_>>(), svg(&d))
            });
            self.text("drawings", &format!("{name} {side}"), lines);
        }
        let mut out = Vec::new();
        let opt = WriteOptions { time: Some("2026-01-01T00:00:00".into()), ..Default::default() };
        let done = heartwood_step::write(&[&b], &opt, &mut out);
        self.text("files", name, done);
        self.add("files", name, &out);
    }
}

/// With `each`, a line for every single result, to find the one that differs.
pub fn run(each: bool) {
    let mut d = Digest { each, kinds: BTreeMap::new() };
    for (i, p) in pairs().iter().enumerate() {
        let (a, b) = (solid(&p["a"]), solid(&p["b"]));
        d.text("distances", &format!("{i}"), distance(&a, &b));
        for op in [Op::Union, Op::Intersect, Op::Subtract] {
            d.body(&format!("{i} {op:?}"), boolean(&a, &b, op));
        }
        // Free-form copies take longer, so there are fewer of them.
        if i % 10 == 0 {
            let (a, b) = (to_nurbs(&a).expect("copy"), to_nurbs(&b).expect("copy"));
            d.text("distances", &format!("{i} free"), distance(&a, &b));
            d.body(&format!("{i} free"), boolean(&a, &b, Op::Subtract));
        }
    }
    let cases = Cases::load(&folder());
    for name in ["C4/N32/multi", "C9/L3/multi", "C13/slab+slab", "C13/slab*slab", "C13/slab-slab"] {
        let c = cases.list.iter().find(|c| c.name == name).expect("name of a case");
        let k = &mut Heartwood;
        let made = c.prepare(k).and_then(|on| c.perform(k, &on));
        d.body(
            name,
            made.and_then(|(_, out)| match out {
                Out::Solid(b) => Ok(b.body().clone()),
                _ => Err(Error::Unsupported),
            }),
        );
    }
    for (kind, (n, all)) in d.kinds {
        println!("{kind:<12}{n:>6}  {all:016x}");
    }
}
