//! Faces on surfaces with creases.
//!
//! A B-spline surface in a file may have lines along which its patches meet at
//! an angle. A face of the kernel is smooth, so such a face is cut along these
//! lines here. The cuts are edges like all others: both sides use the same edge,
//! and where a cut ends on an old edge, that edge gets a vertex that its other
//! face sees as well.

use crate::nurbs::{ends_meet, line_or_circle, plane_of};
use crate::solid::{EdgeIn, MAX_GAP, NONE, Shape, Solid, Use};
use crate::trail::{Outline, Run, Sheet, Track, get, set};
use heartwood::TOL;
use heartwood::geom::nurbs::{NurbsCurve, NurbsError, NurbsSurface};
use heartwood::geom::{Curve, FreeError, Surface};
use heartwood::math::{Vec2, atan2};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::Arc;

type Loops = Vec<Vec<Use>>;

/// Why a face cannot be made.
pub enum Trouble {
    /// The surface itself is no good.
    Surface(FreeError),
    /// An edge is this far from the surface.
    Off(u32, f64),
    /// The boundary does not divide the surface into an inside and an outside.
    Boundary,
}

/// A stretch of boundary between two vertices on one side of all cuts.
struct Piece {
    u: Use,
    from: u32,
    to: u32,
    at: Vec<Vec2>,
    tips: [Option<usize>; 2],
    /// The cut that it runs along.
    along: Option<usize>,
}

/// The lines along which one direction is cut.
struct Lines<'a> {
    sheet: Sheet<'a>,
    /// The coordinate that is constant along a line.
    d: usize,
    at: Vec<f64>,
    left: bool,
}

impl Lines<'_> {
    fn closed(&self) -> bool {
        self.sheet.period[self.d] > 0.0
    }
    /// Parts are numbered by the line at their low end. In an open direction
    /// the part before the first line comes last.
    fn part_of(&self, x: f64) -> usize {
        let n = self.at.len();
        let x = if self.closed() {
            self.at[0] + (x - self.at[0]).rem_euclid(self.sheet.period[self.d])
        } else {
            x
        };
        match self.at.partition_point(|&c| c <= x) {
            0 => n,
            k => k - 1,
        }
    }
    fn before(&self, line: usize) -> usize {
        match (line, self.closed()) {
            (0, false) => self.at.len(),
            (0, true) => self.at.len() - 1,
            (k, _) => k - 1,
        }
    }
    /// The parts of the surface. It is cut in halves again and again, so that
    /// the work does not grow with the square of the number of lines.
    fn slices(&self) -> Result<Vec<NurbsSurface>, NurbsError> {
        fn go(
            s: &NurbsSurface,
            d: usize,
            r: (f64, f64),
            at: &[f64],
            out: &mut Vec<NurbsSurface>,
        ) -> Result<(), NurbsError> {
            let (u, v) = s.domain();
            let s = if d == 0 {
                s.trimmed(r, v)?
            } else {
                s.trimmed(u, r)?
            };
            if at.is_empty() {
                out.push(s);
                return Ok(());
            }
            let m = at.len() / 2;
            go(&s, d, (r.0, at[m]), &at[..m], out)?;
            go(&s, d, (at[m], r.1), &at[m + 1..], out)
        }
        let (r, first) = (self.sheet.domain[self.d], self.at[0]);
        let mut out = Vec::with_capacity(self.at.len() + 1);
        if self.closed() {
            let r = (first, first + self.sheet.period[self.d]);
            go(self.sheet.s, self.d, r, &self.at[1..], &mut out)?;
        } else {
            go(self.sheet.s, self.d, r, &self.at, &mut out)?;
            out.rotate_left(1);
        }
        Ok(out)
    }
    /// The lines within reach of a stretch from `lo` to `hi`, in rising order.
    /// That is all of them only where the stretch goes all the way round.
    fn near(&self, lo: f64, hi: f64) -> impl Iterator<Item = usize> {
        let margin = 2.0 * MAX_GAP / self.sheet.long(self.d, 1.0);
        let (lo, hi) = (lo - margin, hi + margin);
        let within = |by: f64| {
            let first = self.at.partition_point(|&x| x + by < lo);
            first..self.at.partition_point(|&x| x + by <= hi).max(first)
        };
        let period = self.sheet.period[self.d];
        let (first, second) = if !self.closed() {
            (within(0.0), 0..0)
        } else if hi - lo < period {
            // In the turn that starts at the first line and in the next one.
            let turn = ((lo - self.at[0]) / period).floor() * period;
            (within(turn + period), within(turn))
        } else {
            (0..self.at.len(), 0..0)
        };
        first.chain(second)
    }
    /// Distance from the closest line.
    fn clear(&self, p: Vec2) -> f64 {
        let (n, k) = (self.at.len(), self.part_of(get(p, self.d)));
        let next = [k % n, (k + 1) % n];
        next.map(|k| self.off(k, p).abs())
            .into_iter()
            .fold(f64::INFINITY, f64::min)
    }
    /// Distance from a line, about as long as on the surface.
    fn off(&self, line: usize, p: Vec2) -> f64 {
        let x = self.sheet.step(self.d, get(p, self.d), self.at[line]);
        self.sheet.long(self.d, x)
    }
    /// Whether the part before a line sees a walk along it towards larger
    /// parameters as forwards.
    fn before_runs_up(&self) -> bool {
        self.left == (self.d == 0)
    }
}

