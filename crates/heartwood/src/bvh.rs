//! Box trees: a small one over any numbered items, and one over the faces of a
//! body that is made for speed and for bodies that change.

use crate::math::{Aabb, Vec3, vec::vec3};
use crate::par::map;
use crate::simd::{F4, F8};
use crate::topo::{Body, FaceId};
use smallvec::SmallVec;
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

/// A half line with a unit direction, prepared for box tests. Boxes are grown
/// by `pad`, and the line starts `pad` before `o`.
pub(crate) struct Ray {
    pub o: Vec3,
    pub d: Vec3,
    inv: Vec3,
    pad: f64,
}

impl Ray {
    pub fn new(o: Vec3, d: Vec3, pad: f64) -> Ray {
        // Large but finite, so that no product below is undefined.
        let inv = |x: f64| if x.abs() < 1e-200 { 1e200 } else { 1.0 / x };
        Ray { o, d, inv: vec3(inv(d.x), inv(d.y), inv(d.z)), pad }
    }

    /// Where the ray gets into the padded box, infinite when it misses.
    #[inline]
    pub fn enter(&self, b: &Aabb) -> f64 {
        let (t0, t1) = self.span(b);
        if t0 <= t1 { t0 } else { f64::INFINITY }
    }

    /// Where the ray gets into the padded box and out of it. The first is larger
    /// when it misses.
    #[inline]
    pub fn span(&self, b: &Aabb) -> (f64, f64) {
        let (mut t0, mut t1) = (-self.pad, f64::INFINITY);
        let mut clip = |lo: f64, hi: f64, o: f64, inv: f64| {
            let (a, b) = ((lo - self.pad - o) * inv, (hi + self.pad - o) * inv);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        };
        clip(b.min.x, b.max.x, self.o.x, self.inv.x);
        clip(b.min.y, b.max.y, self.o.y, self.inv.y);
        clip(b.min.z, b.max.z, self.o.z, self.inv.z);
        (t0, t1)
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    bb: Aabb,
    /// Inner node: index of the right child, the left one follows directly.
    /// Leaf: first item.
    at: u32,
    /// Number of items, zero for an inner node.
    n: u32,
}

/// A static box tree over numbered items.
#[derive(Debug, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    items: Vec<(Aabb, u32)>,
}

const LEAF: usize = 4;

impl Bvh {
    pub fn new(mut items: Vec<(Aabb, u32)>) -> Bvh {
        let mut nodes = Vec::with_capacity(items.len() / 2 + 1);
        if !items.is_empty() {
            Self::build(&mut items, 0, &mut nodes);
        }
        Bvh { nodes, items }
    }

    fn build(items: &mut [(Aabb, u32)], first: usize, nodes: &mut Vec<Node>) {
        let me = nodes.len();
        let bb = items.iter().fold(Aabb::EMPTY, |b, i| b.union(i.0));
        nodes.push(Node { bb, at: first as u32, n: items.len() as u32 });
        if items.len() <= LEAF {
            return;
        }
        let mut c = Aabb::EMPTY;
        for i in items.iter() {
            c.add(i.0.center());
        }
        let s = c.size();
        let ax = if s.x >= s.y && s.x >= s.z {
            0
        } else if s.y >= s.z {
            1
        } else {
            2
        };
        let m = items.len() / 2;
        let key = |i: &(Aabb, u32)| i.0.min[ax] + i.0.max[ax];
        items.select_nth_unstable_by(m, |a, b| key(a).total_cmp(&key(b)).then(a.1.cmp(&b.1)));
        let (l, r) = items.split_at_mut(m);
        Self::build(l, first, nodes);
        nodes[me].at = nodes.len() as u32;
        nodes[me].n = 0;
        Self::build(r, first + m, nodes);
    }

    /// Visits items in boxes that pass the test.
    #[inline]
    pub fn visit(&self, mut hit: impl FnMut(&Aabb) -> bool, mut f: impl FnMut(u32)) {
        let mut i = 0usize;
        let mut stack = [0u32; 64];
        let mut top = 0;
        if self.nodes.is_empty() {
            return;
        }
        loop {
            let n = &self.nodes[i];
            if hit(&n.bb) {
                if n.n == 0 {
                    stack[top] = n.at;
                    top += 1;
                    i += 1;
                    continue;
                }
                for it in &self.items[n.at as usize..(n.at + n.n) as usize] {
                    if hit(&it.0) {
                        f(it.1);
                    }
                }
            }
            if top == 0 {
                return;
            }
            top -= 1;
            i = stack[top] as usize;
        }
    }
}

