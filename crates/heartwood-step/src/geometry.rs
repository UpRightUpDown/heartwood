//! Points, placements, curves and surfaces of a file, turned into kernel
//! geometry in millimetres.

use crate::error::ErrorKind;
use crate::nurbs::{BsplineCurve, BsplineSurface, line_or_circle, plane_of, tidy_curve};
use crate::part21::{Cursor, Entity, File, Result, Value};
use crate::sweep::Sweep;
use heartwood::geom::nurbs::{NurbsCurve, NurbsError, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Frame, HALF_PI, Point, Transform, Vec3};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

/// Coordinates beyond this (in millimetres) are taken for garbage.
const HUGE: f64 = 1e12;
/// How far instances may refer to each other through wrappers.
const MAX_DEPTH: u32 = 16;

/// The last directions read, by instance number. Most placements of a file
/// share a handful of them.
type Directions = [Cell<(u64, Vec3)>; 16];

/// Reads geometry in the units of one representation.
pub struct Geometry<'f, 'a> {
    pub file: &'f File<'a>,
    /// Millimetres in one unit of length.
    pub length: f64,
    /// Radians in one unit of angle.
    pub angle: f64,
    /// How far apart, in millimetres, things may be that the file means to be together.
    /// Zero if it does not say.
    pub accuracy: f64,
    /// Bytes of the file that may still be read, for all solids together.
    budget: &'f Cell<usize>,
    recent: Directions,
    /// The free-form surfaces read so far. Many faces can lie on one of them.
    patches: RefCell<HashMap<u64, Arc<NurbsSurface>>>,
}

/// A curve of the file. `same` is false when the kernel curve runs the other
/// way. A NURBS curve may still have corners.
pub struct CurveIn {
    pub curve: Curve,
    pub same: bool,
}

/// A surface of the file.
#[derive(Clone)]
pub enum SurfaceIn {
    /// `same` is false when the kernel's natural normal points against that of
    /// the file.
    Exact { surface: Surface, same: bool },
    /// A free-form surface as it is in the file, with the same natural normal.
    /// It may have creases and gaps.
    Patch(Arc<NurbsSurface>),
    /// The same, but how far it has to reach depends on the face.
    Swept(Sweep),
}

impl<'f, 'a> Geometry<'f, 'a> {
    pub fn new(file: &'f File<'a>, length: f64, angle: f64, budget: &'f Cell<usize>) -> Self {
        let recent = std::array::from_fn(|_| Cell::new((u64::MAX, Vec3::ZERO)));
        Geometry {
            file,
            length,
            angle,
            accuracy: 0.0,
            budget,
            recent,
            patches: RefCell::default(),
        }
    }
    pub fn get(&self, id: u64) -> Result<Entity> {
        let Some(i) = self.file.position(id) else {
            let m = format!("#{id} does not exist");
            return Err(crate::StepError::new(ErrorKind::Missing, 0, m));
        };
        let (e, next) = (self.file.entities()[i], self.file.entities().get(i + 1));
        let end = next.map_or(self.file.text().len(), |x| x.at);
        self.budget.set(self.budget.get().saturating_sub(end - e.at));
        if self.budget.get() == 0 {
            let m = "the solids of this file use the same shapes again and again";
            return Err(self.file.error(e, ErrorKind::Unsupported, m));
        }
        Ok(e)
    }
    fn wrong(&self, e: Entity, want: &str) -> crate::StepError {
        self.file.wrong(e, want)
    }
    fn size(&self, e: Entity, v: f64) -> Result<f64> {
        let v = v * self.length;
        if v > 1e-9 && v < HUGE {
            Ok(v)
        } else {
            Err(self.file.error(
                e,
                ErrorKind::Value,
                format!("a size of {v} mm is out of range"),
            ))
        }
    }

