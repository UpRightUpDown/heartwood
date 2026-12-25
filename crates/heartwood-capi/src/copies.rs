//! Which bodies are copies of one solid, and what is new in a body.

use crate::args::*;
use crate::body::copies;
use crate::fail::call;
use crate::object::HwBody;
use crate::types::*;
use heartwood::Body;
use heartwood::math::Transform;
use heartwood::topo::Face;
use std::collections::HashMap;
use std::sync::Arc;

/// Two copies count as equally large when their factors agree to this part. What is left
/// moves a point of the largest body by less than the tolerance.
const SAME_SCALE: f64 = 1e-14;

fn rows(t: &Transform) -> HwTransform {
    let column = |j: usize| t.cols[j] * t.scale;
    let (x, y, z) = (column(0), column(1), column(2));
    let m = [[x.x, y.x, z.x, t.t.x], [x.y, y.y, z.y, t.t.y], [x.z, y.z, z.z, t.t.z]];
    HwTransform { m }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_copies(
    list: List<Handle<HwBody>>,
    count: usize,
    first: OutList<usize>,
    places: OutList<HwTransform>,
) -> HwStatus {
    call(|| {
        // SAFETY: the header asks for `count` bodies, and for as much room in both arrays.
        let (list, mut first, mut places) = unsafe {
            let list = copies(list.slice(count, "the array of bodies")?, "body")?;
            let first = first.room(count, "the array for the first copies")?;
            (list, first, places.room(count, "the array for the places")?)
        };
        // The first copies of each solid, one for each size. Nothing goes through the map in
        // its order.
        let mut seen: HashMap<*const Body, Vec<usize>> = HashMap::new();
        for (i, b) in list.iter().enumerate() {
            let known = seen.entry(Arc::as_ptr(b.original())).or_default();
            let scale = b.at().scale;
            let same = |&&j: &&usize| (list[j].at().scale - scale).abs() <= SAME_SCALE * scale;
            match known.iter().find(same) {
                Some(&j) => {
                    first.push(j);
                    let back = list[j].at().inverse();
                    places.push(rows(&Transform { scale: 1.0, ..b.at().after(&back) }));
                }
                None => {
                    known.push(i);
                    first.push(i);
                    places.push(rows(&Transform::IDENTITY));
                }
            }
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_faces_since(
    body: Handle<HwBody>,
    earlier: Handle<HwBody>,
    ids: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let (body, earlier) = (body.get("the body")?, earlier.get("the earlier body")?);
        // `Body::faces_since` goes by the numbers alone. That is right for a body that was cut
        // from the earlier one, and nobody can know that here. So the surfaces have to agree
        // as well.
        let is_old = |i, f: &Face| {
            earlier.get_face(i).is_some_and(|e| e.sense == f.sense && e.surface == f.surface)
        };
        let new = body.faces().filter(|(i, f)| !is_old(*i, f)).map(|(i, _)| i.0);
        // SAFETY: the header asks for `capacity` entries.
        unsafe { ids.fill(capacity, count, new) }
    })
}
