//! Surfaces of a file, turned into surfaces of the kernel in millimetres.

use crate::blend::Blend;
use crate::body::sense;
use crate::curve::{MAX_DEPTH, knots};
use crate::error::{ErrorKind, Result, XtError};
use crate::file::{File, Node};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::geom::{Curve, Surface};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Vec2, Vec3, sin_cos};
use heartwood_step::given::{SurfaceIn, extruded, revolved};
use heartwood_step::nurbs::{BsplineSurface, plane_of};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

/// Coordinates beyond this (in millimetres) are taken for garbage.
const HUGE: f64 = 1e12;
/// How far a surface that has to be approximated may be from the one in the file,
/// in millimetres.
pub const CLOSE: f64 = 1e-6;

/// Reads geometry. Surfaces and curves can be shared, so a budget keeps the work
/// in proportion to the file.
pub struct Geometry<'f> {
    pub file: &'f File<'f>,
    budget: Cell<usize>,
    surfaces: RefCell<HashMap<u32, Arc<Shape>>>,
    /// The same as surfaces of the kernel, where it has them.
    ready: RefCell<HashMap<u32, Option<Surface>>>,
}

/// A surface as the file describes it.
pub enum Shape {
    /// `turned` when the file has the axis the other way round.
    Exact {
        surface: Surface,
        turned: bool,
    },
    Patch(Arc<NurbsSurface>),
    /// `profile(u) + v d`
    Swept {
        profile: Curve,
        d: Vec3,
    },
    /// The profile at `u`, turned by the angle `v` about the z axis.
    Spun {
        profile: Curve,
        axis: Frame,
    },
    /// A torus whose tube reaches over the axis. The file has the outer part of it,
    /// like an apple, or with a negative radius the inner one, like a lemon.
    Folded {
        f: Frame,
        major: f64,
        minor: f64,
    },
    /// A distance along the normals of another surface.
    Offset {
        base: Arc<Shape>,
        d: f64,
    },
    Blend(Box<Blend>),
}

/// A surface for one face.
pub struct Fitted {
    pub surface: SurfaceIn,
    /// Its normal points the same way as that of the surface in the file.
    pub same: bool,
    /// How far it is from the surface in the file.
    pub off: f64,
}

/// A direction of length one.
pub fn unit(n: Node, field: &str) -> Result<Vec3> {
    let v = n.vector(field).map(|v| vec3(v[0], v[1], v[2]));
    let v = v.ok_or_else(|| n.error(ErrorKind::Missing, format!("its {field} is missing")))?;
    // A unit vector stays as it is, to the last bit.
    if (v.norm() - 1.0).abs() < 1e-15 {
        return Ok(v);
    }
    v.try_unit()
        .filter(|u| u.is_finite())
        .ok_or_else(|| n.error(ErrorKind::Value, format!("its {field} has no length")))
}

/// A point of a curve at a parameter of the file, which are metres on a line.
fn at(c: &Curve, t: f64) -> Point {
    match c {
        Curve::Line { .. } => c.eval(t * 1e3),
        _ => c.eval(t),
    }
}

impl Shape {
    /// The point at a place in the parameters of the file.
    pub fn eval(&self, p: Vec2) -> Option<Point> {
        match self {
            Shape::Exact { surface, turned } => {
                let s = if *turned { -1.0 } else { 1.0 };
                Some(surface.eval(match surface {
                    Surface::Plane(_) => p * 1e3,
                    Surface::Cylinder { .. } => vec2(p.x, p.y * 1e3),
                    Surface::Cone { cos, .. } => vec2(s * p.x, s * p.y * 1e3 / cos),
                    _ => p,
                }))
            }
            Shape::Patch(s) => {
                let ((a, b), (c, d)) = s.domain();
                Some(s.eval(p.x.clamp(a, b), p.y.clamp(c, d)))
            }
            Shape::Swept { profile, d } => Some(at(profile, p.x) + *d * (p.y * 1e3)),
            Shape::Spun { profile, axis } => {
                let q = at(profile, p.x);
                let foot = axis.o + axis.z * (q - axis.o).dot(axis.z);
                let (s, c) = sin_cos(p.y);
                Some(foot + (q - foot) * c + axis.z.cross(q - foot) * s)
            }
            Shape::Folded { f, major, minor } => {
                let ((su, cu), (sv, cv)) = (sin_cos(p.x), sin_cos(p.y));
                Some(f.o + (f.x * cu + f.y * su) * (major + minor * cv) + f.z * (minor * sv))
            }
            Shape::Offset { .. } | Shape::Blend(_) => None,
        }
    }

