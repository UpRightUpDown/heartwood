//! Solids through a row of profiles.

use super::SweepError;
use super::align::{Outline, match_up};
use super::apart::{self, Lid, Patch, Sheet, Tag};
use super::carrier::{self, Wall};
use super::grid::{End, Grid, Shape as Curves};
use super::profile::{EXACT, Profile, Segment, Shape, Wire, reverse};
use super::section::{Cut, line};
use super::strip::{self, Along};
use crate::TOL;
use crate::geom::nurbs::{Hom, NurbsCurve, NurbsSurface};
use crate::geom::{Curve, Surface};
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Point, Vec3};
use crate::topo::{Body, EdgeGeom};
use std::fmt;
use std::sync::Arc;

/// Why there is no loft through the sections. Sections count from zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoftError {
    /// A loft needs two sections, a closed one three, and one of them must be a
    /// profile.
    TooFew,
    /// Only the first and the last section of an open loft can be a point.
    PointWithin(u32),
    /// The section does not have as many outlines, or as many holes, as the
    /// first one.
    Wires(u32),
    /// A profile with several outlines cannot run into one point.
    HoleAtPoint,
    /// The next section is in the plane of this one, or in the same place.
    EdgeOn(u32),
    /// The coordinates of the section are not finite.
    NotFinite(u32),
    /// A segment gets no length when the section is split to match the others.
    TooSmall(u32),
    /// The direction at the start (0) or the end (1) has no length, does not
    /// leave the section forwards, or is given at a point, for a closed loft or
    /// for a ruled one.
    BadDirection(u32),
    /// The curve in one of the sections goes at such different speeds that no
    /// smooth wall can follow it.
    Uneven(u32),
    /// The walls after these two sections meet, or come closer than
    /// [`TOL`](crate::TOL).
    Contact(u32, u32),
}

impl fmt::Display for LoftError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            LoftError::TooFew => write!(f, "a loft needs at least two sections"),
            LoftError::PointWithin(i) => {
                write!(f, "section {i} is a point, which only the first and the last can be")
            }
            LoftError::Wires(i) => {
                write!(f, "section {i} has a different number of outlines or holes than the first")
            }
            LoftError::HoleAtPoint => write!(f, "several outlines cannot run into one point"),
            LoftError::EdgeOn(i) => write!(f, "the loft does not leave the plane of section {i}"),
            LoftError::NotFinite(i) => write!(f, "section {i} has coordinates that are not finite"),
            LoftError::TooSmall(i) => {
                write!(f, "section {i} is too small to be split like the others")
            }
            LoftError::BadDirection(e) => {
                let end = if *e == 0 { "start" } else { "end" };
                write!(f, "the direction at the {end} cannot be used")
            }
            LoftError::Uneven(i) => {
                write!(f, "a curve in section {i} is too uneven for a smooth wall")
            }
            LoftError::Contact(i, j) => {
                write!(f, "the loft runs into itself after section {i} and section {j}")
            }
        }
    }
}
impl std::error::Error for LoftError {}

impl From<LoftError> for SweepError {
    fn from(e: LoftError) -> SweepError {
        SweepError::Loft(e)
    }
}

#[derive(Clone, Debug)]
enum Stop {
    Profile(Profile),
    Point(Point),
}

/// A solid through two or more profiles, in order.
///
/// ```
/// # use heartwood::math::{Frame, Vec3};
/// # use heartwood::sweep::{Loft, Profile};
/// let square = Profile::on(Frame::WORLD).rectangle((-1.0, -1.0), (1.0, 1.0)).build().unwrap();
/// let circle = Profile::on(Frame::WORLD.at(Vec3::Z * 3.0)).circle((0.0, 0.0), 0.5).build().unwrap();
/// let solid = Loft::new().profile(&square).profile(&circle).build().unwrap();
/// # assert_eq!(solid.face_count(), 6);
/// ```
///
/// A loft is smooth from section to section unless it is [`ruled`](Loft::ruled).
/// Its walls are exact: they pass through the segments of all sections, and in
/// between they are straight lines or cubic splines from point to point.
///
/// The profiles may be drawn from either side and start anywhere. Corners go to
/// the corners closest to them once the sections are laid over each other, and
/// where a section has fewer corners its segments are split by length. The
/// sections need the same number of outlines and of holes.
///
/// The loft is refused if its walls meet or come closer than
/// [`TOL`](crate::TOL) to each other. That is decided with bounds that hold for
/// all points of the walls.
#[derive(Clone, Debug, Default)]
pub struct Loft {
    stops: Vec<Stop>,
    ruled: bool,
    closed: bool,
    ends: [Option<Vec3>; 2],
}