    pub fn point(&self, id: u64) -> Result<Point> {
        let e = self.get(id)?;
        let (name, mut c) = self.file.record(e)?;
        if name != b"CARTESIAN_POINT" {
            return Err(self.wrong(e, "CARTESIAN_POINT"));
        }
        c.skip()?;
        self.coordinates(e, &mut c)
    }

    /// A list of up to three coordinates in the parameters of `e`.
    pub fn coordinates(&self, e: Entity, c: &mut Cursor) -> Result<Point> {
        c.open()?;
        let mut p = [0.0; 3];
        for x in &mut p {
            if !c.more() {
                break;
            }
            *x = c.real()? * self.length;
        }
        let p = Vec3::new(p[0], p[1], p[2]);
        if p.abs().max_elem() < HUGE {
            Ok(p)
        } else {
            Err(self
                .file
                .error(e, ErrorKind::Value, "this point is too far away"))
        }
    }

    pub fn direction(&self, id: u64) -> Result<Vec3> {
        let slot = &self.recent[(id % 16) as usize];
        let (known, d) = slot.get();
        if known == id && id != u64::MAX {
            return Ok(d);
        }
        let d = self.read_direction(id)?;
        slot.set((id, d));
        Ok(d)
    }

    fn read_direction(&self, id: u64) -> Result<Vec3> {
        let e = self.get(id)?;
        let (name, mut c) = self.file.record(e)?;
        if name != b"DIRECTION" {
            return Err(self.wrong(e, "DIRECTION"));
        }
        c.skip()?;
        c.open()?;
        let mut p = [0.0; 3];
        for x in &mut p {
            if !c.more() {
                break;
            }
            *x = c.real()?;
        }
        let d = Vec3::new(p[0], p[1], p[2]);
        // A unit vector stays as it is, to the last bit.
        let n = d.norm();
        if (n - 1.0).abs() < 1e-15 {
            return Ok(d);
        }
        d.try_unit().ok_or_else(|| {
            self.file
                .error(e, ErrorKind::Value, "this direction has no length")
        })
    }

    /// `AXIS2_PLACEMENT_3D`, or `AXIS1_PLACEMENT` with any x axis.
    pub fn placement(&self, id: u64) -> Result<Frame> {
        let e = self.get(id)?;
        let (name, mut c) = self.file.record(e)?;
        let full = match name {
            b"AXIS2_PLACEMENT_3D" => true,
            b"AXIS1_PLACEMENT" => false,
            _ => return Err(self.wrong(e, "AXIS2_PLACEMENT_3D")),
        };
        c.skip()?;
        let o = self.point(c.reference()?)?;
        let z = match c.optional_reference()? {
            Some(z) => self.direction(z)?,
            None => Vec3::Z,
        };
        let x = if full && c.more() {
            c.optional_reference()?
        } else {
            None
        };
        let x = match x {
            Some(x) => self.direction(x)?,
            None => Vec3::X,
        };
        Ok(Frame::from_zx(o, z, x))
    }