impl Bvh {
    /// Visits items whose key is not above `limit`, closest boxes first as far
    /// as the tree allows. `f` may lower the limit. Boxes with an infinite key
    /// are left out.
    pub fn visit_nearest(
        &self,
        key: impl Fn(&Aabb) -> f64,
        limit: &Cell<f64>,
        mut f: impl FnMut(u32),
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [(0.0f64, 0u32); 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (k, i) = stack[top];
            if k > limit.get() {
                continue;
            }
            let n = &self.nodes[i as usize];
            if n.n > 0 {
                for it in &self.items[n.at as usize..(n.at + n.n) as usize] {
                    let k = key(&it.0);
                    if k < f64::INFINITY && k <= limit.get() {
                        f(it.1);
                    }
                }
                continue;
            }
            let (l, r) = (i + 1, n.at);
            let (a, b) = (key(&self.nodes[l as usize].bb), key(&self.nodes[r as usize].bb));
            let (near, far) = if a <= b { ((a, l), (b, r)) } else { ((b, r), (a, l)) };
            for x in [far, near] {
                if x.0 < f64::INFINITY {
                    stack[top] = x;
                    top += 1;
                }
            }
        }
    }
}

/// A static tree over boxes with eight boxes to a node, which are tested at once.
///
/// The boxes are in single precision, measured from a point in the middle and
/// rounded outwards. So a search finds every box that it should and now and then
/// one that is just out of reach. The caller tests the item itself anyway.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    o: Vec3,
    shelves: Vec<Shelf>,
    len: u32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
struct Shelf {
    /// Low x, y, z and high x, y, z of the eight boxes.
    b: [[f32; WIDE]; 6],
    /// A node, an item with the bit [`ITEM`] set, or [`FREE`].
    at: [u32; WIDE],
}

/// Boxes in a node. Eight need fewer steps than four, and the processor does two
/// groups of four nearly as quickly as one.
const WIDE: usize = 8;
const ITEM: u32 = 1 << 31;
const FREE: u32 = u32::MAX;

/// Far away from everything, and finite, so that no test meets infinity minus
/// infinity.
const NOWHERE: f32 = 1e30;

/// A single precision number below `x`, by a little more than the rounding of
/// the subtraction that made `x`.
#[inline]
fn below(x: f64) -> f32 {
    (x as f32).next_down()
}
#[inline]
fn above(x: f64) -> f32 {
    (x as f32).next_up()
}

/// A box and an item on the way into the tree.
#[derive(Clone, Copy)]
struct Entry {
    lo: [f32; 4],
    hi: [f32; 4],
    id: u32,
}

impl Entry {
    fn key(&self, ax: usize) -> f32 {
        self.lo[ax] + self.hi[ax]
    }
    fn area(&self) -> f32 {
        area((F4::new(&self.lo), F4::new(&self.hi)))
    }
}

/// Smallest box around entries.
fn around(items: &[Entry]) -> (F4, F4) {
    let none = (F4::splat(f32::INFINITY), F4::splat(f32::NEG_INFINITY));
    items.iter().fold(none, |b, i| (b.0.min(F4::new(&i.lo)), b.1.max(F4::new(&i.hi))))
}

/// Half the area of a box.
fn area(b: (F4, F4)) -> f32 {
    let [x, y, z, _] = b.1.sub(b.0).array();
    x * y + y * z + z * x
}

impl Tree {
    pub fn new(items: &[(Aabb, u32)]) -> Tree {
        let all = items.iter().fold(Aabb::EMPTY, |b, i| b.union(i.0));
        if items.is_empty() {
            return Tree::default();
        }
        let o = all.center();
        let mut list: Vec<Entry> = items
            .iter()
            .map(|(b, id)| {
                let (lo, hi) = (b.min - o, b.max - o);
                Entry {
                    lo: [below(lo.x), below(lo.y), below(lo.z), 0.0],
                    hi: [above(hi.x), above(hi.y), above(hi.z), 0.0],
                    id: *id,
                }
            })
            .collect();
        let mut t =
            Tree { o, shelves: Vec::with_capacity(items.len() / 4 + 1), len: items.len() as u32 };
        t.build(&mut list);
        t.shelves.shrink_to_fit();
        t
    }