impl Loft {
    pub fn new() -> Loft {
        Loft::default()
    }

    /// The next section.
    pub fn profile(&mut self, p: &Profile) -> &mut Self {
        self.stops.push(Stop::Profile(p.clone()));
        self
    }
    /// Lets the loft start or end in a point.
    pub fn point(&mut self, p: Point) -> &mut Self {
        self.stops.push(Stop::Point(p));
        self
    }
    /// Straight lines between each section and the next, with an edge at every
    /// section.
    pub fn ruled(&mut self) -> &mut Self {
        self.ruled = true;
        self
    }
    /// Goes on from the last section to the first, which gives a ring.
    pub fn closed(&mut self) -> &mut Self {
        self.closed = true;
        self
    }
    /// The direction in which all walls leave the first section. Only the
    /// direction counts and not the length.
    pub fn start(&mut self, dir: Vec3) -> &mut Self {
        self.ends[0] = Some(dir);
        self
    }
    /// The direction in which all walls arrive at the last section.
    pub fn end(&mut self, dir: Vec3) -> &mut Self {
        self.ends[1] = Some(dir);
        self
    }

    pub fn build(&self) -> Result<Body, SweepError> {
        let plan = Plan::new(self)?;
        if self.ruled || self.stops.len() == 2 && self.ends == [None; 2] {
            plan.ruled()
        } else {
            plan.smooth()
        }
    }
}

/// A flat section, seen with the loft going upwards.
struct Section {
    cut: Cut,
    segs: Vec<Segment>,
}

struct Plan {
    /// Matched segment by segment.
    sections: Vec<Section>,
    wires: Vec<Wire>,
    rings: Vec<bool>,
    /// Points before the first and after the last section.
    apex: [Option<Point>; 2],
    closed: bool,
    ends: [Option<Vec3>; 2],
    /// A length that no wall exceeds.
    size: f64,
}

/// Rows of control points for one wall between two sections, with the knots of
/// the segments.
struct Strip {
    /// A curve on the knots and with the degree of the rows.
    like: NurbsCurve,
    rows: Vec<Vec<Hom>>,
}

impl Plan {
    fn new(l: &Loft) -> Result<Plan, LoftError> {
        let n = l.stops.len();
        let profiles = l.stops.iter().filter(|s| matches!(s, Stop::Profile(_))).count();
        if n < if l.closed { 3 } else { 2 } || profiles == 0 {
            return Err(LoftError::TooFew);
        }
        // The middle of each section, and the direction from the one before it to
        // the one after it.
        let mut mids: Vec<Point> = Vec::with_capacity(n);
        let mut all = Aabb::EMPTY;
        for (i, s) in l.stops.iter().enumerate() {
            let mid = match s {
                Stop::Point(p) => *p,
                Stop::Profile(p) => {
                    let mut flat = Aabb::EMPTY;
                    p.segs.iter().for_each(|s| flat = flat.union(s.bounds()));
                    p.frame.to_world(flat.center())
                }
            };
            if !mid.is_finite() || mid.abs().max_elem() > 2.0 * crate::REACH {
                return Err(LoftError::NotFinite(i as u32));
            }
            all.add(mid);
            mids.push(mid);
        }
        let step = |i: usize| -> Vec3 {
            let (a, b) = if l.closed {
                ((i + n - 1) % n, (i + 1) % n)
            } else {
                (i.saturating_sub(1), (i + 1).min(n - 1))
            };
            mids[b] - mids[a]
        };
        let mut apex = [None; 2];
        let mut sections: Vec<(Frame, Vec<Segment>, Vec<Wire>)> = Vec::with_capacity(n);
        let mut size = all.diagonal();
        for (i, s) in l.stops.iter().enumerate() {
            let p = match s {
                Stop::Profile(p) => p,
                Stop::Point(_) if l.closed || i > 0 && i + 1 < n => {
                    return Err(LoftError::PointWithin(i as u32));
                }
                Stop::Point(p) => {
                    apex[(i > 0) as usize] = Some(*p);
                    continue;
                }
            };
            let (mut f, mut segs) = (p.frame, p.segs.clone());
            let ahead = f.z.dot(step(i));
            if !(ahead.abs() > 1e-9 * step(i).norm().max(TOL)) {
                return Err(LoftError::EdgeOn(i as u32));
            }
            if ahead < 0.0 {
                segs.iter_mut().for_each(|s| *s = s.mirrored());
                p.wires.iter().for_each(|w| reverse(&mut segs[w.range()]));
                f = f.flipped();
            }
            let mid = f.to_local(mids[i]);
            let far = |s: &Segment| {
                let b = s.bounds();
                (b.min - mid).norm().max((b.max - mid).norm())
            };
            size = size.max(all.diagonal() + 2.0 * segs.iter().map(far).fold(0.0, f64::max));
            sections.push((f, segs, p.wires.clone()));
        }
        if apex.iter().any(|a| a.is_some()) && sections[0].2.len() > 1 {
            return Err(LoftError::HoleAtPoint);
        }
        for (e, d) in l.ends.iter().enumerate() {
            let Some(d) = d else { continue };
            let f = &sections[if e == 0 { 0 } else { sections.len() - 1 }].0;
            let up = d.try_unit().map_or(0.0, |d| d.dot(f.z));
            if !(up > 1e-6) || l.closed || l.ruled || apex[e].is_some() {
                return Err(LoftError::BadDirection(e as u32));
            }
        }
        let first = apex[0].is_some() as usize;
        let (sections, wires) = matched(sections, first)?;
        let rings = sections[0].segs.iter().map(|s| s.is_ring()).collect();
        let ends = l.ends.map(|d| d.map(|d| d.unit()));
        Ok(Plan { sections, wires, rings, apex, closed: l.closed, ends, size })
    }

