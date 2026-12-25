//! Profiles, paths and the bodies they sweep out.

use crate::args::*;
use crate::explain::{self, Course, Motion};
use crate::fail::{Answer, Fail, bad, call};
use crate::object::{HwBody, HwPath, HwProfile};
use crate::types::*;
use heartwood::TOL;
use heartwood::math::{Vec2, Vec3, sin_cos};
use heartwood::sweep::{self, Corner, Draw, Path, Profile, Turn, corner};
use heartwood_io::Number;
use heartwood_io::effect::short;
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
        let steps = unsafe { steps.slice(count, "the array of steps")? };
        for (i, s) in steps.iter().enumerate() {
            for x in s.v {
                number(x, "a number")
                    .map_err(|e| Fail::new(e.status, format_args!("step {i}: {}", e.text)))?;
            }
        }
        let mut start = None;
        for i in 0..count {
            let pen = draw.position();
            add(&mut draw, steps, i, &mut start)?;
            if let Some(e) = draw.mistake() {
                return Err(explain::mistake(e, &steps[i], pen, &draw));
            }
        }
        draw.build().map_err(|e| explain::profile(e, &draw))
    })
}

/// A round corner at the start of the wire that is being drawn. It is finished when the
/// wire is closed.
type Start = Option<Corner>;

/// The point that the line after step `i` leads to. The end of a wire leads to its start.
fn next_point(steps: &[HwDraw], i: usize) -> Option<Vec2> {
    let s = steps.get(i + 1)?;
    match s.kind {
        HW_DRAW_LINE_TO => Some((s.v[0], s.v[1]).into()),
        HW_DRAW_CLOSE => {
            let start = steps[..i].iter().rposition(|s| s.kind == HW_DRAW_MOVE_TO)?;
            Some((steps[start].v[0], steps[start].v[1]).into())
        }
        _ => None,
    }
}

/// The point where the last line of a wire starts, which begins with step `i`.
fn last_point(steps: &[HwDraw], i: usize) -> Option<Vec2> {
    let end = i + steps[i..].iter().position(|s| s.kind == HW_DRAW_CLOSE)?;
    let point = |s: &HwDraw| -> Vec2 { (s.v[0], s.v[1]).into() };
    let lines = |s: &&HwDraw| s.kind != HW_DRAW_ROUND;
    let mut back = steps[i..end].iter().rev().filter(lines);
    let last = back.next().filter(|s| s.kind == HW_DRAW_LINE_TO)?;
    if (point(last) - point(&steps[i])).norm() > TOL {
        return Some(point(last));
    }
    // The wire comes back to its start with a line of its own.
    let before = back.next()?;
    matches!(before.kind, HW_DRAW_LINE_TO | HW_DRAW_MOVE_TO).then(|| point(before))
}

/// The arc for a corner that step `i` + 1 rounds. `before` is where its first line starts.
fn round(steps: &[HwDraw], i: usize, before: Option<Vec2>) -> Answer<Corner> {
    let (s, at) = (&steps[i + 1], explain::at((steps[i].v[0], steps[i].v[1]).into()));
    let radius = size(s.v[0], &format!("the radius of the corner at {at}"))?;
    let fail = |text: String| Err(Fail::new(HW_ERROR_PROFILE, text));
    let (Some(before), Some(after)) = (before, next_point(steps, i + 1)) else {
        return fail(format!(
            "the corner at {at} cannot be rounded, because only a corner between two lines can"
        ));
    };
    match corner(before, (steps[i].v[0], steps[i].v[1]).into(), after, radius) {
        Some(c) => Ok(c),
        None => fail(format!(
            "the corner at {at} cannot be rounded, because the lines there run straight on or \
             straight back"
        )),
    }
}

/// Whether a line has room for the corners at its ends.
fn has_room(other: Vec2, c: &Corner, at: Vec2, radius: f64) -> Answer {
    let room = (at - other).norm();
    if c.cut <= room + 0.01 * TOL {
        return Ok(());
    }
    let text = format_args!(
        "the corner at {} has no room for the radius {}: it takes {} of the line towards {}, and {} are \
         left",
        explain::at(at),
        short(radius),
        short(c.cut),
        explain::at(other),
        short(room)
    );
    Err(Fail::new(HW_ERROR_PROFILE, text))
}

