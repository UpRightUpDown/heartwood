//! What an operation did to the faces, edges and vertices of its bodies.

use crate::args::*;
use crate::fail::{Answer, bad, call};
use crate::object::{HwBody, HwReport};
use crate::types::*;
use heartwood::report::{Handle as Id, Links, Report};

/// Asks the links of the faces, the edges or the vertices.
macro_rules! links {
    ($report:expr, $kind:expr, $ask:expr) => {
        match $kind {
            HW_FACE => Ok($ask(&$report.faces)),
            HW_EDGE => Ok($ask(&$report.edges)),
            HW_VERTEX => Ok($ask(&$report.vertices)),
            k => bad(format_args!("a report has faces, edges and vertices, but no kind {k}")),
        }
    };
}

fn runs<I>(links: &Links<I>) -> Vec<HwRun> {
    let run = |r: &heartwood::report::Run| HwRun {
        input: r.input,
        before: r.old,
        after: r.new,
        count: r.len,
    };
    links.runs().iter().map(run).collect()
}
fn after<I: Id>(links: &Links<I>, input: usize, id: u32) -> Vec<u32> {
    if u32::try_from(input).is_err() {
        return Vec::new();
    }
    links.after(input, I::from_number(id)).map(I::number).collect()
}
fn before<I: Id>(links: &Links<I>, id: u32) -> Vec<HwOrigin> {
    let origin = |(input, i): (usize, I)| HwOrigin { input: input as u32, id: i.number() };
    links.before(I::from_number(id)).map(origin).collect()
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_same(body: Handle<HwBody>, out: OutHandle<HwReport>) -> HwStatus {
    make(out, || Ok(Report::same(body.get("the body")?.original())))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_runs(
    report: Handle<HwReport>,
    kind: i32,
    out: OutList<HwRun>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let report = report.get("the report")?;
        let list = links!(report, kind, runs)?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, list) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_after(
    report: Handle<HwReport>,
    kind: i32,
    input: usize,
    id: u32,
    out: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let report = report.get("the report")?;
        let list = links!(report, kind, |l| after(l, input, id))?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, list) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_before(
    report: Handle<HwReport>,
    kind: i32,
    id: u32,
    out: OutList<HwOrigin>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let report = report.get("the report")?;
        let list = links!(report, kind, |l| before(l, id))?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, list) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_changed(
    report: Handle<HwReport>,
    out: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let report = report.get("the report")?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, report.changed().iter().map(|f| f.0)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_tolerance(report: Handle<HwReport>, out: Out<f64>) -> HwStatus {
    call(|| out.set(report.get("the report")?.tolerance, "the place for the tolerance"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_report_then(
    first: Handle<HwReport>,
    second: Handle<HwReport>,
    input: usize,
    out: OutHandle<HwReport>,
) -> HwStatus {
    make(out, || -> Answer<Report> {
        let (first, second) = (first.get("the first report")?, second.get("the second report")?);
        match first.then(&second, input) {
            Some(both) => Ok(both),
            None => bad(format_args!(
                "input {input} of the second report is not the result of the first one"
            )),
        }
    })
}