    /// Number of the first section as the caller counts.
    fn first(&self) -> usize {
        self.apex[0].is_some() as usize
    }

    /// Names a wall that has no surface.
    fn uneven(&self, i: usize) -> SweepError {
        LoftError::Uneven((i + self.first()) as u32).into()
    }

    /// The segments `k` of the sections `from` to `to`, as curves that go
    /// together, with a row in each point at an end.
    fn strip(&self, k: usize, from: usize, to: usize) -> Result<Strip, SweepError> {
        let n = self.sections.len();
        let row: Vec<(&Segment, Cut)> =
            (from..=to).map(|i| &self.sections[i % n]).map(|s| (&s.segs[k], s.cut)).collect();
        let mut curves = strip::together(&row).ok_or_else(|| self.uneven(from))?;
        let rows = curves.iter().map(|c| c.control_points().to_vec()).collect();
        Ok(Strip { like: curves.swap_remove(0), rows })
    }

    /// Straight walls between each section and the next.
    fn ruled(&self) -> Result<Body, SweepError> {
        let (n, m) = (self.rings.len(), self.sections.len());
        let [before, after] = self.apex.map(|a| a.is_some() as usize);
        let layers = if self.closed { m } else { before + m - 1 + after };
        let mut walls: Vec<Option<Wall>> = vec![None; layers * n];
        let mut patches: Vec<Vec<Vec<Patch>>> = Vec::with_capacity(n);
        for k in 0..n {
            // All sections on one set of knots, for the proof that the walls are
            // clear of each other.
            let last = if self.closed { m } else { m - 1 };
            let all = self.strip(k, 0, last)?;
            let mut rows = all.rows;
            if let Some(p) = self.apex[0] {
                rows.insert(0, strip::gathered(&rows[0], p));
            }
            if let Some(p) = self.apex[1] {
                rows.push(strip::gathered(&rows[rows.len() - 1], p));
            }
            let mut column = Vec::with_capacity(layers);
            for i in 0..layers {
                let pair = [rows[i].clone(), rows[i + 1].clone()];
                column.push(self.cut_up(&all.like, &pair, k, i)?);
                let ends = [i.checked_sub(before), Some(i + 1 - before)]
                    .map(|j| j.filter(|&j| j < m || self.closed).map(|j| &self.sections[j % m]));
                let simple = simple(k, ends, self.apex, &pair);
                walls[i * n + k] = Some(match simple {
                    Some(w) => w?,
                    None => {
                        // Only the knots of the two sections at its ends.
                        let own = match ends {
                            [Some(_), Some(_)] if layers > 1 => {
                                self.strip(k, i - before, i + 1 - before)?
                            }
                            _ => Strip { like: all.like.clone(), rows: pair.to_vec() },
                        };
                        free(&own.like, (1, vec![0.0, 0.0, 1.0, 1.0]), &own.rows)?
                    }
                });
            }
            patches.push(column);
        }
        self.prove(patches)?;
        let walls = walls.into_iter().flatten().collect();
        self.assemble(walls, &|_, _, p, q| line(p, q))
    }