    fn build(&mut self, items: &mut [Entry]) -> u32 {
        let me = self.shelves.len();
        self.shelves.push(Shelf { b: [[NOWHERE; WIDE]; 6], at: [FREE; WIDE] });
        let mut ends: SmallVec<[usize; WIDE + 1]> = SmallVec::from_slice(&[0]);
        if items.len() > WIDE {
            // Faces about as large as the whole would spoil any group.
            let most = 0.25 * area(around(items));
            for i in 0..items.len() {
                let big = items[i].area() > most;
                if big && ends.len() <= WIDE / 2 {
                    items.swap(i, ends.len() - 1);
                    ends.push(ends.len());
                }
            }
            ends.push(items.len());
            // Cut the largest group in two while it is more than one node holds.
            while ends.len() <= WIDE {
                let size = |k: usize| ends[k] - ends[k - 1];
                let k = (1..ends.len()).rev().max_by_key(|&k| size(k)).unwrap();
                if size(k) <= WIDE {
                    break;
                }
                let (from, to) = (ends[k - 1], ends[k]);
                ends.insert(k, from + cut(&mut items[from..to]));
            }
            // A group whose items fit into the free places saves a node.
            loop {
                let free = WIDE + 1 - ends.len();
                let size = |k: usize| ends[k] - ends[k - 1];
                let fits = |&k: &usize| size(k) > 1 && size(k) <= free + 1;
                let Some(k) = (1..ends.len()).rev().filter(fits).max_by_key(|&k| size(k)) else {
                    break;
                };
                (ends[k - 1] + 1..ends[k]).rev().for_each(|e| ends.insert(k, e));
            }
        } else {
            ends.extend(1..=items.len());
        }
        for k in 1..ends.len() {
            let part = &mut items[ends[k - 1]..ends[k]];
            let (lo, hi) = around(part);
            let (lo, hi) = (lo.array(), hi.array());
            let at = match part {
                [one] => one.id | ITEM,
                _ => self.build(part),
            };
            let q = &mut self.shelves[me];
            q.at[k - 1] = at;
            for ax in 0..3 {
                q.b[ax][k - 1] = lo[ax];
                q.b[ax + 3][k - 1] = hi[ax];
            }
        }
        me as u32
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Visits the items in boxes that pass the test. The test gives one bit for
    /// each box of a node.
    #[inline]
    fn visit(&self, test: impl Fn(&Shelf) -> u32, mut f: impl FnMut(u32)) {
        if self.shelves.is_empty() {
            return;
        }
        let mut stack: SmallVec<[u32; 64]> = SmallVec::new();
        let mut i = 0;
        loop {
            let q = &self.shelves[i as usize];
            let mut m = test(q);
            while m != 0 {
                let at = q.at[m.trailing_zeros() as usize];
                m &= m - 1;
                if at & ITEM == 0 {
                    stack.push(at);
                } else if at != FREE {
                    f(at & !ITEM);
                }
            }
            let Some(next) = stack.pop() else { return };
            i = next;
        }
    }

    /// Visits items in the order of the keys of their boxes, as far as the tree
    /// allows, and leaves out those with a key above `limit`. `f` may lower the
    /// limit. Boxes with an infinite key are left out if there is a limit.
    #[inline]
    fn visit_nearest(
        &self,
        keys: impl Fn(&Shelf) -> [f32; WIDE],
        limit: &Cell<f64>,
        mut f: impl FnMut(u32),
    ) {
        if self.shelves.is_empty() {
            return;
        }
        // Nodes on the way down, with the keys of the boxes still to visit. Most
        // of these are never looked at again, so they are not sorted.
        let mut stack: SmallVec<[(u32, [f32; WIDE]); 16]> = SmallVec::new();
        stack.push((0, keys(&self.shelves[0])));
        while let Some((node, left)) = stack.last_mut() {
            let (mut least, mut k) = (f32::INFINITY, 0);
            for (i, &x) in left.iter().enumerate() {
                if x < least {
                    (least, k) = (x, i);
                }
            }
            if least == f32::INFINITY || least as f64 > limit.get() {
                stack.pop();
                continue;
            }
            left[k] = f32::INFINITY;
            let at = self.shelves[*node as usize].at[k];
            if at & ITEM == 0 {
                stack.push((at, keys(&self.shelves[at as usize])));
            } else if at != FREE {
                f(at & !ITEM);
            }
        }
    }
}

impl Tree {
    /// Visits every item with the numbers of the rays that meet its box. All
    /// rays go down the tree together, so each node is looked at once.
    fn visit_many(&self, rays: &[NearRay], which: &[u32], mut f: impl FnMut(u32, &[u32])) {
        if !self.shelves.is_empty() && !which.is_empty() {
            let (mut list, mut hits) = (which.to_vec(), Vec::with_capacity(4 * which.len()));
            self.down(0, rays, (0, which.len()), &mut list, &mut hits, &mut f);
        }
    }