    /// The motion and scale of a `CARTESIAN_TRANSFORMATION_OPERATOR_3D`, or
    /// `None` for an instance of another kind.
    pub fn operator(&self, id: u64) -> Result<Option<Transform>> {
        let e = self.get(id)?;
        let (name, mut c) = self.file.record(e)?;
        if name != b"CARTESIAN_TRANSFORMATION_OPERATOR_3D" {
            return Ok(None);
        }
        // The names in front of the last five parameters are one or three.
        let (mut rest, mut count) = (c, 0);
        while rest.more() {
            rest.skip()?;
            count += 1;
        }
        for _ in 5..count {
            c.skip()?;
        }
        let axis = |c: &mut Cursor| {
            let d = c.optional_reference()?;
            d.map(|d| self.direction(d)).transpose()
        };
        let (x, y) = (axis(&mut c)?, axis(&mut c)?);
        let t = self.point(c.reference()?)?;
        let mut rest = c;
        let scale = if let Value::Omitted = rest.value()? {
            c = rest;
            1.0
        } else {
            c.real()?
        };
        if !(1e-6..1e6).contains(&scale.abs()) {
            let m = "the scale of this placement makes no sense";
            return Err(self.file.error(e, ErrorKind::Value, m));
        }
        let z = axis(&mut c)?;
        // The standard takes z for a third axis that is left out. The first two
        // may contradict that, and then they count.
        let z = match (x, y, z) {
            (_, _, Some(z)) => z,
            (Some(x), Some(y), None) if x.z.abs().max(y.z.abs()) > 1e-9 => {
                x.cross(y).try_unit().unwrap_or(Vec3::Z)
            }
            _ => Vec3::Z,
        };
        let f = Frame::from_zx(t, z, x.unwrap_or(Vec3::X));
        let mirrored = y.is_some_and(|y| y.dot(f.y) < 0.0);
        let y = if mirrored { -f.y } else { f.y };
        // The standard wants a scale above zero, but OpenCASCADE writes -1 for a
        // mirror image.
        Ok(Some(Transform {
            cols: [f.x, y, f.z].map(|a| a * scale.signum()),
            t,
            scale: scale.abs(),
        }))
    }

    pub fn curve(&self, id: u64) -> Result<CurveIn> {
        self.curve_at(id, 0)
    }

