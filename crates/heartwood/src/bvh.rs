//! Box tree over the faces of a body.

use crate::math::{Aabb, Vec3, vec::vec3};
use crate::par::map;
use crate::topo::{Body, FaceId};
use std::cell::Cell;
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
        let (mut t0, mut t1) = (-self.pad, f64::INFINITY);
        let mut clip = |lo: f64, hi: f64, o: f64, inv: f64| {
            let (a, b) = ((lo - self.pad - o) * inv, (hi + self.pad - o) * inv);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        };
        clip(b.min.x, b.max.x, self.o.x, self.inv.x);
        clip(b.min.y, b.max.y, self.o.y, self.inv.y);
        clip(b.min.z, b.max.z, self.o.z, self.inv.z);
        if t0 <= t1 { t0 } else { f64::INFINITY }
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
        let ax = if s.x >= s.y && s.x >= s.z { 0 } else if s.y >= s.z { 1 } else { 2 };
        let m = items.len() / 2;
        let key = |i: &(Aabb, u32)| i.0.min[ax] + i.0.max[ax];
        items.select_nth_unstable_by(m, |a, b| key(a).total_cmp(&key(b)).then(a.1.cmp(&b.1)));
        let (l, r) = items.split_at_mut(m);
        Self::build(l, first, nodes);
        nodes[me].at = nodes.len() as u32;
        nodes[me].n = 0;
        Self::build(r, first + m, nodes);
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn bbox(&self) -> Aabb {
        self.nodes.first().map_or(Aabb::EMPTY, |n| n.bb)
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

/// Face index of a body: a tree over most faces, and a short list of faces that
/// are newer than the tree. Faces keep their handles for life, so the tree
/// stays valid while faces come and go.
#[derive(Clone, Debug, Default)]
pub struct Index {
    tree: Arc<Bvh>,
    /// Faces with this handle or a larger one are not in the tree.
    covered: u32,
    /// Older faces whose box has grown since the tree was built.
    grown: Vec<FaceId>,
    /// A tree over the newer faces up to a handle, made by the first query that
    /// finds many of them.
    recent: OnceLock<(u32, Arc<Bvh>)>,
}

impl Index {
    pub(crate) fn add(&mut self, f: FaceId) {
        if let Some((end, t)) = self.recent.get()
            && f.0 - end > 48 + t.len() as u32 / 16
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

    /// Rebuilds the tree when too many faces are outside it.
    pub(crate) fn refresh(body: &mut Body) {
        let fresh = body.faces.capacity() as u32 - body.index.covered;
        let loose = fresh as usize + body.index.grown.len();
        if loose > 48 + body.index.tree.len() / 16 {
            let faces: Vec<FaceId> = body.faces().map(|f| f.0).collect();
            let items = map(&faces, 200, |&id| (body.face_bbox(id), id.0));
            body.index = Index {
                tree: Arc::new(Bvh::new(items)),
                covered: body.faces.capacity() as u32,
                grown: Vec::new(),
                recent: OnceLock::new(),
            };
        }
    }

    pub(crate) fn bbox(&self, body: &Body) -> Aabb {
        let mut b = self.tree.bbox();
        if let Some((_, t)) = self.recent.get() {
            b = b.union(t.bbox());
        }
        self.loose(body, |f| b = b.union(body.face_bbox(f)));
        b
    }

    fn loose(&self, body: &Body, mut f: impl FnMut(FaceId)) {
        let from = self.recent.get().map_or(self.covered, |r| r.0);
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

    /// Makes the tree over the newer faces when there are many of them.
    pub(crate) fn gather(&self, body: &Body) {
        let end = body.faces.capacity() as u32;
        if self.recent.get().is_none() && (end - self.covered) as usize > 48 + self.tree.len() / 16 {
            self.recent.get_or_init(|| {
                let faces = (self.covered..end).filter(|&i| body.faces.get(i).is_some());
                let faces: Vec<u32> = faces.collect();
                let items = map(&faces, 200, |&i| (body.face_bbox(FaceId(i)), i));
                (end, Arc::new(Bvh::new(items)))
            });
        }
    }

    /// Whether the entry for face `i` in one of the trees is up to date.
    fn current(&self, body: &Body, i: u32) -> bool {
        body.faces.get(i).is_some() && (self.grown.is_empty() || !self.grown.contains(&FaceId(i)))
    }

    /// Calls `f` once for every face whose box passes the test.
    pub fn visit(&self, body: &Body, mut hit: impl FnMut(&Aabb) -> bool, mut f: impl FnMut(FaceId)) {
        self.gather(body);
        let trees = std::iter::once(&self.tree).chain(self.recent.get().map(|r| &r.1));
        for t in trees {
            t.visit(&mut hit, |i| {
                if self.current(body, i) {
                    f(FaceId(i))
                }
            });
        }
        self.loose(body, |id| {
            if hit(&body.face_bbox(id)) {
                f(id)
            }
        });
    }

    /// Calls `f` once for every face whose box has a key up to `limit`, the
    /// closest first as far as the trees allow. `f` may lower the limit.
    pub fn visit_nearest(
        &self,
        body: &Body,
        key: impl Fn(&Aabb) -> f64,
        limit: &Cell<f64>,
        mut f: impl FnMut(FaceId),
    ) {
        self.gather(body);
        let trees = std::iter::once(&self.tree).chain(self.recent.get().map(|r| &r.1));
        for t in trees {
            t.visit_nearest(&key, limit, |i| {
                if self.current(body, i) {
                    f(FaceId(i))
                }
            });
        }
        self.loose(body, |id| {
            let k = key(&body.face_bbox(id));
            if k < f64::INFINITY && k <= limit.get() {
                f(id)
            }
        });
    }

    pub fn overlapping(&self, body: &Body, b: &Aabb, f: impl FnMut(FaceId)) {
        self.visit(body, |x| x.overlaps(b), f)
    }

    /// Faces whose box meets the half line from `o` along `d`.
    pub fn along_ray(&self, body: &Body, o: Vec3, d: Vec3, pad: f64, f: impl FnMut(FaceId)) {
        self.visit(body, |x| x.grow(pad).clip_line(o, d, 0.0, f64::INFINITY).is_some(), f)
    }
}