impl Solid<'_, '_, '_> {
    /// Turns a face on a surface of the file into faces on smooth surfaces.
    pub fn smooth_faces(
        &mut self,
        s: NurbsSurface,
        sense: bool,
        loops: Loops,
        id: u64,
    ) -> Result<Vec<(Surface, Loops)>, Trouble> {
        let mut out = Vec::new();
        let mut todo = vec![(s, loops)];
        let mut cut = false;
        while let Some((s, mut loops)) = todo.pop() {
            self.expand(&mut loops);
            if let Some(p) = cut.then(|| plane_of(&s)).flatten() {
                out.push((p, loops));
                continue;
            }
            let along_v = match Surface::nurbs(&s) {
                Ok(f) => {
                    out.push((f, loops));
                    continue;
                }
                Err(FreeError::Crease { along_v, .. } | FreeError::Seam { along_v }) => along_v,
                Err(e) => return Err(Trouble::Surface(e)),
            };
            let lines = lines(&s, along_v);
            if lines.is_empty() {
                return Err(Trouble::Surface(FreeError::Seam { along_v }));
            }
            cut = true;
            let parts = self.cut(&s, sense, loops, along_v, lines, id)?;
            todo.extend(parts.into_iter().rev());
        }
        if !cut {
            return Ok(out);
        }
        let mut faces = Vec::new();
        for (s, mut loops) in out {
            self.expand(&mut loops);
            if loops.len() < 2 {
                faces.push((s, loops));
                continue;
            }
            let groups = self.regions(&s, sense, &loops).ok_or(Trouble::Boundary)?;
            let mut names = groups.clone();
            names.sort_unstable();
            names.dedup();
            for name in names {
                let own = loops.iter().zip(&groups).filter(|x| *x.1 == name);
                faces.push((s.clone(), own.map(|x| x.0.clone()).collect()));
            }
        }
        Ok(faces)
    }

    fn cut(
        &mut self,
        s: &NurbsSurface,
        sense: bool,
        mut loops: Loops,
        along_v: bool,
        lines: Vec<f64>,
        id: u64,
    ) -> Result<Vec<(NurbsSurface, Loops)>, Trouble> {
        let meets = [ends_meet(s, false), ends_meet(s, true)];
        let lines = Lines {
            sheet: Sheet::new(s, meets),
            d: along_v as usize,
            at: lines,
            left: sense,
        };
        self.split_at_tips(&lines.sheet, &mut loops);
        let laps: Vec<Vec<Track>> = loops
            .iter()
            .map(|l| lines.sheet.lap(l.iter().map(|u| self.run(*u)), sense))
            .collect();
        for (u, t) in loops.iter().flatten().zip(laps.iter().flatten()) {
            if t.off.is_nan() || t.off > self.most {
                return Err(Trouble::Off(u.edge, t.off));
            }
        }
        let outline = Outline::new(&lines.sheet, &laps, sense);
        let (mut pieces, stops) = self.split_at_lines(&lines, &loops, laps);
        let mut sheets = lines.slices().map_err(|_| Trouble::Boundary)?;
        self.add_cuts(&lines, &sheets, &outline, stops, &mut pieces, id);
        // Sort the pieces by the part of the surface that they bound.
        let mut parts: Vec<Vec<Piece>> = (0..=lines.at.len()).map(|_| Vec::new()).collect();
        for p in pieces {
            parts[lines.home(&p)].push(p);
        }
        let mut out = Vec::new();
        for (pieces, sheet) in parts.into_iter().zip(sheets.drain(..)) {
            if !pieces.is_empty() {
                let loops = chain(&lines, pieces).ok_or(Trouble::Boundary)?;
                out.push((sheet, loops));
            }
        }
        Ok(out)
    }

    fn run(&self, u: Use) -> Run<'_> {
        let e = &self.edges[u.edge as usize];
        // Edges without a curve never get into a loop.
        const NOWHERE: Curve = Curve::Line {
            o: heartwood::math::Vec3::ZERO,
            d: heartwood::math::Vec3::X,
        };
        static LINE: Curve = NOWHERE;
        match &e.shape {
            Shape::Exact(c) => (c, e.t0, e.t1, u.fwd),
            Shape::Gone => (&LINE, 0.0, 1.0, u.fwd),
        }
    }

    /// The start and the end of a use.
    fn ends(&self, u: Use) -> (u32, u32) {
        let v = self.edges[u.edge as usize].v;
        if u.fwd { (v[0], v[1]) } else { (v[1], v[0]) }
    }

    /// Gives edges that pass through a pole a vertex there.
    fn split_at_tips(&mut self, sheet: &Sheet, loops: &mut Loops) {
        if sheet.tips.is_empty() {
            return;
        }
        for u in loops.iter().flatten() {
            for tip in &sheet.tips {
                let e = &self.edges[u.edge as usize];
                let Shape::Exact(c) = &e.shape else { continue };
                let t = c.project(tip.p, e.t0);
                let inside = t > e.t0 && t < e.t1;
                let ends = [e.t0, e.t1].map(|t| c.eval(t).dist(tip.p));
                if inside && c.eval(t).dist(tip.p) < 1e-6 && ends[0].min(ends[1]) > 1e-5 {
                    let v = self.add_vertex(tip.p);
                    self.split_edge(u.edge, &[(t, v)]);
                    break;
                }
            }
        }
        self.expand(loops);
    }

    /// Splits the boundary where it meets the lines. Also returns the vertices
    /// on each line with their place along it.
    fn split_at_lines(
        &mut self,
        lines: &Lines,
        loops: &Loops,
        laps: Vec<Vec<Track>>,
    ) -> (Vec<Piece>, Vec<Vec<(f64, u32)>>) {
        let (d, n) = (lines.d, lines.at.len());
        let sheet = &lines.sheet;
        // A place on a line, unless it is at a tip, where all lines end.
        let on_line = |t: &Track, end: usize| {
            let tol = (4.0 * t.off).clamp(1e-6, MAX_GAP);
            let at = t.at[if end == 0 { 0 } else { t.at.len() - 1 }].1;
            if t.tips[end].is_some_and(|i| sheet.tips[i].d != d) {
                return None;
            }
            let x = get(at, d);
            let near = lines.near(x, x).find(|&k| lines.off(k, at).abs() < tol);
            near.map(|k| (k, get(at, 1 - d)))
        };
        let mut on: HashMap<u32, (usize, f64)> = HashMap::new();
        for (u, t) in loops.iter().flatten().zip(laps.iter().flatten()) {
            let (from, to) = self.ends(*u);
            for (v, end) in [(from, 0), (to, 1)] {
                if v != NONE
                    && let Some(x) = on_line(t, end)
                {
                    on.entry(v).or_insert(x);
                }
            }
        }
        let mut pieces = Vec::new();
        for (u, t) in loops.iter().flatten().zip(laps.into_iter().flatten()) {
            let tol = (4.0 * t.off).clamp(1e-6, MAX_GAP);
            let (from, to) = self.ends(*u);
            let mut along = None;
            // Position among the places of the track, parameter and vertex.
            let mut cuts: Vec<(usize, f64, Vec2, u32)> = Vec::new();
            let ways = t.at.iter().map(|x| get(x.1, d));
            let (lo, hi) = ways.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| {
                (r.0.min(x), r.1.max(x))
            });
            for k in lines.near(lo, hi) {
                let fixed = [from, to].map(|v| v != NONE && on.get(&v).is_some_and(|x| x.0 == k));
                let last = t.at.len() - 1;
                let off = |i: usize| {
                    if i == 0 && fixed[0] || i == last && fixed[1] {
                        0.0
                    } else {
                        lines.off(k, t.at[i].1)
                    }
                };
                if (0..=last).all(|i| off(i).abs() < tol) {
                    along = Some(k);
                    break;
                }
                let mut was: Option<(usize, f64)> = None;
                let half = 0.5 * sheet.long(d, sheet.period[d]);
                let crosses =
                    |x: f64, y: f64| (x > 0.0) != (y > 0.0) && (half == 0.0 || (x - y).abs() < half);
                // A closed edge may start on the line. Whether it crosses there is seen
                // from the places next to the start, on both sides of it.
                let starts = from == NONE && off(0).abs().max(off(last).abs()) < TOL;
                let range = if starts { 1..last } else { 0..last + 1 };
                let mut sides = range.clone().map(off).filter(|&y| y != 0.0);
                if starts
                    && let Some(y) = sides.next()
                    && sides.next_back().is_some_and(|x| crosses(x, y))
                {
                    let (s, mut uv) = t.at[0];
                    let Shape::Exact(c) = &self.edges[u.edge as usize].shape else {
                        continue;
                    };
                    let v = self.add_vertex(c.eval(s));
                    let x = get(uv, d);
                    set(&mut uv, d, x - sheet.step(d, x, lines.at[k]));
                    on.insert(v, (k, get(uv, 1 - d)));
                    cuts.push((0, s, uv, v));
                }
                for i in range {
                    let y = off(i);
                    if y == 0.0 {
                        continue;
                    }
                    if let Some((j, x)) = was
                        && crosses(x, y)
                    {
                        let Shape::Exact(c) = &self.edges[u.edge as usize].shape else {
                            continue;
                        };
                        let (s, mut uv) = sheet.meet(c, t.at[j], t.at[i], d, lines.at[k]);
                        let p = c.eval(s);
                        // Next to a vertex on the line it is that vertex again.
                        let old = [from, to]
                            .into_iter()
                            .zip(fixed)
                            .any(|(v, on)| on && self.vertices[v as usize].p.dist(p) < 10.0 * tol);
                        if !old {
                            let x = get(uv, d);
                            set(&mut uv, d, x - sheet.step(d, x, lines.at[k]));
                            let v = self.add_vertex(p);
                            on.insert(v, (k, get(uv, 1 - d)));
                            cuts.push((i, s, uv, v));
                        }
                    }
                    was = Some((i, y));
                }
            }
            cuts.sort_by(|a, b| {
                a.0.cmp(&b.0).then_with(|| {
                    let x = a.1.total_cmp(&b.1);
                    if u.fwd { x } else { x.reverse() }
                })
            });
            if cuts.is_empty() {
                pieces.push(Piece {
                    u: *u,
                    from,
                    to,
                    at: t.at.iter().map(|x| x.1).collect(),
                    tips: t.tips,
                    along,
                });
                continue;
            }
            let mut by_t: Vec<(f64, u32)> = cuts.iter().map(|c| (c.1, c.3)).collect();
            by_t.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut parts = self.split_edge(u.edge, &by_t);
            if !u.fwd {
                parts.reverse();
            }
            // A ring starts at its first cut, wherever the track starts.
            let ring = from == NONE;
            let mut at: Vec<Vec<Vec2>> = Vec::new();
            let mut i = 0;
            let mut now = Vec::new();
            for c in &cuts {
                now.extend(t.at[i..c.0].iter().map(|x| x.1));
                now.push(c.2);
                at.push(std::mem::replace(&mut now, vec![c.2]));
                i = c.0;
            }
            now.extend(t.at[i..].iter().map(|x| x.1));
            if ring {
                let head = std::mem::take(&mut at[0]);
                let by = now[now.len() - 1] - head[0];
                now.extend(head[1..].iter().map(|p| *p + by));
                at.push(now);
                at.remove(0);
                if !u.fwd {
                    // The first part starts at the lowest cut, which is the
                    // last one on the way back.
                    parts.rotate_left(1);
                }
            } else {
                at.push(now);
            }
            let m = at.len();
            for (i, (edge, at)) in parts.into_iter().zip(at).enumerate() {
                let u = Use { edge, fwd: u.fwd };
                let (from, to) = self.ends(u);
                pieces.push(Piece {
                    u,
                    from,
                    to,
                    at,
                    tips: [
                        t.tips[0].filter(|_| i == 0),
                        t.tips[1].filter(|_| i + 1 == m),
                    ],
                    along: None,
                });
            }
        }
        let mut stops = vec![Vec::new(); n];
        for (v, (k, y)) in on {
            stops[k].push((y, v));
        }
        (pieces, stops)
    }

    /// Makes the new edges along the lines, wherever these are inside the face.
    fn add_cuts(
        &mut self,
        lines: &Lines,
        sheets: &[NurbsSurface],
        outline: &Outline,
        stops: Vec<Vec<(f64, u32)>>,
        pieces: &mut Vec<Piece>,
        id: u64,
    ) {
        let (sheet, d) = (&lines.sheet, lines.d);
        let (y0, y1) = sheet.domain[1 - d];
        let period = sheet.period[1 - d];
        let smooth = if d == 0 {
            sheet.s.closed_v()
        } else {
            sheet.s.closed_u()
        };
        // The vertex of each tip at the end of the lines, once there is one.
        let mut tips: Vec<u32> = vec![NONE; sheet.tips.len()];
        for p in pieces.iter() {
            for (tip, v) in p.tips.iter().zip([p.from, p.to]) {
                if let Some(i) = tip {
                    tips[*i] = v;
                }
            }
        }
        /// Stands for a vertex that is made when it is needed.
        const TIP: u32 = NONE - 64;
        // The middle and half the length of what runs along each line.
        let stretch = |p: &Piece| {
            let y = |i: usize| get(p.at[i], 1 - d);
            let last = p.at.len() - 1;
            (0.5 * (y(0) + y(last)), 0.5 * (y(0) - y(last)).abs())
        };
        let mut taken: Vec<Vec<(f64, f64)>> = vec![Vec::new(); stops.len()];
        for p in pieces.iter() {
            if let Some(k) = p.along {
                taken[k].push(stretch(p));
            }
        }
        for (k, (mut stops, mut taken)) in stops.into_iter().zip(taken).enumerate() {
            let x = lines.at[k];
            // The part behind a line starts with it.
            let line = if d == 0 {
                sheets[k].iso_u(x)
            } else {
                sheets[k].iso_v(x)
            };
            for s in &mut stops {
                if period > 0.0 {
                    s.0 = y0 + (s.0 - y0).rem_euclid(period);
                    // Rounding must not put a vertex at both ends.
                    if sheet.long(1 - d, y1 - s.0) < 1e-6 {
                        s.0 = y0;
                    }
                }
            }
            for (i, t) in sheet.tips.iter().enumerate() {
                if t.d != d {
                    stops.push((t.at, TIP + i as u32));
                }
            }
            // Where the line itself has a corner at its ends, it needs a vertex.
            if period > 0.0 && !smooth && !stops.iter().any(|s| s.0 == y0) {
                stops.push((y0, NONE));
            }
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            let place = |y: f64| {
                let mut p = Vec2::new(x, x);
                set(&mut p, 1 - d, y);
                p
            };
            if stops.is_empty() {
                if period > 0.0 && outline.contains(sheet, place(0.5 * (y0 + y1))) {
                    self.add_cut(lines, k, line, [NONE; 2], pieces, id);
                }
                continue;
            }
            let n = stops.len();
            for i in 0..if period > 0.0 { n } else { n - 1 } {
                let (a, b) = (stops[i], stops[(i + 1) % n]);
                let end = if i + 1 < n { b.0 } else { b.0 + period };
                let mid = 0.5 * (a.0 + end);
                let known = taken
                    .iter()
                    .any(|&(c, half)| sheet.step(1 - d, mid, c).abs() < half);
                if known || end - a.0 < 1e-9 * (y1 - y0) || !outline.contains(sheet, place(mid)) {
                    continue;
                }
                let mut vertex = |s: &mut Self, v: u32, y: f64| {
                    if v == NONE {
                        // The same corner may end the next stretch too.
                        return s.add_vertex(line.eval(y));
                    }
                    if v < TIP {
                        return v;
                    }
                    let i = (v - TIP) as usize;
                    if tips[i] == NONE {
                        tips[i] = s.add_vertex(sheet.tips[i].p);
                    }
                    tips[i]
                };
                let v = [vertex(self, a.1, a.0), vertex(self, b.1, b.0)];
                for (s, v) in [(i, v[0]), ((i + 1) % n, v[1])] {
                    if stops[s].1 == NONE {
                        stops[s].1 = v;
                    }
                }
                let v = if i == (i + 1) % n { [v[0]; 2] } else { v };
                if let Ok(c) = line.trimmed(a.0, end) {
                    let old = pieces.len();
                    self.add_cut(lines, k, c, v, pieces, id);
                    taken.extend(pieces[old..].iter().map(stretch));
                }
            }
        }
    }

    /// Adds a curve along a line as an edge for the parts on both sides of it.
    fn add_cut(
        &mut self,
        lines: &Lines,
        k: usize,
        c: NurbsCurve,
        v: [u32; 2],
        pieces: &mut Vec<Piece>,
        id: u64,
    ) {
        let (y0, y1) = c.domain();
        // Creases in the other direction are corners of the curve.
        let mut stops: Vec<(f64, u32)> = Vec::new();
        for y in c.corners() {
            stops.push((y, self.add_vertex(c.eval(y))));
        }
        if v[0] != NONE {
            stops.insert(0, (y0, v[0]));
            stops.push((y1, v[1]));
        } else if let Some(&(y, v)) = stops.first() {
            stops.push((y + (y1 - y0), v));
        } else {
            stops = vec![(y0, NONE), (y1, NONE)];
        }
        for w in stops.windows(2) {
            // The parameter of the curve is the place along the line.
            let (a, b) = (w[0].0, w[1].0);
            let part = if (a, b) == (y0, y1) {
                c.clone()
            } else {
                let Ok(part) = c.trimmed(a, b) else { continue };
                part
            };
            let (curve, t0, t1) = simplest(part);
            let edge = self.add_edge(EdgeIn {
                id,
                shape: Shape::Exact(curve),
                t0,
                t1,
                v: [w[0].1, w[1].1],
                off: None,
            });
            let up: Vec<Vec2> = (0..=4)
                .map(|i| {
                    let mut p = Vec2::new(lines.at[k], lines.at[k]);
                    set(&mut p, 1 - lines.d, a + (b - a) * i as f64 / 4.0);
                    p
                })
                .collect();
            for fwd in [true, false] {
                let u = Use { edge, fwd };
                let (from, to) = self.ends(u);
                let mut at = up.clone();
                if !fwd {
                    at.reverse();
                }
                pieces.push(Piece {
                    u,
                    from,
                    to,
                    at,
                    tips: [from, to].map(|v| {
                        let p = self.vertices.get(v as usize)?.p;
                        let tips = &lines.sheet.tips;
                        tips.iter()
                            .position(|t| t.d != lines.d && t.p.dist(p) < 1e-6)
                    }),
                    along: Some(k),
                });
            }
        }
    }
}

