//! Sketches of loose curves, their regions, and offsets and booleans of profiles.

use crate::args::*;
use crate::fail::{Answer, Fail, bad, call};
use crate::object::{HwProfile, HwRegions};
use crate::types::*;
use heartwood::math::vec::vec2;
use heartwood::math::{Vec2, atan2};
use heartwood::sketch::{
    CORNER, Combine, Corners, OffsetOptions, Options, Place, Sketch, combine, offset_with,
};
use heartwood::sweep::{Profile, Segment, Shape, Turn};

/// What `hw_profile_offset` uses when the caller gives no tolerance.
const TOLERANCE: f64 = 0.1 * heartwood::TOL;

#[unsafe(no_mangle)]
pub extern "C" fn hw_sketch_regions(
    f: In<HwFrame>,
    curves: List<HwCurve2>,
    count: usize,
    report: f64,
    close: f64,
    out: OutHandle<HwRegions>,
) -> HwStatus {
    make(out, || {
        let mut sketch = Sketch::on(frame(f)?);
        // SAFETY: the header asks for `count` curves.
        for (i, c) in unsafe { curves.slice(count, "the array of curves")? }.iter().enumerate() {
            add(&mut sketch, c)
                .map_err(|e| Fail::new(e.status, format_args!("curve {i}: {}", e.text)))?;
        }
        let options = Options {
            report: tolerance(report, "the size of gaps to report")?,
            close: tolerance(close, "the size of gaps to close")?,
        };
        Ok(sketch.regions_with(&options)?)
    })
}

