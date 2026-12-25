//! Holes, and tubes from two radii.

use crate::args::*;
use crate::body::{operation, tell};
use crate::fail::{Answer, Fail, bad};
use crate::object::{HwBody, HwBytes, HwReport};
use crate::types::*;
use heartwood::boolean::Op;
use heartwood::hole::{Head, Hole, HoleError};
use heartwood::sweep::{Profile, extrude_between};
use heartwood_io::Number;
use heartwood_io::effect;

impl From<HoleError> for Fail {
    fn from(e: HoleError) -> Fail {
        match e {
            HoleError::Boolean(e) => e.into(),
            HoleError::Sweep(e) => e.into(),
            e => Fail::new(HW_ERROR_ARGUMENT, e),
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_tube(
    f: In<HwFrame>,
    outer_radius: f64,
    inner_radius: f64,
    height: f64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let outer = size(outer_radius, "the outer radius")?;
        let inner = size(inner_radius, "the inner radius")?;
        let height = size(height, "the height")?;
        if outer - inner <= heartwood::TOL {
            return bad(format_args!(
                "the outer radius is {}, but must be larger than the inner radius of {}",
                Number(outer),
                Number(inner)
            ));
        }
        let ring =
            Profile::on(frame(f)?).circle((0.0, 0.0), outer).circle((0.0, 0.0), inner).build()?;
        Ok(extrude_between(&ring, 0.0, height)?)
    })
}

/// The hole that the numbers mean, where 0 stands for what is not there.
fn hole(h: &HwHole) -> Answer<Hole> {
    let half = |d: f64, what: &str| size(d, what).map(|d| 0.5 * d);
    let given = |a: f64, b: f64| a != 0.0 || b != 0.0;
    let bore = given(h.counterbore_diameter, h.counterbore_depth);
    let sink = given(h.countersink_diameter, h.countersink_angle);
    if bore && sink {
        return bad("a hole has a counterbore or a countersink, and not both");
    }
    let head = if bore {
        Some(Head::Counterbore {
            radius: half(h.counterbore_diameter, "the diameter of the counterbore")?,
            depth: size(h.counterbore_depth, "the depth of the counterbore")?,
        })
    } else if sink {
        Some(Head::Countersink {
            radius: half(h.countersink_diameter, "the diameter of the countersink")?,
            angle: match finite(h.countersink_angle, "the angle of the countersink")? {
                0.0 => std::f64::consts::FRAC_PI_2,
                angle => angle,
            },
        })
    } else {
        None
    };
    let depth = if h.depth == 0.0 { None } else { Some(size(h.depth, "the depth of the hole")?) };
    Ok(Hole { radius: half(h.diameter, "the diameter of the hole")?, depth, head })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_hole(
    body: Handle<HwBody>,
    places: List<HwFrame>,
    count: usize,
    form: In<HwHole>,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    make_noted(out, report, notes, || {
        let body = body.get("the body")?;
        let hole = hole(&form.get("the form of the hole")?)?;
        // SAFETY: the header asks for `count` places.
        let places = unsafe { places.slice(count, "the array of places")? };
        let places = places.iter().map(as_frame).collect::<Answer<Vec<_>>>()?;
        let tools = hole.tools(&body, &places)?;
        let result = effect::combine(&body, &tools, operation(HW_SUBTRACT)?)
            .map_err(|e| tell(e, &body, &tools))?;
        let note = effect::remark(&body, &tools, Op::Subtract, &result, "hole");
        Ok((result, note))
    })
}
