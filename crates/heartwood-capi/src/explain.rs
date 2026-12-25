//! What is wrong with a drawing or a sweep, with the places in coordinates.
//!
//! The kernel names the number of a segment. Somebody who drew a gear with 300 of them
//! needs to know where that one is, which numbers it was drawn with, and what would fit.

use crate::fail::Fail;
use crate::types::*;
use heartwood::TOL;
use heartwood::math::vec::vec3;
use heartwood::math::{Vec2, Vec3};
use heartwood::sweep::{
    Draw, PathError, Profile, ProfileError, Segment, SegmentId, Shape, SweepError, Unsupported,
    extrude_drafted,
};
use heartwood_io::effect::{at as at3, short};

/// A point of a drawing for a message.
pub fn at(p: Vec2) -> String {
    format!("({}, {})", short(p.x), short(p.y))
}
fn xy(x: f64, y: f64) -> Vec2 {
    (x, y).into()
}
fn dist(a: Vec2, b: Vec2) -> f64 {
    (a - b).norm()
}

/// Such as "the line from (0, 0) to (4, 0)".
fn segment(s: &Segment) -> String {
    let (a, b) = (at(s.a), at(s.b));
    match s.shape {
        Shape::Line => format!("the line from {a} to {b}"),
        Shape::Arc { c, r, .. } if s.a == s.b => {
            format!("the circle around {} with the radius {}", at(c), short(r))
        }
        Shape::Arc { c, r, .. } => {
            format!("the arc from {a} to {b} around {} with the radius {}", at(c), short(r))
        }
        Shape::Ellipse { c, .. } if s.a == s.b => format!("the ellipse around {}", at(c)),
        Shape::Ellipse { c, .. } => {
            format!("the arc from {a} to {b} of the ellipse around {}", at(c))
        }
    }
}

/// The same with its number.
fn numbered(id: SegmentId, all: &[Segment]) -> String {
    match all.iter().find(|s| s.id == id) {
        Some(s) => format!("{id}, {},", segment(s)),
        None => id.to_string(),
    }
}

/// Points along a segment, for finding out about where two of them meet.
fn points(s: &Segment) -> Vec<Vec2> {
    const PIECES: usize = 200;
    let turn = |p: Vec2, by: f64| {
        let (sn, cs) = heartwood::math::sin_cos(by);
        xy(p.x * cs - p.y * sn, p.x * sn + p.y * cs)
    };
    let point = |k: f64| match s.shape {
        Shape::Line => s.a.lerp(s.b, k),
        Shape::Arc { c, sweep, .. } => c + turn(s.a - c, sweep * k),
        Shape::Ellipse { c, u, a, b, from, sweep } => {
            let (sn, cs) = heartwood::math::sin_cos(from + sweep * k);
            c + u * (a * cs) + xy(-u.y, u.x) * (b * sn)
        }
    };
    (0..=PIECES).map(|i| point(i as f64 / PIECES as f64)).collect()
}

/// About where two segments meet. For a message this is enough, and nothing is decided
/// with it.
fn meeting(a: &Segment, b: &Segment) -> Vec2 {
    let (p, q) = (points(a), points(b));
    let mut best = (f64::INFINITY, a.a);
    // Two lines have a formula.
    if let (Shape::Line, Shape::Line) = (a.shape, b.shape) {
        let (d, e) = (a.b - a.a, b.b - b.a);
        let k = (b.a - a.a).cross(e) / d.cross(e);
        if (0.0..=1.0).contains(&k) {
            return a.a.lerp(a.b, k);
        }
    }
    // Neighbours always meet at the corner that they share.
    let corner = |x: Vec2| {
        let shared = |c: Vec2| dist(x, c) <= TOL;
        (shared(a.a) || shared(a.b)) && (shared(b.a) || shared(b.b))
    };
    for &x in p.iter().filter(|x| !corner(**x)) {
        for &y in q.iter().filter(|y| !corner(**y)) {
            if dist(x, y) < best.0 {
                best = (dist(x, y), x.lerp(y, 0.5));
            }
        }
    }
    best.1
}