    fn curve_at(&self, id: u64, depth: u32) -> Result<CurveIn> {
        let e = self.get(id)?;
        if depth > MAX_DEPTH {
            return Err(self
                .file
                .error(e, ErrorKind::Value, "this curve refers to itself"));
        }
        let (name, mut c) = self.file.record(e)?;
        let exact = |curve| Ok(CurveIn { curve, same: true });
        match name {
            b"LINE" => {
                c.skip()?;
                let o = self.point(c.reference()?)?;
                exact(Curve::Line {
                    o,
                    d: self.vector(c.reference()?)?,
                })
            }
            b"CIRCLE" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                exact(Curve::Circle {
                    f,
                    r: self.size(e, c.real()?)?,
                })
            }
            b"ELLIPSE" | b"HYPERBOLA" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                let (a, b) = (self.size(e, c.real()?)?, self.size(e, c.real()?)?);
                exact(match name {
                    b"HYPERBOLA" => Curve::Hyperbola { f, a, b },
                    _ if a == b => Curve::Circle { f, r: a },
                    _ => Curve::Ellipse { f, a, b },
                })
            }
            b"PARABOLA" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                exact(Curve::Parabola {
                    f,
                    focal: self.size(e, c.real()?)?,
                })
            }
            b"SURFACE_CURVE" | b"SEAM_CURVE" | b"INTERSECTION_CURVE" => {
                c.skip()?;
                self.curve_at(c.reference()?, depth + 1)
            }
            b"TRIMMED_CURVE" => {
                c.skip()?;
                let mut base = self.curve_at(c.reference()?, depth + 1)?;
                c.skip()?;
                c.skip()?;
                base.same ^= !c.boolean()?;
                Ok(base)
            }
            b"POLYLINE" => {
                c.skip()?;
                c.open()?;
                let mut points = Vec::new();
                while c.more() {
                    points.push(self.point(c.reference()?)?);
                }
                let line = match points[..] {
                    [a, .., b] => (b - a).try_unit().map(|d| (a, d)),
                    _ => None,
                };
                match line {
                    Some((o, d)) if points.iter().all(|p| (*p - o).reject(d).norm() < 1e-9) => {
                        exact(Curve::Line { o, d })
                    }
                    _ => {
                        points.dedup_by(|a, b| a.dist(*b) < 1e-9);
                        let last = points.len().max(1) as f64 - 1.0;
                        let mut knots: Vec<f64> = (0..points.len()).map(|i| i as f64).collect();
                        knots.insert(0, 0.0);
                        knots.push(last);
                        let c = NurbsCurve::new(1, knots, points, None);
                        exact(Curve::Nurbs(Arc::new(c.map_err(|m| self.refused(e, m))?)))
                    }
                }
            }
            _ => match BsplineCurve::read(self.file, e, &mut |id| self.point(id))? {
                Some(s) => {
                    let s = s.to_nurbs().map_err(|m| self.refused(e, m))?;
                    exact(match line_or_circle(&s) {
                        Some(curve) => curve,
                        None => Curve::Nurbs(Arc::new(tidy_curve(s))),
                    })
                }
                None => Err(self.wrong(e, "a curve")),
            },
        }
    }

    /// What the kernel says about a curve or surface that it cannot take.
    fn refused(&self, e: Entity, m: NurbsError) -> crate::StepError {
        let kind = match m {
            NurbsError::Degree(_) => ErrorKind::Unsupported,
            _ => ErrorKind::Value,
        };
        self.file.error(e, kind, m.to_string())
    }

    fn unsupported(&self, e: Entity, m: &str) -> crate::StepError {
        self.file.error(e, ErrorKind::Unsupported, m)
    }

    fn vector(&self, id: u64) -> Result<Vec3> {
        let e = self.get(id)?;
        let (name, mut c) = self.file.record(e)?;
        match name {
            b"VECTOR" => {
                c.skip()?;
                // The length says nothing about a line, and may be zero for an edge
                // without length.
                let d = self.direction(c.reference()?)?;
                Ok(if c.real()? < 0.0 { -d } else { d })
            }
            b"DIRECTION" => self.direction(id),
            _ => Err(self.wrong(e, "VECTOR")),
        }
    }

    pub fn surface(&self, id: u64) -> Result<SurfaceIn> {
        self.surface_at(id, 0)
    }

    fn surface_at(&self, id: u64, depth: u32) -> Result<SurfaceIn> {
        let e = self.get(id)?;
        if depth > MAX_DEPTH {
            return Err(self
                .file
                .error(e, ErrorKind::Value, "this surface refers to itself"));
        }
        if let Some(s) = self.patches.borrow().get(&id) {
            return Ok(SurfaceIn::Patch(s.clone()));
        }
        let (name, mut c) = self.file.record(e)?;
        let natural = |surface| {
            Ok(SurfaceIn::Exact {
                surface,
                same: true,
            })
        };
        match name {
            b"PLANE" => {
                c.skip()?;
                natural(Surface::Plane(self.placement(c.reference()?)?))
            }
            b"CYLINDRICAL_SURFACE" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                natural(Surface::Cylinder {
                    f,
                    r: self.size(e, c.real()?)?,
                })
            }
            b"SPHERICAL_SURFACE" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                natural(Surface::Sphere {
                    f,
                    r: self.size(e, c.real()?)?,
                })
            }
            b"CONICAL_SURFACE" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                let r = c.real()? * self.length;
                let a = c.real()? * self.angle;
                if !(0.0..HUGE).contains(&r) || a.abs() < 1e-9 || a.abs() > HALF_PI - 1e-6 {
                    return Err(self
                        .file
                        .error(e, ErrorKind::Value, "impossible size of a cone"));
                }
                natural(Surface::cone(f, r, a))
            }
            b"TOROIDAL_SURFACE" | b"DEGENERATE_TOROIDAL_SURFACE" => {
                c.skip()?;
                let f = self.placement(c.reference()?)?;
                let major = c.real()?;
                let mut inner = major < 0.0;
                let (major, minor) = (self.size(e, major.abs())?, self.size(e, c.real()?)?);
                // The tube may just reach the axis. In inches both numbers are rounded.
                let minor = if (minor - major).abs() < 1e-9 * major { major } else { minor };
                // A tube that is wider than the ring meets itself on the axis. That makes
                // two surfaces, one in the other. The inner one has a flag, or a negative
                // radius as in the kernel. With the flag its circles are gone through from
                // the far side of the axis, and so the normal points towards the axis.
                let mut same = true;
                if name == b"DEGENERATE_TOROIDAL_SURFACE" && !c.boolean()? && major < minor {
                    (inner, same) = (true, false);
                }
                let major = if inner && major < minor { -major } else { major };
                let surface = Surface::Torus { f, major, minor };
                Ok(SurfaceIn::Exact { surface, same })
            }
            b"SURFACE_OF_LINEAR_EXTRUSION" => {
                c.skip()?;
                let profile = self.profile(c.reference()?, depth)?;
                let d = self.vector(c.reference()?)?;
                if let Some(s) = extrusion(&profile, d) {
                    return Ok(s);
                }
                if let Some((_, n)) = profile.plane()
                    && n.dot(d).abs() < 1e-9
                {
                    return Err(self.unsupported(e, "a flat curve extruded within its own plane"));
                }
                if matches!(profile, Curve::Line { .. }) {
                    let m = "a line extruded along itself is no surface";
                    return Err(self.file.error(e, ErrorKind::Value, m));
                }
                Ok(SurfaceIn::Swept(Sweep::Along { profile, d }))
            }
            b"SURFACE_OF_REVOLUTION" => {
                c.skip()?;
                let profile = self.profile(c.reference()?, depth)?;
                let axis = self.placement(c.reference()?)?;
                if let Some(s) = revolution(&profile, &axis) {
                    return Ok(s);
                }
                if let Curve::Line { d, .. } = &profile
                    && d.cross(axis.z).norm() < 1e-9
                {
                    let m = "a line turned about itself is no surface";
                    return Err(self.file.error(e, ErrorKind::Value, m));
                }
                Ok(SurfaceIn::Swept(Sweep::About { profile, axis }))
            }
            b"RECTANGULAR_TRIMMED_SURFACE" | b"CURVE_BOUNDED_SURFACE" => {
                c.skip()?;
                self.surface_at(c.reference()?, depth + 1)
            }
            b"OFFSET_SURFACE" => {
                c.skip()?;
                let base = self.surface_at(c.reference()?, depth + 1)?;
                let free = "an offset of a free-form surface is not supported";
                let SurfaceIn::Exact { surface, same } = base else {
                    return Err(self.unsupported(e, free));
                };
                let d = c.real()? * self.length;
                let d = if same { d } else { -d };
                let surface = match surface {
                    Surface::Plane(f) => Surface::Plane(f.at(f.o + f.z * d)),
                    Surface::Cylinder { f, r } => Surface::Cylinder { f, r: r + d },
                    Surface::Sphere { f, r } => Surface::Sphere { f, r: r + d },
                    Surface::Cone { f, r, sin, cos } => Surface::Cone {
                        f: f.at(f.o - f.z * (d * sin)),
                        r: r + d * cos,
                        sin,
                        cos,
                    },
                    Surface::Torus { f, major, minor } => Surface::Torus {
                        f,
                        major,
                        minor: minor + d,
                    },
                    Surface::Nurbs(_) => return Err(self.unsupported(e, free)),
                };
                let ok = match &surface {
                    Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r > 1e-9,
                    Surface::Torus { major, minor, .. } => *minor > 1e-9 && minor < major,
                    _ => true,
                };
                if !ok || d.abs() > HUGE {
                    return Err(self.unsupported(e, "this offset turns the surface inside out"));
                }
                Ok(SurfaceIn::Exact { surface, same })
            }
            _ => match BsplineSurface::read(self.file, e, &mut |id| self.point(id))? {
                Some(s) => {
                    let s = s.to_nurbs().map_err(|m| self.refused(e, m))?;
                    match plane_of(&s) {
                        Some(surface) => natural(surface),
                        None => {
                            let s = Arc::new(s);
                            self.patches.borrow_mut().insert(id, s.clone());
                            Ok(SurfaceIn::Patch(s))
                        }
                    }
                }
                None => Err(self.wrong(e, "a surface")),
            },
        }
    }

    /// A profile curve. Direction matters for the normal of the swept surface.
    fn profile(&self, id: u64, depth: u32) -> Result<Curve> {
        let CurveIn { curve, same } = self.curve_at(id, depth + 1)?;
        if same {
            return Ok(curve);
        }
        Ok(match curve {
            Curve::Line { o, d } => Curve::Line { o, d: -d },
            Curve::Circle { f, r } => Curve::Circle { f: f.flipped(), r },
            Curve::Ellipse { f, a, b } => Curve::Ellipse {
                f: f.flipped(),
                a,
                b,
            },
            Curve::Parabola { f, focal } => Curve::Parabola {
                f: f.flipped(),
                focal,
            },
            Curve::Hyperbola { f, a, b } => Curve::Hyperbola {
                f: f.flipped(),
                a,
                b,
            },
            Curve::Nurbs(c) => Curve::Nurbs(Arc::new(c.reversed())),
            c => c,
        })
    }
}