    /// Takes the rays in the given part of `list` through a node. `hits` holds
    /// the boxes that each of them meets.
    fn down(
        &self,
        node: u32,
        rays: &[NearRay],
        (from, to): (usize, usize),
        list: &mut Vec<u32>,
        hits: &mut Vec<u32>,
        f: &mut impl FnMut(u32, &[u32]),
    ) {
        let q = &self.shelves[node as usize];
        hits.truncate(from);
        hits.extend(list[from..to].iter().map(|&i| rays[i as usize].test(q)));
        for k in 0..WIDE {
            if q.at[k] == FREE {
                continue;
            }
            list.resize(2 * to - from, 0);
            let (mine, next) = list.split_at_mut(to);
            let mut n = 0;
            for (&i, &m) in mine[from..].iter().zip(&hits[from..to]) {
                // No branch, as there is no telling which way it would go.
                next[n] = i;
                n += (m >> k & 1) as usize;
            }
            if n == 0 {
                continue;
            }
            if q.at[k] & ITEM != 0 {
                f(q.at[k] & !ITEM, &next[..n]);
            } else {
                self.down(q.at[k], rays, (to, to + n), list, hits, f);
            }
        }
    }

    /// Visits items whose box may be closer to `p` than the square root of
    /// `limit`, the closest first as far as the tree allows. `f` may lower the
    /// limit.
    pub fn near(&self, p: Vec3, limit: &Cell<f64>, f: impl FnMut(u32)) {
        self.near_box(&Aabb { min: p, max: p }, limit, f);
    }

    /// The same for the distance from a box.
    pub fn near_box(&self, b: &Aabb, limit: &Cell<f64>, f: impl FnMut(u32)) {
        let near = NearBox::new(self, b);
        self.visit_nearest(|q| near.test(q).array(), limit, f);
    }
}

/// Splits entries in two where the areas of the halves, times their numbers, add
/// up to the least. Returns the length of the first half, and puts the entries
/// in order for it.
fn cut(items: &mut [Entry]) -> usize {
    const BINS: usize = 8;
    let n = items.len();
    if n == 2 {
        return 1;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for i in items.iter() {
        for ax in 0..3 {
            lo[ax] = lo[ax].min(i.key(ax));
            hi[ax] = hi[ax].max(i.key(ax));
        }
    }
    let size: [f32; 3] = std::array::from_fn(|ax| hi[ax] - lo[ax]);
    let ax = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b]).then(b.cmp(&a))).unwrap();
    let middle = |items: &mut [Entry]| {
        items.select_nth_unstable_by(n / 2, |a, b| {
            a.key(ax).total_cmp(&b.key(ax)).then(a.id.cmp(&b.id))
        });
        n / 2
    };
    let k = BINS as f32 / size[ax];
    if n <= 4 || !k.is_finite() {
        return middle(items);
    }
    let bin = |i: &Entry| (((i.key(ax) - lo[ax]) * k) as usize).min(BINS - 1);
    let none = (F4::splat(f32::INFINITY), F4::splat(f32::NEG_INFINITY));
    let mut bins = [(none, 0usize); BINS];
    for i in items.iter() {
        let b = &mut bins[bin(i)];
        *b = ((b.0.0.min(F4::new(&i.lo)), b.0.1.max(F4::new(&i.hi))), b.1 + 1);
    }
    let join = |a: (F4, F4), b: (F4, F4)| (a.0.min(b.0), a.1.max(b.1));
    let cost = |b: (F4, F4), n: usize| if n == 0 { 0.0 } else { area(b) * n as f32 };
    let mut right = [0.0; BINS];
    let mut acc = (none, 0);
    for i in (1..BINS).rev() {
        acc = (join(acc.0, bins[i].0), acc.1 + bins[i].1);
        right[i] = cost(acc.0, acc.1);
    }
    let mut acc = (none, 0);
    let mut best = (f32::INFINITY, 0);
    for i in 1..BINS {
        acc = (join(acc.0, bins[i - 1].0), acc.1 + bins[i - 1].1);
        let c = cost(acc.0, acc.1) + right[i];
        if acc.1 > 0 && acc.1 < n && c < best.0 {
            best = (c, i);
        }
    }
    if best.1 == 0 {
        return middle(items);
    }
    let mut m = 0;
    for i in 0..n {
        if bin(&items[i]) < best.1 {
            items.swap(m, i);
            m += 1;
        }
    }
    m
}

/// A ray against the eight boxes of a node.
#[derive(Clone, Copy)]
struct NearRay {
    /// Origin moved by the padding, against the low and the high sides.
    up: [f32; 3],
    down: [f32; 3],
    inv: [f32; 3],
    start: f32,
}

impl NearRay {
    fn new(t: &Tree, r: &Ray) -> NearRay {
        let o = r.o - t.o;
        NearRay {
            up: [0, 1, 2].map(|i| above(o[i] + r.pad)),
            down: [0, 1, 2].map(|i| below(o[i] - r.pad)),
            inv: [0, 1, 2].map(|i| r.inv[i].clamp(-1e30, 1e30) as f32),
            start: -above(r.pad),
        }
    }

    /// The boxes that the ray meets.
    #[inline(always)]
    fn test(&self, q: &Shelf) -> u32 {
        let (t0, t1) = self.span(q);
        t0.le(t1)
    }

