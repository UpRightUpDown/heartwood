//! Bodies as visible and hidden lines in a plane.

use crate::args::*;
use crate::body::similarity;
use crate::fail::{Answer, Fail, bad, call};
use crate::file::BytesObject;
use crate::object::{HwBody, HwBytes, HwPicture};
use crate::types::*;
use heartwood::Placed;
use heartwood::math::{Transform, Vec2, atan2};
use heartwood::view::{self, Drawing, From, Kind, Line, Options, Shape, View};

pub struct PictureObject {
    drawing: Drawing,
    tolerance: f64,
}

impl PictureObject {
    fn line(&self, i: usize) -> Answer<&Line> {
        self.drawing.lines.get(i).ok_or_else(|| {
            let n = self.drawing.lines.len();
            Fail::new(HW_ERROR_NOT_FOUND, format_args!("there is no line {i}, only {n}"))
        })
    }
}

fn options(o: In<HwViewOptions>) -> Answer<(View, Options)> {
    let Some(o) = o.maybe("the options of the view")? else {
        return Ok((View::ISO, Options::default()));
    };
    let direction = direction(o.direction, "the direction of view")?;
    let up = point(o.up, "the direction upwards")?;
    let tolerance = size(o.tolerance, "the tolerance of the picture")?;
    let options = Options { tolerance, hidden: o.no_hidden == 0, smooth: o.no_smooth == 0 };
    Ok((View { direction, up }, options))
}

fn vec2(p: Vec2) -> HwVec2 {
    HwVec2 { x: p.x, y: p.y }
}

fn line(l: &Line) -> HwPictureLine {
    let (on, id) = match l.from {
        From::Edge(e) => (HW_EDGE, e.0),
        From::Face(f) => (HW_FACE, f.0),
    };
    let zero = HwVec2 { x: 0.0, y: 0.0 };
    let mut out = HwPictureLine {
        shape: HW_LINE,
        kind: match l.kind {
            Kind::Sharp => HW_SHARP,
            Kind::Outline => HW_OUTLINE,
            Kind::Smooth => HW_SMOOTH,
        },
        visible: l.visible as i32,
        body: l.body as u32,
        on,
        id,
        start: vec2(l.shape.at(0.0)),
        end: vec2(l.shape.at(1.0)),
        center: zero,
        radius: 0.0,
        minor_radius: 0.0,
        tilt: 0.0,
        angle: 0.0,
        turn: 0.0,
    };
    match &l.shape {
        Shape::Segment { .. } => {}
        Shape::Arc { center, radius, a0, a1 } => {
            (out.shape, out.center) = (HW_CIRCLE, vec2(*center));
            (out.radius, out.minor_radius) = (*radius, *radius);
            (out.angle, out.turn) = (*a0, a1 - a0);
        }
        Shape::Ellipse { center, major, ratio, a0, a1 } => {
            (out.shape, out.center) = (HW_ELLIPSE, vec2(*center));
            (out.radius, out.minor_radius) = (major.norm(), major.norm() * ratio);
            out.tilt = atan2(major.y, major.x);
            (out.angle, out.turn) = (*a0, a1 - a0);
        }
        Shape::Spline(_) => out.shape = HW_NURBS_CURVE,
        Shape::Points(_) => out.shape = HW_INTERSECTION,
    }
    out
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_draw(
    list: List<Handle<HwBody>>,
    places: List<HwTransform>,
    count: usize,
    opt: In<HwViewOptions>,
    out: OutHandle<HwPicture>,
) -> HwStatus {
    make(out, || {
        // SAFETY: the header asks for `count` bodies.
        let list = unsafe { list.slice(count, "the array of bodies")? };
        // SAFETY: and for as many places, or none.
        let places =
            unsafe { places.slice(if places.is_null() { 0 } else { count }, "the places")? };
        let (view, opt) = options(opt)?;
        let mut bodies = Vec::with_capacity(count);
        for (i, b) in list.iter().enumerate() {
            let at = places.get(i).map_or(Ok(Transform::IDENTITY), |t| similarity(t.m))?;
            bodies.push(Placed::new(b.get("a body")?, at));
        }
        let drawing = view::draw(&bodies, &view, &opt)?;
        Ok(PictureObject { drawing, tolerance: opt.tolerance })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_picture_lines(
    picture: Handle<HwPicture>,
    out: OutList<HwPictureLine>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let p = picture.get("the picture")?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, p.drawing.lines.iter().map(line)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_picture_points(
    picture: Handle<HwPicture>,
    index: usize,
    points: OutList<HwVec2>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        count.ready("the place for the count")?;
        let p = picture.get("the picture")?;
        let mut all = Vec::new();
        p.line(index)?.shape.outline(p.tolerance, &mut |q| all.push(vec2(q)));
        // SAFETY: the header asks for `capacity` entries.
        unsafe { points.fill(capacity, count, all) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_picture_bytes(
    picture: Handle<HwPicture>,
    format: i32,
    out: OutHandle<HwBytes>,
) -> HwStatus {
    make(out, || {
        let p = picture.get("the picture")?;
        let text = match format {
            HW_PICTURE_SVG => view::svg(&p.drawing),
            HW_PICTURE_DXF => view::dxf(&p.drawing, p.tolerance),
            _ => return bad(format_args!("there is no format {format} for pictures")),
        };
        Ok(BytesObject::new(text.into_bytes()))
    })
}
