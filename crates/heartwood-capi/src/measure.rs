//! Mass properties, questions about points and rays, and checks.

use crate::args::*;
use crate::fail::{Answer, Fail, bad, call};
use crate::object::HwBody;
use crate::types::*;
use heartwood::math::Vec3;
use heartwood::query::{self, Entity, RayHit, Side};
use heartwood::{audit, mass, topo};

#[unsafe(no_mangle)]
pub extern "C" fn hw_mass(body: Handle<HwBody>, out: Out<HwMass>) -> HwStatus {
    call(|| {
        out.ready("the place for the result")?;
        let m = mass::mass(&*body.get("the body")?);
        let m = HwMass {
            volume: m.volume,
            area: m.area,
            centroid: m.centroid.into(),
            inertia: m.inertia,
            error: m.error,
            area_error: m.area_error,
        };
        out.set(m, "the place for the result")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_bounds(body: Handle<HwBody>, out: Out<HwBox>) -> HwStatus {
    call(|| out.set(body.get("the body")?.bbox().into(), "the place for the box"))
}

/// Names the entry of an array that is wrong.
fn each<T: Copy, R>(list: &[T], what: &str, f: impl Fn(T) -> Answer<R>) -> Answer<Vec<R>> {
    let one = |(i, &x): (usize, &T)| {
        f(x).map_err(|e| Fail::new(e.status, format_args!("{what} {i}: {}", e.text)))
    };
    list.iter().enumerate().map(one).collect()
}

fn points(list: &[HwVec3]) -> Answer<Vec<Vec3>> {
    each(list, "point", |p| point(p, "a coordinate"))
}

/// Directions keep their length, because hits are measured in it.
fn rays(list: &[HwAxis]) -> Answer<Vec<(Vec3, Vec3)>> {
    each(list, "ray", |r| {
        direction(r.direction, "the ray")?;
        Ok((point(r.origin, "the origin")?, point(r.direction, "the direction")?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_locate(
    body: Handle<HwBody>,
    list: List<HwVec3>,
    count: usize,
    tol: f64,
    out: OutList<HwPlace>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let tol = tolerance(tol, "the tolerance")?;
        // SAFETY: the header asks for `count` points and `count` places.
        let (list, mut room) =
            unsafe { (list.slice(count, "the array of points")?, out.room(count, "the array")?) };
        for side in query::contains_many(&body, &points(list)?, tol) {
            let (side, face) = match side {
                Side::Out => (HW_OUTSIDE, HW_NONE),
                Side::In => (HW_INSIDE, HW_NONE),
                Side::On(f) => (HW_ON_BOUNDARY, f.0),
            };
            room.push(HwPlace { side, face });
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_closest(
    body: Handle<HwBody>,
    list: List<HwVec3>,
    count: usize,
    out: OutList<HwClosest>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `count` points and `count` places.
        let (list, mut room) =
            unsafe { (list.slice(count, "the array of points")?, out.room(count, "the array")?) };
        let list = points(list)?;
        for (&p, closest) in list.iter().zip(query::closest_many(&body, &list)) {
            let (point, distance, (kind, id)) = match closest {
                None => (p, f64::INFINITY, (HW_NOTHING, HW_NONE)),
                Some(c) => {
                    let on = match c.on {
                        Entity::Face(f) => (HW_FACE, f.0),
                        Entity::Edge(e) => (HW_EDGE, e.0),
                        Entity::Vertex(v) => (HW_VERTEX, v.0),
                    };
                    (c.p, c.dist, on)
                }
            };
            room.push(HwClosest { point: point.into(), distance, kind, id });
        }
        Ok(())
    })
}

fn hit(h: &RayHit) -> HwHit {
    HwHit { t: h.t, point: h.p.into(), face: h.face.0, enters: h.enters as i32 }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_first_hits(
    body: Handle<HwBody>,
    list: List<HwAxis>,
    count: usize,
    out: OutList<HwHit>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `count` rays and `count` hits.
        let (list, mut room) =
            unsafe { (list.slice(count, "the array of rays")?, out.room(count, "the array")?) };
        let miss = HwHit { t: f64::INFINITY, point: Vec3::ZERO.into(), face: HW_NONE, enters: 0 };
        for (o, d) in rays(list)? {
            room.push(query::first_hit(&body, o, d).as_ref().map_or(miss, hit));
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_ray_hits(
    body: Handle<HwBody>,
    list: List<HwAxis>,
    count: usize,
    starts: OutList<usize>,
    hits: OutList<HwHit>,
    capacity: usize,
    total: Out<usize>,
) -> HwStatus {
    call(|| {
        total.ready("the place for the total")?;
        let body = body.get("the body")?;
        // SAFETY: the header asks for `count` rays.
        let list = unsafe { list.slice(count, "the array of rays")? };
        let entries = if starts.is_null() { 0 } else { count + 1 };
        // SAFETY: the header asks for `count` + 1 starts and `capacity` hits.
        let (mut starts, mut hits) = unsafe {
            (
                starts.room(entries, "the array of starts")?,
                hits.room(capacity, "the array of hits")?,
            )
        };
        starts.push(0);
        for list in query::rays_many(&body, &rays(list)?).iter() {
            list.iter().for_each(|h| hits.push(hit(h)));
            starts.push(hits.used());
        }
        hits.finish(total, "the place for the total")
    })
}

fn invalid(text: impl std::fmt::Display) -> Fail {
    Fail::new(HW_ERROR_INVALID, text)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_check(body: Handle<HwBody>, tol: f64) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        topo::check(&body, tolerance(tol, "the tolerance")?).map_err(invalid)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_audit(body: Handle<HwBody>, unseen: Out<usize>) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        // The integrals do not end when rounding is worse than their tolerance.
        if let Some(text) = heartwood_io::reach_warning(&body) {
            return bad(text);
        }
        unseen.offer(audit::audit_body(&body).map_err(invalid)?, "the place for the number")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_audit_boolean(
    a: Handle<HwBody>,
    b: Handle<HwBody>,
    result: Handle<HwBody>,
    op: i32,
    samples: usize,
    seed: u64,
    unseen: Out<usize>,
) -> HwStatus {
    call(|| {
        let (a, b) = (a.get("the first body")?, b.get("the second body")?);
        let result = result.get("the result")?;
        let op = crate::body::operation(op)?;
        if samples > 10_000_000 {
            return bad(format_args!("{samples} samples are too many"));
        }
        let n = audit::audit_boolean(&a, &b, &result, |x, y| op.keeps(x, y), samples, seed);
        unseen.offer(n.map_err(invalid)?, "the place for the number")
    })
}