impl Lines<'_> {
    /// The part of the surface on whose side a piece of boundary is.
    fn home(&self, p: &Piece) -> usize {
        if let Some(k) = p.along {
            let y = |i: usize| get(p.at[i], 1 - self.d);
            let up = y(p.at.len() - 1) > y(0);
            return if up == self.before_runs_up() {
                self.before(k)
            } else {
                k
            };
        }
        // The place furthest from all lines leaves no doubt. Between two places
        // on lines the middle is one too.
        let mids = p.at.windows(2).map(|w| w[0].lerp(w[1], 0.5));
        let all = p.at.iter().copied().chain(mids);
        let best = all.max_by(|a, b| self.clear(*a).total_cmp(&self.clear(*b)));
        self.part_of(get(best.unwrap_or(p.at[0]), self.d))
    }

    /// Of several pieces that leave a vertex, the one next to the inside of the
    /// piece that arrives there.
    fn next(&self, p: &Piece, all: &[Piece], open: &[usize]) -> Option<usize> {
        let sheet = &self.sheet;
        let long = |a: Vec2, b: Vec2| {
            let w = b - a;
            Vec2::new(sheet.long(0, w.x), sheet.long(1, w.y))
        };
        let end = p.at[p.at.len() - 1];
        let back = long(end, p.at[p.at.len() - 2]);
        let sign = if self.left { 1.0 } else { -1.0 };
        let cost = |q: &Piece| {
            if let (Some(i), Some(_)) = (p.tips[1], q.tips[0]) {
                let tip = &sheet.tips[i];
                let r = 1 - tip.d;
                let up = if (tip.d == 1) != tip.high {
                    sign
                } else {
                    -sign
                };
                let way = (get(q.at[0], r) - get(end, r)) * up;
                let t = sheet.period[r];
                return if t > 0.0 {
                    way.rem_euclid(t)
                } else {
                    way.abs()
                };
            }
            let out = long(q.at[0], q.at[1]);
            let turn = sign * (atan2(back.y, back.x) - atan2(out.y, out.x));
            let turn = turn.rem_euclid(TAU);
            if turn < 1e-9 { TAU } else { turn }
        };
        let leaving = open.iter().copied().filter(|&i| all[i].from == p.to);
        leaving.min_by(|&a, &b| cost(&all[a]).total_cmp(&cost(&all[b])))
    }
}