    /// A surface of the kernel that reaches all of `points`, which lie on the
    /// boundary of the face.
    pub fn fitted(&self, points: &[Point]) -> std::result::Result<Fitted, String> {
        let done = |surface, same| Ok(Fitted { surface, same, off: 0.0 });
        match self {
            Shape::Exact { surface, .. } => {
                done(SurfaceIn::Exact { surface: surface.clone(), same: true }, true)
            }
            Shape::Patch(s) => done(
                match plane_of(s) {
                    Some(surface) => SurfaceIn::Exact { surface, same: true },
                    None => SurfaceIn::Patch(s.clone()),
                },
                true,
            ),
            Shape::Swept { profile, d } => done(extruded(profile.clone(), *d)?, true),
            // The normal of the file is that of the profile times the motion.
            Shape::Spun { profile, axis } => done(revolved(profile.clone(), *axis)?, false),
            Shape::Folded { f, major, minor } => {
                // What the circle of the tube sweeps. The part that the points lie on
                // is kept.
                let o = f.o + f.x * *major;
                let upright = Frame { o, x: f.x, y: f.z, z: f.x.cross(f.z) };
                done(revolved(Curve::Circle { f: upright, r: *minor }, *f)?, true)
            }
            Shape::Offset { base, d } => offset(base, *d, points),
            Shape::Blend(b) => b.fitted(points),
        }
    }
}

/// The offset of a surface that has a formula.
fn exact_offset(s: &Surface, d: f64) -> Option<Surface> {
    Some(match s {
        Surface::Plane(f) => Surface::Plane(f.at(f.o + f.z * d)),
        Surface::Cylinder { f, r } if r + d > 1e-9 => Surface::Cylinder { f: *f, r: r + d },
        Surface::Sphere { f, r } if r + d > 1e-9 => Surface::Sphere { f: *f, r: r + d },
        Surface::Cone { f, r, sin, cos } => {
            Surface::Cone { f: f.at(f.o - f.z * (d * sin)), r: r + d * cos, sin: *sin, cos: *cos }
        }
        Surface::Torus { f, major, minor } if minor + d > 1e-9 && minor + d < *major => {
            Surface::Torus { f: *f, major: *major, minor: minor + d }
        }
        _ => return None,
    })
}

fn offset(base: &Shape, d: f64, points: &[Point]) -> std::result::Result<Fitted, String> {
    let base = base.fitted(points)?;
    let d = if base.same { d } else { -d };
    let patch = match base.surface {
        SurfaceIn::Exact { surface, same } => {
            let surface = exact_offset(&surface, if same { d } else { -d })
                .ok_or("this offset turns the surface inside out")?;
            return Ok(Fitted { surface: SurfaceIn::Exact { surface, same }, ..base });
        }
        SurfaceIn::Patch(s) => s,
        SurfaceIn::Swept(s) => Arc::new(s.patch(points).map_err(|e| e.to_string())?),
    };
    let (u, v) = patch.domain();
    let at = |u: f64, v: f64| patch.eval(u, v) + patch.normal(u, v) * d;
    let made = NurbsSurface::approximate(at, u, v, 3, CLOSE);
    let (s, report) = made.map_err(|e| format!("this offset cannot be followed: {e}"))?;
    if !(report.max_error <= 100.0 * CLOSE) {
        return Err("this offset has creases and cannot be followed".into());
    }
    let surface = SurfaceIn::Patch(Arc::new(s));
    Ok(Fitted { surface, same: base.same, off: report.max_error.max(base.off) })
}

