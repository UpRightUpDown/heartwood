//! Box tree over the faces of a body.

use crate::math::{Aabb, Vec3};
use crate::topo::{Body, FaceId};
use std::sync::Arc;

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
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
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
}

impl Index {
    pub(crate) fn add(&mut self, _: FaceId) {}

    pub(crate) fn note_grown(&mut self, f: FaceId) {
        if f.0 < self.covered && !self.grown.contains(&f) {
            self.grown.push(f);
        }
    }

    /// Rebuilds the tree when too many faces are outside it.
    pub(crate) fn refresh(body: &mut Body) {
        let fresh = body.faces.capacity() as u32 - body.index.covered;
        let loose = fresh as usize + body.index.grown.len();
        if loose > 48 + body.index.tree.len() / 16 {
            let items = body.faces().map(|(id, _)| (body.face_bbox(id), id.0)).collect();
            body.index = Index {
                tree: Arc::new(Bvh::new(items)),
                covered: body.faces.capacity() as u32,
                grown: Vec::new(),
            };
        }
    }

    pub(crate) fn bbox(&self, body: &Body) -> Aabb {
        let mut b = self.tree.bbox();
        self.loose(body, |f| b = b.union(body.face_bbox(f)));
        b
    }

    fn loose(&self, body: &Body, mut f: impl FnMut(FaceId)) {
        for i in self.covered..body.faces.capacity() as u32 {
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

    /// Calls `f` for every face whose box passes the test. A face whose box
    /// has grown can be reported twice.
    pub fn visit(&self, body: &Body, mut hit: impl FnMut(&Aabb) -> bool, mut f: impl FnMut(FaceId)) {
        self.tree.visit(&mut hit, |i| {
            if body.faces.get(i).is_some() {
                f(FaceId(i))
            }
        });
        self.loose(body, |id| {
            if hit(&body.face_bbox(id)) {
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
