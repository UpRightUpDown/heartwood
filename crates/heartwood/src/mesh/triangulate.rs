//! Triangulation of plane regions bounded by polygons, with exact predicates.
//!
//! The sweep runs along `x` and visits only the turning points of the loops.
//! It cuts the region into pieces whose lower and upper boundary both run from
//! left to right, and each piece is triangulated in one pass. The work is
//! linear in the number of points plus `k log k` for `k` turning points, so a
//! plate with thousands of round holes costs little more than its points.

use crate::math::Vec2;

const NONE: u32 = u32::MAX;

/// Sign of the area of the triangle `a b c`, exact: positive when it turns to
/// the left. The value is only an approximation of twice the area.
#[inline]
pub fn orient2d(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let l = (a.x - c.x) * (b.y - c.y);
    let r = (a.y - c.y) * (b.x - c.x);
    let det = l - r;
    // Bound on the rounding error of the three lines above.
    if det.abs() > 3.330_669_073_875_472e-16 * (l.abs() + r.abs()) {
        return det;
    }
    orient2d_exact(a, b, c)
}

#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let t = s - a;
    (s, (a - (s - t)) + (b - t))
}

#[inline]
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let split = |v: f64| {
        let c = 134_217_729.0 * v;
        let hi = c - (c - v);
        (hi, v - hi)
    };
    let p = a * b;
    let ((ah, al), (bh, bl)) = (split(a), split(b));
    (p, al * bl - (((p - ah * bh) - al * bh) - ah * bl))
}

/// The determinant as an exact sum of twelve numbers.
#[cold]
fn orient2d_exact(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    // Points on a line along an axis are common and need no work.
    if (a.x == b.x && b.x == c.x) || (a.y == b.y && b.y == c.y) {
        return 0.0;
    }
    let terms = [
        (a.x, b.y),
        (-a.x, c.y),
        (-c.x, b.y),
        (-a.y, b.x),
        (a.y, c.x),
        (c.y, b.x),
    ];
    // Parts do not overlap and grow in size, so the last one has the sign.
    let mut e = [0.0f64; 12];
    let mut n = 0;
    for (x, y) in terms {
        let (hi, lo) = two_product(x, y);
        for v in [lo, hi] {
            let mut q = v;
            let mut m = 0;
            for i in 0..n {
                let (s, r) = two_sum(q, e[i]);
                if r != 0.0 {
                    e[m] = r;
                    m += 1;
                }
                q = s;
            }
            if q != 0.0 {
                e[m] = q;
                m += 1;
            }
            n = m;
        }
    }
    if n == 0 { 0.0 } else { e[n - 1] }
}

/// Order along the sweep. Points in the same place are ordered by number.
#[inline]
fn less((p, i): (Vec2, u32), (q, j): (Vec2, u32)) -> bool {
    if p.x != q.x {
        p.x < q.x
    } else {
        p.y < q.y || (p.y == q.y && i < j)
    }
}

/// Why a region could not be triangulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tangled;

/// A stretch of a loop between two turning points, seen from left to right.
/// It is a lower boundary when `dir` is +1 and an upper one when it is -1.
#[derive(Clone, Copy)]
struct Chain {
    end: u32,
    /// Last point that the sweep has passed.
    cur: u32,
    dir: i32,
}

#[derive(Clone, Copy)]
struct Event {
    v: (Vec2, u32),
    at: u32,
    /// The chains that arrive at and leave this point along the loop.
    into: u32,
    out: u32,
    left: bool,
}

/// Points `from..=to` of the work array, in either direction.
#[derive(Clone, Copy)]
struct Run {
    from: u32,
    to: u32,
    next: u32,
}

#[derive(Clone, Copy)]
struct Side {
    head: u32,
    tail: u32,
    /// Start of the run that is still growing.
    from: u32,
}

#[derive(Clone, Copy)]
struct Piece {
    lo: Side,
    up: Side,
}

/// The region between two chains that face each other at the sweep line.
#[derive(Clone, Copy)]
struct Interval {
    lo: u32,
    up: u32,
    piece: u32,
    /// Set while a point where two intervals joined waits for its diagonal:
    /// the point, the piece above it, and the next points of both chains.
    joined: u32,
    above: u32,
    next_lo: u32,
    next_up: u32,
    /// How far the two sides of the gap below have been compared: a point of
    /// the upper chain of the interval below, and one of `lo`.
    gap: [u32; 2],
}

