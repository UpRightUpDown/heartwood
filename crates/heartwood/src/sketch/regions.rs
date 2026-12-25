//! The bounded regions that a sketch cuts out of the plane.

use super::SketchError;
use super::arrange::{Pieces, Source, rect};
use super::gaps::Gap;
use super::map::{Half, Map, NONE, Spot};
use super::outline::outline;
use super::tree::Rect;
use crate::math::{Frame, Vec2};
use crate::sweep::Profile;
use crate::sweep::profile::{Segment, SegmentId};

/// All bounded regions of a sketch, numbered from zero, from left to right by their
/// leftmost points. So the numbers change with the sketch. A program that wants to find a
/// region again keeps a point in it, or the curves in [`boundary`](Regions::boundary).
pub struct Regions {
    frame: Frame,
    /// The curves that were cut, after gaps were closed.
    roots: Vec<Segment>,
    map: Map,
    /// The face of each region, and the region of each face.
    faces: Vec<u32>,
    numbers: Vec<u32>,
    gaps: Vec<Gap>,
}

/// Where a point lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Inside this region.
    Region(usize),
    /// On this piece of a curve, within the tolerance.
    Piece(usize),
    Outside,
}

/// A piece of one or more curves between two places where curves meet or end.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    /// The geometry, from the first end to the second.
    pub segment: &'a Segment,
    /// The curves that run along here. There are several where curves overlap.
    pub from: &'a [Source],
    /// The numbers of the points at the ends. Pieces that meet have the same.
    pub ends: [u32; 2],
    /// The regions on both sides, seen along the piece.
    pub left: Option<usize>,
    pub right: Option<usize>,
    /// Whether the piece bounds nothing. It is a loose end then, or it leads from one
    /// closed shape to another.
    pub loose: bool,
}

impl Regions {
    pub(super) fn new(
        frame: Frame,
        roots: Vec<Segment>,
        pieces: Pieces,
        gaps: Vec<Gap>,
    ) -> Result<Regions, SketchError> {
        let map = Map::new(pieces)?;
        let mut order: Vec<(Rect, f64, u32)> = Vec::with_capacity(map.around.len() - 1);
        for f in 1..map.around.len() as u32 {
            let (start, area) = map.loops[map.around[f as usize] as usize];
            let mut b = Rect::EMPTY;
            let mut h = start;
            loop {
                b = b.with(&rect(&map.edges[h as usize / 2].seg));
                h = map.next[h as usize];
                if h == start {
                    break;
                }
            }
            order.push((b, area, f));
        }
        order.sort_by(|a, b| {
            let by = |f: fn(&Rect) -> f64| f(&a.0).total_cmp(&f(&b.0));
            by(|r| r.lo.x)
                .then(by(|r| r.lo.y))
                .then(by(|r| r.hi.x))
                .then(by(|r| r.hi.y))
                .then(a.1.total_cmp(&b.1))
        });
        let faces: Vec<u32> = order.iter().map(|x| x.2).collect();
        let mut numbers = vec![NONE; map.around.len()];
        for (i, &f) in faces.iter().enumerate() {
            numbers[f as usize] = i as u32;
        }
        Ok(Regions { frame, roots, map, faces, numbers, gaps })
    }

    /// The number of regions.
    pub fn len(&self) -> usize {
        self.faces.len()
    }
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// The area of a region, without its holes. Zero when there is no such region.
    pub fn area(&self, i: usize) -> f64 {
        let Some(&f) = self.faces.get(i) else { return 0.0 };
        let map = &self.map;
        let holes: f64 = map.within[f as usize].iter().map(|&l| map.loops[l as usize].1).sum();
        map.loops[map.around[f as usize] as usize].1 + holes
    }

    /// Where a point of the sketch lies.
    ///
    /// Within some tolerances of several pieces the numbers may not tell on which side of
    /// them a point is. Then it counts as on the closest one.
    pub fn at(&self, p: impl Into<Vec2>) -> Place {
        let p = p.into();
        if self.map.edges.is_empty() || !(p.x.is_finite() && p.y.is_finite()) {
            return Place::Outside;
        }
        match self.map.locate(p) {
            Spot::Edge(e) => Place::Piece(e as usize),
            Spot::Face(0) => Place::Outside,
            Spot::Face(f) => Place::Region(self.numbers[f as usize] as usize),
        }
    }

    /// One region with its holes.
    ///
    /// In the profile, the `wire` of a [`SegmentId`] is the number of the curve that
    /// a segment came from, and its `segment` is the number of the piece.
    pub fn profile(&self, i: usize) -> Result<Profile, SketchError> {
        self.join(&[i])
    }

    /// Several regions as one profile. Pieces between two of them vanish.
    pub fn join(&self, regions: &[usize]) -> Result<Profile, SketchError> {
        let mut chosen = Vec::with_capacity(regions.len());
        for &i in regions {
            chosen.push(*self.faces.get(i).ok_or(SketchError::NoRegion(i))?);
        }
        chosen.sort_unstable();
        chosen.dedup();
        outline(&self.map, &self.roots, self.frame, &chosen, |h| self.id(h))?
            .ok_or(SketchError::NoRegion(0))
    }

    /// Everything that the sketch encloses, as one profile.
    pub fn joined(&self) -> Result<Profile, SketchError> {
        let all: Vec<usize> = (0..self.len()).collect();
        self.join(&all)
    }

    fn id(&self, h: Half) -> SegmentId {
        let e = h / 2;
        SegmentId { wire: self.map.edges[e as usize].from[0].curve, segment: e }
    }

    /// All pieces of all curves.
    pub fn pieces(&self) -> impl ExactSizeIterator<Item = Piece<'_>> {
        let region = |h: usize| match self.map.face[h] {
            NONE | 0 => None,
            f => Some(self.numbers[f as usize] as usize),
        };
        self.map.edges.iter().enumerate().map(move |(e, x)| Piece {
            segment: &x.seg,
            from: &x.from,
            ends: x.ends,
            left: region(2 * e),
            right: region(2 * e + 1),
            loose: self.map.loose[e],
        })
    }

    /// The pieces around a region and its holes, each with whether the region is to
    /// its left. The pieces of one loop follow each other.
    pub fn boundary(&self, i: usize) -> Vec<(usize, bool)> {
        let Some(&f) = self.faces.get(i) else { return Vec::new() };
        let map = &self.map;
        let mut out = Vec::new();
        for &l in std::iter::once(&map.around[f as usize]).chain(&map.within[f as usize]) {
            let start = map.loops[l as usize].0;
            let mut h = start;
            loop {
                out.push((h as usize / 2, h & 1 == 0));
                h = map.next[h as usize];
                if h == start {
                    break;
                }
            }
        }
        out
    }

    /// The pieces that bound no region.
    pub fn loose(&self) -> impl Iterator<Item = usize> + '_ {
        self.map.loose.iter().enumerate().filter(|x| *x.1).map(|x| x.0)
    }

    /// The points where pieces meet or end.
    pub fn points(&self) -> &[Vec2] {
        &self.map.at
    }

    /// Ends that nearly reach another curve, and gaps that were closed.
    pub fn gaps(&self) -> &[Gap] {
        &self.gaps
    }
}