/// What a step of a drawing is called in a message.
pub fn step(s: &HwDraw) -> String {
    let [a, b, c, d, _, f, g] = s.v;
    match s.kind {
        HW_DRAW_MOVE_TO => format!("the start at {}", at(xy(a, b))),
        HW_DRAW_LINE_TO => format!("the line to {}", at(xy(a, b))),
        HW_DRAW_ARC_THROUGH => {
            format!("the arc through {} to {}", at(xy(a, b)), at(xy(c, d)))
        }
        HW_DRAW_ARC_TO => format!("the arc around {} to {}", at(xy(a, b)), at(xy(c, d))),
        HW_DRAW_TANGENT_ARC_TO => format!("the tangent arc to {}", at(xy(a, b))),
        HW_DRAW_ELLIPSE_ARC_TO => {
            format!("the arc of the ellipse around {} to {}", at(xy(a, b)), at(xy(f, g)))
        }
        HW_DRAW_ARC_RADIUS => {
            format!("the arc to {} with the radius {}", at(xy(a, b)), short(c))
        }
        HW_DRAW_CLOSE => "the end of a wire".into(),
        HW_DRAW_CIRCLE => format!("the circle around {}", at(xy(a, b))),
        HW_DRAW_ELLIPSE => format!("the ellipse around {}", at(xy(a, b))),
        HW_DRAW_RECTANGLE | HW_DRAW_ROUNDED_RECTANGLE => {
            format!("the rectangle from {} to {}", at(xy(a, b)), at(xy(c, d)))
        }
        HW_DRAW_SLOT => format!("the slot from {} to {}", at(xy(a, b)), at(xy(c, d))),
        HW_DRAW_REGULAR_POLYGON => format!("the polygon around {}", at(xy(a, b))),
        _ => "this step".into(),
    }
}
/// A mistake that a step made. `pen` is where the wire was before it.
pub fn mistake(e: ProfileError, s: &HwDraw, pen: Option<Vec2>, draw: &Draw) -> Fail {
    let name = step(s);
    let [a, b, c, d, _, f, g] = s.v;
    let text = match (e, pen) {
        (ProfileError::NoStart(_), _) => {
            format!("{name} has no start: begin the wire with move_to")
        }
        (ProfileError::NoTangent(_), _) => {
            format!("{name} needs a line or an arc before it, whose direction it takes")
        }
        (ProfileError::Open(wire), Some(p)) => open(wire, p, draw),
        (ProfileError::NoArea(wire), Some(p)) => {
            format!("wire {wire}, which starts at {}, has no lines or arcs", at(p))
        }
        (ProfileError::BadArc(_), Some(p)) => match s.kind {
            HW_DRAW_ARC_THROUGH if dist(p, xy(c, d)) <= TOL => format!(
                "{name} ends where it starts, at {}, so it has no direction. Use a circle, or two \
                 arcs",
                at(p)
            ),
            HW_DRAW_ARC_THROUGH => {
                format!(
                    "{name} does not exist: these points and its start {} lie on one line",
                    at(p)
                )
            }
            HW_DRAW_ARC_TO => {
                let centre = xy(a, b);
                format!(
                    "{name} does not exist: its start {} is {} from the centre, but its end is {}",
                    at(p),
                    short(dist(p, centre)),
                    short(dist(xy(c, d), centre))
                )
            }
            HW_DRAW_TANGENT_ARC_TO => {
                format!("{name} does not exist: its end lies straight behind its start {}", at(p))
            }
            HW_DRAW_ELLIPSE_ARC_TO => format!(
                "{name} does not exist: its start {} and its end {} have to lie on the ellipse",
                at(p),
                at(xy(f, g))
            ),
            HW_DRAW_ARC_RADIUS => {
                let far = dist(p, xy(a, b));
                match far <= TOL {
                    true => format!("{name} ends where it starts. Use a circle, or two arcs"),
                    false => format!(
                        "{name} does not exist: its start {} is {} away, so the radius must be at \
                         least {}",
                        at(p),
                        short(far),
                        short(0.5 * far)
                    ),
                }
            }
            _ => format!("{name} does not exist"),
        },
        (e, _) => format!("{name} is wrong: {e}"),
    };
    Fail::new(HW_ERROR_PROFILE, text)
}