fn add(sketch: &mut Sketch, s: &HwCurve2) -> Answer {
    let turn = match s.turn {
        HW_COUNTERCLOCKWISE => Turn::Left,
        HW_CLOCKWISE => Turn::Right,
        t => return bad(format_args!("the unknown direction {t}")),
    };
    let points = || -> Answer<Vec<Vec2>> {
        // SAFETY: the header asks for `count` points in curves of these kinds.
        let points = unsafe { s.points.slice(s.count, "the array of points")? };
        let one = |p: &HwVec2| Ok(vec2(number(p.x, "a point")?, number(p.y, "a point")?));
        points.iter().map(one).collect()
    };
    for x in s.v {
        number(x, "a number")?;
    }
    let [a, b, c, d, e, f, g] = s.v;
    match s.kind {
        HW_SKETCH_LINE => sketch.line((a, b), (c, d)),
        HW_SKETCH_ARC_THROUGH => sketch.arc_through((a, b), (c, d), (e, f)),
        HW_SKETCH_ARC_AROUND => sketch.arc_around((a, b), (c, d), (e, f), turn),
        HW_SKETCH_CIRCLE => sketch.circle((a, b), c),
        HW_SKETCH_ELLIPSE => sketch.ellipse((a, b), (c, d), e),
        HW_SKETCH_ELLIPSE_ARC => sketch.ellipse_arc((a, b), (c, d), e, (f, g)),
        HW_SKETCH_SPLINE => sketch.spline(&points()?),
        HW_SKETCH_CLOSED_SPLINE => sketch.closed_spline(&points()?),
        HW_SKETCH_BEZIER => sketch.bezier(&points()?),
        k => return bad(format_args!("the unknown kind {k}")),
    };
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_count(regions: Handle<HwRegions>, out: Out<usize>) -> HwStatus {
    call(|| out.set(regions.get("the regions")?.len(), "the place for the count"))
}

fn known(count: usize, region: u32) -> Answer<usize> {
    if (region as usize) < count {
        return Ok(region as usize);
    }
    let text = format_args!("there is no region {region}, only {count} of them, counted from 0");
    Err(Fail::new(HW_ERROR_NOT_FOUND, text))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_area(
    regions: Handle<HwRegions>,
    region: u32,
    out: Out<f64>,
) -> HwStatus {
    call(|| {
        let r = regions.get("the regions")?;
        out.set(r.area(known(r.len(), region)?), "the place for the area")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_at(
    regions: Handle<HwRegions>,
    x: f64,
    y: f64,
    region: Out<u32>,
    piece: Out<u32>,
) -> HwStatus {
    call(|| {
        let r = regions.get("the regions")?;
        region.ready("the place for the region")?;
        let at = r.at((number(x, "x")?, number(y, "y")?));
        let (a, b) = match at {
            Place::Region(i) => (i as u32, HW_NONE),
            Place::Piece(i) => (HW_NONE, i as u32),
            Place::Outside => (HW_NONE, HW_NONE),
        };
        region.set(a, "the place for the region")?;
        piece.offer(b, "the place for the piece")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_profile(
    regions: Handle<HwRegions>,
    which: List<u32>,
    count: usize,
    out: OutHandle<HwProfile>,
) -> HwStatus {
    make(out, || {
        let r = regions.get("the regions")?;
        // SAFETY: the header asks for `count` numbers.
        let which = unsafe { which.slice(count, "the array of regions")? };
        if which.is_empty() {
            return bad("no region is named");
        }
        let which = which.iter().map(|&i| known(r.len(), i)).collect::<Answer<Vec<_>>>()?;
        Ok(r.join(&which)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_pieces(
    regions: Handle<HwRegions>,
    out: OutList<HwPiece>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let r = regions.get("the regions")?;
        let flat = |p: Vec2| HwVec2 { x: p.x, y: p.y };
        let side = |s: Option<usize>| s.map_or(HW_NONE, |i| i as u32);
        let rows = r.pieces().enumerate().flat_map(|(i, p)| {
            let one = HwPiece {
                piece: i as u32,
                curve: 0,
                forward: 0,
                loose: p.loose as i32,
                left: side(p.left),
                right: side(p.right),
                points: p.ends,
                start: flat(p.segment.a),
                end: flat(p.segment.b),
            };
            p.from.iter().map(move |s| HwPiece { curve: s.curve, forward: s.forward as i32, ..one })
        });
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, rows) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_gaps(
    regions: Handle<HwRegions>,
    out: OutList<HwGap>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let r = regions.get("the regions")?;
        let flat = |p: Vec2| HwVec2 { x: p.x, y: p.y };
        let rows = r.gaps().iter().map(|g| HwGap {
            curve: g.curve,
            at_start: g.at_start as i32,
            other: g.other,
            closed: g.closed as i32,
            other_end: g.other_end.map_or(-1, |start| !start as i32),
            unused: 0,
            from: flat(g.from),
            to: flat(g.to),
            size: g.size,
        });
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, rows) }
    })
}

/// A segment with its shape, as numbers that would draw it.
fn told(s: &Segment, wire: u32, hole: bool) -> HwSegment {
    let flat = |p: Vec2| HwVec2 { x: p.x, y: p.y };
    let (a, b) = (s.a, s.b);
    let way = |sweep: f64| if sweep < 0.0 { HW_CLOCKWISE } else { HW_COUNTERCLOCKWISE };
    let (kind, turn, v) = match s.shape {
        Shape::Line => (HW_SKETCH_LINE, 0, [a.x, a.y, b.x, b.y, 0.0, 0.0, 0.0]),
        Shape::Arc { c, r, sweep } if a == b => {
            (HW_SKETCH_CIRCLE, way(sweep), [c.x, c.y, r, 0.0, 0.0, 0.0, 0.0])
        }
        Shape::Arc { c, sweep, .. } => {
            (HW_SKETCH_ARC_AROUND, way(sweep), [c.x, c.y, a.x, a.y, b.x, b.y, 0.0])
        }
        Shape::Ellipse { c, u, a, b, from, sweep } => {
            let tilt = atan2(u.y, u.x);
            (HW_SKETCH_ELLIPSE_ARC, way(sweep), [c.x, c.y, a, b, tilt, from, from + sweep])
        }
        Shape::Spline(_) => (HW_SKETCH_NURBS, 0, [0.0; 7]),
    };
    HwSegment {
        kind,
        turn,
        wire,
        hole: hole as i32,
        curve: s.id.wire,
        segment: s.id.segment & !CORNER,
        corner: (s.id.segment & CORNER != 0) as i32,
        unused: 0,
        start: flat(a),
        end: flat(b),
        v,
    }
}

/// The numbers of a free-form segment.
fn nurbs(s: &Segment) -> Answer<Vec<f64>> {
    let Shape::Spline(c) = &s.shape else {
        return Err(Fail::new(HW_ERROR_NOT_FOUND, "the segment is no free-form curve"));
    };
    let points = c.control_points();
    let mut out = vec![c.degree() as f64, points.len() as f64];
    out.extend(c.knots());
    out.extend(points.iter().flat_map(|h| [h[0] / h[3], h[1] / h[3], h[3]]));
    Ok(out)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_segments(
    regions: Handle<HwRegions>,
    out: OutList<HwSegment>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let r = regions.get("the regions")?;
        let rows = r.pieces().map(|p| told(p.segment, HW_NONE, false));
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, rows) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_regions_nurbs(
    regions: Handle<HwRegions>,
    piece: u32,
    out: OutList<f64>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let r = regions.get("the regions")?;
        let Some(p) = r.pieces().nth(piece as usize) else {
            return Err(Fail::new(HW_ERROR_NOT_FOUND, format_args!("there is no piece {piece}")));
        };
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, nurbs(p.segment)?) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile_segments(
    profile: Handle<HwProfile>,
    out: OutList<HwSegment>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let p = profile.get("the profile")?;
        let rows = p
            .wires()
            .enumerate()
            .flat_map(|(i, (segs, hole))| segs.iter().map(move |s| told(s, i as u32, hole)));
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, rows) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile_nurbs(
    profile: Handle<HwProfile>,
    segment: u32,
    out: OutList<f64>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let p = profile.get("the profile")?;
        let Some(s) = p.wires().flat_map(|w| w.0).nth(segment as usize) else {
            let text = format_args!("there is no segment {segment}");
            return Err(Fail::new(HW_ERROR_NOT_FOUND, text));
        };
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, nurbs(s)?) }
    })
}

/// Writes a profile, or a null pointer when there is none.
fn maybe(out: OutHandle<HwProfile>, work: impl FnOnce() -> Answer<Option<Profile>>) -> HwStatus {
    call(|| {
        out.clear()?;
        match work()? {
            Some(p) => out.put(p),
            None => Ok(()),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile_offset(
    profile: Handle<HwProfile>,
    distance: f64,
    sharp: f64,
    exact: f64,
    out: OutHandle<HwProfile>,
) -> HwStatus {
    maybe(out, || {
        let p = profile.get("the profile")?;
        let limit = tolerance(sharp, "the limit of sharp corners")?;
        let exact = tolerance(exact, "the tolerance")?;
        let options = OffsetOptions {
            corners: if limit == 0.0 { Corners::Round } else { Corners::Sharp { limit } },
            tolerance: if exact == 0.0 { TOLERANCE } else { exact },
        };
        Ok(offset_with(&p, number(distance, "the distance")?, &options)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile_boolean(
    a: Handle<HwProfile>,
    b: Handle<HwProfile>,
    operation: i32,
    out: OutHandle<HwProfile>,
) -> HwStatus {
    maybe(out, || {
        let how = match operation {
            HW_UNION => Combine::Union,
            HW_SUBTRACT => Combine::Subtract,
            HW_INTERSECT => Combine::Intersect,
            x => return bad(format_args!("{x} is not an operation")),
        };
        Ok(combine(&*a.get("the first profile")?, &*b.get("the second profile")?, how)?)
    })
}
