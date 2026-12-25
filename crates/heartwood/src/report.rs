//! What an operation did to the faces, edges and vertices of its inputs.
//!
//! A program often keeps something with a face, such as a colour, a sketch or the
//! choice of a user. After an operation it has to know where that face went. A
//! handle does not say it: when a cut splits a face, one part keeps the handle, and
//! which part that is can change with the smallest change of a size.
//!
//! So an operation can return a [`Report`]. Its [`Links`] say which things of the
//! inputs went on as which things of the result. A thing that was split has a link
//! to each part, and one that was joined from several has a link to each of those.
//! An old thing without a link is gone, and a new one without a link is new.
//!
//! The size of a report follows the size of the change, because things that go on in
//! a row are one [`Run`]. Reports of steps that follow each other can be put together
//! with [`Report::then`], at a cost that follows their sizes.

use crate::topo::{Body, EdgeId, FaceId, Fin, VertId};
use smallvec::SmallVec;
use std::fmt;
use std::marker::PhantomData;
use std::sync::OnceLock;

/// The handle of a face, an edge or a vertex.
pub trait Handle: Copy + Ord + fmt::Debug + sealed::Sealed {
    fn number(self) -> u32;
    fn from_number(n: u32) -> Self;
}
mod sealed {
    pub trait Sealed {}
}
macro_rules! handles {
    ($($t:ident)+) => {$(
        impl sealed::Sealed for $t {}
        impl Handle for $t {
            fn number(self) -> u32 { self.0 }
            fn from_number(n: u32) -> $t { $t(n) }
        }
    )+};
}
handles!(FaceId EdgeId VertId);

/// `len` things of an input whose handles follow each other, and that went on as
/// `len` things of the result whose handles follow each other, too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run {
    /// Which input of the operation, from 0 on. The tools of an operation come after
    /// its body.
    pub input: u32,
    /// The first handle in the input.
    pub old: u32,
    /// The first handle in the result.
    pub new: u32,
    pub len: u32,
}

/// Which faces, edges or vertices of the inputs went on as which of the result.
#[derive(Clone, Debug)]
pub struct Links<I> {
    /// As long as possible and sorted, so that equal links are equal runs. A run can
    /// hold handles that nothing has, in the input and in the result alike.
    runs: Vec<Run>,
    index: OnceLock<[Side; 2]>,
    of: PhantomData<fn() -> I>,
}

impl<I> PartialEq for Links<I> {
    fn eq(&self, o: &Links<I>) -> bool {
        self.runs == o.runs
    }
}
impl<I> Default for Links<I> {
    fn default() -> Links<I> {
        Links::new(Vec::new())
    }
}

impl<I> Links<I> {
    /// The runs may come in any order and may overlap.
    pub fn new(mut runs: Vec<Run>) -> Links<I> {
        runs.retain(|r| r.len > 0);
        // Runs that can be joined lead from old to new handles by the same distance.
        runs.sort_unstable_by_key(|r| (r.input, r.new.wrapping_sub(r.old), r.old));
        runs.dedup_by(|b, a| {
            let along =
                a.input == b.input && a.new.wrapping_sub(a.old) == b.new.wrapping_sub(b.old);
            let joined = along && b.old <= a.old + a.len;
            if joined {
                a.len = a.len.max(b.old + b.len - a.old);
            }
            joined
        });
        runs.sort_unstable_by_key(|r| (r.input, r.old, r.new));
        Links { runs, index: OnceLock::new(), of: PhantomData }
    }
    /// Sorted by input, old handle and new handle.
    pub fn runs(&self) -> &[Run] {
        &self.runs
    }
    fn index(&self) -> &[Side; 2] {
        self.index.get_or_init(|| [Side::new(&self.runs, of_old), Side::new(&self.runs, of_new)])
    }
    /// Links from the inputs of a first step to the result of a second one. The
    /// result of the first is input `slot` of the second, and `place` gives the new
    /// place of an input of the second.
    fn then(&self, next: &Links<I>, slot: u32, place: impl Fn(u32) -> u32) -> Links<I> {
        let mut out = Vec::new();
        for r in &next.runs {
            if r.input != slot {
                out.push(Run { input: place(r.input), ..*r });
                continue;
            }
            let (a, b) = (r.old as u64, (r.old + r.len) as u64);
            self.index()[1].find(&self.runs, of_new, a, b, &mut |f| {
                let from = f.new.max(r.old);
                let to = (f.new + f.len).min(r.old + r.len);
                let old = f.old + (from - f.new);
                out.push(Run { input: f.input, old, new: r.new + (from - r.old), len: to - from });
            });
        }
        Links::new(out)
    }
}