    /// Where the ray gets into each box. Huge for one that it misses.
    #[inline(always)]
    fn keys(&self, q: &Shelf) -> [f32; WIDE] {
        let (t0, t1) = self.span(q);
        t0.max(t0.sub(t1).mul(F8::splat(1e38))).array()
    }

    /// Where the ray gets into each box and out of it.
    #[inline(always)]
    fn span(&self, q: &Shelf) -> (F8, F8) {
        let along = |i: usize| {
            let inv = F8::splat(self.inv[i]);
            let a = F8::new(&q.b[i]).sub(F8::splat(self.up[i])).mul(inv);
            let b = F8::new(&q.b[i + 3]).sub(F8::splat(self.down[i])).mul(inv);
            (a.min(b), a.max(b))
        };
        let ((x0, x1), (y0, y1), (z0, z1)) = (along(0), along(1), along(2));
        // The factors cover the rounding of what comes before.
        let t0 = x0.max(y0).max(z0).mul(F8::splat(1.0 - 1e-6)).max(F8::splat(self.start));
        let t1 = x1.min(y1).min(z1).mul(F8::splat(1.0 + 1e-6));
        (t0, t1)
    }
}

/// A box against the eight boxes of a node.
struct Overlap {
    lo: [F8; 3],
    hi: [F8; 3],
}

impl Overlap {
    fn new(t: &Tree, b: &Aabb) -> Overlap {
        let (lo, hi) = (b.min - t.o, b.max - t.o);
        Overlap {
            lo: [0, 1, 2].map(|i| F8::splat(below(lo[i]))),
            hi: [0, 1, 2].map(|i| F8::splat(above(hi[i]))),
        }
    }
    #[inline(always)]
    fn test(&self, q: &Shelf) -> u32 {
        let along =
            |i: usize| F8::new(&q.b[i]).le(self.hi[i]) & self.lo[i].le(F8::new(&q.b[i + 3]));
        along(0) & along(1) & along(2)
    }
}

/// Another box, or a point, against the eight boxes of a node.
struct NearBox([(F8, F8); 3]);

impl NearBox {
    fn new(t: &Tree, b: &Aabb) -> NearBox {
        let (lo, hi) = (b.min - t.o, b.max - t.o);
        NearBox([0, 1, 2].map(|ax| (F8::splat(above(hi[ax])), F8::splat(below(lo[ax])))))
    }
    /// Squared distances, rounded down.
    #[inline(always)]
    fn test(&self, q: &Shelf) -> F8 {
        let zero = F8::splat(0.0);
        let along = |ax: usize| {
            let (up, down) = self.0[ax];
            let (lo, hi) = (F8::new(&q.b[ax]), F8::new(&q.b[ax + 3]));
            let d = lo.sub(up).max(down.sub(hi)).max(zero);
            d.mul(d)
        };
        along(0).add(along(1)).add(along(2)).mul(F8::splat(1.0 - 1e-6))
    }
}

/// Face index of a body: a tree over most faces, and a short list of faces that
/// are newer than the tree. Faces keep their handles for life, so the tree
/// stays valid while faces come and go.
#[derive(Debug, Default)]
pub struct Index {
    tree: Arc<Tree>,
    /// Faces with this handle or a larger one are not in the tree.
    covered: u32,
    /// Older faces whose box has grown since the tree was built.
    grown: Vec<FaceId>,
    /// A tree over the newer faces up to a handle, made by the first search that
    /// is likely to pay for it.
    recent: OnceLock<(u32, Arc<Tree>)>,
    /// Searches made without `recent`.
    asked: AtomicU32,
}

impl Clone for Index {
    fn clone(&self) -> Index {
        Index {
            tree: self.tree.clone(),
            covered: self.covered,
            grown: self.grown.clone(),
            recent: self.recent.clone(),
            asked: AtomicU32::new(0),
        }
    }
}

type Recent<'a> = Option<&'a (u32, Arc<Tree>)>;

/// Faces that may be missing from the trees before they are built again.
const LOOSE: usize = 48;

impl Index {
    pub(crate) fn add(&mut self, f: FaceId) {
        if let Some((end, t)) = self.recent.get()
            && f.0 - end > 12 + t.len() as u32 / 4
        {
            self.recent = OnceLock::new();
        }
    }

    pub(crate) fn note_grown(&mut self, f: FaceId) {
        if f.0 >= self.covered {
            self.recent = OnceLock::new();
        }
        if f.0 < self.covered && !self.grown.contains(&f) {
            self.grown.push(f);
        }
    }

