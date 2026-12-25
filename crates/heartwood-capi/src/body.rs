//! Bodies, booleans and transforms.

use crate::args::*;
use crate::fail::{Answer, Fail, bad, call};
use crate::object::{HwBody, HwBytes, HwReport};
use crate::types::*;
use heartwood::TOL;
use heartwood::boolean::{self, Op};
use heartwood::math::vec::vec3;
use heartwood::math::{Aabb, Transform, Vec3};
use heartwood::primitives;
use heartwood::sweep::{Profile, extrude_between};
use heartwood::{Body, Placed};
use heartwood_io::{Number, effect};
use std::f64::consts::TAU;

#[unsafe(no_mangle)]
pub extern "C" fn hw_empty(out: OutHandle<HwBody>) -> HwStatus {
    make(out, || Ok(Body::new()))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_copy(body: Handle<HwBody>, out: OutHandle<HwBody>) -> HwStatus {
    call(|| {
        out.clear()?;
        out.put_shared(body.get("the body")?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_block(
    f: In<HwFrame>,
    x: f64,
    y: f64,
    z: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let size = vec3(
            size(x, "the length in x")?,
            size(y, "the length in y")?,
            size(z, "the length in z")?,
        );
        Ok(primitives::block(&frame(f)?, size))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_cylinder(
    f: In<HwFrame>,
    radius: f64,
    height: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let (r, h) = (size(radius, "the radius")?, size(height, "the height")?);
        Ok(primitives::cylinder(&frame(f)?, r, h))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_cone(
    f: In<HwFrame>,
    bottom_radius: f64,
    top_radius: f64,
    height: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let radius = |r: f64, what| if r == 0.0 { Ok(0.0) } else { size(r, what) };
        let r0 = radius(bottom_radius, "the bottom radius")?;
        let r1 = radius(top_radius, "the top radius")?;
        if r0 + r1 == 0.0 {
            return bad("one of the radii of a cone must be larger than 0");
        }
        Ok(primitives::cone(&frame(f)?, r0, r1, size(height, "the height")?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_sphere(f: In<HwFrame>, radius: f64, out: OutHandle<HwBody>) -> HwStatus {
    make(out, || Ok(primitives::sphere(&frame(f)?, size(radius, "the radius")?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_torus(
    f: In<HwFrame>,
    major_radius: f64,
    minor_radius: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let major = size(major_radius, "the major radius")?;
        let minor = size(minor_radius, "the minor radius")?;
        size(major - minor, "the hole of the torus, major minus minor radius,")?;
        Ok(primitives::torus(&frame(f)?, major, minor))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_prism(
    f: In<HwFrame>,
    corners: List<HwVec2>,
    count: usize,
    height: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        // SAFETY: the header asks for `count` corners.
        let corners = unsafe { corners.slice(count, "the array of corners")? };
        let height = size(height, "the height")?;
        let mut points = Vec::with_capacity(count);
        for c in corners {
            points.push((number(c.x, "a corner")?, number(c.y, "a corner")?));
        }
        // A profile is checked, unlike the corners of the primitive.
        let profile = Profile::on(frame(f)?).polygon(&points).build()?;
        Ok(extrude_between(&profile, 0.0, height)?)
    })
}

/// The operation behind one of the `HW_UNION` constants.
pub fn operation(op: i32) -> Answer<Op> {
    match op {
        HW_UNION => Ok(Op::Union),
        HW_SUBTRACT => Ok(Op::Subtract),
        HW_INTERSECT => Ok(Op::Intersect),
        _ => bad(format_args!("there is no boolean operation {op}")),
    }
}

fn combine(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    op: i32,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
) -> HwStatus {
    make_unreported(out, report, || {
        let (a, b) = (a.get("the first body")?, b.get("the second body")?);
        let made = boolean::boolean(&a, &b, operation(op)?);
        made.map_err(|e| tell(e, &a, std::slice::from_ref(&*b)))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_boolean(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    op: i32,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
) -> HwStatus {
    combine(a, b, op, out, report)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_union(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    combine(a, b, HW_UNION, out, OutHandle::NULL)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_subtract(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    combine(a, b, HW_SUBTRACT, out, OutHandle::NULL)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_intersect(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    combine(a, b, HW_INTERSECT, out, OutHandle::NULL)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_subtract_all(
    body: Handle<HwBody>,
    tools: List<Handle<HwBody>>,
    count: usize,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
) -> HwStatus {
    make_unreported(out, report, || {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `count` tools.
        let tools = unsafe { tools.slice(count, "the array of tools")? };
        let tools = bodies(tools, "tool")?;
        boolean::subtract_all(&body, &tools).map_err(|e| tell(e, &body, &tools))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_union_all(
    list: List<Handle<HwBody>>,
    count: usize,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
) -> HwStatus {
    make_unreported(out, report, || {
        // SAFETY: the header asks for `count` bodies.
        let list = unsafe { list.slice(count, "the array of bodies")? };
        Ok(boolean::union_all(&bodies(list, "body")?)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_boolean_all(
    body: Handle<HwBody>,
    others: List<Handle<HwBody>>,
    count: usize,
    op: i32,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    make_noted(out, report, notes, || {
        let (body, op) = (body.get("the body")?, operation(op)?);
        // SAFETY: the header asks for `count` bodies.
        let others = unsafe { others.slice(count, "the array of bodies")? };
        let others = bodies(others, "body")?;
        let result = effect::combine(&body, &others, op).map_err(|e| tell(e, &body, &others))?;
        let note = if notes.is_null() {
            None
        } else {
            effect::remark(&body, &others, op, &result, "tool")
        };
        Ok((result, note))
    })
}

/// Says where the bodies are that the kernel could not combine.
pub fn tell(e: boolean::BooleanError, body: &Body, others: &[Body]) -> Fail {
    let near = others.iter().map(|b| b.bbox().intersection(body.bbox())).find(|b| !b.is_empty());
    let mut fail = Fail::from(e);
    if let Some(b) = near {
        let (from, to) = (effect::at(b.min), effect::at(b.max));
        fail.text += &format!(". The bodies meet between {from} and {to}");
    }
    fail
}

/// Several bodies, each as a copy that shares what it is a copy of.
pub fn copies(list: &[Handle<HwBody>], what: &str) -> Answer<Vec<Placed>> {
    let get = |(i, b): (usize, &Handle<HwBody>)| Ok((*b.get(&format!("{what} {i}"))?).clone());
    list.iter().enumerate().map(get).collect()
}

/// The same with their faces where they stand, for the operations that need those.
pub fn bodies(list: &[Handle<HwBody>], what: &str) -> Answer<Vec<Body>> {
    let get = |(i, b): (usize, &Handle<HwBody>)| Ok(b.get(&format!("{what} {i}"))?.body().clone());
    list.iter().enumerate().map(get).collect()
}

/// Whether a copy is sure to lie within reach and to have a size. Its faces need not be
/// moved to find out.
fn is_near(copy: &Placed) -> bool {
    let around = copy.around();
    // Two points of the body are at least as far apart as its box is long.
    let least = copy.original().bbox().size().max_elem() * copy.at().scale;
    around.max_abs().max(around.diagonal()) <= REACH && least > 10.0 * TOL
}

/// Moves a body, unless that takes it out of reach. The result is a copy that shares the
/// body.
fn moved(
    body: Handle<HwBody>,
    out: OutHandle<HwBody>,
    motion: impl FnOnce() -> Answer<Transform>,
) -> HwStatus {
    make(out, || {
        let new = body.get("the body")?.moved(&motion()?);
        let b = if new.original().is_empty() || is_near(&new) { Aabb::EMPTY } else { new.bbox() };
        if !b.is_empty() {
            for p in [b.min, b.max] {
                point(p.into(), "a coordinate of the moved body")?;
            }
            size(b.diagonal(), "the size of the moved body")?;
        }
        Ok(new)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_translate(
    body: Handle<HwBody>,
    x: f64,
    y: f64,
    z: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    moved(body, out, || Ok(Transform::translate(point(HwVec3 { x, y, z }, "the shift")?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_rotate(
    body: Handle<HwBody>,
    about: In<HwAxis>,
    angle: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    moved(body, out, || {
        let (origin, direction) = axis(about, "the axis")?;
        Ok(Transform::rotate(origin, direction, turn(angle)?))
    })
}

/// An angle of no more than a full turn. A larger one is nearly always in degrees.
pub fn turn(angle: f64) -> Answer<f64> {
    if finite(angle, "the angle")?.abs() > TAU + 1e-9 {
        return bad(format_args!(
            "the angle is {} radians, but a full turn is 6.28. Angles are in radians, not in \
             degrees",
            Number(angle)
        ));
    }
    Ok(angle)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_scale(
    body: Handle<HwBody>,
    centre: In<HwVec3>,
    factor: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    moved(body, out, || {
        let centre = match centre.maybe("the centre")? {
            Some(c) => point(c, "the centre")?,
            None => Vec3::ZERO,
        };
        Ok(Transform::scale(centre, size(factor, "the factor")?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mirror(
    body: Handle<HwBody>,
    plane: In<HwAxis>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    moved(body, out, || {
        let (origin, normal) = axis(plane, "the plane")?;
        Ok(Transform::mirror(origin, normal))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_place(
    body: Handle<HwBody>,
    to: In<HwFrame>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    moved(body, out, || Ok(Transform::to_frame(&frame(to)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_transform(
    body: Handle<HwBody>,
    transform: In<HwTransform>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    moved(body, out, || similarity(transform.get("the transform")?.m))
}

/// How far the axes of a matrix may be from square and from equal length, next to
/// that length. Seven digits are enough to stay below it.
const SKEW: f64 = 1e-6;

/// Takes a matrix apart that turns, mirrors, scales evenly and shifts.
pub(crate) fn similarity(m: [[f64; 4]; 3]) -> Answer<Transform> {
    let col = |j: usize| HwVec3 { x: m[0][j], y: m[1][j], z: m[2][j] };
    let t = point(col(3), "the shift of the transform")?;
    let mut c = [Vec3::ZERO; 3];
    for (j, c) in c.iter_mut().enumerate() {
        *c = point(col(j), "the transform")?;
    }
    let mut scale = size(c[0].norm(), "the factor of the transform")?;
    let mut off = 0.0f64;
    for i in 0..3 {
        for j in 0..=i {
            let want = if i == j { scale * scale } else { 0.0 };
            off = off.max((c[i].dot(c[j]) - want).abs() / (scale * scale));
        }
    }
    if off > SKEW {
        return bad(format_args!(
            "the transform shears, or scales some directions more than others: its axes are off \
             by {off:.0e} of their length, and at most {SKEW:e} is allowed"
        ));
    }
    // A turn that was written with a few digits is meant to keep the size.
    if (scale - 1.0).abs() <= 10.0 * off {
        scale = 1.0;
    }
    // Remove what rounding left, so that the axes are square to the last digit.
    let x = c[0].unit();
    let y = c[1].reject(x).unit();
    let z = x.cross(y);
    let z = if z.dot(c[2]) < 0.0 { -z } else { z };
    Ok(Transform { cols: [x, y, z], t, scale })
}