impl<I: Handle> Links<I> {
    /// What became of a thing of an input, in the order of handles. Nothing when it
    /// is gone.
    pub fn after(&self, input: usize, old: I) -> impl Iterator<Item = I> + use<I> {
        let mut out: SmallVec<[I; 4]> = SmallVec::new();
        // No operation has more inputs than a run can count.
        if let Ok(input) = u32::try_from(input) {
            let at = (input as u64) << 32 | old.number() as u64;
            self.index()[0].find(&self.runs, of_old, at, at + 1, &mut |r| {
                out.push(I::from_number(r.new + (old.number() - r.old)));
            });
        }
        out.sort_unstable();
        out.into_iter()
    }
    /// What a thing of the result was before, as the number of the input and the
    /// handle there. Nothing when it is new.
    pub fn before(&self, new: I) -> impl Iterator<Item = (usize, I)> + use<I> {
        let mut out: SmallVec<[(usize, I); 4]> = SmallVec::new();
        let at = new.number() as u64;
        self.index()[1].find(&self.runs, of_new, at, at + 1, &mut |r| {
            out.push((r.input as usize, I::from_number(r.old + (new.number() - r.new))));
        });
        out.sort_unstable();
        out.into_iter()
    }
}

/// Where a run starts, for a search by old and by new handles.
fn of_old(r: &Run) -> u64 {
    (r.input as u64) << 32 | r.old as u64
}
fn of_new(r: &Run) -> u64 {
    r.new as u64
}

/// The runs by where they start, as a balanced tree without pointers. The middle of
/// each range is its root.
#[derive(Clone, Debug)]
struct Side {
    order: Vec<u32>,
    /// Where the last run of the range around a root ends.
    reach: Vec<u64>,
}

impl Side {
    fn new(runs: &[Run], start: fn(&Run) -> u64) -> Side {
        let mut order: Vec<u32> = (0..runs.len() as u32).collect();
        order.sort_by_key(|&i| start(&runs[i as usize]));
        let ends: Vec<u64> =
            order.iter().map(|&i| start(&runs[i as usize]) + runs[i as usize].len as u64).collect();
        let mut reach = ends.clone();
        fn fill(ends: &[u64], reach: &mut [u64]) -> u64 {
            if ends.is_empty() {
                return 0;
            }
            let m = ends.len() / 2;
            let (a, b) = reach.split_at_mut(m);
            b[0] = ends[m].max(fill(&ends[..m], a)).max(fill(&ends[m + 1..], &mut b[1..]));
            b[0]
        }
        fill(&ends, &mut reach);
        Side { order, reach }
    }
    /// Calls `f` for each run that has a handle from `a` to before `b`.
    fn find(&self, runs: &[Run], start: fn(&Run) -> u64, a: u64, b: u64, f: &mut impl FnMut(&Run)) {
        let mut todo: SmallVec<[(usize, usize); 48]> = SmallVec::new();
        todo.push((0, self.order.len()));
        while let Some((lo, hi)) = todo.pop() {
            let m = lo + (hi - lo) / 2;
            if lo == hi || self.reach[m] <= a {
                continue;
            }
            todo.push((lo, m));
            let r = &runs[self.order[m] as usize];
            if start(r) < b {
                if start(r) + r.len as u64 > a {
                    f(r);
                }
                todo.push((m + 1, hi));
            }
        }
    }
}

/// How many handles the tables of a body have used up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Used([u32; 3]);

