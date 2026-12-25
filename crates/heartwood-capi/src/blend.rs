//! Fillets and chamfers.

use crate::args::*;
use crate::fail::Answer;
use crate::object::{HwBody, HwReport};
use crate::topology::edges_in;
use crate::types::*;
use heartwood::blend::{Chamfer, chamfer, fillet, smooth_chain};
use heartwood::topo::{Body, EdgeId};

/// The edges of a list and those that they go on into smoothly, each with the
/// same size. A blend cannot stop where an edge goes on smoothly, so the kernel
/// would refuse the list without them.
///
/// # Safety
///
/// As for [`List::slice`].
unsafe fn chain<T: Copy>(
    body: &Body,
    edges: List<u32>,
    count: usize,
    size: T,
) -> Answer<Vec<(EdgeId, T)>> {
    // SAFETY: the same promise.
    let edges = unsafe { edges_in(body, edges, count)? };
    Ok(smooth_chain(body, &edges).into_iter().map(|e| (e, size)).collect())
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_fillet(
    body: Handle<HwBody>,
    edges: List<u32>,
    count: usize,
    radius: f64,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
) -> HwStatus {
    make_unreported(out, report, || {
        let body = body.get("the body")?;
        let radius = size(radius, "the radius")?;
        // SAFETY: the header asks for `count` edges.
        let edges = unsafe { chain(&body, edges, count, radius)? };
        Ok(fillet(&body, &edges)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_chamfer(
    body: Handle<HwBody>,
    edges: List<u32>,
    count: usize,
    distance: f64,
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
) -> HwStatus {
    make_unreported(out, report, || {
        let body = body.get("the body")?;
        let distance = Chamfer::Equal(size(distance, "the distance")?);
        // SAFETY: the header asks for `count` edges.
        let edges = unsafe { chain(&body, edges, count, distance)? };
        Ok(chamfer(&body, &edges)?)
    })
}
