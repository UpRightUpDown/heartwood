//! Places where the surfaces touch.
//!
//! Where the normals of both surfaces are parallel, no pair of cells can be
//! settled. Seen along the normal, the gap between the surfaces is close to a
//! quadratic function there. Its two principal directions decide:
//!
//! * The gap changes in both directions: the surfaces touch in one point.
//!   When it rises in one and falls in the other, two branches cross there.
//! * It stays within tolerance along one direction: the surfaces touch along a
//!   curve.
//! * It stays within tolerance in both: they coincide.
//!
//! A touching point gets a zone, a box that is left out of the search.

use super::cells::{Fail, Pair, Tracer, Zone};
use super::other::Against;
use crate::geom::Surface;
use crate::math::{Point, Vec3};

/// How the surfaces lie to each other where their normals nearly agree.
#[derive(Clone, Copy, Debug)]
struct Gap {
    /// Signed distance of the first surface from the second.
    height: f64,
    /// First derivatives of the first surface, and the normal of the second.
    d: [Vec3; 2],
    p: Point,
    /// Principal directions as steps in `u` and `v` of unit length in space.
    /// The first is the one in which the gap bends more.
    way: [[f64; 2]; 2],
    /// Slope and second derivative of the gap along each.
    slope: [f64; 2],
    bend: [f64; 2],
    /// Largest curvature of either surface.
    curved: f64,
    /// How far the place lies outside either surface.
    past: f64,
}

/// How far contact goes on around a place where the gap does not bend.
#[derive(PartialEq)]
enum Spread {
    /// The gap opens.
    Opens,
    /// The surfaces end here.
    Point,
    Curve,
    Area,
}

/// Eigenvalues of `[a b; b c]`, the larger by size first, and the eigenvector
/// of that one.
fn principal(a: f64, b: f64, c: f64) -> ([f64; 2], [f64; 2]) {
    let (mid, half) = (0.5 * (a + c), 0.5 * (a - c));
    let r = (half * half + b * b).sqrt();
    // The vector for `mid + r`, from the longer of two equal forms.
    let (x, y) = if half >= 0.0 { (half + r, b) } else { (b, r - half) };
    let l = (x * x + y * y).sqrt();
    let v = if l > 0.0 { [x / l, y / l] } else { [1.0, 0.0] };
    if mid >= 0.0 { ([mid + r, mid - r], v) } else { ([mid - r, mid + r], [-v[1], v[0]]) }
}