/// `profile(u) + v d`
pub fn extrusion(profile: &Curve, d: Vec3) -> Option<SurfaceIn> {
    match profile {
        Curve::Line { o, d: along } => {
            let n = along.cross(d);
            (n.norm() > 1e-9).then(|| SurfaceIn::Exact {
                surface: Surface::Plane(Frame::from_zx(*o, n, *along)),
                same: true,
            })
        }
        Curve::Circle { f, r } if f.z.cross(d).norm() < 1e-9 => Some(SurfaceIn::Exact {
            surface: Surface::Cylinder { f: *f, r: *r },
            same: f.z.dot(d) > 0.0,
        }),
        _ => None,
    }
}

/// The surface that `profile` sweeps when it turns about the z axis of `axis`.
pub fn revolution(profile: &Curve, axis: &Frame) -> Option<SurfaceIn> {
    let (o, z) = (axis.o, axis.z);
    let foot = |p: Point| o + z * (p - o).dot(z);
    let (surface, t) = match profile {
        Curve::Line { o: p, d } => {
            let along = d.dot(z);
            let away = *p - foot(*p);
            if d.cross(z).norm() < 1e-9 {
                let r = away.norm();
                if r < 1e-9 {
                    return None;
                }
                (
                    Surface::Cylinder {
                        f: Frame::from_zx(foot(*p), z, away),
                        r,
                    },
                    0.0,
                )
            } else if along.abs() < 1e-9 {
                // On the side of the axis the file starts from. The other side
                // has the opposite normal.
                let t = if z.cross(away).cross(*d).norm() > 1e-9 {
                    0.0
                } else {
                    1.0
                };
                (Surface::Plane(Frame::from_zx(foot(*p), z, *d)), t)
            } else {
                let square = d.cross(z).unit();
                if (*p - o).dot(square).abs() > 1e-9 * (1.0 + away.norm()) {
                    return None;
                }
                // A point of the profile on the side the file starts from.
                let t = if away.norm() > 1e-9 { 0.0 } else { 1.0 };
                let q = *p + *d * t;
                let away = q - foot(q);
                let out = d.dot(away.unit());
                let up = if out * along > 0.0 { z } else { -z };
                let half = heartwood::math::atan2(out.abs(), along.abs());
                (
                    Surface::cone(Frame::from_zx(foot(q), up, away), away.norm(), half),
                    t,
                )
            }
        }
        Curve::Circle { f, r } => {
            let c = foot(f.o);
            let major = f.o.dist(c);
            let reach = 1e-9 * (1.0 + r + major);
            if f.z.dot(z).abs() > 1e-9 || (f.o - o).dot(f.z).abs() > reach {
                return None;
            }
            // The half of the circle around its x axis counts for a sphere.
            let t = if f.x.cross(z).norm() > 0.1 { 0.0 } else { 0.7 };
            if major <= reach {
                (
                    Surface::Sphere {
                        f: Frame::from_zx(c, z, f.x),
                        r: *r,
                    },
                    t,
                )
            } else if major > *r {
                (
                    Surface::Torus {
                        f: Frame::from_zx(c, z, f.o - c),
                        major,
                        minor: *r,
                    },
                    t,
                )
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let (p, d) = profile.d1(t);
    let natural = z.cross(p - o).cross(d);
    Some(SurfaceIn::Exact {
        same: natural.dot(surface.normal(p)) > 0.0,
        surface,
    })
}

/// A cone in a file reaches over its tip onto a second, mirrored cone. The
/// kernel keeps one of the two: the one that `p` lies on.
pub fn cone_side(s: Surface, p: Point) -> Surface {
    let Surface::Cone { f, r, sin, cos } = &s else {
        return s;
    };
    let Some(apex) = s.apex() else { return s };
    let h = (p - apex).dot(f.z);
    if h >= 0.0 {
        return s;
    }
    // Same size of circle at the same distance on the other side of the tip.
    let o = apex + (apex - f.o);
    Surface::Cone {
        f: f.flipped().at(o),
        r: *r,
        sin: *sin,
        cos: *cos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::vec::vec3;

    #[test]
    fn swept_surfaces_become_analytic_with_the_right_normal() {
        let axis = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(0.2, 0.3, 1.0));
        let at = |x: f64, z: f64| axis.to_world(vec3(x, 0.0, z));
        let up = Frame {
            o: at(5.0, 1.0),
            x: axis.x,
            y: axis.z,
            z: axis.x.cross(axis.z),
        };
        let profiles = [
            Curve::line(at(4.0, 0.0), at(4.0, 3.0)),
            Curve::line(at(1.0, 0.0), at(4.0, 0.0)),
            Curve::line(at(4.0, 0.0), at(2.0, 3.0)),
            Curve::line(at(0.0, 0.0), at(2.0, -3.0)),
            Curve::Circle { f: up, r: 2.0 },
            Curve::Circle {
                f: up.at(at(0.0, 1.0)),
                r: 2.0,
            },
        ];
        for c in &profiles {
            for flip in [false, true] {
                let c = match c {
                    Curve::Line { o, d } if flip => Curve::Line { o: *o, d: -*d },
                    Curve::Circle { f, r } if flip => Curve::Circle {
                        f: f.flipped(),
                        r: *r,
                    },
                    c => c.clone(),
                };
                let Some(SurfaceIn::Exact { surface, same }) = revolution(&c, &axis) else {
                    panic!("{c:?}")
                };
                for k in 1..8 {
                    let t = if matches!(c, Curve::Line { .. }) {
                        if flip && c.eval(1.0).dist(at(0.0, 0.0)) < 2.0 {
                            -0.3 * k as f64
                        } else {
                            0.3 * k as f64
                        }
                    } else {
                        -1.4 + 0.33 * k as f64
                    };
                    let p = c.eval(t);
                    let (_, d) = c.d1(t);
                    let surface = cone_side(surface.clone(), p);
                    assert!(surface.dist(p).abs() < 1e-12, "{surface:?}");
                    let n = axis.z.cross(p - axis.o).cross(d);
                    if n.norm() > 1e-3 {
                        assert_eq!(n.dot(surface.normal(p)) > 0.0, same, "{c:?} {t}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_other_side_of_a_cone() {
        let s = Surface::cone(
            Frame::from_z(vec3(1.0, 0.0, 0.0), vec3(0.1, 1.0, 2.0)),
            2.0,
            0.5,
        );
        let apex = s.apex().unwrap();
        let p = s.eval(heartwood::math::vec::vec2(0.7, 3.0));
        let q = apex + (apex - p);
        let t = cone_side(s.clone(), q);
        assert!(t.dist(q).abs() < 1e-12 && t.apex().unwrap().dist(apex) < 1e-12);
        assert_eq!(cone_side(s.clone(), p), s);
    }
}