/// Working memory of the sweep, kept between faces.
#[derive(Default)]
pub struct Sweep {
    /// Points with their numbers, loop after loop. Turning points and chains
    /// refer to places in this list.
    v: Vec<(Vec2, u32)>,
    points: usize,
    loops: usize,
    chains: Vec<Chain>,
    events: Vec<Event>,
    order: Vec<(Vec2, u32)>,
    intervals: Vec<Interval>,
    status: Vec<u32>,
    pieces: Vec<Piece>,
    runs: Vec<Run>,
    lower: Vec<(Vec2, u32)>,
    upper: Vec<(Vec2, u32)>,
    stack: Vec<(Vec2, u32)>,
    folded: bool,
}

impl Sweep {
    pub fn clear(&mut self) {
        self.v.clear();
        self.points = 0;
        self.loops = 0;
        self.chains.clear();
        self.events.clear();
        self.intervals.clear();
        self.status.clear();
        self.pieces.clear();
        self.runs.clear();
        self.folded = false;
    }

    /// Adds a loop. The region lies to its left.
    pub fn add_loop(&mut self, pts: impl Iterator<Item = (Vec2, u32)>) {
        let s = self.v.len();
        self.v.extend(pts);
        let n = self.v.len() - s;
        if n < 3 {
            // Encloses nothing.
            self.v.truncate(s);
            return;
        }
        let l = &self.v[s..];
        let mut min = 0;
        for i in 1..n {
            if less(l[i], l[min]) {
                min = i;
            }
        }
        // Repeating the points up to the smallest one gives a run that starts
        // and ends there.
        self.v.extend_from_within(s..=s + min);
        self.points += n;
        self.loops += 1;
        let s = s + min;
        let last = s + n;
        let first_chain = self.chains.len() as u32;
        let mut i = s;
        while i < last {
            let a = i;
            i += 1;
            while i < last && less(self.v[i], self.v[i + 1]) {
                i += 1;
            }
            let up = self.chains.len() as u32;
            self.chains.push(Chain {
                end: i as u32,
                cur: a as u32,
                dir: 1,
            });
            self.push_event(a, up.wrapping_sub(1), up, true);
            let b = i;
            // The last point repeats the first, which is the smallest.
            while i < last && (i + 1 == last || less(self.v[i + 1], self.v[i])) {
                i += 1;
            }
            self.chains.push(Chain {
                end: b as u32,
                cur: i as u32,
                dir: -1,
            });
            self.push_event(b, up, up + 1, false);
        }
        let n = self.chains.len() as u32;
        // The first point is reached by the last chain.
        let k = self.events.len() - (n - first_chain) as usize;
        self.events[k].into = n - 1;
    }

    fn push_event(&mut self, at: usize, into: u32, out: u32, left: bool) {
        self.events.push(Event {
            v: self.v[at],
            at: at as u32,
            into,
            out,
            left,
        });
    }

    #[inline]
    fn before(&self, i: u32, j: u32) -> bool {
        less(self.v[i as usize], self.v[j as usize])
    }

    /// Moves a chain up to the event and says on which side of it the event
    /// lies: positive above.
    #[inline]
    fn side(&mut self, chain: u32, ev: &Event) -> f64 {
        let c = &mut self.chains[chain as usize];
        let mut cur = c.cur;
        while cur != c.end {
            let n = cur.wrapping_add_signed(c.dir);
            if !less(self.v[n as usize], ev.v) {
                break;
            }
            cur = n;
        }
        c.cur = cur;
        if cur == c.end {
            return 0.0;
        }
        let (a, b) = (
            self.v[cur as usize].0,
            self.v[cur.wrapping_add_signed(c.dir) as usize].0,
        );
        let s = orient2d(a, b, ev.v.0);
        if s != 0.0 || !ev.left {
            return s;
        }
        // The event touches the chain: its neighbours decide.
        for (ch, d) in [(ev.out, 1), (ev.into, -1)] {
            let cur = self.chains[ch as usize].cur;
            let s = orient2d(a, b, self.v[cur.wrapping_add_signed(d) as usize].0);
            if s != 0.0 {
                return s;
            }
        }
        0.0
    }