fn add(draw: &mut Draw, steps: &[HwDraw], i: usize, start: &mut Start) -> Answer {
    let s = &steps[i];
    let turn = match s.turn {
        HW_COUNTERCLOCKWISE => Turn::Left,
        HW_CLOCKWISE => Turn::Right,
        t => return bad(format_args!("step {i} has the unknown direction {t}")),
    };
    let [a, b, c, d, e, f, g] = s.v;
    let rounded = steps.get(i + 1).is_some_and(|s| s.kind == HW_DRAW_ROUND);
    // The words are only put together when something is wrong.
    let named = |what: &str| format!("the {what} of {}", explain::step(s));
    let length = |x: f64, what: &str| match x > TOL && x <= REACH {
        true => Ok(x),
        false => size(x, &named(what)),
    };
    match s.kind {
        HW_DRAW_MOVE_TO if rounded && draw.position().is_none() => {
            let c = round(steps, i, last_point(steps, i))?;
            draw.move_to(c.to);
            *start = Some(c);
        }
        HW_DRAW_MOVE_TO => {
            *start = None;
            draw.move_to((a, b));
        }
        HW_DRAW_LINE_TO if rounded && draw.position().is_some() => {
            let pen = draw.position();
            let c = round(steps, i, pen)?;
            has_room(pen.unwrap(), &c, (a, b).into(), steps[i + 1].v[0])?;
            draw.rounded_to(&c);
            // The rest of the next line has to hold the corner at its other end, which is
            // seen there, but it cannot be shorter than what this one takes.
            if let Some(next) = next_point(steps, i + 1) {
                has_room(next, &c, (a, b).into(), steps[i + 1].v[0])?;
            }
        }
        // The last line goes back to a start that is round.
        HW_DRAW_LINE_TO if start.is_some() && next_is_close(steps, i) && back(steps, i) => {}
        HW_DRAW_LINE_TO => {
            draw.line_to((a, b));
        }
        HW_DRAW_ROUND => {
            let drawn = i > 0 && matches!(steps[i - 1].kind, HW_DRAW_MOVE_TO | HW_DRAW_LINE_TO);
            if !drawn {
                let text = "a corner can only be rounded right after the line that leads to it";
                return Err(Fail::new(HW_ERROR_PROFILE, text));
            }
        }
        HW_DRAW_ARC_THROUGH => {
            draw.arc_through((a, b), (c, d));
        }
        HW_DRAW_ARC_TO => {
            draw.arc_to((a, b), (c, d), turn);
        }
        HW_DRAW_ARC_RADIUS => {
            length(c, "radius")?;
            draw.arc_with_radius((a, b), c, turn, d != 0.0);
        }
        HW_DRAW_TANGENT_ARC_TO => {
            draw.tangent_arc_to((a, b));
        }
        HW_DRAW_ELLIPSE_ARC_TO => {
            length(c, "first radius")?;
            length(d, "second radius")?;
            draw.ellipse_arc_to((a, b), (c, d), e, (f, g), turn);
        }
        HW_DRAW_CLOSE => {
            if let (Some(c), Some(pen)) = (start.take(), draw.position()) {
                let first = steps[..i].iter().rposition(|s| s.kind == HW_DRAW_MOVE_TO).unwrap();
                let at = (steps[first].v[0], steps[first].v[1]).into();
                has_room(pen, &c, at, steps[first + 1].v[0])?;
                draw.rounded_to(&c);
            }
            draw.close();
        }
        HW_DRAW_CIRCLE => {
            draw.circle((a, b), length(c, "radius")?);
        }
        HW_DRAW_ELLIPSE => {
            length(c, "first radius")?;
            length(d, "second radius")?;
            draw.ellipse((a, b), (c, d), e);
        }
        HW_DRAW_RECTANGLE => {
            sides(s)?;
            draw.rectangle((a, b), (c, d));
        }
        HW_DRAW_ROUNDED_RECTANGLE => {
            sides(s)?;
            length(e, "radius")?;
            let most = 0.5 * (c - a).abs().min((d - b).abs());
            if e > most + TOL {
                let text = format_args!(
                    "{} is {}, but may be at most half of the shorter side, which is {}",
                    named("radius"),
                    short(e),
                    short(most)
                );
                return Err(Fail::new(HW_ERROR_PROFILE, text));
            }
            draw.rounded_rectangle((a, b), (c, d), e);
        }
        HW_DRAW_SLOT => {
            draw.slot((a, b), (c, d), length(e, "radius")?);
        }
        HW_DRAW_REGULAR_POLYGON => regular(draw, s)?,
        k => return bad(format_args!("step {i} has the unknown kind {k}")),
    }
    Ok(())
}

fn next_is_close(steps: &[HwDraw], i: usize) -> bool {
    steps.get(i + 1).is_some_and(|s| s.kind == HW_DRAW_CLOSE)
}
/// Whether the line of step `i` goes back to where its wire starts.
fn back(steps: &[HwDraw], i: usize) -> bool {
    let start = steps[..i].iter().rposition(|s| s.kind == HW_DRAW_MOVE_TO);
    start.is_some_and(|k| {
        let (p, q): (Vec2, Vec2) =
            ((steps[k].v[0], steps[k].v[1]).into(), (steps[i].v[0], steps[i].v[1]).into());
        (p - q).norm() <= TOL
    })
}