impl Tracer<'_> {
    /// Measures the gap at parameters `u` and `v` of the first surface. The
    /// other two parameters are a guess for the foot on the second one and are
    /// corrected.
    fn gap(&mut self, at: &mut [f64; 4]) -> Option<Gap> {
        let (a, past) = self.a.d2(at[0], at[1])?;
        let own = a.du.cross(a.dv).try_unit()?;
        let (height, n, h, curved, past) = match &mut self.b {
            Against::Smooth(b) => {
                let (f, n) = b.s.near(a.p);
                let second = |x: Vec3, y: Vec3| b.second(a.p, n, x, y);
                let h = [
                    n.dot(a.duu) + second(a.du, a.du),
                    n.dot(a.duv) + second(a.du, a.dv),
                    n.dot(a.dvv) + second(a.dv, a.dv),
                ];
                (f, n, h, b.s.max_curvature(a.p), past)
            }
            Against::Patches(b) => {
                let (mut s, mut out) = b.d2(at[2], at[3])?;
                let mut inv = [0.0; 3];
                for _ in 0..12 {
                    let r = a.p - s.p;
                    let (e, f, g) = (s.du.norm2(), s.du.dot(s.dv), s.dv.norm2());
                    let det = e * g - f * f;
                    if !(det > 1e-14 * e * g) {
                        return None;
                    }
                    inv = [g / det, -f / det, e / det];
                    let (x, y) = (r.dot(s.du), r.dot(s.dv));
                    let (dx, dy) = (inv[0] * x + inv[1] * y, inv[1] * x + inv[2] * y);
                    let step = (s.du * dx + s.dv * dy).norm();
                    if step <= 1e-3 * self.tol {
                        break;
                    }
                    (at[2], at[3]) = (at[2] + dx, at[3] + dy);
                    (s, out) = b.d2(at[2], at[3])?;
                }
                let n = s.du.cross(s.dv).try_unit()?;
                // Steps on the second surface that go with those on the first.
                let foot = |d: Vec3| {
                    let (x, y) = (d.dot(s.du), d.dot(s.dv));
                    [inv[0] * x + inv[1] * y, inv[1] * x + inv[2] * y]
                };
                let (c, d) = (foot(a.du), foot(a.dv));
                let own = [n.dot(s.duu), n.dot(s.duv), n.dot(s.dvv)];
                let form = |x: [f64; 2], y: [f64; 2]| {
                    own[0] * x[0] * y[0]
                        + own[1] * (x[0] * y[1] + x[1] * y[0])
                        + own[2] * x[1] * y[1]
                };
                let h = [
                    n.dot(a.duu) - form(c, c),
                    n.dot(a.duv) - form(c, d),
                    n.dot(a.dvv) - form(d, d),
                ];
                (n.dot(a.p - s.p), n, h, curvature(s.du, s.dv, own), past.max(out))
            }
        };
        // Steps of unit length along `du` and across it.
        let l = a.du.norm();
        let e1 = a.du / l;
        let e2 = own.cross(e1);
        let (x, y) = (a.dv.dot(e1), a.dv.dot(e2));
        let steps = [[1.0 / l, 0.0], [-x / (y * l), 1.0 / y]];
        let form = |s: [f64; 2], t: [f64; 2]| {
            h[0] * s[0] * t[0] + h[1] * (s[0] * t[1] + s[1] * t[0]) + h[2] * s[1] * t[1]
        };
        let (bend, v) =
            principal(form(steps[0], steps[0]), form(steps[0], steps[1]), form(steps[1], steps[1]));
        let to = |v: [f64; 2]| {
            [v[0] * steps[0][0] + v[1] * steps[1][0], v[0] * steps[0][1] + v[1] * steps[1][1]]
        };
        let way = [to(v), to([-v[1], v[0]])];
        let slope = way.map(|w| n.dot(a.du * w[0] + a.dv * w[1]));
        let own_bend = [own.dot(a.duu), own.dot(a.duv), own.dot(a.dvv)];
        Some(Gap {
            height,
            d: [a.du, a.dv],
            p: a.p,
            way,
            slope,
            bend,
            curved: curved.max(curvature(a.du, a.dv, own_bend)),
            past,
        })
    }

    /// Looks for a place near an open pair where the surfaces touch within
    /// tolerance. Returns whether a zone was added.
    pub fn touch(&mut self, c: &Pair) -> Result<bool, Fail> {
        let own = &self.a.patches[c.a.patch as usize];
        let param = |r: (f64, f64), x: f64| r.0 + (r.1 - r.0) * x;
        let mut at = [param(own.range[0], c.a.mid[0]), param(own.range[1], c.a.mid[1]), 0.0, 0.0];
        let mut size = own.size[0].max(own.size[1]);
        let mut reach = c.a.radius();
        if let Against::Patches(b) = &self.b {
            let other = &b.patches[c.b.patch as usize];
            at[2] = param(other.range[0], c.b.mid[0]);
            at[3] = param(other.range[1], c.b.mid[1]);
            size = size.min(other.size[0].max(other.size[1]));
            reach += c.b.radius();
        }
        let mut last = None;
        for _ in 0..12 {
            let Some(g) = self.gap(&mut at) else { return Ok(false) };
            let l = stretch(&g, size);
            let flat = 2.0 * self.tol / (l * l);
            let mut step = [0.0; 2];
            let mut len = 0.0;
            for k in 0..2 {
                if g.bend[k].abs() > flat {
                    let s = -g.slope[k] / g.bend[k];
                    len += s * s;
                    step = [step[0] + s * g.way[k][0], step[1] + s * g.way[k][1]];
                }
            }
            let len = len.sqrt();
            if !(len <= 3.0 * reach) || g.p.dist(c.a.p) > 4.0 * reach {
                return Ok(false);
            }
            last = Some((g, l, flat));
            if len <= 1e-3 * self.tol {
                break;
            }
            last = None;
            at = [at[0] + step[0], at[1] + step[1], at[2], at[3]];
        }
        let Some((g, l, flat)) = last else { return Ok(false) };
        if g.past.max(g.height.abs()) > self.tol || !self.region.grow(self.tol).contains(g.p) {
            return Ok(false);
        }
        let open = g.bend.map(|b| b.abs() <= flat);
        if !open[0] && !open[1] {
            let crossing = g.bend[0] * g.bend[1] < 0.0;
            // The box must hold everything within tolerance.
            let least = 3.0 * (2.0 * g.height.abs() / g.bend[1].abs()).sqrt();
            let want = if crossing { Want::Four } else { Want::None };
            return self.add_zone(at, &g, size, least, want);
        }
        let spread = if open[0] {
            self.spread(&at, &g, l)
        } else if self.stays(&at, &g, l) {
            Spread::Curve
        } else {
            Spread::Opens
        };
        match spread {
            Spread::Area => Err(Fail::Area(g.p)),
            Spread::Curve => Err(Fail::Along(g.p)),
            Spread::Point => self.add_zone(at, &g, size, 0.0, Want::None),
            // The gap opens with a higher power of the distance.
            Spread::Opens if (0..2).all(|k| !open[k] || (g.slope[k] * l).abs() < self.tol) => {
                self.add_zone(at, &g, size, 0.0, Want::Any)
            }
            Spread::Opens => Ok(false),
        }
    }

    /// Whether the surfaces stay within tolerance on the way of length `l`
    /// along the second principal direction, on every side where both go on.
    fn stays(&mut self, at: &[f64; 4], g: &Gap, l: f64) -> bool {
        let mut seen = false;
        for s in [-1.0, -0.5, 0.5, 1.0] {
            let step = g.way[1].map(|w| w * s * l);
            let mut q = [at[0] + step[0], at[1] + step[1], at[2], at[3]];
            let Some(mut o) = self.gap(&mut q) else { continue };
            // The bottom of the gap may lie a little to the side.
            for _ in 0..4 {
                let m = -o.slope[0] / o.bend[0];
                if !(m.abs() <= 0.5 * l) || m.abs() <= 1e-2 * self.tol {
                    break;
                }
                q = [q[0] + m * o.way[0][0], q[1] + m * o.way[0][1], q[2], q[3]];
                match self.gap(&mut q) {
                    Some(next) => o = next,
                    None => break,
                }
            }
            if o.past > self.tol {
                continue;
            }
            if o.height.abs() > self.tol {
                return false;
            }
            seen = true;
        }
        seen
    }

    /// Looks around a place where the gap does not bend in any direction.
    fn spread(&mut self, at: &[f64; 4], g: &Gap, l: f64) -> Spread {
        const W: f64 = std::f64::consts::FRAC_1_SQRT_2;
        const ROUND: [[f64; 2]; 8] =
            [[1.0, 0.0], [W, W], [0.0, 1.0], [-W, W], [-1.0, 0.0], [-W, -W], [0.0, -1.0], [W, -W]];
        let mut look = |step: [f64; 2]| {
            let mut q = [at[0] + step[0], at[1] + step[1], at[2], at[3]];
            let o = self.gap(&mut q).filter(|o| o.past <= self.tol)?;
            // Next to a pole steps in the parameters lead somewhere else.
            let far = o.p.dist(g.p);
            Some(o.height.abs() <= self.tol && far > 0.3 * l && far < 2.0 * l)
        };
        let mut seen = [false; 8];
        for (k, [x, y]) in ROUND.into_iter().enumerate() {
            for r in [0.5 * l, l] {
                let step = [0, 1].map(|i: usize| r * (x * g.way[0][i] + y * g.way[1][i]));
                match look(step) {
                    Some(true) => seen[k] = true,
                    Some(false) => return Spread::Opens,
                    None => {}
                }
            }
        }
        if (0..8).any(|k| seen[k] && seen[(k + 1) % 8]) {
            return Spread::Area;
        }
        // Surfaces that go on into each other share only their edge.
        for k in 0..2 {
            for s in [-l, -0.5 * l, 0.5 * l, l] {
                let mut step = [0.0; 2];
                step[k] = s / g.d[k].norm().max(1e-300);
                match look(step) {
                    Some(true) => return Spread::Curve,
                    Some(false) => return Spread::Opens,
                    None => {}
                }
            }
        }
        if seen.contains(&true) { Spread::Curve } else { Spread::Point }
    }

    /// Puts a box around a touching point. Its size is the largest one that
    /// holds nothing but what belongs to that point.
    fn add_zone(
        &mut self,
        at: [f64; 4],
        g: &Gap,
        size: f64,
        least: f64,
        want: Want,
    ) -> Result<bool, Fail> {
        if self.zones.iter().any(|z| z.p.dist(g.p) <= 10.0 * self.tol) {
            return Ok(false);
        }
        let mut r = (self.zone_size / g.curved.max(1e-12)).min(0.15 * size).max(least);
        for _ in 0..16 {
            if let Some(mut z) = self.zone_box(&at, g, r) {
                let clear = self.zones.iter().all(|o| !self.collide(&z, o));
                if clear && self.steady(&at, g, r, want) {
                    let n = self.around_zone(&z)?.len();
                    let clipped = (0..2).any(|k| {
                        self.a.is_border(k, z.lo[k]) || self.a.is_border(k, z.lo[k] + z.size[k])
                    });
                    let good = match want {
                        Want::Four => n == 4 || (clipped && n > 0 && n < 4),
                        Want::Two => n == 2 || n == 0 || (clipped && n == 1),
                        Want::None => n == 0,
                        Want::Any => true,
                    };
                    if good {
                        z.crossing = n > 0;
                        self.zones.push(z);
                        return Ok(true);
                    }
                }
            }
            r *= 0.5;
            if r < least {
                break;
            }
        }
        Ok(false)
    }

    fn zone_box(&self, at: &[f64; 4], g: &Gap, r: f64) -> Option<Zone> {
        let mut z = Zone {
            lo: [0.0; 2],
            size: [0.0; 2],
            other: [(0.0, 0.0); 2],
            at: *at,
            p: g.p,
            crossing: false,
        };
        // Half the box as steps in the parameters.
        let mut wide = [0.0f64; 2];
        for k in 0..2 {
            let (i, x) = self.a.place(k, at[k])?;
            let breaks = if k == 0 { self.a.s.breaks().0 } else { self.a.s.breaks().1 };
            let span = breaks[i + 1] - breaks[i];
            let part = (r / (g.d[k].norm() * span).max(1e-300)).min(0.25);
            let mut h = 0.25;
            while h > part && h > 1e-12 {
                h *= 0.5;
            }
            let n = self.a.spans[k] as f64;
            let c = ((i as f64 + x) / h).round();
            let mut lo = (c - 1.0) * h;
            if self.a.closed[k] {
                lo = lo.rem_euclid(n);
            } else {
                lo = lo.clamp(0.0, n - 2.0 * h);
            }
            (z.lo[k], z.size[k]) = (lo, 2.0 * h);
            // The next span may be longer than this one.
            let near = [i.saturating_sub(1), i, (i + 1).min(self.a.spans[k] - 1)];
            let most = near.iter().fold(0.0f64, |m, &j| m.max(breaks[j + 1] - breaks[j]));
            wide[k] = 1.6 * h * most;
        }
        if let Against::Patches(b) = &self.b {
            let foot = self.b_steps(at, g)?;
            for k in 0..2 {
                let w = 1.6 * (foot[0][k].abs() * wide[0] + foot[1][k].abs() * wide[1]);
                // Positions of the ends, unwrapped around the middle.
                let (i, x) = b.place(k, at[k + 2])?;
                let mid = i as f64 + x;
                let n = b.spans[k] as f64;
                let end = |t: f64, side: f64| match b.place(k, t) {
                    Some((i, x)) => {
                        let y = i as f64 + x;
                        if b.closed[k] && (y - mid) * side < 0.0 { y + side * n } else { y }
                    }
                    None => mid + side * n,
                };
                z.other[k] = (end(at[k + 2] - w, -1.0), end(at[k + 2] + w, 1.0));
            }
        }
        Some(z)
    }

    /// Steps on the second surface for a unit of `u` and of `v` on the first.
    fn b_steps(&self, at: &[f64; 4], g: &Gap) -> Option<[[f64; 2]; 2]> {
        let Against::Patches(b) = &self.b else { return None };
        let (_, du, dv) = b.s.d1(at[2], at[3]);
        let (e, f, h) = (du.norm2(), du.dot(dv), dv.norm2());
        let det = e * h - f * f;
        (det > 0.0).then(|| {
            g.d.map(|d| {
                let (x, y) = (d.dot(du), d.dot(dv));
                [(h * x - f * y) / det, (e * y - f * x) / det]
            })
        })
    }

    fn collide(&self, a: &Zone, b: &Zone) -> bool {
        (0..2).all(|k| {
            let n = self.a.spans[k] as f64;
            let hit =
                |s: f64| a.lo[k] + s < b.lo[k] + b.size[k] && b.lo[k] < a.lo[k] + a.size[k] + s;
            hit(0.0) || (self.a.closed[k] && (hit(n) || hit(-n)))
        }) && match &self.b {
            Against::Patches(s) => (0..2).all(|k| {
                let n = s.spans[k] as f64;
                let (x, y) = (a.other[k], b.other[k]);
                let hit = |s: f64| x.0 + s <= y.1 && y.0 <= x.1 + s;
                hit(0.0) || (s.closed[k] && (hit(n) || hit(-n)))
            }),
            Against::Smooth(_) => true,
        }
    }

    /// Whether the gap keeps its shape within `r`: a saddle or a bowl all over
    /// has no second touching point.
    fn steady(&mut self, at: &[f64; 4], g: &Gap, r: f64, want: Want) -> bool {
        if matches!(want, Want::Any | Want::Two) {
            return true;
        }
        let det = g.bend[0] * g.bend[1];
        for (x, y) in [
            (1.0, 1.0),
            (1.0, 0.0),
            (1.0, -1.0),
            (0.0, -1.0),
            (-1.0, -1.0),
            (-1.0, 0.0),
            (-1.0, 1.0),
            (0.0, 1.0),
        ] {
            let step = [0, 1].map(|k: usize| (x * g.way[0][k] + y * g.way[1][k]) * r);
            let mut q = [at[0] + step[0], at[1] + step[1], at[2], at[3]];
            // Outside the domain there is nothing to check.
            if let Some(o) = self.gap(&mut q)
                && o.past <= self.tol
                && !(o.bend[0] * o.bend[1] * det.signum() > 0.2 * det.abs())
            {
                return false;
            }
        }
        true
    }

    /// Puts zones around the points of an analytic surface that have no
    /// normal, when the other surface runs through them.
    pub fn tips(&mut self) -> Result<(), Fail> {
        let Against::Smooth(b) = &self.b else { return Ok(()) };
        let mut tips: Vec<Point> = Vec::new();
        match &b.s {
            Surface::Cone { .. } => tips.extend(b.s.apex()),
            Surface::Torus { f, major, minor } if major <= minor => {
                let h = (minor * minor - major * major).max(0.0).sqrt();
                tips.extend([f.o + f.z * h, f.o - f.z * h]);
            }
            _ => {}
        }
        for tip in tips {
            if !self.region.grow(self.tol).contains(tip) {
                continue;
            }
            let world = tip + self.a.origin();
            if !self.a.s.bounds().grow(self.tol).contains(world) {
                continue;
            }
            let uv = self.a.s.project(world, None);
            let Some((d, _)) = self.a.d2(uv.x, uv.y) else { continue };
            if d.p.dist(tip) > self.tol {
                continue;
            }
            let Some(n) = d.du.cross(d.dv).try_unit() else { continue };
            let own = [n.dot(d.duu), n.dot(d.duv), n.dot(d.dvv)];
            let g = Gap {
                height: 0.0,
                d: [d.du, d.dv],
                p: d.p,
                way: [[0.0; 2]; 2],
                slope: [0.0; 2],
                bend: [0.0; 2],
                curved: curvature(d.du, d.dv, own),
                past: 0.0,
            };
            let size = self.a.s.bounds().diagonal();
            self.add_zone([uv.x, uv.y, 0.0, 0.0], &g, size, 0.0, Want::Two)?;
        }
        Ok(())
    }
}

/// How many knots the border of a zone should have.
#[derive(Clone, Copy, Debug)]
enum Want {
    /// Two branches cross.
    Four,
    /// The tip of a cone: one branch with a kink, or nothing.
    Two,
    None,
    Any,
}

/// The way along which contact counts as a curve and no longer as a point.
fn stretch(g: &Gap, size: f64) -> f64 {
    (0.05 / g.curved.max(1e-300)).min(0.1 * size)
}

/// Largest curvature of a surface from its derivatives and the parts of the
/// second derivatives along the normal.
fn curvature(du: Vec3, dv: Vec3, h: [f64; 3]) -> f64 {
    let l = du.norm();
    let e1 = du / l;
    let x = dv.dot(e1);
    let y = (dv - e1 * x).norm();
    let a = h[0] / (l * l);
    let b = (h[1] / l - a * x) / y;
    let c = (h[2] - 2.0 * h[1] / l * x + a * x * x) / (y * y);
    principal(a, b, c).0[0].abs()
}