/// Joins the pieces around one part of the surface into loops.
fn chain(lines: &Lines, pieces: Vec<Piece>) -> Option<Loops> {
    let mut open: Vec<usize> = (0..pieces.len()).collect();
    let mut out = Vec::new();
    while let Some(&first) = open.last() {
        let mut l = vec![pieces[first].u];
        let mut now = first;
        if pieces[first].from == NONE {
            // A closed edge is a loop of its own.
            open.pop();
        } else {
            loop {
                now = lines.next(&pieces[now], &pieces, &open)?;
                open.retain(|&i| i != now);
                if now == first {
                    break;
                }
                l.push(pieces[now].u);
            }
        }
        out.push(l);
    }
    Some(out)
}

/// Where to cut a direction so that every part is smooth, and no part goes all
/// the way round.
fn lines(s: &NurbsSurface, along_v: bool) -> Vec<f64> {
    let mut out: Vec<f64> = s.creases(along_v).collect();
    let (r, closed) = if along_v {
        (s.domain().1, s.closed_v())
    } else {
        (s.domain().0, s.closed_u())
    };
    if !closed && !ends_meet(s, along_v) {
        return out;
    }
    if !closed {
        out.insert(0, r.0);
    }
    if out.len() == 1 {
        // Opposite the only line, at a joint of the surface if one is near.
        let period = r.1 - r.0;
        let far = r.0 + (out[0] - r.0 + 0.5 * period).rem_euclid(period);
        let breaks = if along_v { s.breaks().1 } else { s.breaks().0 };
        let joint = breaks[1..breaks.len() - 1]
            .iter()
            .copied()
            .min_by(|a, b| (a - far).abs().total_cmp(&(b - far).abs()));
        out.push(
            joint
                .filter(|x| (x - far).abs() < 0.2 * period)
                .unwrap_or(far),
        );
        out.sort_by(f64::total_cmp);
    }
    out
}