    /// Whether the two sides of the gap below an interval keep their order from
    /// where they were compared last up to the event.
    ///
    /// Two lines that run from left to right do not cross when each corner of
    /// one lies on the right side of the other. The order at both ends of the
    /// stretch is known: an event is put between its neighbours by the same
    /// exact predicate. Each stretch of a chain borders one gap at most, so all
    /// calls together look at every point once.
    fn apart(&mut self, below: u32, above: u32, ev: &Event) -> bool {
        let [mut i, mut j] = self.intervals[above as usize].gap;
        let lo = self.chains[self.intervals[below as usize].up as usize];
        let up = self.chains[self.intervals[above as usize].lo as usize];
        let v = &self.v[..];
        let mut good = true;
        while good && i != lo.end && j != up.end {
            let (i2, j2) = (i.wrapping_add_signed(lo.dir), j.wrapping_add_signed(up.dir));
            let (a, b) = (v[i2 as usize], v[j2 as usize]);
            if less(a, b) {
                if less(ev.v, a) {
                    break;
                }
                // Most points are clear of the other side by height alone.
                let (c, d) = (v[j as usize].0, b.0);
                good = a.0.y <= c.y.min(d.y) || orient2d(c, d, a.0) <= 0.0;
                i = i2;
            } else {
                if less(ev.v, b) {
                    break;
                }
                let (c, d) = (v[i as usize].0, a.0);
                good = b.0.y >= c.y.max(d.y) || orient2d(c, d, b.0) >= 0.0;
                j = j2;
            }
        }
        self.intervals[above as usize].gap = [i, j];
        good
    }

    /// Whether the straight line between the ends of a gap that is a whole hole
    /// keeps its two sides apart. That is so for nearly all holes, and quicker
    /// to find out than with [`Self::apart`]. False says nothing.
    fn line_between(&self, x: u32, ev: &Event) -> bool {
        let x = &self.intervals[x as usize];
        // The lower side of the hole runs backwards in memory.
        let ([i, j], e) = (x.gap, ev.at);
        let v = |i: u32| self.v[i as usize].0;
        if j >= e || i <= e || v(i) != v(j) {
            return false;
        }
        let (a, b) = (v(j), ev.v.0);
        let side = |c: &(Vec2, u32)| {
            let l = (a.x - c.0.x) * (b.y - c.0.y);
            let r = (a.y - c.0.y) * (b.x - c.0.x);
            // The rounding error is that of `orient2d`.
            (l - r, 4e-16 * (l.abs() + r.abs()))
        };
        let (up, lo) = (&self.v[j as usize + 1..e as usize], &self.v[e as usize + 1..i as usize]);
        up.iter().map(side).all(|(d, err)| d > err) && lo.iter().map(side).all(|(d, err)| d < -err)
    }

    fn single(&mut self, side: &mut Side, i: u32) {
        self.run(side, i, i);
    }

    fn run(&mut self, side: &mut Side, from: u32, to: u32) {
        let r = self.runs.len() as u32;
        self.runs.push(Run {
            from,
            to,
            next: NONE,
        });
        if side.head == NONE {
            side.head = r;
        } else {
            self.runs[side.tail as usize].next = r;
        }
        side.tail = r;
    }

    fn end_run(&mut self, piece: u32, lower: bool, to: u32) {
        let mut p = self.pieces[piece as usize];
        let s = if lower { &mut p.lo } else { &mut p.up };
        let from = s.from;
        self.run(s, from, to);
        self.pieces[piece as usize] = p;
    }

    fn add_single(&mut self, piece: u32, lower: bool, i: u32) {
        let mut p = self.pieces[piece as usize];
        self.single(if lower { &mut p.lo } else { &mut p.up }, i);
        self.pieces[piece as usize] = p;
    }

    fn new_piece(&mut self, lo: u32, up: u32) -> u32 {
        let s = |from| Side {
            head: NONE,
            tail: NONE,
            from,
        };
        self.pieces.push(Piece {
            lo: s(lo),
            up: s(up),
        });
        self.pieces.len() as u32 - 1
    }