/// Refuses a rectangle without a width or a height.
fn sides(s: &HwDraw) -> Answer {
    for (side, what) in [(s.v[2] - s.v[0], "width"), (s.v[3] - s.v[1], "height")] {
        if !(side.abs() > TOL) {
            size(side.abs(), &format!("the {what} of {}", explain::step(s)))?;
        }
    }
    Ok(())
}

/// A polygon with equal sides. One of the two widths is 0.
fn regular(draw: &mut Draw, s: &HwDraw) -> Answer {
    let [x, y, sides, flats, corners, tilt, round] = s.v;
    let what = explain::step(s);
    // More corners than this are a circle for all that anybody can make.
    if !(3.0..=1000.0).contains(&sides) || sides.fract() != 0.0 {
        return bad(format_args!("{what} has {} sides, but may have 3 to 1000", short(sides)));
    }
    let n = sides as u32;
    let radius = match (flats != 0.0, corners != 0.0) {
        (true, false) => {
            let flats = size(flats, &format!("the width across flats of {what}"))?;
            sweep::corner_radius(n, 0.5 * flats)
        }
        (false, true) => 0.5 * size(corners, &format!("the width across corners of {what}"))?,
        _ => {
            return bad(format_args!(
                "{what} needs its width across flats or across corners, and not both"
            ));
        }
    };
    if round == 0.0 {
        draw.regular_polygon((x, y), n, radius, tilt);
        return Ok(());
    }
    let round = size(round, &format!("the radius at the corners of {what}"))?;
    let inside = radius * sin_cos(std::f64::consts::PI / sides).1;
    if round >= inside - TOL {
        let text = format_args!(
            "the radius at the corners of {what} is {}, but must be less than {}, the distance of \
             its sides from the centre",
            short(round),
            short(inside)
        );
        return Err(Fail::new(HW_ERROR_PROFILE, text));
    }
    let corner = |i: u32| {
        let (sn, cs) = sin_cos(tilt + TAU * i as f64 / sides);
        ((x + radius * cs, y + radius * sn), round)
    };
    draw.rounded_polygon(&(0..n).map(corner).collect::<Vec<_>>());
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

/// A path, and how it was made for the case that something is wrong with it.
pub struct PathObject {
    path: Path,
    course: Course,
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path(
    start: In<HwVec3>,
    steps: List<HwStep>,
    count: usize,
    out: OutHandle<HwPath>,
) -> HwStatus {
    make(out, || {
        let start = point(start.get("the start of the path")?, "the start")?;
        let mut path = Path::start(start);
        // SAFETY: the header asks for `count` steps.
        let steps = unsafe { steps.slice(count, "the array of steps")? };
        for (i, s) in steps.iter().enumerate() {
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
        Ok(PathObject { path, course: Course::Steps(start, steps.to_vec()) })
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
        let radius = tolerance(radius, "the radius")?;
        let path = Path::rounded(&points, radius);
        Ok(PathObject { path, course: Course::Rounded(points, radius) })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path_start_frame(path: Handle<HwPath>, out: Out<HwFrame>) -> HwStatus {
    call(|| out.set((&path.get("the path")?.path.start_frame()).into(), "the place for the frame"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_path_length(path: Handle<HwPath>, out: Out<f64>) -> HwStatus {
    call(|| out.set(path.get("the path")?.path.length(), "the place for the length"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_extrude(
    profile: Handle<HwProfile>,
    along: In<HwVec3>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let p = profile.get("the profile")?;
        let along = point(along.get("the vector")?, "the vector")?;
        sweep::extrude(&p, along).map_err(|e| explain::sweep(e, &p, Motion::Along(along)))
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
        let swept = sweep::extrude_between(&p, from, to);
        swept.map_err(|e| explain::sweep(e, &p, Motion::Between(from, to)))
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
                "the draft is {} radians, but a wall stands upright at 0 and lies flat at 1.57. \
                 Angles are in radians, not in degrees",
                Number(draft)
            );
            return Err(Fail::new(HW_ERROR_SWEEP, text));
        }
        let swept = sweep::extrude_drafted(&p, height, draft);
        swept.map_err(|e| explain::sweep(e, &p, Motion::Drafted(height, draft)))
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
        let angle = crate::body::turn(angle);
        let angle = angle.map_err(|e| Fail { status: HW_ERROR_SWEEP, ..e })?;
        let swept = sweep::revolve(&p, origin, direction, angle);
        swept.map_err(|e| explain::sweep(e, &p, Motion::About(origin, direction)))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_pipe(
    profile: Handle<HwProfile>,
    path: Handle<HwPath>,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let (p, path) = (profile.get("the profile")?, path.get("the path")?);
        let swept = sweep::pipe(&p, &path.path);
        swept.map_err(|e| explain::sweep(e, &p, Motion::Path(&path.course)))
    })
}