fn open(wire: u32, end: Vec2, draw: &Draw) -> String {
    let start = draw.segments().iter().find(|s| s.id.wire == wire).map(|s| s.a);
    match start {
        Some(s) if dist(s, end) <= TOL => format!(
            "wire {wire} comes back to its start {} but is not closed. End it with close",
            at(s)
        ),
        Some(s) => format!(
            "wire {wire} is not closed: it starts at {} and ends at {}. End it with close, which \
             adds the line back to the start",
            at(s),
            at(end)
        ),
        None => format!("wire {wire} is not closed: it is only its start at {}", at(end)),
    }
}

/// A mistake that shows when the whole drawing is there.
pub fn profile(e: ProfileError, draw: &Draw) -> Fail {
    let all = draw.segments();
    let find = |id: SegmentId| all.iter().find(|s| s.id == id);
    let text = match e {
        ProfileError::Empty => "the profile is empty: nothing was drawn".into(),
        ProfileError::Open(w) => match draw.position() {
            Some(p) => open(w, p, draw),
            None => e.to_string(),
        },
        ProfileError::ZeroLength(id) => match find(id) {
            Some(s) => format!("{id} has no length: it starts and ends at {}", at(s.a)),
            None => e.to_string(),
        },
        ProfileError::NoArea(w) => match all.iter().find(|s| s.id.wire == w) {
            Some(s) => format!("wire {w}, which starts at {}, surrounds no area", at(s.a)),
            None => e.to_string(),
        },
        ProfileError::Contact(a, b) => {
            let near = match (find(a), find(b)) {
                (Some(x), Some(y)) => format!(" near {}", at(meeting(x, y))),
                _ => String::new(),
            };
            let runs = format!("{} runs into {}", numbered(a, all), numbered(b, all));
            let runs = runs.trim_end_matches(',');
            match a.wire == b.wire {
                true => format!("wire {} crosses itself{near}: {runs}", a.wire),
                false => format!("two wires meet{near}: {runs}"),
            }
        }
        e => e.to_string(),
    };
    Fail::new(HW_ERROR_PROFILE, text)
}

/// How a profile was to be moved, as far as a message needs it.
pub enum Motion<'a> {
    Along(Vec3),
    Between(f64, f64),
    Drafted(f64, f64),
    About(Vec3, Vec3),
    Path(&'a Course),
}

/// Why a sweep was refused.
pub fn sweep(e: SweepError, p: &Profile, motion: Motion) -> Fail {
    let all: Vec<Segment> = p.wires().flat_map(|w| w.0.iter().copied()).collect();
    let name = |id: SegmentId| numbered(id, &all);
    let f = p.frame();
    let plane = || format!("goes through {} with the normal {}", at3(f.o), at3(f.z));
    let text = match (e, motion) {
        (SweepError::Path(e), Motion::Path(c)) => c.explain(e, p),
        (SweepError::Unsupported(why, id), _) => {
            let hint = match why {
                Unsupported::SpindleTorus => {
                    ". Put the centre of the arc on the axis, or end the arc beside it"
                }
                _ => "",
            };
            format!("{} is not supported: {why}{hint}", name(id))
        }
        (SweepError::Collapses(id), Motion::Drafted(height, draft)) => format!(
            "the draft of {} radians, which is {} degrees, uses up {} at the height {}, but the \
             height is {}",
            short(draft),
            short(draft.to_degrees()),
            name(id).trim_end_matches(','),
            short(last_height(p, height, draft)),
            short(height)
        ),
        (SweepError::Flat, Motion::Along(v)) => format!(
            "the vector {} runs along the plane of the profile, whose normal is {}",
            at3(v),
            at3(f.z)
        ),
        (SweepError::Flat, Motion::Between(a, b)) => {
            format!("nothing lies between the heights {} and {}", short(a), short(b))
        }
        (SweepError::Flat, Motion::Drafted(h, _)) => {
            format!("the height is {}, so nothing is extruded", short(h))
        }
        (SweepError::BadAxis, Motion::About(o, d)) => format!(
            "the axis through {} along {} does not lie in the plane of the profile, which {}",
            at3(o),
            at3(d),
            plane()
        ),
        (SweepError::BadAngle, _) => {
            "the angle is 0, so nothing is turned. It must be from 0 to 6.28 radians".into()
        }
        (SweepError::CrossesAxis(id), Motion::About(o, d)) => format!(
            "{} is on the other side of the axis through {} along {}. The whole profile must be \
             on one side",
            name(id),
            at3(o),
            at3(d)
        ),
        (SweepError::TooThin(id), _) => {
            format!("the ends of the sweep are too close at {}", name(id).trim_end_matches(','))
        }
        (e, _) => e.to_string(),
    };
    Fail::new(HW_ERROR_SWEEP, text)
}