impl Used {
    fn of(b: &Body) -> Used {
        Used([b.faces.capacity(), b.edges.capacity(), b.verts.capacity()].map(|n| n as u32))
    }
}

/// What an operation did to its inputs. The [module](self) says how to read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub faces: Links<FaceId>,
    pub edges: Links<EdgeId>,
    pub vertices: Links<VertId>,
    changed: Vec<FaceId>,
    /// The tolerance that the operation worked with, in the units of the body. It is
    /// larger than usual when a usual one did not give a sound result.
    pub tolerance: f64,
    inputs: Vec<Used>,
    result: Used,
}

/// The body that an operation made, and the report about it.
#[derive(Clone, Debug)]
pub struct Made {
    pub body: Body,
    pub report: Report,
}

impl Report {
    /// Runs of faces, edges and vertices, and the faces of the result that are not
    /// quite what they were.
    pub fn new(
        inputs: &[&Body],
        result: &Body,
        runs: [Vec<Run>; 3],
        mut changed: Vec<FaceId>,
        tolerance: f64,
    ) -> Report {
        let [f, e, v] = runs;
        changed.sort_unstable();
        changed.dedup();
        Report {
            faces: Links::new(f),
            edges: Links::new(e),
            vertices: Links::new(v),
            changed,
            tolerance,
            inputs: inputs.iter().map(|b| Used::of(b)).collect(),
            result: Used::of(result),
        }
    }
    /// Everything went on under the same handle, as when a body is only moved.
    pub fn same(b: &Body) -> Report {
        let runs = Used::of(b).0.map(|len| vec![Run { input: 0, old: 0, new: 0, len }]);
        Report::new(&[b], b, runs, Vec::new(), crate::TOL)
    }
}

impl Report {
    /// Faces of the result that come from a face of an input but have another border
    /// or another surface now, in order. New faces are not among them.
    pub fn changed(&self) -> &[FaceId] {
        &self.changed
    }
    /// Whether a face of the result is not on any face of an input.
    pub fn is_new(&self, f: FaceId) -> bool {
        self.faces.before(f).next().is_none()
    }

    /// The report of this step and the next one together, where the result of this
    /// step was input `slot` of the next.
    ///
    /// The inputs are first those of this step, and then those of the next one without
    /// `slot`. `None` when the next step cannot have worked on the result of this one.
    pub fn then(&self, next: &Report, slot: usize) -> Option<Report> {
        if next.inputs.get(slot) != Some(&self.result) {
            return None;
        }
        let (n, s) = (self.inputs.len() as u32, slot as u32);
        let place = |i: u32| n + i - (i > s) as u32;
        let faces = self.faces.then(&next.faces, s, place);
        let earlier = self.changed.iter().flat_map(|f| next.faces.after(slot, *f));
        let mut changed: Vec<FaceId> = earlier.chain(next.changed.iter().copied()).collect();
        changed.retain(|f| faces.before(*f).next().is_some());
        changed.sort_unstable();
        changed.dedup();
        let mut inputs = self.inputs.clone();
        inputs.extend(next.inputs.iter().enumerate().filter(|x| x.0 != slot).map(|x| *x.1));
        Some(Report {
            faces,
            edges: self.edges.then(&next.edges, s, place),
            vertices: self.vertices.then(&next.vertices, s, place),
            changed,
            tolerance: self.tolerance.max(next.tolerance),
            inputs,
            result: next.result,
        })
    }

