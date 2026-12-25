//! Pictures of bodies.

use crate::args::*;
use crate::body::copies;
use crate::fail::{Answer, bad};
use crate::file::BytesObject;
use crate::object::{HwBody, HwBytes};
use crate::types::*;
use heartwood::math::Vec3;
use heartwood_io::picture::{LARGEST, View, picture};

fn view(o: &HwPictureOptions) -> Answer<View> {
    let usual = View::default();
    let or = |d: HwVec3, usual: Vec3, what: &str| match (d.x, d.y, d.z) {
        (0.0, 0.0, 0.0) => Ok(usual),
        _ => direction(d, what),
    };
    let pixels = |n: u32, usual: u32, what: &str| match n {
        0 => Ok(usual),
        n if n <= LARGEST => Ok(n),
        n => bad(format_args!("the {what} is {n} pixels, but may be at most {LARGEST}")),
    };
    Ok(View {
        width: pixels(o.width, usual.width, "width")?,
        height: pixels(o.height, usual.height, "height")?,
        from: or(o.from, usual.from, "the direction of the eye")?,
        up: or(o.up, usual.up, "the upward direction")?,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_picture(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwPictureOptions>,
    out: OutHandle<HwBytes>,
) -> HwStatus {
    make(out, || {
        // SAFETY: the header asks for `count` bodies.
        let list = copies(unsafe { list.slice(count, "the array of bodies")? }, "body")?;
        let options = options.maybe("the options")?;
        let mut view = options.as_ref().map_or_else(|| Ok(View::default()), view)?;
        let given = options.is_some_and(|o| (o.up.x, o.up.y, o.up.z) != (0.0, 0.0, 0.0));
        // Seen from above, the usual upward direction is no direction in the picture.
        if !given && view.up.cross(view.from).norm() <= 1e-9 * view.up.norm() * view.from.norm() {
            view.up = Vec3::Y;
        }
        match picture(&list, &view)? {
            Some(data) => Ok(BytesObject::new(data)),
            None => bad("the eye looks along the upward direction"),
        }
    })
}