/// About the height up to which a draft works.
fn last_height(p: &Profile, height: f64, draft: f64) -> f64 {
    let (mut low, mut high) = (0.0, height);
    // Twenty halvings give six digits, which is what the message shows.
    for _ in 0..20 {
        let mid = 0.5 * (low + high);
        match extrude_drafted(p, mid, draft) {
            Ok(_) => low = mid,
            Err(_) => high = mid,
        }
    }
    high
}

// --------------------------------------------------------------------- paths

/// How a path was made, for telling what is wrong with it.
pub enum Course {
    Steps(Vec3, Vec<HwStep>),
    Rounded(Vec<Vec3>, f64),
}

/// A piece of a path: its ends and its directions there.
#[derive(Clone, Copy)]
struct Leg {
    a: Vec3,
    b: Vec3,
    ways: Option<[Vec3; 2]>,
    arc: bool,
}

impl Leg {
    fn line(a: Vec3, b: Vec3) -> Leg {
        let d = (b - a).try_unit();
        Leg { a, b, ways: d.map(|d| [d, d]), arc: false }
    }
    /// The arc that leaves `a` in the direction `t`.
    fn tangent(a: Vec3, t: Option<Vec3>, b: Vec3) -> Leg {
        let ways = t.zip((b - a).try_unit()).map(|(t, u)| [t, u * (2.0 * t.dot(u)) - t]);
        Leg { a, b, ways, arc: true }
    }
    fn through(a: Vec3, m: Vec3, b: Vec3) -> Leg {
        let (d, e) = (m - a, b - a);
        let n = d.cross(e);
        let c = n.cross(d) * e.norm2() + e.cross(n) * d.norm2();
        let t = n.cross(-c).try_unit();
        Leg::tangent(a, t, b)
    }
    fn name(&self) -> String {
        let what = if self.arc { "arc" } else { "line" };
        format!("the {what} from {} to {}", at3(self.a), at3(self.b))
    }
}