    /// Rebuilds the tree when too many faces are outside it, or when most of
    /// what it holds is gone.
    pub(crate) fn refresh(body: &mut Body) {
        let end = body.faces.capacity() as u32;
        let (index, live) = (&mut body.index, body.faces.len());
        let loose = (end - index.covered) as usize + index.grown.len();
        let held = index.tree.len();
        if loose > LOOSE + held / 16 || held > 2 * live + LOOSE {
            let faces: Vec<FaceId> = body.faces().map(|f| f.0).collect();
            let items = map(&faces, 200, |&id| (body.face_bbox(id), id.0));
            let tree = Arc::new(Tree::new(&items));
            body.index = Index { tree, covered: end, ..Index::default() };
        } else if let Some((from, t)) = index.recent.get()
            && end - from > 12 + t.len() as u32 / 4
        {
            index.recent = OnceLock::new();
        }
    }

    /// Calls `f` for the faces that are not in the trees of a search.
    fn loose(&self, body: &Body, recent: Recent, mut f: impl FnMut(FaceId)) {
        let from = recent.map_or(self.covered, |r| r.0);
        for i in from..body.faces.capacity() as u32 {
            if body.faces.get(i).is_some() {
                f(FaceId(i));
            }
        }
        for &g in &self.grown {
            if body.faces.get(g.0).is_some() {
                f(g);
            }
        }
    }

