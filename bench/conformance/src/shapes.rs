//! Primitives and sweeps, translated into the kernel's own words.

use crate::{array, point};
use brep_protocol::Refusal;
use brep_protocol::model::{self, PathSeg, Primitive, Rigid};
use brep_protocol::profile::{Profile as Drawing, Seg};
use heartwood::math::{Frame, Vec2, sin_cos, vec::vec2};
use heartwood::primitives as prim;
use heartwood::sweep::{Path, Profile, ProfileError, SweepError, Turn, extrude, pipe, revolve};
use heartwood::topo::Body;
use std::f64::consts::TAU;

pub fn frame(f: &model::Frame) -> Frame {
    Frame { o: point(f.origin), x: point(f.x), y: point(f.y), z: point(f.z) }
}

fn bad_profile(e: ProfileError) -> Refusal {
    Refusal::invalid(e.to_string())
}

fn bad_sweep(e: SweepError) -> Refusal {
    match e {
        SweepError::Unsupported(..) => Refusal::unsupported(e.to_string()),
        SweepError::Surface(_) => Refusal::failed(e.to_string()),
        _ => Refusal::invalid(e.to_string()),
    }
}

/// The loops of a drawing in the plane of a frame. The first one is the outline and
/// all others are holes in it.
fn profile(on: Frame, d: &Drawing) -> Result<Profile, Refusal> {
    let mut draw = Profile::on(on);
    let at = |p: [f64; 2]| vec2(p[0], p[1]);
    for segs in &d.loops {
        let Some(first) = segs.first() else {
            return Err(Refusal::invalid("a loop without segments"));
        };
        draw.move_to(at(first.eval(0.0).0));
        for s in segs {
            match s {
                Seg::Line { b, .. } => draw.line_to(at(*b)),
                Seg::Arc { center, radius, start, sweep } => {
                    let c = at(*center);
                    let on = |t: f64| -> Vec2 {
                        let (sin, cos) = sin_cos(t);
                        c + vec2(cos, sin) * *radius
                    };
                    let turn = if *sweep > 0.0 { Turn::Left } else { Turn::Right };
                    // A whole circle ends exactly where it starts.
                    let end = if sweep.abs() >= TAU { on(*start) } else { on(start + sweep) };
                    draw.arc_to(c, end, turn)
                }
                _ => {
                    return Err(Refusal::unsupported(
                        "Heartwood draws profiles with lines and arcs only",
                    ));
                }
            };
        }
        draw.close();
    }
    let profile = draw.build().map_err(bad_profile)?;
    // Heartwood tells holes from outlines by what lies in what, so it would make a loop
    // beside the outline into a second lump. The drawing calls that loop a hole.
    if profile.wires().filter(|(_, hole)| !hole).count() != 1 {
        return Err(Refusal::invalid("a hole of the profile does not lie in its outline"));
    }
    Ok(profile)
}

pub fn make(p: &Primitive) -> Result<Body, Refusal> {
    let f = frame(&p.frame());
    Ok(match p {
        Primitive::Box { size, .. } => prim::block(&f, point(*size)),
        Primitive::Cylinder { radius, height, .. } => prim::cylinder(&f, *radius, *height),
        Primitive::Sphere { radius, .. } => prim::sphere(&f, *radius),
        Primitive::Torus { major, minor, .. } => prim::torus(&f, *major, *minor),
        Primitive::Cone { bottom, top, height, .. } => prim::cone(&f, *bottom, *top, *height),
        Primitive::Extrude { profile: d, height, .. } => {
            extrude(&profile(f, d)?, f.z * *height).map_err(bad_sweep)?
        }
        Primitive::Revolve { profile: d, angle, .. } => {
            // Drawn in the plane of the axes x and z.
            let on = Frame { o: f.o, x: f.x, y: f.z, z: -f.y };
            revolve(&profile(on, d)?, f.o, f.z, *angle).map_err(bad_sweep)?
        }
        Primitive::Sweep { profile: d, path, frame } => {
            pipe(&profile(f, d)?, &spine(frame, path)).map_err(bad_sweep)?
        }
        _ => return Err(Refusal::unsupported(format!("Heartwood has no {}", p.kind()))),
    })
}

/// The path of a sweep. Every bend turns towards the x axis of the frame that
/// has come along so far.
fn spine(start: &model::Frame, path: &[PathSeg]) -> Path {
    let mut f = *start;
    let mut out = Path::start(point(f.origin));
    for piece in path {
        match *piece {
            PathSeg::Line { length } => {
                f.origin = array(point(f.origin) + point(f.z) * length);
                out.line_to(point(f.origin));
            }
            PathSeg::Arc { radius, angle } => {
                let centre = array(point(f.origin) + point(f.x) * radius);
                let turned = |a: f64| f.moved(&Rigid::about(centre, f.y, a));
                let (mid, end) = (turned(0.5 * angle), turned(angle));
                out.arc_through(point(mid.origin), point(end.origin));
                f = end;
            }
        }
    }
    out
}