    /// One smooth wall for each segment, through all sections.
    fn smooth(&self) -> Result<Body, SweepError> {
        let n = self.rings.len();
        let last = if self.closed { self.sections.len() } else { self.sections.len() - 1 };
        let mut strips: Vec<Strip> = Vec::with_capacity(n);
        for k in 0..n {
            let mut s = self.strip(k, 0, last)?;
            if self.closed {
                s.rows.pop();
            }
            if let Some(p) = self.apex[0] {
                s.rows.insert(0, strip::gathered(&s.rows[0], p));
            }
            if let Some(p) = self.apex[1] {
                s.rows.push(strip::gathered(&s.rows[s.rows.len() - 1], p));
            }
            strips.push(s);
        }
        let along = Along { at: self.spacing(&strips)?, closed: self.closed, ends: self.ends };
        let layers = along.at.len() - 1;
        let mut patches: Vec<Vec<Vec<Patch>>> = Vec::with_capacity(n);
        let mut walls: Vec<Wall> = Vec::with_capacity(n);
        let mut posts: Vec<Option<NurbsCurve>> = Vec::with_capacity(n);
        for (k, s) in strips.iter().enumerate() {
            let pieces = along.pieces(&s.rows);
            let least = s.rows.iter().flatten().map(|h| h[3]).fold(f64::INFINITY, f64::min);
            if pieces.iter().flatten().flatten().any(|h| !(h[3] > 0.1 * least)) {
                return Err(self.uneven(0));
            }
            let mut column = Vec::with_capacity(layers);
            for (i, p) in pieces.iter().enumerate() {
                column.push(self.cut_up(&s.like, p, k, i)?);
            }
            patches.push(column);
            let (knots, rows) = strip::joined(&pieces, &along.at);
            let ends = [0, self.sections.len() - 1].map(|i| &self.sections[i]);
            let ends = [0, 1].map(|e| self.apex[e].is_none().then_some(ends[e]));
            let straight = !self.closed && straight(&rows);
            let simple = straight.then(|| {
                let pair = [rows[0].clone(), rows[rows.len() - 1].clone()];
                simple(k, ends, self.apex, &pair)
            });
            walls.push(match simple.flatten().or_else(|| flat(&rows).map(Ok)) {
                Some(w) => w?,
                None if straight => {
                    let pair = [rows[0].clone(), rows[rows.len() - 1].clone()];
                    free(&s.like, (1, vec![0.0, 0.0, 1.0, 1.0]), &pair)?
                }
                None => free(&s.like, (3, knots.clone()), &rows)?,
            });
            let first: Vec<Hom> = rows.iter().map(|r| r[0]).collect();
            let post = NurbsCurve::from_homogeneous(3, knots, first);
            posts.push(post.ok().filter(|_| !straight_line(&rows)));
        }
        self.prove(patches)?;
        self.assemble(walls, &|_, k, p, q| match &posts[k] {
            None => line(p, q),
            Some(c) => {
                let (t0, t1) = c.domain();
                EdgeGeom::new(Curve::Nurbs(Arc::new(c.clone())), t0, t1)
            }
        })
    }

    /// Parameters for the sections, by the mean distance from one to the next.
    fn spacing(&self, strips: &[Strip]) -> Result<Vec<f64>, SweepError> {
        let m = strips[0].rows.len();
        let steps = if self.closed { m } else { m - 1 };
        let place = |h: &Hom| Vec3::new(h[0], h[1], h[2]) / h[3];
        let mut at = vec![0.0];
        for i in 0..steps {
            let (mut sum, mut count) = (0.0, 0);
            for s in strips {
                for (p, q) in s.rows[i].iter().zip(&s.rows[(i + 1) % m]) {
                    sum += place(p).dist(place(q));
                    count += 1;
                }
            }
            let step = sum / count as f64;
            if !(step > TOL) {
                return Err(LoftError::EdgeOn(i as u32).into());
            }
            at.push(at[i] + step);
        }
        Ok(at)
    }