    /// Compares the report with the bodies it is about. It is for tests, because it
    /// looks at all of them.
    ///
    /// A link has to join things in the same place, and a face that is not said to have
    /// changed has to have the border it had. What a report leaves out by mistake shows
    /// as well: a new face may not lie on a face of an input where that one was.
    pub fn check(&self, inputs: &[&Body], result: &Body) -> Result<(), String> {
        let near = 10.0 * self.tolerance.max(crate::TOL);
        if self.inputs != inputs.iter().map(|b| Used::of(b)).collect::<Vec<_>>()
            || self.result != Used::of(result)
        {
            return Err("the report is about other bodies".into());
        }
        live(&self.faces, inputs, result, |b, f| b.get_face(f).is_some())?;
        live(&self.edges, inputs, result, |b, e| b.get_edge(e).is_some())?;
        live(&self.vertices, inputs, result, |b, v| b.get_vertex(v).is_some())?;
        for (v, x) in result.vertices() {
            for (i, old) in self.vertices.before(v) {
                let d = inputs[i].vertex(old).p.dist(x.p);
                if d > near + x.tol {
                    return Err(format!("{v:?} was {old:?} of input {i}, {d:e} away"));
                }
            }
        }
        for (e, x) in result.edges() {
            for (i, old) in self.edges.before(e) {
                // An edge can be a part of the old one, or longer after two were joined.
                let old = &inputs[i].edge(old).geom;
                let d = old.nearest(x.geom.mid()).1.min(x.geom.nearest(old.mid()).1);
                if d > near + 1e-12 * x.geom.mid().norm() {
                    return Err(format!("{e:?} is {d:e} away from the edge it was in input {i}"));
                }
            }
        }
        for (f, x) in result.faces() {
            let parents: Vec<_> = self.faces.before(f).collect();
            let changed = self.changed.binary_search(&f).is_ok();
            let Some(p) = result.chart(f).interior_point() else { continue };
            for &(i, old) in &parents {
                let d = inputs[i].face(old).surface.dist(p).abs();
                if d > near {
                    return Err(format!("{f:?} is {d:e} away from {old:?} of input {i}"));
                }
            }
            if parents.is_empty() {
                for (i, b) in inputs.iter().enumerate() {
                    let on =
                        |g: &(FaceId, _)| b.locate(g.0, p, crate::TOL) == crate::topo::Spot::In;
                    let old =
                        b.faces().find(|g| g.1.surface.dist(p).abs() < 1e-9 && on(&(g.0, ())));
                    if let Some((g, _)) = old {
                        return Err(format!(
                            "{f:?} is said to be new, but lies on {g:?} of input {i}"
                        ));
                    }
                }
                if changed {
                    return Err(format!("{f:?} cannot be new and changed"));
                }
            } else if !changed {
                let whole = parents.len() == 1 && {
                    let (i, old) = parents[0];
                    let border = inputs[i].face(old).loops.iter();
                    border.len() == x.loops.len()
                        && border.zip(&x.loops).all(|(l, k)| self.follows(i, l, k))
                };
                if !whole {
                    return Err(format!("{f:?} has another border than before"));
                }
            }
        }
        Ok(())
    }

    /// Whether a loop has the edges of an old one in the same order, from any of them
    /// on. In a hole that a tool leaves, the loops of the tool run backwards.
    fn follows(&self, input: usize, old: &[Fin], new: &[Fin]) -> bool {
        let n = old.len();
        let same = |a: &Fin, b: &Fin, flip: bool| {
            a.fwd != (b.fwd == flip) && self.edges.after(input, a.edge).eq([b.edge])
        };
        n == new.len()
            && (0..n).any(|k| {
                (0..n).all(|i| same(&old[i], &new[(i + k) % n], false))
                    || (0..n).all(|i| same(&old[i], &new[(n + k - i) % n], true))
            })
    }
}