impl<'f> Geometry<'f> {
    pub fn new(file: &'f File<'f>) -> Geometry<'f> {
        let budget = Cell::new(file.size().saturating_mul(64).saturating_add(1 << 22));
        Geometry { file, budget, surfaces: RefCell::default(), ready: RefCell::default() }
    }

    /// Counts work, and refuses when a file asks for far more than its size
    /// explains.
    pub fn spend(&self, n: Node, work: usize) -> Result<()> {
        self.budget.set(self.budget.get().saturating_sub(work));
        if self.budget.get() > 0 {
            return Ok(());
        }
        let m = "the bodies of this file use the same shapes again and again";
        Err(n.error(ErrorKind::Unsupported, m))
    }

    pub fn point(&self, n: Node, field: &str) -> Result<Point> {
        let v = n.vector(field);
        let v = v.ok_or_else(|| n.error(ErrorKind::Missing, format!("its {field} is missing")))?;
        let p = vec3(v[0], v[1], v[2]) * 1e3;
        if p.abs().max_elem() < HUGE {
            Ok(p)
        } else {
            Err(n.error(ErrorKind::Value, "this point is too far away"))
        }
    }

    pub fn size(&self, n: Node, field: &str) -> Result<f64> {
        let v = n.need_real(field)? * 1e3;
        if v > 1e-9 && v < HUGE {
            Ok(v)
        } else {
            Err(n.error(ErrorKind::Value, format!("its {field} of {v} mm is out of range")))
        }
    }

    /// The frame of a circle or a surface. The oldest files have no x axis.
    pub fn frame(&self, n: Node, origin: &str, axis: &str) -> Result<Frame> {
        let (o, z) = (self.point(n, origin)?, unit(n, axis)?);
        if !n.has("x_axis") {
            return Ok(Frame::from_z(o, z));
        }
        Ok(Frame::from_zx(o, z, unit(n, "x_axis")?))
    }

    /// A surface with the normal that its parameters give it. The sense that is
    /// stored with it is not looked at.
    pub fn surface(&self, n: Node<'f>, depth: u32) -> Result<Arc<Shape>> {
        if depth > MAX_DEPTH {
            return Err(n.error(ErrorKind::Value, "this surface refers to itself"));
        }
        if let Some(s) = self.surfaces.borrow().get(&n.index()) {
            return Ok(s.clone());
        }
        self.spend(n, 16)?;
        let s = Arc::new(self.read_surface(n, depth)?);
        self.surfaces.borrow_mut().insert(n.index(), s.clone());
        Ok(s)
    }

    /// A surface as the kernel has it, if it needs no face to know where the surface
    /// ends.
    pub fn kernel_surface(&self, n: Node<'f>, depth: u32) -> Option<Surface> {
        if let Some(s) = self.ready.borrow().get(&n.index()) {
            return s.clone();
        }
        let s = match &*self.surface(n, depth).ok()? {
            Shape::Exact { surface, .. } => Some(surface.clone()),
            Shape::Patch(s) => plane_of(s).or_else(|| Surface::nurbs(s).ok()),
            Shape::Blend(b) => b.surface().cloned(),
            _ => None,
        };
        self.ready.borrow_mut().insert(n.index(), s.clone());
        s
    }

    fn read_surface(&self, n: Node<'f>, depth: u32) -> Result<Shape> {
        let exact = |surface| Ok(Shape::Exact { surface, turned: false });
        let unsupported = |m: &str| Err(n.error(ErrorKind::Unsupported, m));
        match n.kind() {
            50 => exact(Surface::Plane(self.frame(n, "pvec", "normal")?)),
            51 => {
                let f = self.frame(n, "pvec", "axis")?;
                exact(Surface::Cylinder { f, r: self.size(n, "radius")? })
            }
            52 => {
                let f = self.frame(n, "pvec", "axis")?;
                let r = n.need_real("radius")? * 1e3;
                let (sin, cos) = (n.need_real("sin_half_angle")?, n.need_real("cos_half_angle")?);
                let len = (sin * sin + cos * cos).sqrt();
                let fits = (0.0..HUGE).contains(&r) && (len - 1.0).abs() < 1e-6;
                if !fits || sin.abs() < 1e-9 || cos < 1e-6 {
                    return Err(n.error(ErrorKind::Value, "impossible size of a cone"));
                }
                let turned = sin < 0.0;
                let f = if turned { f.flipped() } else { f };
                let surface = Surface::Cone { f, r, sin: sin.abs() / len, cos: cos / len };
                Ok(Shape::Exact { surface, turned })
            }
            53 => {
                let f = self.frame(n, "centre", if n.has("axis") { "axis" } else { "centre" });
                // The oldest files give a sphere no axis.
                let f = if n.has("axis") { f? } else { Frame::WORLD.at(self.point(n, "centre")?) };
                exact(Surface::Sphere { f, r: self.size(n, "radius")? })
            }
            54 => {
                let f = self.frame(n, "centre", "axis")?;
                let major = n.need_real("major_radius")? * 1e3;
                let minor = self.size(n, "minor_radius")?;
                // The tube may just reach the axis, up to rounding.
                let minor = if (minor - major).abs() < 1e-9 * major { major } else { minor };
                if !(major.abs() < HUGE) {
                    return Err(n.error(ErrorKind::Value, "impossible size of a torus"));
                }
                if major < minor {
                    return Ok(Shape::Folded { f, major, minor });
                }
                exact(Surface::Torus { f, major, minor })
            }
            56 => Ok(Shape::Blend(Box::new(self.blend(n, depth)?))),
            60 => {
                let below = n.need("surface")?;
                let base = self.surface(below, depth + 1)?;
                // The distance counts along the normal that the sense of the base gives.
                let d = n.need_real("offset")? * if sense(below)? { 1e3 } else { -1e3 };
                if d.abs() >= HUGE {
                    return Err(n.error(ErrorKind::Value, "this offset is too far"));
                }
                if let Shape::Exact { surface, turned } = &*base {
                    return match exact_offset(surface, d) {
                        Some(surface) => Ok(Shape::Exact { surface, turned: *turned }),
                        None => unsupported("this offset turns the surface inside out"),
                    };
                }
                Ok(Shape::Offset { base, d })
            }
            67 => {
                let profile = self.curve(n.need("section")?, depth + 1)?;
                Ok(Shape::Swept { profile, d: unit(n, "sweep")? })
            }
            68 => {
                let profile = self.curve(n.need("profile")?, depth + 1)?;
                let axis = Frame::from_z(self.point(n, "base")?, unit(n, "axis")?);
                Ok(Shape::Spun { profile, axis })
            }
            124 => Ok(Shape::Patch(Arc::new(self.patch(n)?))),
            120 => unsupported("surfaces of other programs are not supported"),
            _ => unsupported("surfaces of this type are not supported"),
        }
    }

    fn patch(&self, n: Node) -> Result<NurbsSurface> {
        let s = n.need("nurbs")?;
        let size = |field: &str| s.int(field).max(0) as usize;
        let (u_degree, v_degree) = (size("u_degree"), size("v_degree"));
        let (u_count, v_count) = (size("n_u_vertices"), size("n_v_vertices"));
        let (dim, rational) = (size("vertex_dim"), s.logical("rational"));
        let values = s.need("bspline_vertices")?.list("vertices");
        self.spend(n, values.len())?;
        let wrong = |m: &str| -> XtError { s.error(ErrorKind::Value, m) };
        let fits = u_count.checked_mul(v_count).and_then(|c| c.checked_mul(dim));
        let degrees = u_degree >= 1 && v_degree >= 1 && u_count > u_degree && v_count > v_degree;
        if fits != Some(values.len()) || dim != 3 + rational as usize || !degrees {
            return Err(wrong("its control points do not fit its sizes"));
        }
        if values.iter().any(|x| x.is_nan()) {
            return Err(wrong("a coordinate of a control point is missing"));
        }
        let mut points = Vec::with_capacity(u_count * v_count);
        let mut weights = rational.then(Vec::new);
        for p in values.chunks_exact(dim) {
            let mut w = 1.0;
            if let Some(list) = &mut weights {
                w = p[3];
                if !(w > 0.0) {
                    return Err(wrong("a weight is not positive"));
                }
                list.push(w);
            }
            points.push(vec3(p[0], p[1], p[2]) * (1e3 / w));
        }
        let patch = BsplineSurface {
            u_degree,
            v_degree,
            u_count,
            v_count,
            points,
            weights,
            u_knots: knots(s, "n_u_knots", "u_knot_mult", "u_knots", u_count + u_degree + 1)?,
            v_knots: knots(s, "n_v_knots", "v_knot_mult", "v_knots", v_count + v_degree + 1)?,
        };
        patch.to_nurbs().map_err(|m| s.error(ErrorKind::Value, m.to_string()))
    }
}