impl Course {
    fn legs(&self) -> Vec<Leg> {
        let mut out: Vec<Leg> = Vec::new();
        match self {
            Course::Steps(start, steps) => {
                for s in steps {
                    let a = out.last().map_or(*start, |l| l.b);
                    let way = out.last().and_then(|l| l.ways).map(|w| w[1]);
                    let at = |k: usize| vec3(s.v[k], s.v[k + 1], s.v[k + 2]);
                    match s.kind {
                        HW_PATH_LINE_TO => out.push(Leg::line(a, at(0))),
                        HW_PATH_ARC_THROUGH => out.push(Leg::through(a, at(0), at(3))),
                        HW_PATH_TANGENT_ARC_TO => out.push(Leg::tangent(a, way, at(0))),
                        _ if a.dist(*start) > TOL => out.push(Leg::line(a, *start)),
                        _ => {}
                    }
                }
            }
            Course::Rounded(points, radius) => {
                let mut pen = points.first().copied().unwrap_or_default();
                for w in points.windows(3) {
                    let (Some(d), Some(e)) = ((w[1] - w[0]).try_unit(), (w[2] - w[1]).try_unit())
                    else {
                        return out;
                    };
                    let turn = d.cross(e).norm();
                    if *radius == 0.0 || turn <= 1e-9 && d.dot(e) > 0.0 {
                        out.push(Leg::line(pen, w[1]));
                        pen = w[1];
                        continue;
                    }
                    let cut = radius * turn / (1.0 + d.dot(e));
                    let (from, to) = (w[1] - d * cut, w[1] + e * cut);
                    if pen.dist(from) > TOL {
                        out.push(Leg::line(pen, from));
                    }
                    out.push(Leg { a: from, b: to, ways: Some([d, e]), arc: true });
                    pen = to;
                }
                if let Some(&end) = points.last()
                    && pen.dist(end) > TOL
                {
                    out.push(Leg::line(pen, end));
                }
            }
        }
        out
    }

    fn explain(&self, e: PathError, p: &Profile) -> String {
        let legs = self.legs();
        let leg = |i: u32| match legs.get(i as usize) {
            Some(l) => format!("piece {i} of the path, {},", l.name()),
            None => format!("piece {i} of the path"),
        };
        match e {
            PathError::BadPiece(i) => format!("{} has no length", leg(i)),
            PathError::BadArc(i) => match legs.get(i as usize) {
                Some(l) if l.a.dist(l.b) <= TOL => {
                    format!("{} ends where it starts. Use two arcs", leg(i))
                }
                Some(_) if i == 0 => format!(
                    "{} does not exist: its points lie on one line, or it is a tangent arc and \
                     nothing comes before it",
                    leg(i)
                ),
                _ => format!("{} does not exist: its points lie on one line", leg(i)),
            },
            PathError::NoRoom(i) => {
                let Course::Rounded(points, radius) = self else { return e.to_string() };
                let Some(p) = points.get(i as usize) else { return e.to_string() };
                format!(
                    "there is no room for a bend with the radius {} at point {i} of the path, {}: \
                     the lines beside it are too short",
                    short(*radius),
                    at3(*p)
                )
            }
            PathError::Kink(i) => {
                let before = if i == 0 { legs.len().wrapping_sub(1) } else { i as usize - 1 };
                let ways = |k: usize| legs.get(k).and_then(|l| l.ways);
                let (Some(x), Some(y)) = (ways(before), ways(i as usize)) else {
                    return e.to_string();
                };
                let angle = x[1].angle(y[0]);
                format!(
                    "{} starts at an angle of {} radians, which is {} degrees, to the piece before \
                     it, and one of them is an arc. Only lines may meet at an angle, so an arc has \
                     to go on straight, as a tangent arc does",
                    leg(i),
                    short(angle),
                    short(angle.to_degrees())
                )
            }
            PathError::NotSquare => {
                let f = p.frame();
                let start = legs.first().map_or(String::new(), |l| {
                    let way = l.ways.map_or(String::new(), |w| format!(" along {}", at3(w[0])));
                    format!(" It starts at {}{way}.", at3(l.a))
                });
                format!(
                    "the path has to start in the plane of the profile and square to it.{start} \
                     The profile lies in the plane through {} with the normal {}. Draw it on the \
                     start frame of the path",
                    at3(f.o),
                    at3(f.z)
                )
            }
            PathError::TurnsBack(i) => format!(
                "the path turns straight back where {} starts",
                leg(i).trim_end_matches(',')
            ),
            PathError::TooTight(i) => format!("{} bends too tightly for the profile", leg(i)),
            PathError::TooShort(i) => format!("{} is too short for the cuts at its ends", leg(i)),
            PathError::Contact(i, j) => {
                format!(
                    "the sweep runs into itself: {} meets {}",
                    leg(i),
                    leg(j).trim_end_matches(',')
                )
            }
            e => e.to_string(),
        }
    }
}
