//! Edits that change some faces of a body: offsets, shells, drafts, moves, and faces that
//! are taken away.

use crate::args::*;
use crate::body::similarity;
use crate::fail::bad;
use crate::object::HwBody;
use crate::topology::faces_in;
use crate::types::*;
use heartwood::direct;
use heartwood::math::Frame;
use heartwood_io::Number;

#[unsafe(no_mangle)]
pub extern "C" fn hw_offset_body(
    body: Handle<HwBody>,
    distance: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        Ok(direct::offset_body(&body, number(distance, "the distance")?)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_offset_faces(
    body: Handle<HwBody>,
    faces: List<u32>,
    count: usize,
    distance: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        let distance = number(distance, "the distance")?;
        // SAFETY: the header asks for `count` faces.
        let faces = unsafe { faces_in(&body, faces, count)? };
        let list: Vec<_> = faces.into_iter().map(|f| (f, distance)).collect();
        Ok(direct::offset_faces(&body, &list)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_shell(
    body: Handle<HwBody>,
    open: List<u32>,
    count: usize,
    thickness: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        size(thickness.abs(), "the thickness")?;
        // SAFETY: the header asks for `count` faces.
        let open = unsafe { faces_in(&body, open, count)? };
        Ok(direct::shell(&body, thickness, &open)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_draft(
    body: Handle<HwBody>,
    faces: List<u32>,
    count: usize,
    plane: In<HwAxis>,
    angle: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        let (origin, pull) = axis(plane, "the neutral plane")?;
        if finite(angle, "the angle")?.abs() >= 1.5 {
            return bad(format_args!(
                "the angle is {} radians, but must be below 1.5. Angles are in radians, not in \
                 degrees",
                Number(angle)
            ));
        }
        // SAFETY: the header asks for `count` faces.
        let faces = unsafe { faces_in(&body, faces, count)? };
        Ok(direct::draft(&body, &faces, &Frame::from_z(origin, pull), pull, angle)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_move_faces(
    body: Handle<HwBody>,
    faces: List<u32>,
    count: usize,
    transform: In<HwTransform>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        let mut motion = similarity(transform.get("the transform")?.m)?;
        // The axes of a turn have a length of 1 up to rounding.
        if (motion.scale - 1.0).abs() <= 1e-12 {
            motion.scale = 1.0;
        }
        if motion.scale != 1.0 {
            return bad(format_args!(
                "the transform scales by {}, but faces can only be turned and shifted",
                Number(motion.scale)
            ));
        }
        // SAFETY: the header asks for `count` faces.
        let faces = unsafe { faces_in(&body, faces, count)? };
        Ok(direct::move_faces(&body, &faces, &motion)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_delete_faces(
    body: Handle<HwBody>,
    faces: List<u32>,
    count: usize,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `count` faces.
        let faces = unsafe { faces_in(&body, faces, count)? };
        Ok(direct::delete_faces(&body, &faces)?)
    })
}