/// Every link has to join two things that are there. In a row, handles that nothing
/// has may go along.
fn live<I: Handle>(
    links: &Links<I>,
    inputs: &[&Body],
    result: &Body,
    has: impl Fn(&Body, I) -> bool,
) -> Result<(), String> {
    for r in links.runs() {
        for k in 0..r.len {
            let (old, new) = (I::from_number(r.old + k), I::from_number(r.new + k));
            let there = [has(inputs[r.input as usize], old), has(result, new)];
            if there[0] != there[1] {
                return Err(format!(
                    "{old:?} of input {} is linked to {new:?}: {there:?}",
                    r.input
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::Vec3;
    use std::collections::BTreeSet;

    /// Input, old handle, new handle.
    type Pairs = BTreeSet<(u32, u32, u32)>;

    fn pairs(l: &Links<FaceId>) -> Pairs {
        let of = |r: &Run| (0..r.len).map(|k| (r.input, r.old + k, r.new + k)).collect::<Vec<_>>();
        l.runs().iter().flat_map(of).collect()
    }

    /// Links between two inputs and a result of 60 handles each: a long row that goes
    /// on unchanged, with pieces that go, split, move and merge.
    fn random(r: &mut Rng, inputs: u32) -> Links<FaceId> {
        let mut n = |most: u32| (r.next_u64() % most as u64) as u32;
        let mut runs = Vec::new();
        let gap = n(60);
        runs.push(Run { input: 0, old: 0, new: 0, len: gap });
        runs.push(Run { input: 0, old: gap + 1, new: gap + 1, len: 59 - gap });
        for _ in 0..n(12) {
            let len = 1 + if n(3) == 0 { n(10) } else { 0 };
            runs.push(Run { input: n(inputs), old: n(60 - len), new: n(60 - len), len });
        }
        Links::new(runs)
    }

    #[test]
    fn links_answer_like_a_list_of_pairs() {
        let mut r = Rng::new(5);
        for _ in 0..2000 {
            let l = random(&mut r, 2);
            let all = pairs(&l);
            assert_eq!(l.runs().iter().map(|r| r.len as usize).sum::<usize>(), all.len());
            for k in 0..60 {
                for i in 0..2 {
                    let want = all.iter().filter(|p| (p.0, p.1) == (i, k)).map(|p| FaceId(p.2));
                    assert!(l.after(i as usize, FaceId(k)).eq(want));
                }
                let want = all.iter().filter(|p| p.2 == k).map(|p| (p.0 as usize, FaceId(p.1)));
                assert!(l.before(FaceId(k)).eq(want));
            }
            // The same links from single pairs are the same runs.
            let one = |p: &(u32, u32, u32)| Run { input: p.0, old: p.1, new: p.2, len: 1 };
            assert_eq!(l, Links::new(all.iter().rev().map(one).collect()));
        }
    }

    #[test]
    fn steps_can_be_put_together_in_any_order() {
        let mut r = Rng::new(6);
        let used = Used([60; 3]);
        let report = |r: &mut Rng, inputs: u32| Report {
            faces: random(r, inputs),
            edges: Links::default(),
            vertices: Links::default(),
            changed: Vec::new(),
            tolerance: 1e-7,
            inputs: vec![used; inputs as usize],
            result: used,
        };
        for _ in 0..1000 {
            let (a, b, c) = (report(&mut r, 2), report(&mut r, 2), report(&mut r, 3));
            // `a` was the second input of `b`, and `b` the first of `c`.
            let ab = a.then(&b, 1).unwrap();
            let mut want = Pairs::new();
            for (i, old, new) in pairs(&b.faces) {
                if i == 0 {
                    want.insert((2, old, new));
                } else {
                    want.extend(
                        pairs(&a.faces).iter().filter(|p| p.2 == old).map(|p| (p.0, p.1, new)),
                    );
                }
            }
            assert_eq!(pairs(&ab.faces), want);
            let left = ab.then(&c, 0).unwrap();
            // The inputs of `c` that follow come later in both ways.
            let bc = b.then(&c, 0).unwrap();
            let right = a.then(&bc, 1).unwrap();
            assert_eq!(left.faces, right.faces);
            assert_eq!(left.inputs, right.inputs);
        }
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn an_input_beyond_all_numbers_has_no_links() {
        let l: Links<FaceId> = Links::new(vec![Run { input: 0, old: 0, new: 0, len: 6 }]);
        assert_eq!(l.after(0, FaceId(3)).count(), 1);
        assert_eq!(l.after(1 << 32, FaceId(3)).count(), 0);
    }

    #[test]
    fn a_step_that_does_not_follow_is_refused() {
        let a = Report::same(&crate::primitives::block_between(Vec3::ZERO, Vec3::splat(1.0)));
        let b = Report::same(&Body::new());
        assert!(a.then(&b, 0).is_none() && a.then(&a, 1).is_none());
        assert_eq!(a.then(&a, 0), Some(a));
    }
}
