//! Solids, the parts they belong to, and where the parts are placed.

use heartwood::Body;
use heartwood::math::Transform;

/// Placed solids beyond this number are left out. A short file can ask for
/// billions of copies.
pub const MAX_PLACED: usize = 1 << 18;
/// Bodies that are made all at once may have this many faces together. That is
/// about four gigabytes.
pub const MAX_FACES: usize = 4_000_000;
/// Parts may lie in each other this many times.
pub const MAX_DEPTH: usize = 64;

/// A solid in the coordinates of its part. Lengths are millimetres.
#[derive(Clone, Debug)]
pub struct Solid {
    pub body: Body,
    pub name: String,
    /// The largest distance between an edge and one of its faces. It is zero up
    /// to rounding unless a file is not exact where two free-form faces touch.
    pub tolerance: f64,
}

/// A part with solids of its own, with other parts in it, or both.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub name: String,
    /// Indices into [`Assembly::solids`].
    pub solids: Vec<usize>,
    pub children: Vec<Child>,
}

/// A place of a part in a larger one.
#[derive(Clone, Debug)]
pub struct Child {
    /// Index into [`Assembly::parts`]. It is lower than that of the larger part,
    /// so no part can hold itself.
    pub part: usize,
    /// The name of this copy of the part. It may be empty.
    pub name: String,
    pub motion: Transform,
}

/// Solids and how they are put together. Each solid and each part is here once,
/// however often it is placed.
#[derive(Clone, Debug, Default)]
pub struct Assembly {
    pub solids: Vec<Solid>,
    pub parts: Vec<Part>,
    /// The parts that lie in no other one.
    pub roots: Vec<usize>,
}

/// A solid in one of its places.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// Index into [`Assembly::solids`].
    pub solid: usize,
    /// Index into [`Assembly::parts`].
    pub part: usize,
    pub motion: Transform,
}

impl Assembly {
    /// Bodies side by side, each a part with a name. Several of them make up an
    /// assembly that is called `name`.
    pub fn of<'a>(name: &str, bodies: impl IntoIterator<Item = (&'a str, &'a Body)>) -> Assembly {
        let mut out = Assembly::default();
        for (i, (name, body)) in bodies.into_iter().enumerate() {
            out.solids.push(Solid {
                body: body.clone(),
                name: name.into(),
                tolerance: 0.0,
            });
            out.parts.push(Part {
                name: name.into(),
                solids: vec![i],
                children: Vec::new(),
            });
        }
        out.roots = (0..out.parts.len()).collect();
        if out.roots.len() > 1 {
            out.gather(name);
        }
        out
    }

    /// Puts all roots into a new part, which is then the only root.
    pub fn gather(&mut self, name: &str) {
        let child = |&part: &usize| Child {
            part,
            name: self.parts[part].name.clone(),
            motion: Transform::IDENTITY,
        };
        let children = self.roots.iter().map(child).collect();
        self.roots = vec![self.parts.len()];
        self.parts.push(Part {
            name: name.into(),
            solids: Vec::new(),
            children,
        });
    }

    /// The number of placed solids in each part.
    fn counts(&self) -> Vec<u64> {
        let mut n: Vec<u64> = Vec::with_capacity(self.parts.len());
        for p in &self.parts {
            let inner = p.children.iter().filter_map(|c| n.get(c.part));
            n.push(inner.fold(p.solids.len() as u64, |a, b| a.saturating_add(*b)));
        }
        n
    }

    /// The number of places of all solids. It can be far larger than the length
    /// of [`placed`](Self::placed).
    pub fn count(&self) -> u64 {
        let n = self.counts();
        let roots = self.roots.iter().filter_map(|&r| n.get(r));
        roots.fold(0, |a, b| a.saturating_add(*b))
    }

    /// Every solid in every place, but no more than about 260,000 of them.
    pub fn placed(&self) -> Vec<Placed> {
        let n = self.counts();
        let some = |part: usize| n.get(part).is_some_and(|&n| n > 0);
        let mut out = Vec::new();
        // The next part is the last one here.
        let roots = self.roots.iter().rev().filter(|&&r| some(r));
        let mut todo: Vec<(usize, Transform)> = roots.map(|&r| (r, Transform::IDENTITY)).collect();
        for _ in 0..MAX_PLACED * MAX_DEPTH {
            let Some((part, motion)) = todo.pop() else {
                break;
            };
            let p = &self.parts[part];
            for &solid in &p.solids {
                if out.len() == MAX_PLACED {
                    return out;
                }
                out.push(Placed {
                    solid,
                    part,
                    motion,
                });
            }
            let inner = p.children.iter().rev();
            let inner = inner.filter(|c| c.part < part && some(c.part));
            todo.extend(inner.map(|c| (c.part, motion.after(&c.motion))));
        }
        out
    }

    /// The body of a solid in its place.
    pub fn body(&self, p: &Placed) -> Body {
        let body = &self.solids[p.solid].body;
        if p.motion == Transform::IDENTITY {
            body.clone()
        } else {
            body.transformed(&p.motion)
        }
    }

    /// The name of a solid, or else that of its part.
    pub fn name(&self, p: &Placed) -> &str {
        let own = &self.solids[p.solid].name;
        if own.is_empty() {
            &self.parts[p.part].name
        } else {
            own
        }
    }

    /// [`Solid::tolerance`] in the size that the solid has in its place.
    pub fn tolerance(&self, p: &Placed) -> f64 {
        self.solids[p.solid].tolerance * p.motion.scale
    }
}