/// The parts of a curve between places in rising order. Like a surface it is cut
/// in halves again and again.
pub fn slices(c: &NurbsCurve, at: &[f64], out: &mut Vec<(Curve, f64, f64)>) {
    let (a, b) = (at[0], at[at.len() - 1]);
    let part = c.trimmed(a, b);
    if at.len() > 2 {
        let c = part.as_ref().unwrap_or(c);
        slices(c, &at[..=at.len() / 2], out);
        slices(c, &at[at.len() / 2..], out);
        return;
    }
    out.push(match part {
        Ok(c) => simplest(c),
        Err(_) => (Curve::Nurbs(Arc::new(c.clone())), a, b),
    });
}

/// A part of a curve as the simplest curve that traces it.
pub fn simplest(c: NurbsCurve) -> (Curve, f64, f64) {
    let (a, b) = c.domain();
    let ends = (c.eval(a), c.eval(b));
    match line_or_circle(&c) {
        Some(Curve::Line { o, d }) => (Curve::Line { o, d }, 0.0, (ends.1 - o).dot(d)),
        Some(Curve::Circle { f, r }) => {
            let full = ends.0.dist(ends.1) < 1e-9 * r;
            let circle = Curve::Circle { f, r };
            let t = if full {
                TAU
            } else {
                circle.project(ends.1, 0.0)
            };
            (circle, 0.0, t)
        }
        _ => (Curve::Nurbs(Arc::new(c)), a, b),
    }
}