    /// Draws the diagonal from a joining point to the next point of the
    /// interval, which completes one of the two pieces there.
    fn settle(&mut self, iv: u32, out: &mut Vec<[u32; 3]>) {
        let mut v = self.intervals[iv as usize];
        if v.joined == NONE {
            return;
        }
        if self.before(v.next_lo, v.next_up) {
            self.end_run(v.piece, true, v.next_lo);
            self.add_single(v.piece, false, v.next_lo);
            self.finish(v.piece, out);
            v.piece = v.above;
            self.pieces[v.piece as usize].lo.from = v.next_lo;
        } else {
            self.end_run(v.above, false, v.next_up);
            self.add_single(v.above, true, v.next_up);
            self.finish(v.above, out);
            self.pieces[v.piece as usize].up.from = v.next_up;
        }
        v.joined = NONE;
        self.intervals[iv as usize] = v;
    }

    /// Triangulates the region between the loops and appends the triangles,
    /// all turning to the left, as the numbers given with the points.
    ///
    /// Fails when the loops cross, but not when they touch. The output then
    /// holds a part of the region and must be thrown away.
    ///
    /// Nothing crosses when at every place of the sweep the chains there are in
    /// order. For the two sides of a gap [`Self::apart`] says so. Between the
    /// two sides of a piece the triangles do: if all of them turn to the left,
    /// the way through them from the lower side to the upper one only rises.
    pub fn triangulate(&mut self, out: &mut Vec<[u32; 3]>) -> Result<(), Tangled> {
        let events = std::mem::take(&mut self.events);
        let mut order = std::mem::take(&mut self.order);
        order.clear();
        order.extend(events.iter().enumerate().map(|(i, e)| (e.v.0, i as u32)));
        order.sort_unstable_by(|a, b| {
            a.0.x
                .total_cmp(&b.0.x)
                .then(a.0.y.total_cmp(&b.0.y))
                .then_with(|| {
                    let (a, b) = (&events[a.1 as usize], &events[b.1 as usize]);
                    (a.v.1, a.left, a.at).cmp(&(b.v.1, b.left, b.at))
                })
        });
        let from = out.len();
        let mut res = Ok(());
        let (mut outer, mut inner) = (0usize, 0usize);
        for (_, i) in &order {
            match self.step(&events[*i as usize], out) {
                Ok(true) => outer += 1,
                Ok(false) => inner += 1,
                Err(e) => {
                    res = Err(e);
                    break;
                }
            }
        }
        // An outer loop has two more convex turning points than reflex ones, a
        // hole two fewer, which gives the number of triangles.
        let want = self.points as i64 - (outer as i64 - inner as i64);
        self.events = events;
        self.order = order;
        res?;
        if self.folded || !self.status.is_empty() || (out.len() - from) as i64 != want {
            return Err(Tangled);
        }
        Ok(())
    }