    /// The patches of a wall between two sections.
    fn cut_up(
        &self,
        like: &NurbsCurve,
        rows: &[Vec<Hom>],
        k: usize,
        layer: usize,
    ) -> Result<Vec<Patch>, SweepError> {
        let degree = [like.degree(), rows.len() - 1];
        let mut out: Vec<Patch> = Vec::new();
        for row in rows {
            let parts = strip::split(like, row).map_err(|_| self.uneven(layer))?;
            if out.is_empty() {
                let tag = Tag { column: k as u32, layer: layer as u32 };
                out.resize(parts.len(), Patch { tag, degree, net: Vec::new() });
            }
            out.iter_mut().zip(parts).for_each(|(p, net)| p.net.extend(net));
        }
        Ok(out)
    }

    /// Proves that the walls meet only at their borders. The patches come by
    /// column and by layer.
    fn prove(&self, patches: Vec<Vec<Vec<Patch>>>) -> Result<(), SweepError> {
        let layers = patches[0].len();
        let sheet = |w: &Wire| {
            let columns = &patches[w.range()];
            let row = |i: usize| columns.iter().flat_map(move |c| c[i].iter().cloned());
            Sheet {
                around: columns.iter().map(|c| c[0].len()).sum(),
                closed: self.closed,
                apex: self.apex.map(|a| a.is_some()),
                patches: (0..layers).flat_map(row).collect(),
            }
        };
        let sheets: Vec<Sheet> = self.wires.iter().map(sheet).collect();
        let mut lids: Vec<Lid> = Vec::with_capacity(2);
        let (first, last) = (&self.sections[0], &self.sections[self.sections.len() - 1]);
        let ends = if self.closed {
            vec![(first, [true, true])]
        } else {
            vec![(first, [true, false]), (last, [false, true])]
        };
        for (e, (s, touch)) in ends.into_iter().enumerate() {
            if self.apex[e].is_none() {
                lids.push(Lid { plane: s.cut.f, segs: &s.segs, wires: &self.wires, touch });
            }
        }
        apart::clear(sheets, &lids).map_err(|(a, b)| {
            let (a, b) = (a.layer.min(b.layer), a.layer.max(b.layer));
            LoftError::Contact(a, b).into()
        })
    }

    fn assemble(
        &self,
        walls: Vec<Wall>,
        post: &dyn Fn(usize, usize, Point, Point) -> EdgeGeom,
    ) -> Result<Body, SweepError> {
        let m = self.sections.len();
        let layers = walls.len() / self.rings.len();
        // Section of the grid to section of the loft.
        let at = |j: usize| -> &Section {
            if self.closed {
                &self.sections[j]
            } else if j == layers {
                &self.sections[m - 1]
            } else {
                &self.sections[j - self.first().min(j)]
            }
        };
        let end = |e: usize, s: &Section| match self.apex[e] {
            _ if self.closed => End::Joined,
            Some(p) => End::Apex(p),
            None => End::Cap(s.cut.f),
        };
        let ends = [end(0, &self.sections[0]), end(1, &self.sections[m - 1])];
        let grid = Grid { wires: &self.wires, walls, ends, size: self.size };
        let curves = Curves {
            corner: |j: usize, k: usize| at(j).cut.at(at(j).segs[k].a),
            rim: |j: usize, k: usize, p, q| at(j).cut.edge(&at(j).segs[k], p, q),
            post,
        };
        Ok(grid.assemble(&self.rings, &curves))
    }
}