    /// The tree over the newer faces, which is made when it is likely to pay. A
    /// search asks once: another thread can finish the tree at any time, and faces
    /// must not fall between the trees and the rest.
    fn gather(&self, body: &Body) -> Recent<'_> {
        if let Some(r) = self.recent.get() {
            return Some(r);
        }
        let end = body.faces.capacity() as u32;
        let loose = (end - self.covered) as usize;
        if loose < 8 || (loose <= LOOSE && self.asked.fetch_add(1, Ordering::Relaxed) < 8) {
            return None;
        }
        Some(self.recent.get_or_init(|| {
            let faces: Vec<u32> =
                (self.covered..end).filter(|&i| body.faces.get(i).is_some()).collect();
            let items = map(&faces, 200, |&i| (body.face_bbox(FaceId(i)), i));
            (end, Arc::new(Tree::new(&items)))
        }))
    }

    /// Whether the entry for face `i` in one of the trees is up to date.
    #[inline]
    fn current(&self, body: &Body, i: u32) -> bool {
        body.faces.get(i).is_some() && (self.grown.is_empty() || !self.grown.contains(&FaceId(i)))
    }

    fn trees<'a>(&'a self, recent: Recent<'a>) -> impl Iterator<Item = &'a Tree> {
        std::iter::once(&*self.tree).chain(recent.map(|r| &*r.1))
    }

    /// Calls `f` once for every face whose box overlaps `b`.
    pub fn overlapping(&self, body: &Body, b: &Aabb, mut f: impl FnMut(FaceId)) {
        let recent = self.gather(body);
        for t in self.trees(recent) {
            let over = Overlap::new(t, b);
            t.visit(
                |q| over.test(q),
                |i| {
                    if self.current(body, i) && body.face_bbox(FaceId(i)).overlaps(b) {
                        f(FaceId(i))
                    }
                },
            );
        }
        self.loose(body, recent, |id| {
            if body.face_bbox(id).overlaps(b) {
                f(id)
            }
        });
    }

    /// Calls `f` once for every face that the ray may meet: those whose padded
    /// box it meets, and perhaps a few more.
    pub(crate) fn along(&self, body: &Body, r: &Ray, mut f: impl FnMut(FaceId)) {
        let recent = self.gather(body);
        for t in self.trees(recent) {
            let near = NearRay::new(t, r);
            t.visit(
                |q| near.test(q),
                |i| {
                    if self.current(body, i) {
                        f(FaceId(i))
                    }
                },
            );
        }
        self.loose(body, recent, |id| {
            if r.enter(&body.face_bbox(id)) < f64::INFINITY {
                f(id)
            }
        });
    }

    /// [`Index::along`] for the rays with the numbers in `which`. Calls `f` once
    /// for every face that some of them may meet, with their numbers.
    pub(crate) fn along_many(
        &self,
        body: &Body,
        rays: &[Ray],
        which: &[u32],
        mut f: impl FnMut(FaceId, &[u32]),
    ) {
        let recent = self.gather(body);
        for t in self.trees(recent) {
            let near: Vec<NearRay> = rays.iter().map(|r| NearRay::new(t, r)).collect();
            t.visit_many(&near, which, |i, some| {
                if self.current(body, i) {
                    f(FaceId(i), some)
                }
            });
        }
        let mut some = Vec::new();
        self.loose(body, recent, |id| {
            let bb = body.face_bbox(id);
            let meets = |i: &u32| rays[*i as usize].enter(&bb) < f64::INFINITY;
            some.clear();
            some.extend(which.iter().copied().filter(meets));
            if !some.is_empty() {
                f(id, &some)
            }
        });
    }

    /// As [`Index::along`], the faces that the ray gets to first come first as
    /// far as the trees allow. Leaves out faces that it meets after `limit`,
    /// which `f` may lower.
    pub(crate) fn first_along(
        &self,
        body: &Body,
        r: &Ray,
        limit: &Cell<f64>,
        mut f: impl FnMut(FaceId),
    ) {
        let recent = self.gather(body);
        for t in self.trees(recent) {
            let near = NearRay::new(t, r);
            t.visit_nearest(
                |q| near.keys(q),
                limit,
                |i| {
                    if self.current(body, i) {
                        f(FaceId(i))
                    }
                },
            );
        }
        self.loose(body, recent, |id| {
            let k = r.enter(&body.face_bbox(id));
            if k < f64::INFINITY && k <= limit.get() {
                f(id)
            }
        });
    }

    /// Calls `f` once for every face whose box may be closer to `p` than the
    /// square root of `limit`, the closest first as far as the trees allow. `f`
    /// may lower the limit.
    pub(crate) fn near(&self, body: &Body, p: Vec3, limit: &Cell<f64>, mut f: impl FnMut(FaceId)) {
        let recent = self.gather(body);
        for t in self.trees(recent) {
            t.near(p, limit, |i| {
                if self.current(body, i) {
                    f(FaceId(i))
                }
            });
        }
        self.loose(body, recent, |id| {
            if body.face_bbox(id).dist2(p) <= limit.get() {
                f(id)
            }
        });
    }

    /// [`Index::near`] for the distance from a box.
    pub(crate) fn near_box(
        &self,
        body: &Body,
        b: &Aabb,
        limit: &Cell<f64>,
        mut f: impl FnMut(FaceId),
    ) {
        let recent = self.gather(body);
        for t in self.trees(recent) {
            t.near_box(b, limit, |i| {
                if self.current(body, i) {
                    f(FaceId(i))
                }
            });
        }
        self.loose(body, recent, |id| {
            if body.face_bbox(id).gap2(b) <= limit.get() {
                f(id)
            }
        });
    }

    /// Faces whose box meets the half line from `o` along `d`.
    pub fn along_ray(&self, body: &Body, o: Vec3, d: Vec3, pad: f64, f: impl FnMut(FaceId)) {
        self.along(body, &Ray::new(o, d, pad), f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use std::collections::BTreeSet;

    /// Boxes of many sizes, some of them flat, away from the origin.
    fn boxes(n: usize, r: &mut Rng) -> Vec<(Aabb, u32)> {
        let far = vec3(300.0, -200.0, 1000.0);
        (0..n as u32)
            .map(|i| {
                let p = far + vec3(r.unit(), r.unit(), r.unit()) * 50.0;
                let k = libm::pow(10.0, 4.0 * r.unit() - 3.0);
                let s = vec3(r.unit() * k, r.unit() * k, if i % 3 == 0 { 0.0 } else { k });
                (Aabb { min: p, max: p + s }, 7 * i)
            })
            .collect()
    }

    fn rays(t: &Tree, r: &Ray) -> BTreeSet<u32> {
        let (near, mut got) = (NearRay::new(t, r), BTreeSet::new());
        t.visit(|q| near.test(q), |i| assert!(got.insert(i)));
        got
    }

    #[test]
    fn searches_miss_nothing() {
        let mut r = Rng::new(11);
        for n in [0, 1, 2, 3, 4, 5, 17, 400] {
            let list = boxes(n, &mut r);
            let t = Tree::new(&list);
            assert_eq!(t.len(), n);
            let mut all = Vec::new();
            for k in 0..300 {
                let o = vec3(300.0, -200.0, 1000.0) + vec3(r.unit(), r.unit(), r.unit()) * 60.0;
                let mut d = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
                match k % 4 {
                    0 => d.x = 0.0,
                    1 => d = Vec3::Z,
                    _ => {}
                }
                // Now and then right along the side of a box.
                let o = if k % 5 == 0 && n > 0 { list[k % n].0.min - d * 3.0 } else { o };
                let ray = Ray::new(o, d.unit(), 1e-7);
                let got = rays(&t, &ray);
                for (b, i) in &list {
                    if ray.enter(b) < f64::INFINITY {
                        assert!(got.contains(i), "{b:?} {o:?} {d:?}");
                    }
                }
                // Single precision lets few boxes in that are not hit.
                let loose = Ray::new(o, d.unit(), 1e-3);
                let more = list.iter().filter(|(b, _)| loose.enter(b) < f64::INFINITY).count();
                assert!(got.len() <= more);
                all.push((NearRay::new(&t, &ray), got));

                let near = NearBox::new(&t, &Aabb { min: o, max: o });
                let test = |q: &Shelf| near.test(q).array();
                let limit = Cell::new(f64::INFINITY);
                let mut best = f64::INFINITY;
                t.visit_nearest(test, &limit, |i| {
                    let d = list[i as usize / 7].0.dist2(o);
                    best = best.min(d);
                    limit.set(best);
                });
                let want = list.iter().map(|(b, _)| b.dist2(o)).fold(f64::INFINITY, f64::min);
                assert_eq!(best, want);
            }
            // All rays but a few at once.
            let near: Vec<NearRay> = all.iter().map(|a| a.0).collect();
            let which: Vec<u32> = (0..near.len() as u32).filter(|i| i % 7 != 3).collect();
            let mut got = vec![BTreeSet::new(); near.len()];
            t.visit_many(&near, &which, |i, some| {
                some.iter().for_each(|&k| assert!(got[k as usize].insert(i)));
            });
            for (k, got) in got.iter().enumerate() {
                assert!(if k % 7 == 3 { got.is_empty() } else { *got == all[k].1 });
            }
        }
    }

    /// `cargo test --release -p heartwood tree_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "prints timings"]
    fn tree_speed() {
        let best = |f: &mut dyn FnMut() -> usize| {
            let (mut t, mut got) = (f64::INFINITY, 0);
            for _ in 0..40 {
                let s = std::time::Instant::now();
                got = f();
                t = t.min(s.elapsed().as_secs_f64());
            }
            (t * 1e6, got)
        };
        let plate = |n: usize, shift: f64| -> Vec<(Aabb, u32)> {
            let b = crate::query::tests::plate(n);
            let by = vec3(shift, shift, 0.0);
            let moved = |x: Aabb| Aabb { min: x.min + by, max: x.max + by };
            let faces = b.faces().enumerate();
            faces.map(|(i, (id, _))| (moved(b.face_bbox(id)), i as u32)).collect()
        };
        let ball = |n: usize, shift: f64| -> Vec<(Aabb, u32)> {
            let mut r = Rng::new(3);
            let size = (4.0 * std::f64::consts::PI / n as f64).sqrt();
            (0..n as u32)
                .map(|i| {
                    let z = 2.0 * r.unit() - 1.0;
                    let (s, c) = crate::math::sin_cos(std::f64::consts::TAU * r.unit());
                    let q = (1.0 - z * z).sqrt();
                    let p = vec3(q * c + shift, q * s, z);
                    let h = (Vec3::splat(1.2) - (p - Vec3::X * shift).abs()) * (0.5 * size);
                    (Aabb { min: p - h, max: p + h }, i)
                })
                .collect()
        };
        let cases = [
            ("plate 1030", plate(32, 0.0), plate(32, 3.0)),
            ("ball 1000", ball(1000, 0.0), ball(1000, 1.0)),
            ("ball 10000", ball(10000, 0.0), ball(10000, 1.0)),
        ];
        println!("{:<14}{:>24}{:>24}", "us, fastest", "two boxes, f64", "eight boxes, f32");
        for (name, a, b) in &cases {
            let show = |what: &str, x: (f64, usize), y: (f64, usize)| {
                println!("{name:<12}{what:<14}{:>12.2} {:>8}{:>12.2} {:>8}", x.0, x.1, y.0, y.1);
            };
            let old = best(&mut || Bvh::new(a.clone()).nodes.len());
            let new = best(&mut || Tree::new(a).shelves.len());
            show("build", old, new);
            let (old, new) = (Bvh::new(a.clone()), Tree::new(a));
            let x = best(&mut || {
                let mut n = 0;
                for (q, _) in b {
                    old.visit(|x| x.overlaps(q), |_| n += 1);
                }
                n
            });
            let y = best(&mut || {
                let mut n = 0;
                for (q, _) in b {
                    let test = Overlap::new(&new, q);
                    new.visit(|x| test.test(x), |i| n += a[i as usize].0.overlaps(q) as usize);
                }
                n
            });
            assert_eq!(x.1, y.1);
            show("pairs", x, y);
            let mut r = Rng::new(9);
            let bb = a.iter().fold(Aabb::EMPTY, |b, i| b.union(i.0));
            let rays: Vec<Ray> = (0..1000)
                .map(|_| {
                    let s = bb.size();
                    let o = bb.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit());
                    let d = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
                    Ray::new(o, d.unit(), 1e-7)
                })
                .collect();
            let x = best(&mut || {
                let mut n = 0;
                for r in &rays {
                    old.visit(|x| r.enter(x) < f64::INFINITY, |_| n += 1);
                }
                n
            });
            let y = best(&mut || {
                let mut n = 0;
                for r in &rays {
                    let near = NearRay::new(&new, r);
                    new.visit(|x| near.test(x), |_| n += 1);
                }
                n
            });
            show("1000 rays", x, y);
        }
    }
}