    /// Handles one turning point. Returns whether it is convex.
    fn step(&mut self, ev: &Event, out: &mut Vec<[u32; 3]>) -> Result<bool, Tangled> {
        // The first interval whose lower chain is not below the point.
        let (mut a, mut b) = (0, self.status.len());
        while a < b {
            let m = (a + b) / 2;
            let lo = self.intervals[self.status[m] as usize].lo;
            if lo != ev.into && self.side(lo, ev) > 0.0 {
                a = m + 1
            } else {
                b = m
            }
        }
        let k = a;
        let fresh = |lo, up, piece| Interval {
            lo,
            up,
            piece,
            joined: NONE,
            above: NONE,
            next_lo: NONE,
            next_up: NONE,
            gap: [NONE; 2],
        };
        if ev.left {
            let inside = k > 0 && {
                let up = self.intervals[self.status[k - 1] as usize].up;
                self.side(up, ev) < 0.0
            };
            // The chains arrive and leave in work order.
            let into_at = self.chains[ev.into as usize].cur;
            let turn = orient2d(
                self.v[into_at as usize - 1].0,
                ev.v.0,
                self.v[ev.at as usize + 1].0,
            );
            if (turn > 0.0 && inside) || (turn < 0.0 && !inside) {
                return Err(Tangled);
            }
            if !inside {
                let piece = self.new_piece(ev.at, into_at);
                let mut new = fresh(ev.out, ev.into, piece);
                // The gap in which this interval starts becomes two.
                if k > 0 {
                    let y = self.status[k - 1];
                    let up = self.intervals[y as usize].up;
                    new.gap = [self.chains[up as usize].cur, ev.at];
                    if let Some(&x) = self.status.get(k) {
                        if !self.apart(y, x, ev) {
                            return Err(Tangled);
                        }
                    }
                }
                if let Some(&x) = self.status.get(k) {
                    let x = &mut self.intervals[x as usize];
                    x.gap = [into_at, self.chains[x.lo as usize].cur];
                }
                self.intervals.push(new);
                self.status.insert(k, self.intervals.len() as u32 - 1);
                return Ok(true);
            }
            let iv = self.status[k - 1];
            let v = self.intervals[iv as usize];
            if v.joined != NONE {
                let next = if self.before(v.next_lo, v.next_up) {
                    v.next_lo
                } else {
                    v.next_up
                };
                if self.before(next, ev.at) {
                    self.settle(iv, out);
                }
            }
            let v = self.intervals[iv as usize];
            let (below, above);
            if v.joined != NONE {
                // The diagonal runs from the joining point to this one.
                below = v.piece;
                above = v.above;
            } else {
                let (l, u) = (
                    self.chains[v.lo as usize].cur,
                    self.chains[v.up as usize].cur,
                );
                if self.before(u, l) {
                    self.end_run(v.piece, true, l);
                    above = v.piece;
                    below = self.new_piece(l, NONE);
                    self.add_single(below, false, l);
                } else {
                    self.end_run(v.piece, false, u);
                    below = v.piece;
                    above = self.new_piece(NONE, u);
                    self.add_single(above, true, u);
                }
            }
            self.pieces[below as usize].up.from = into_at;
            self.pieces[above as usize].lo.from = ev.at;
            self.intervals[iv as usize] = Interval { gap: v.gap, ..fresh(v.lo, ev.into, below) };
            self.intervals.push(Interval { gap: [into_at, ev.at], ..fresh(ev.out, v.up, above) });
            self.status.insert(k, self.intervals.len() as u32 - 1);
            return Ok(false);
        }
        // A right end: `into` was a lower chain, `out` an upper one.
        let Some(&x) = self.status.get(k) else {
            return Err(Tangled);
        };
        if self.intervals[x as usize].lo != ev.into {
            return Err(Tangled);
        }
        if k > 0 && !self.line_between(x, ev) && !self.apart(self.status[k - 1], x, ev) {
            return Err(Tangled);
        }
        if self.intervals[x as usize].up == ev.out {
            // The gaps on either side of the interval become one.
            if let Some(&z) = self.status.get(k + 1) {
                if !self.apart(x, z, ev) {
                    return Err(Tangled);
                }
                let below = self.intervals[x as usize].gap[0];
                self.intervals[z as usize].gap[0] = below;
            }
            self.settle(x, out);
            let piece = self.intervals[x as usize].piece;
            self.end_run(piece, true, ev.at);
            self.end_run(piece, false, ev.at);
            self.finish(piece, out);
            self.status.remove(k);
            return Ok(true);
        }
        if k == 0 || self.intervals[self.status[k - 1] as usize].up != ev.out {
            return Err(Tangled);
        }
        let y = self.status[k - 1];
        self.settle(x, out);
        self.settle(y, out);
        let (vx, vy) = (self.intervals[x as usize], self.intervals[y as usize]);
        self.end_run(vx.piece, true, ev.at);
        self.end_run(vy.piece, false, ev.at);
        self.side(vy.lo, ev);
        self.side(vx.up, ev);
        let next = |c: &Chain| {
            if c.cur == c.end {
                Err(Tangled)
            } else {
                Ok(c.cur.wrapping_add_signed(c.dir))
            }
        };
        self.intervals[y as usize] = Interval {
            lo: vy.lo,
            up: vx.up,
            piece: vy.piece,
            joined: ev.at,
            above: vx.piece,
            next_lo: next(&self.chains[vy.lo as usize])?,
            next_up: next(&self.chains[vx.up as usize])?,
            gap: vy.gap,
        };
        self.status.remove(k);
        Ok(false)
    }

