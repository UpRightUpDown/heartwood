//! How bodies lie relative to each other, and what a plane cuts out of one.

use crate::args::*;
use crate::body::copies;
use crate::fail::{Answer, Fail, call};
use crate::measure::entity;
use crate::mesh::options;
use crate::object::{HwBody, HwGroup, HwProfile, HwSection};
use crate::topology::curve;
use crate::types::*;
use heartwood::math::Vec3;
use heartwood::relate::{self, Clash, Distance, Group, Section, SectionCurve};
use std::sync::{Arc, Mutex, PoisonError};

fn kind(c: Clash) -> i32 {
    match c {
        Clash::Apart => HW_APART,
        Clash::Touch => HW_TOUCH,
        Clash::Overlap => HW_OVERLAP,
    }
}

fn distance(d: &Distance) -> HwDistance {
    let on = d.on.map(entity);
    HwDistance {
        distance: d.dist,
        clash: kind(d.clash),
        points: d.p.map(Into::into),
        kinds: on.map(|x| x.0),
        ids: on.map(|x| x.1),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_distance(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    out: Out<HwDistance>,
) -> HwStatus {
    call(|| {
        out.ready("the place for the distance")?;
        let (a, b) = (a.get("the first body")?, b.get("the second body")?);
        out.set(distance(&relate::distance(&a, &b)?), "the place for the distance")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_closer_than(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    clearance: f64,
    out: Out<i32>,
) -> HwStatus {
    call(|| {
        out.ready("the place for the answer")?;
        let (a, b) = (a.get("the first body")?, b.get("the second body")?);
        let clearance = tolerance(clearance, "the clearance")?;
        out.set(relate::closer_than(&a, &b, clearance)? as i32, "the place for the answer")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_clash(a: Handle<HwBody>, b: Handle<HwBody>, out: Out<i32>) -> HwStatus {
    call(|| {
        out.ready("the place for the answer")?;
        let (a, b) = (a.get("the first body")?, b.get("the second body")?);
        out.set(kind(relate::clash(&a, &b)?), "the place for the answer")
    })
}

// -------------------------------------------------------------------- groups

/// A clearance and the pairs that came closer than that.
type Asked = Option<(f64, Arc<Vec<HwPair>>)>;

pub struct GroupObject {
    group: Group<'static>,
    /// The last answer, because a caller asks once for the number of pairs and once
    /// for the pairs.
    last: Mutex<Asked>,
}

impl GroupObject {
    fn clashes(&self, clearance: f64) -> Answer<Arc<Vec<HwPair>>> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((c, pairs)) = &*last
            && *c == clearance
        {
            return Ok(pairs.clone());
        }
        let found = self.group.clashes(clearance)?;
        let pair = |a, b, distance| HwPair { a, b, distance };
        let mut pairs: Vec<HwPair> =
            found.pairs.iter().map(|x| pair(x.a, x.b, distance(&x.distance))).collect();
        let none = HwDistance {
            distance: 0.0,
            clash: HW_UNCLEAR,
            points: [Vec3::ZERO.into(); 2],
            kinds: [HW_NOTHING; 2],
            ids: [HW_NONE; 2],
        };
        pairs.extend(found.unclear.iter().map(|(a, b, _)| pair(*a, *b, none)));
        pairs.sort_by_key(|x| (x.a, x.b));
        let pairs = Arc::new(pairs);
        *last = Some((clearance, pairs.clone()));
        Ok(pairs)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_group(
    list: List<Handle<HwBody>>,
    count: usize,
    out: OutHandle<HwGroup>,
) -> HwStatus {
    make(out, || {
        // SAFETY: the header asks for `count` bodies.
        let list = copies(unsafe { list.slice(count, "the array of bodies")? }, "body")?;
        Ok(GroupObject { group: Group::of_copies(list)?, last: Mutex::default() })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_group_clashes(
    group: Handle<HwGroup>,
    clearance: f64,
    out: OutList<HwPair>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        count.ready("the place for the count")?;
        let group = group.get("the group")?;
        let pairs = group.clashes(tolerance(clearance, "the clearance")?)?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, pairs.iter().copied()) }
    })
}

fn empty_group() -> Fail {
    Fail::new(HW_ERROR_NOT_FOUND, "no body of the group has a face")
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_group_nearest(
    group: Handle<HwGroup>,
    body: Handle<HwBody>,
    index: Out<usize>,
    out: Out<HwDistance>,
) -> HwStatus {
    call(|| {
        index.ready("the place for the number")?;
        out.ready("the place for the distance")?;
        let (group, body) = (group.get("the group")?, body.get("the body")?);
        let (i, d) = group.group.nearest(&body)?.ok_or_else(empty_group)?;
        index.set(i, "the place for the number")?;
        out.set(distance(&d), "the place for the distance")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_group_closest(
    group: Handle<HwGroup>,
    p: In<HwVec3>,
    index: Out<usize>,
    out: Out<HwClosest>,
) -> HwStatus {
    call(|| {
        index.ready("the place for the number")?;
        out.ready("the place for the result")?;
        let group = group.get("the group")?;
        let p = point(p.get("the point")?, "the point")?;
        let n = group.group.nearest_to_point(p)?.ok_or_else(empty_group)?;
        let (kind, id) = entity(n.on);
        index.set(n.body, "the place for the number")?;
        let closest = HwClosest { point: n.p.into(), distance: n.dist, kind, id };
        out.set(closest, "the place for the result")
    })
}

// ------------------------------------------------------------------ sections

pub struct SectionObject {
    section: Section,
    /// The outline and the place in it of every curve.
    places: Vec<(usize, usize)>,
}

impl SectionObject {
    fn curve(&self, i: usize) -> Answer<&SectionCurve> {
        let Some(&(l, k)) = self.places.get(i) else {
            let n = self.places.len();
            let text = format_args!("there is no curve {i}, only {n}");
            return Err(Fail::new(HW_ERROR_NOT_FOUND, text));
        };
        Ok(&self.section.outlines[l].curves[k])
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_section(
    body: Handle<HwBody>,
    plane: In<HwAxis>,
    out: OutHandle<HwSection>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        let (o, n) = axis(plane, "the plane")?;
        let section = relate::section(&body, o, n)?;
        let all = section.outlines.iter().enumerate();
        let places = all.flat_map(|(l, o)| (0..o.curves.len()).map(move |k| (l, k))).collect();
        Ok(SectionObject { section, places })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_section_area(section: Handle<HwSection>, out: Out<f64>) -> HwStatus {
    call(|| out.set(section.get("the section")?.section.area(), "the place for the area"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_section_frame(section: Handle<HwSection>, out: Out<HwFrame>) -> HwStatus {
    call(|| out.set((&section.get("the section")?.section.frame).into(), "the place for the frame"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_section_curves(
    section: Handle<HwSection>,
    out: OutList<HwSectionCurve>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let s = section.get("the section")?;
        let curves = s.places.iter().map(|&(l, k)| {
            let outline = &s.section.outlines[l];
            let c = &outline.curves[k];
            let [start, end] = c.ends().map(Into::into);
            let mut curve = curve(&c.geom.curve);
            if !c.fwd {
                // Then it runs along or around its axis the other way.
                let z = &mut curve.frame.z;
                *z = HwVec3 { x: -z.x, y: -z.y, z: -z.z };
            }
            HwSectionCurve {
                curve,
                start,
                end,
                face: c.face.0,
                outline: l as u32,
                hole: outline.hole as i32,
            }
        });
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, curves) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_section_line(
    section: Handle<HwSection>,
    index: usize,
    opt: In<HwMeshOptions>,
    points: OutList<HwVec3>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let s = section.get("the section")?;
        let opt = options(opt)?;
        let c = s.curve(index)?;
        heartwood_io::check_edge(&c.geom, &opt)?;
        let mut line = heartwood::mesh::edge_line(&c.geom, &opt);
        if !c.fwd {
            line.reverse();
        }
        // SAFETY: the header asks for `capacity` entries.
        unsafe { points.fill(capacity, count, line.into_iter().map(Into::into)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_section_profile(
    section: Handle<HwSection>,
    out: OutHandle<HwProfile>,
) -> HwStatus {
    make(out, || Ok(section.get("the section")?.section.profile()?))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_split(
    body: Handle<HwBody>,
    plane: In<HwAxis>,
    below: OutHandle<HwBody>,
    above: OutHandle<HwBody>,
) -> HwStatus {
    call(|| {
        let ready = below.clear();
        above.clear()?;
        ready?;
        below.apart(above)?;
        let body = body.get("the body")?;
        let (o, n) = axis(plane, "the plane")?;
        let parts = relate::split(&body, o, n)?;
        below.put(parts.below)?;
        above.put(parts.above)
    })
}