/// The sections with their outlines in one order, and segment by segment
/// matched to each other. `first` is the number of the first one.
fn matched(
    sections: Vec<(Frame, Vec<Segment>, Vec<Wire>)>,
    first: usize,
) -> Result<(Vec<Section>, Vec<Wire>), LoftError> {
    // Axes that go along from section to section without turning.
    let mut axes = [sections[0].0.x, sections[0].0.y];
    let mut z = sections[0].0.z;
    let wires = &sections[0].2;
    let mut outlines: Vec<Vec<Outline>> = wires.iter().map(|_| Vec::new()).collect();
    for (i, (f, segs, own)) in sections.iter().enumerate() {
        let c = 1.0 + z.dot(f.z);
        axes = if c > 1e-6 { axes.map(|x| x - (z + f.z) * (x.dot(f.z) / c)) } else { [f.x, f.y] };
        z = f.z;
        let flat = axes.map(|x| vec2(x.dot(f.x), x.dot(f.y)));
        let holes = |w: &[Wire]| w.iter().filter(|w| w.hole).count();
        if own.len() != wires.len() || holes(own) != holes(wires) {
            return Err(LoftError::Wires((i + first) as u32));
        }
        let mut mine: Vec<Option<Outline>> = own
            .iter()
            .map(|w| Some(Outline { segs: segs[w.range()].to_vec(), axes: flat }))
            .collect();
        if own.len() > 1 && i > 0 {
            pair_up(&mut mine, own, &outlines, wires);
        }
        for (all, o) in outlines.iter_mut().zip(mine) {
            all.push(o.expect("every outline has its place"));
        }
    }
    outlines.iter_mut().for_each(|o| match_up(o));
    let mut out: Vec<Section> = Vec::with_capacity(sections.len());
    for (i, (f, ..)) in sections.iter().enumerate() {
        let mut segs: Vec<Segment> = Vec::new();
        for o in &outlines {
            segs.extend_from_slice(&o[i].segs);
        }
        if segs.iter().any(|s| s.length() <= TOL) {
            return Err(LoftError::TooSmall((i + first) as u32));
        }
        out.push(Section { cut: Cut::square(*f), segs });
    }
    let mut from = 0;
    let wires = wires.iter().zip(&outlines).map(|(w, o)| {
        let len = o[0].segs.len() as u32;
        let w = Wire { first: from, len, hole: w.hole };
        from += len;
        w
    });
    let wires = wires.collect();
    Ok((out, wires))
}