    /// Triangulates a completed piece.
    fn finish(&mut self, piece: u32, out: &mut Vec<[u32; 3]>) {
        let piece = self.pieces[piece as usize];
        for (side, buf) in [(piece.lo, &mut self.lower), (piece.up, &mut self.upper)] {
            buf.clear();
            let mut r = side.head;
            while r != NONE {
                let run = self.runs[r as usize];
                let (a, b) = (run.from as usize, run.to as usize);
                if a <= b {
                    buf.extend_from_slice(&self.v[a..=b]);
                } else {
                    buf.extend(self.v[b..=a].iter().rev());
                }
                r = run.next;
            }
        }
        // Both sides start at the first point and end at the last one.
        let (lo, up) = (&self.lower[..], &self.upper[..]);
        let (nl, nu) = (lo.len() - 1, up.len() - 1);
        if nl + nu < 3 {
            return;
        }
        let stack = &mut self.stack;
        let mut folded = false;
        let mut emit = |a: (Vec2, u32), b: (Vec2, u32), c: (Vec2, u32), low: bool| {
            out.push(if low {
                [a.1, b.1, c.1]
            } else {
                [b.1, a.1, c.1]
            });
        };
        stack.clear();
        stack.push(lo[0]);
        let mut top_low = true;
        let (mut i, mut j) = (1, 1);
        for _ in 0..nl + nu - 2 {
            let low = i < nl && (j >= nu || less(lo[i], up[j]));
            let v = *(if low { &lo[i] } else { &up[j] });
            i += low as usize;
            j += !low as usize;
            if stack.len() == 1 {
                top_low = low;
            } else if low != top_low {
                // A point on the other side sees the whole stack.
                for w in stack.windows(2) {
                    let o = orient2d(w[0].0, w[1].0, v.0);
                    folded |= if top_low { o < 0.0 } else { o > 0.0 };
                    emit(w[0], w[1], v, top_low);
                }
                stack[0] = stack[stack.len() - 1];
                stack.truncate(1);
                top_low = low;
            } else {
                while let [.., a, b] = stack[..] {
                    let o = orient2d(a.0, b.0, v.0);
                    let convex = if low { o > 0.0 } else { o < 0.0 };
                    if !convex {
                        break;
                    }
                    emit(a, b, v, low);
                    stack.pop();
                }
            }
            stack.push(v);
        }
        // So does the last point.
        for w in stack.windows(2) {
            let o = orient2d(w[0].0, w[1].0, lo[nl].0);
            folded |= if top_low { o < 0.0 } else { o > 0.0 };
            emit(w[0], w[1], lo[nl], top_low);
        }
        self.folded |= folded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec::vec2;

    /// A small repeatable stream of numbers in `[0, 1)`.
    pub fn noise(seed: u64) -> impl FnMut() -> f64 {
        let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    fn area(p: &[Vec2], t: &[[u32; 3]]) -> f64 {
        t.iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| p[i as usize]);
                0.5 * (b - a).cross(c - a)
            })
            .sum()
    }

    fn run(loops: &[Vec<Vec2>]) -> Result<(Vec<Vec2>, Vec<[u32; 3]>), Tangled> {
        let mut s = Sweep::default();
        let mut pts = Vec::new();
        for l in loops {
            let at = pts.len() as u32;
            s.add_loop(l.iter().enumerate().map(|(i, p)| (*p, at + i as u32)));
            pts.extend_from_slice(l);
        }
        let mut out = Vec::new();
        s.triangulate(&mut out)?;
        Ok((pts, out))
    }

    fn check(loops: &[Vec<Vec2>]) {
        let (p, t) = run(loops).unwrap();
        // Every loop edge once, every inner edge twice in opposite directions.
        let mut edges = std::collections::BTreeMap::new();
        for t in &t {
            assert!(orient2d(p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]) >= 0.0);
            for k in 0..3 {
                *edges.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        let mut at = 0u32;
        let mut want = 0.0;
        for l in loops {
            let n = l.len() as u32;
            for i in 0..n {
                let (a, b) = (l[i as usize], l[((i + 1) % n) as usize]);
                want += 0.5 * a.cross(b);
                *edges.entry((at + (i + 1) % n, at + i)).or_insert(0) += 1;
            }
            at += n;
        }
        for (&(a, b), n) in &edges {
            assert_eq!((*n, edges.get(&(b, a))), (1, Some(&1)), "edge {a} {b}");
        }
        assert!((area(&p, &t) - want).abs() < 1e-9 * want.abs());
    }

    #[test]
    fn orientation_is_exact_where_rounding_hides_the_answer() {
        let e = f64::EPSILON;
        let (b, c) = (vec2(12.0, 12.0), vec2(24.0, 24.0));
        for i in 0..64 {
            for j in 0..64 {
                let a = vec2(0.5 + i as f64 * e, 0.5 + j as f64 * e);
                let o = orient2d(a, b, c);
                assert_eq!(
                    o.partial_cmp(&0.0),
                    (j as f64).partial_cmp(&(i as f64)),
                    "{i} {j}"
                );
            }
        }
        assert_eq!(
            orient2d(vec2(0.1, 0.1), vec2(0.2, 0.2), vec2(0.7, 0.7)),
            0.0
        );
    }

    #[test]
    fn squares_with_square_holes_on_a_grid() {
        // Everything lines up, so every tie rule is used.
        for n in [0, 1, 2, 5] {
            let s = (2 * n + 1) as f64;
            let mut loops = vec![vec![vec2(0.0, 0.0), vec2(s, 0.0), vec2(s, s), vec2(0.0, s)]];
            for i in 0..n {
                for j in 0..n {
                    let (x, y) = (2.0 * i as f64 + 1.0, 2.0 * j as f64 + 1.0);
                    loops.push(vec![
                        vec2(x, y),
                        vec2(x, y + 1.0),
                        vec2(x + 0.5, y + 1.0),
                        vec2(x + 1.0, y + 1.0),
                        vec2(x + 1.0, y),
                    ]);
                }
            }
            check(&loops);
        }
    }

    #[test]
    fn random_star_shapes_with_random_holes() {
        for seed in 1..400 {
            let mut r = noise(seed);
            let n = 3 + (r() * 60.0) as usize;
            // Coarse coordinates make points line up often.
            let grid = [1e-9, 0.25, 1.0][(r() * 3.0) as usize];
            let snap = |v: f64| (v / grid).round() * grid;
            let star = |r: &mut dyn FnMut() -> f64, c: Vec2, n: usize, lo: f64, hi: f64| {
                (0..n)
                    .map(|i| {
                        let (s, k) =
                            crate::math::sin_cos(std::f64::consts::TAU * i as f64 / n as f64);
                        let q = lo + r() * (hi - lo);
                        vec2(snap(c.x + k * q), snap(c.y + s * q))
                    })
                    .collect::<Vec<_>>()
            };
            let mut loops = vec![star(&mut r, vec2(0.0, 0.0), n, 40.0, 90.0)];
            for i in 0..5 {
                for j in 0..5 {
                    if r() < 0.6 {
                        let c = vec2(i as f64 * 9.0 - 18.0, j as f64 * 9.0 - 18.0);
                        let n = 4 + (r() * 9.0) as usize;
                        let mut h = star(&mut r, c, n, 2.0, 4.0);
                        h.reverse();
                        loops.push(h);
                    }
                }
            }
            if n >= 8 {
                check(&loops);
            }
        }
    }

    /// Whether any two edges of the loops cross, by trying all pairs.
    fn crosses(loops: &[Vec<Vec2>]) -> bool {
        let edges = |l: &Vec<Vec2>| (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()])).collect::<Vec<_>>();
        let e: Vec<_> = loops.iter().flat_map(edges).collect();
        let apart = |a, b, c, d| orient2d(a, b, c) * orient2d(a, b, d) < 0.0;
        e.iter().enumerate().any(|(i, &(a, b))| {
            e[i + 1..].iter().any(|&(c, d)| apart(a, b, c, d) && apart(c, d, a, b))
        })
    }

    /// The upper side of the hole dips under its lower side. The region is
    /// covered twice there, by triangles that all turn to the left and whose
    /// number is right.
    #[test]
    fn a_hole_that_crosses_itself_is_reported() {
        let block = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)];
        let hole = [
            (1.0, 2.0), (2.0, 2.5), (3.0, 1.8), (4.0, 2.5), (5.0, 2.0), (4.0, 1.5), (3.0, 2.2), (2.0, 1.5),
        ];
        let of = |l: &[(f64, f64)]| l.iter().map(|p| vec2(p.0, p.1)).collect::<Vec<_>>();
        assert!(run(&[of(&block), of(&hole)]).is_err());
    }

    /// Up to three thin crescents, one above the other, are taken exactly when
    /// none of their edges cross.
    #[test]
    fn thin_holes_are_refused_when_they_cross() {
        let mut r = noise(7);
        let (mut good, mut bad) = (0, 0);
        for case in 0..60_000 {
            let mut loops =
                vec![vec![vec2(-5.0, -5.0), vec2(5.0, -5.0), vec2(5.0, 5.0), vec2(-5.0, 5.0)]];
            let (s, k) = crate::math::sin_cos(r() * 6.3);
            let rough = if case % 2 == 0 { 0.0 } else { r() };
            let (w, step) = (10f64.powf(-3.0 * r()), 0.5 + 2.0 * r());
            // Coarse coordinates make points line up and touch.
            let grid = if case % 3 == 0 { 0.125 } else { 1e-9 };
            for i in 0..1 + case % 3 {
                let (n, m) = (2 + (r() * 8.0) as usize, 2 + (r() * 8.0) as usize);
                // One above the other with the same bow, or nearly.
                let h = 0.7 + 0.1 * w * r();
                let lift = i as f64 * step * w;
                let at = |t: f64, up: f64, jitter: f64| {
                    let bow = 4.0 * t * (1.0 - t);
                    let y = lift + (h + up * w + jitter * w * rough) * bow;
                    let q = vec2(4.0 * t - 2.0, y);
                    let q = vec2(q.x * k - q.y * s, q.x * s + q.y * k);
                    vec2((q.x / grid).round() * grid, (q.y / grid).round() * grid)
                };
                let mut l: Vec<Vec2> = (0..=n)
                    .map(|i| {
                        let end = i == 0 || i == n;
                        at(i as f64 / n as f64, 1.0, if end { 0.0 } else { r() - 0.5 })
                    })
                    .collect();
                l.extend((1..m).rev().map(|i| at(i as f64 / m as f64, 0.0, r() - 0.5)));
                loops.push(l);
            }
            let (got, cross) = (run(&loops).is_err(), crosses(&loops));
            if cross {
                assert!(got, "case {case} crosses: {loops:?}");
                bad += 1;
            } else if grid < 1e-3 {
                // Holes on a coarse grid may touch or lie inside each other.
                assert!(!got || inside_out(&loops), "case {case} is fine: {loops:?}");
                good += !got as usize;
            }
        }
        assert!(good > 5000 && bad > 5000, "{good} {bad}");
    }

    /// Whether a hole lies in another one, or runs the wrong way round.
    fn inside_out(loops: &[Vec<Vec2>]) -> bool {
        let area = |l: &[Vec2]| (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum::<f64>();
        let holds = |l: &[Vec2], p: Vec2| {
            let up = |i: usize| {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                (a.y > p.y) != (b.y > p.y) && (orient2d(a, b, p) > 0.0) == (b.y > a.y)
            };
            (0..l.len()).filter(|&i| up(i)).count() % 2 == 1
        };
        let holes = &loops[1..];
        holes.iter().any(|h| area(h) >= 0.0)
            || (0..holes.len()).any(|i| (0..holes.len()).any(|j| i != j && holds(&holes[i], holes[j][0])))
    }

    #[test]
    fn crossing_loops_are_reported() {
        let sq = |x: f64, y: f64, s: f64| {
            vec![
                vec2(x, y),
                vec2(x + s, y),
                vec2(x + s, y + s),
                vec2(x, y + s),
            ]
        };
        let mut hole = sq(3.0, 1.0, 2.0);
        hole.reverse();
        assert!(run(&[sq(0.0, 0.0, 4.0), hole]).is_err());
        assert!(
            run(&[vec![
                vec2(0.0, 0.0),
                vec2(1.0, 1.0),
                vec2(1.0, 0.0),
                vec2(0.0, 1.0)
            ]])
            .is_err()
        );
        let bad = vec2(f64::NAN, 0.0);
        let _ = run(&[vec![vec2(0.0, 0.0), bad, vec2(1.0, 1.0)]]);
    }
}
