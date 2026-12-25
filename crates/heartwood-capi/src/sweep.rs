//! Profiles, paths and the bodies they sweep out.

use crate::args::*;
use crate::fail::{Answer, Fail, bad, call};
use crate::object::{HwBody, HwPath, HwProfile};
use crate::types::*;
use heartwood::math::Vec3;
use heartwood::sweep::{self, Draw, Path, Profile, Turn};
use heartwood_io::Number;
use std::f64::consts::{FRAC_PI_2, TAU};

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile(
    f: In<HwFrame>,
    steps: List<HwDraw>,
    count: usize,
    out: OutHandle<HwProfile>,
) -> HwStatus {
    make(out, || {
        let mut draw = Profile::on(frame(f)?);
        // SAFETY: the header asks for `count` steps.
        for (i, s) in unsafe { steps.slice(count, "the array of steps")? }.iter().enumerate() {
            add(&mut draw, i, s)?;
        }
        Ok(draw.build()?)
    })
}

fn add(draw: &mut Draw, i: usize, s: &HwDraw) -> Answer {
    let turn = match s.turn {
        HW_COUNTERCLOCKWISE => Turn::Left,
        HW_CLOCKWISE => Turn::Right,
        t => return bad(format_args!("step {i} has the unknown direction {t}")),
    };
    for x in s.v {
        number(x, "a number")
            .map_err(|e| Fail::new(e.status, format_args!("step {i}: {}", e.text)))?;
    }
    let [a, b, c, d, e, f, g] = s.v;
    match s.kind {
        HW_DRAW_MOVE_TO => draw.move_to((a, b)),
        HW_DRAW_LINE_TO => draw.line_to((a, b)),
        HW_DRAW_ARC_THROUGH => draw.arc_through((a, b), (c, d)),
        HW_DRAW_ARC_TO => draw.arc_to((a, b), (c, d), turn),
        HW_DRAW_TANGENT_ARC_TO => draw.tangent_arc_to((a, b)),
        HW_DRAW_ELLIPSE_ARC_TO => draw.ellipse_arc_to((a, b), (c, d), e, (f, g), turn),
        HW_DRAW_CLOSE => draw.close(),
        HW_DRAW_CIRCLE => draw.circle((a, b), c),
        HW_DRAW_ELLIPSE => draw.ellipse((a, b), (c, d), e),
        HW_DRAW_RECTANGLE => draw.rectangle((a, b), (c, d)),
        HW_DRAW_ROUNDED_RECTANGLE => {
            let most = 0.5 * (c - a).abs().min((d - b).abs());
            if e > most + heartwood::TOL {
                let text = format_args!(
                    "step {i}: the radius is {}, but half of the shorter side is {}",
                    Number(e),
                    Number(most)
                );
                return Err(Fail::new(HW_ERROR_PROFILE, text));
            }
            draw.rounded_rectangle((a, b), (c, d), e)
        }
        HW_DRAW_SLOT => draw.slot((a, b), (c, d), e),
        k => return bad(format_args!("step {i} has the unknown kind {k}")),
    };
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile_place(
    profile: Handle<HwProfile>,
    f: In<HwFrame>,
    out: OutHandle<HwProfile>,
) -> HwStatus {
    make(out, || Ok(profile.get("the profile")?.placed(frame(f)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_profile_area(profile: Handle<HwProfile>, out: Out<f64>) -> HwStatus {
    call(|| out.set(profile.get("the profile")?.area(), "the place for the area"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path(
    start: In<HwVec3>,
    steps: List<HwStep>,
    count: usize,
    out: OutHandle<HwPath>,
) -> HwStatus {
    make(out, || {
        let mut path = Path::start(point(start.get("the start of the path")?, "the start")?);
        // SAFETY: the header asks for `count` steps.
        for (i, s) in unsafe { steps.slice(count, "the array of steps")? }.iter().enumerate() {
            let at = |k: usize| -> Answer<Vec3> {
                let p = HwVec3 { x: s.v[k], y: s.v[k + 1], z: s.v[k + 2] };
                point(p, "a point of the path")
            };
            match s.kind {
                HW_PATH_LINE_TO => path.line_to(at(0)?),
                HW_PATH_ARC_THROUGH => path.arc_through(at(0)?, at(3)?),
                HW_PATH_TANGENT_ARC_TO => path.tangent_arc_to(at(0)?),
                HW_PATH_CLOSE => path.close(),
                k => return bad(format_args!("step {i} has the unknown kind {k}")),
            };
        }
        Ok(path)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path_rounded(
    points: List<HwVec3>,
    count: usize,
    radius: f64,
    out: OutHandle<HwPath>,
) -> HwStatus {
    make(out, || {
        // SAFETY: the header asks for `count` points.
        let points = unsafe { points.slice(count, "the array of points")? };
        let points: Vec<Vec3> =
            points.iter().map(|&p| point(p, "a point of the path")).collect::<Answer<_>>()?;
        Ok(Path::rounded(&points, tolerance(radius, "the radius")?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path_start_frame(path: Handle<HwPath>, out: Out<HwFrame>) -> HwStatus {
    call(|| out.set((&path.get("the path")?.start_frame()).into(), "the place for the frame"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path_length(path: Handle<HwPath>, out: Out<f64>) -> HwStatus {
    call(|| out.set(path.get("the path")?.length(), "the place for the length"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_extrude(
    profile: Handle<HwProfile>,
    along: In<HwVec3>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let p = profile.get("the profile")?;
        Ok(sweep::extrude(&p, point(along.get("the vector")?, "the vector")?)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_extrude_between(
    profile: Handle<HwProfile>,
    from: f64,
    to: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let p = profile.get("the profile")?;
        let (from, to) = (number(from, "the first height")?, number(to, "the second height")?);
        Ok(sweep::extrude_between(&p, from, to)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_extrude_drafted(
    profile: Handle<HwProfile>,
    height: f64,
    draft: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let p = profile.get("the profile")?;
        let (height, draft) = (number(height, "the height")?, finite(draft, "the draft")?);
        if draft.abs() > FRAC_PI_2 {
            let text = format_args!(
                "the draft is {} radians, but a wall stands upright at 0 and lies flat at 1.57",
                Number(draft)
            );
            return Err(Fail::new(HW_ERROR_SWEEP, text));
        }
        Ok(sweep::extrude_drafted(&p, height, draft)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_revolve(
    profile: Handle<HwProfile>,
    about: In<HwAxis>,
    angle: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let p = profile.get("the profile")?;
        let (origin, direction) = axis(about, "the axis")?;
        if finite(angle, "the angle")?.abs() > TAU + 1e-9 {
            let angle = Number(angle);
            let text = format_args!("the angle is {angle} radians, but a full turn is 6.28");
            return Err(Fail::new(HW_ERROR_SWEEP, text));
        }
        Ok(sweep::revolve(&p, origin, direction, angle)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_pipe(
    profile: Handle<HwProfile>,
    path: Handle<HwPath>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || Ok(sweep::pipe(&*profile.get("the profile")?, &*path.get("the path")?)?))
}