/// Puts the outlines of a section into the order of those before it. Outlines go
/// to the ones closest to them, and holes only to holes.
fn pair_up(mine: &mut [Option<Outline>], own: &[Wire], before: &[Vec<Outline>], wires: &[Wire]) {
    let middle = |o: &Outline| o.view().middle();
    let old: Vec<_> = before.iter().map(|o| middle(&o[o.len() - 1])).collect();
    let new: Vec<_> = mine.iter().map(|o| middle(o.as_ref().expect("still there"))).collect();
    let mean = |v: &[super::Vec2]| v.iter().fold(vec2(0.0, 0.0), |s, &p| s + p) / v.len() as f64;
    let (a, b) = (mean(&old), mean(&new));
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, p) in old.iter().enumerate() {
        for (j, q) in new.iter().enumerate() {
            if wires[i].hole == own[j].hole {
                let d = (*p - a) - (*q - b);
                pairs.push((d.dot(d), i, j));
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
    let mut out: Vec<Option<Outline>> = mine.iter().map(|_| None).collect();
    for (_, i, j) in pairs {
        if out[i].is_none() && mine[j].is_some() {
            out[i] = mine[j].take();
        }
    }
    mine.iter_mut().zip(out).for_each(|(m, o)| *m = o);
}

fn point(h: &Hom) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}

/// The wall between two rows as one of the simple surfaces, if it is one. The
/// rows belong to segment `k` of the sections at the ends, or to a point.
fn simple(
    k: usize,
    ends: [Option<&Section>; 2],
    apex: [Option<Point>; 2],
    rows: &[Vec<Hom>; 2],
) -> Option<Result<Wall, SweepError>> {
    if let Some(w) = flat(rows) {
        return Some(Ok(w));
    }
    let round = |s: &Section| match s.segs[k].shape {
        Shape::Arc { c, r, sweep } => Some((s.cut.at(c), r, sweep, s.cut.dir(s.segs[k].a - c))),
        _ => None,
    };
    let whole = |s: &Section| s.segs[k].is_ring();
    // Centre and radius at both ends, with the axis of the first.
    let (axis, c, r, sweep) = match ends {
        [Some(a), Some(b)] => {
            let moved =
                |(p, q): (&Hom, &Hom)| ((p[3] - q[3]).abs() <= 1e-14).then(|| point(q) - point(p));
            let step = moved((&rows[0][0], &rows[1][0])).unwrap_or(Vec3::ZERO);
            let all = || rows[0].iter().zip(&rows[1]).map(moved);
            if step != Vec3::ZERO && all().all(|d| d.is_some_and(|d| (d - step).norm() <= EXACT)) {
                let (dir, l) = (step.unit(), step.norm());
                return Some(carrier::extruded(&a.segs[k], &a.cut.f, dir, (0.0, l)));
            }
            let ((c, r, sweep, d), (o, q, turn, e)) = (round(a)?, round(b)?);
            let same = (sweep - turn).abs() * r.max(q) <= EXACT
                && a.cut.f.z.cross(b.cut.f.z).norm() * r.max(q) <= EXACT
                && (whole(a) || (d * (q / r) - e).norm() <= EXACT);
            if !same {
                return None;
            }
            (a.cut.f.z, [c, o], [r, q], sweep)
        }
        [Some(a), None] => {
            let (c, r, sweep, _) = round(a)?;
            (a.cut.f.z, [c, apex[1]?], [r, 0.0], sweep)
        }
        [None, Some(b)] => {
            let (c, r, sweep, _) = round(b)?;
            (b.cut.f.z, [apex[0]?, c], [0.0, r], sweep)
        }
        [None, None] => return None,
    };
    let step = c[1] - c[0];
    if step.reject(axis).norm() > EXACT {
        return None;
    }
    let (h, grow) = (step.dot(axis), r[1] - r[0]);
    let x = ends.iter().flatten().next().map(|s| s.cut.f.x)?;
    if grow.abs() <= EXACT {
        let f = Frame::from_zx(c[0], axis, x);
        return Some(Ok((Surface::Cylinder { f, r: r[0] }, sweep > 0.0)));
    }
    // From the narrow end, with the axis towards the wide one.
    let l = h.hypot(grow);
    let (o, r, z) = if grow > 0.0 { (c[0], r[0], axis) } else { (c[1], r[1], -axis) };
    let f = Frame::from_zx(o, z, x);
    Some(Ok((Surface::Cone { f, r, sin: grow.abs() / l, cos: h / l }, sweep > 0.0)))
}

/// The plane that all rows lie in, if there is one.
fn flat(rows: &[Vec<Hom>]) -> Option<Wall> {
    let (first, last) = (&rows[0], &rows[rows.len() - 1]);
    let n = first.len() - 1;
    let [a, b, c, d] = [&first[0], &first[n], &last[0], &last[n]].map(point);
    // Twice the area between the corners, for a wall that may end in a point.
    let z = (d - a).cross(c - b).try_unit()?;
    let o = 0.25 * (a + b + c + d).dot(z);
    if !rows.iter().flatten().all(|h| (point(h).dot(z) - o).abs() <= EXACT) {
        return None;
    }
    let x = if b.dist2(a) >= d.dist2(c) { b - a } else { d - c };
    Some((Surface::Plane(Frame::from_zx(a.lerp(b, 0.5), z, x)), true))
}

/// Whether all rows lie between the first and the last, each at one share of the
/// way, so that the wall is made of straight lines.
fn straight(rows: &[Vec<Hom>]) -> bool {
    let (a, b) = (&rows[0], &rows[rows.len() - 1]);
    let far = |i: usize| point(&a[i]).dist2(point(&b[i]));
    let k = (0..a.len()).max_by(|&i, &j| far(i).total_cmp(&far(j))).expect("a row has points");
    let d = point(&b[k]) - point(&a[k]);
    let mut last = 0.0;
    rows.iter().all(|r| {
        let x = (point(&r[k]) - point(&a[k])).dot(d) / d.norm2();
        let up = x >= last;
        last = x;
        up && (0..a.len()).all(|i| {
            let same = (r[i][3] - a[i][3]).abs() <= 1e-14 && (r[i][3] - b[i][3]).abs() <= 1e-14;
            same && point(&r[i]).dist(point(&a[i]).lerp(point(&b[i]), x)) <= EXACT
        })
    })
}

/// Whether the first points of all rows are on a line, one after the other.
fn straight_line(rows: &[Vec<Hom>]) -> bool {
    let ends: Vec<Vec<Hom>> = rows.iter().map(|r| vec![r[0]]).collect();
    straight(&ends)
}

/// A wall as a free-form surface. The solid is to the left of the segments and
/// the rows go up, so its natural normal points out.
fn free(
    like: &NurbsCurve,
    (degree, knots): (usize, Vec<f64>),
    rows: &[Vec<Hom>],
) -> Result<Wall, SweepError> {
    let s = NurbsSurface::from_homogeneous(
        like.degree(),
        degree,
        like.knots().to_vec(),
        knots,
        rows.concat(),
    );
    let s = s.map_err(|_| SweepError::Surface(crate::geom::FreeError::Folded))?;
    Ok((Surface::nurbs(&s).map_err(SweepError::Surface)?, true))
}
