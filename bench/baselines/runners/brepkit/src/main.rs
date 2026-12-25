//! brepkit as one of the measured kernels.
//!
//! Its volumes come from exact integrals where it has them, and otherwise from a
//! mesh with a chord of 0.001 mm.

use brepkit_check::classify::{ClassifyOptions, PointClassification, SolidClassifier};
use brepkit_io::step::{read_step, write_step};
use brepkit_math::mat::Mat4;
use brepkit_math::nurbs::curve::NurbsCurve;
use brepkit_math::nurbs::intersection::intersect_nurbs_nurbs;
use brepkit_math::nurbs::surface::NurbsSurface;
use brepkit_math::vec::{Point2, Point3};
use brepkit_operations::blend_ops::{chamfer_v2, fillet_v2};
use brepkit_operations::boolean::{
    BooleanOp, BooleanOptions, boolean, compound_cut, mesh_fallback_count,
};
use brepkit_operations::compound_ops::fuse_all;
use brepkit_operations::copy::copy_and_transform_solid;
use brepkit_operations::distance::{point_to_edge, point_to_face, solid_to_solid_distance};
use brepkit_operations::draft::draft;
use brepkit_operations::extrude::extrude;
use brepkit_operations::loft::{loft, loft_smooth};
use brepkit_operations::measure::{face_area, solid_volume};
use brepkit_operations::offset_v2::{offset_solid_arc_v2, offset_solid_v2};
use brepkit_operations::primitives as prim;
use brepkit_operations::projection::project_edges;
use brepkit_operations::section::section;
use brepkit_operations::shell_op::shell;
use brepkit_operations::split::split;
use brepkit_operations::tessellate::tessellate_solid_with_tolerance;
use brepkit_operations::transform::transform_solid;
use brepkit_operations::validate::validate_solid;
use brepkit_topology::Topology;
use brepkit_topology::builder::make_planar_face;
use brepkit_topology::compound::Compound;
use brepkit_topology::edge::{Edge, EdgeCurve, EdgeId};
use brepkit_topology::explorer::{solid_edges, solid_faces};
use brepkit_topology::face::{Face, FaceId, FaceSurface};
use brepkit_topology::solid::SolidId;
use brepkit_topology::vertex::Vertex;
use brepkit_topology::wire::{OrientedEdge, Wire};
use kernel_bench::{Error, Frame, KNOTS, Kernel, Mesh, Res, Shape, Sheet, Vec3, aside, station};

struct Brepkit {
    /// All solids live here, and solids are numbers.
    t: Topology,
    /// How many results came out of its booleans of meshes up to now.
    meshes: u64,
    /// Whether free-form surfaces met since the last run.
    splines: bool,
}

/// brepkit keeps the curves in which free-form surfaces met lately, so a second
/// run would only look them up. There is no call to empty that store. It holds
/// 2^19 points, so one pair of surfaces with exactly as many pushes out the rest.
fn forget() -> Res<()> {
    let sheet = |n: usize, z: f64| {
        // Neither is flat, and they are far apart, so there is nothing to find.
        let row =
            |x: f64| (0..n).map(|j| Point3::new(x, j as f64, z + x * (j % 2) as f64)).collect();
        let knots =
            [0.0].into_iter().chain((0..n).map(|j| j as f64)).chain([n as f64 - 1.0]).collect();
        NurbsSurface::new(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            knots,
            vec![row(0.0), row(1.0)],
            vec![vec![1.0; n]; 2],
        )
    };
    intersect_nurbs_nurbs(&sheet(2, 0.0)?, &sheet((1 << 18) - 2, 1000.0)?, 5, 0.0)?;
    Ok(())
}

/// The free-form surface `heights` above its frame.
fn sheet(at: &Frame, heights: &[Vec<f64>]) -> Res<NurbsSurface> {
    let m = matrix(at);
    let grid: Vec<Vec<Point3>> = (heights.iter().enumerate())
        .map(|(i, row)| {
            row.iter()
                .enumerate()
                .map(|(j, z)| m.mul_point(Point3::new(station(i), station(j), *z)))
                .collect()
        })
        .collect();
    let ones = grid.iter().map(|row| vec![1.0; row.len()]).collect();
    Ok(NurbsSurface::new(3, 3, KNOTS.to_vec(), KNOTS.to_vec(), grid, ones)?)
}

fn matrix(f: &Frame) -> Mat4 {
    let row = |i: usize| [f.x[i], f.y[i], f.z[i], f.o[i]];
    Mat4([row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]])
}
fn point(p: &Vec3) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}

fn direction(p: &Vec3) -> brepkit_math::vec::Vec3 {
    brepkit_math::vec::Vec3::new(p[0], p[1], p[2])
}

/// How long some lines of a picture are.
fn length(lines: &[Vec<Point2>]) -> f64 {
    let far = |p: &[Point2]| (p[1].x() - p[0].x()).hypot(p[1].y() - p[0].y());
    lines.iter().flat_map(|l| l.windows(2)).map(far).sum()
}

/// The free-form surface with its four borders, moved down along z by `depth`.
fn slab(t: &mut Topology, heights: &[Vec<f64>], depth: f64) -> Res<SolidId> {
    let surface = sheet(
        &Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] },
        heights,
    )?;
    let grid = surface.control_points().to_vec();
    let n = grid.len() - 1;
    let corner = [grid[0][0], grid[n][0], grid[n][n], grid[0][n]]
        .map(|p| t.add_vertex(Vertex::new(p, 1e-7)));
    let column = |j: usize| grid.iter().map(|row| row[j]).collect::<Vec<_>>();
    // Each border runs with its parameter, so two of them are walked backwards.
    let borders = [
        (0, 1, column(0), true),
        (1, 2, grid[n].clone(), true),
        (3, 2, column(n), false),
        (0, 3, grid[0].clone(), false),
    ];
    let mut wire = Vec::new();
    for (from, to, points, forward) in borders {
        let ones = vec![1.0; points.len()];
        let curve = EdgeCurve::NurbsCurve(NurbsCurve::new(3, KNOTS.to_vec(), points, ones)?);
        wire.push(OrientedEdge::new(
            t.add_edge(Edge::new(corner[from], corner[to], curve)),
            forward,
        ));
    }
    let wire = t.add_wire(Wire::new(wire, true)?);
    let face = t.add_face(Face::new(wire, vec![], FaceSurface::Nurbs(surface)));
    Ok(extrude(t, face, direction(&[0.0, 0.0, -1.0]), depth)?)
}

impl Brepkit {
    fn edges(&self, a: SolidId, at: &[Vec3]) -> Res<Vec<EdgeId>> {
        aside(|| {
            let all = solid_edges(&self.t, a)?;
            let far = |e: EdgeId, p: &Vec3| {
                point_to_edge(&self.t, point(p), e).map_or(f64::MAX, |d| d.distance)
            };
            let near = |p| {
                all.iter()
                    .copied()
                    .min_by(|a, b| far(*a, p).total_cmp(&far(*b, p)))
                    .expect("a solid has edges")
            };
            Ok(at.iter().map(near).collect())
        })
    }
    fn faces(&self, a: SolidId, at: &[Vec3]) -> Res<Vec<FaceId>> {
        aside(|| {
            let all = solid_faces(&self.t, a)?;
            let far =
                |f, p: &Vec3| point_to_face(&self.t, point(p), f).map_or(f64::MAX, |d| d.distance);
            let near = |p| {
                all.iter()
                    .copied()
                    .min_by(|a, b| far(*a, p).total_cmp(&far(*b, p)))
                    .expect("a solid has faces")
            };
            Ok(at.iter().map(near).collect())
        })
    }
}

impl Kernel for Brepkit {
    type Solid = SolidId;

    fn make(&mut self, shape: &Shape) -> Res<SolidId> {
        let t = &mut self.t;
        let (at, id) = match shape {
            Shape::Block { at, size } => (at, prim::make_box(t, size[0], size[1], size[2])?),
            Shape::Cylinder { at, r, h } => (at, prim::make_cylinder(t, *r, *h)?),
            Shape::Cone { at, r0, r1, h } => (at, prim::make_cone(t, *r0, *r1, *h)?),
            Shape::Sphere { at, r } => (at, prim::make_sphere(t, *r, 32)?),
            Shape::Torus { at, major, minor } => (at, prim::make_torus(t, *major, *minor, 32)?),
            Shape::Prism { at, outline, h } => {
                let p: Vec<Point3> = outline.iter().map(|p| Point3::new(p[0], p[1], 0.0)).collect();
                let face = make_planar_face(t, &p, 1e-7)?;
                (at, extrude(t, face, brepkit_math::vec::Vec3::new(0.0, 0.0, 1.0), *h)?)
            }
            Shape::Loft { at, outline, scales, heights, smooth } => {
                let mut sections = Vec::new();
                for (f, z) in scales.iter().zip(heights) {
                    let p: Vec<Point3> =
                        outline.iter().map(|p| Point3::new(f * p[0], f * p[1], *z)).collect();
                    sections.push(make_planar_face(t, &p, 1e-7)?);
                }
                (at, if *smooth { loft_smooth(t, &sections)? } else { loft(t, &sections)? })
            }
            // It keeps the profile square to the helix, which gives another solid.
            Shape::Screw { .. } => return Err(Error::Unsupported),
            Shape::Slab { at, heights, depth } => {
                self.splines = true;
                (at, slab(t, heights, *depth)?)
            }
            Shape::Field { at, heights } => {
                self.splines = true;
                // brepkit cuts the slab at z = 0 itself.
                let deep = slab(t, heights, 60.0)?;
                (
                    at,
                    split(t, deep, Point3::new(0.0, 0.0, 0.0), direction(&[0.0, 0.0, 1.0]))?
                        .positive,
                )
            }
        };
        transform_solid(t, id, &matrix(at))?;
        Ok(id)
    }
    fn union(&mut self, a: &SolidId, b: &SolidId) -> Res<SolidId> {
        Ok(boolean(&mut self.t, BooleanOp::Fuse, *a, *b)?)
    }
    fn common(&mut self, a: &SolidId, b: &SolidId) -> Res<SolidId> {
        Ok(boolean(&mut self.t, BooleanOp::Intersect, *a, *b)?)
    }
    fn cut(&mut self, a: &SolidId, b: &SolidId) -> Res<SolidId> {
        Ok(boolean(&mut self.t, BooleanOp::Cut, *a, *b)?)
    }
    fn union_all(&mut self, all: &[&SolidId]) -> Res<SolidId> {
        let all = self.t.add_compound(Compound::new(all.iter().map(|s| **s).collect()));
        Ok(fuse_all(&mut self.t, all)?)
    }
    fn cut_all(&mut self, a: &SolidId, tools: &[&SolidId]) -> Res<SolidId> {
        let tools: Vec<SolidId> = tools.iter().map(|t| **t).collect();
        Ok(compound_cut(&mut self.t, *a, &tools, BooleanOptions::default())?)
    }
    fn fillet(&mut self, a: &SolidId, at: &[Vec3], r: f64) -> Res<SolidId> {
        let edges = self.edges(*a, at)?;
        let out = fillet_v2(&mut self.t, *a, &edges, r)?;
        match out.failed.first() {
            Some((_, e)) => Err(Error::Refused(format!("an edge was left out: {e}"))),
            None => Ok(out.solid),
        }
    }
    fn chamfer(&mut self, a: &SolidId, at: &[Vec3], d: f64) -> Res<SolidId> {
        let edges = self.edges(*a, at)?;
        let out = chamfer_v2(&mut self.t, *a, &edges, d, d)?;
        match out.failed.first() {
            Some((_, e)) => Err(Error::Refused(format!("an edge was left out: {e}"))),
            None => Ok(out.solid),
        }
    }
    fn shell(&mut self, a: &SolidId, open: &[Vec3], thick: f64) -> Res<SolidId> {
        let faces = self.faces(*a, open)?;
        Ok(shell(&mut self.t, *a, thick, &faces)?)
    }
    fn offset(&mut self, a: &SolidId, d: f64) -> Res<SolidId> {
        Ok(offset_solid_arc_v2(&mut self.t, *a, d)?)
    }
    fn offset_faces(&mut self, a: &SolidId, faces: &[Vec3], d: f64) -> Res<SolidId> {
        // It moves all faces of a solid or none.
        if aside(|| solid_faces(&self.t, *a))?.len() != faces.len() {
            return Err(Error::Unsupported);
        }
        Ok(offset_solid_v2(&mut self.t, *a, d)?)
    }
    fn draft(&mut self, a: &SolidId, at: &[Vec3], o: Vec3, pull: Vec3, angle: f64) -> Res<SolidId> {
        let faces = self.faces(*a, at)?;
        Ok(draft(&mut self.t, *a, &faces, direction(&pull), point(&o), angle)?)
    }
    fn drawing(&mut self, a: &SolidId, way: Vec3, chord: f64) -> Res<[f64; 2]> {
        // It draws the edges alone, so a round face must not have an outline in this picture.
        let way = direction(&way);
        let outlined = aside(|| -> Res<bool> {
            for f in solid_faces(&self.t, *a)? {
                let along = match self.t.face(f)?.surface() {
                    FaceSurface::Plane { .. } => true,
                    FaceSurface::Cylinder(c) => c.axis().cross(way).length() < 1e-9 * way.length(),
                    _ => false,
                };
                if !along {
                    return Ok(true);
                }
            }
            Ok(false)
        })?;
        if outlined {
            return Err(Error::Unsupported);
        }
        let x = if way.x().abs() < 0.5 * way.length() { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let drawn = project_edges(&self.t, *a, point(&[0.0; 3]), way, direction(&x), true, chord)?;
        Ok(aside(|| [length(&drawn.visible), length(&drawn.hidden)]))
    }
    fn place(&mut self, a: &SolidId, to: &Frame) -> Res<SolidId> {
        Ok(copy_and_transform_solid(&mut self.t, *a, &matrix(to))?)
    }
    fn volume(&mut self, a: &SolidId) -> Res<f64> {
        Ok(solid_volume(&self.t, *a, 1e-3)?)
    }
    fn check(&mut self, a: &SolidId) -> Res<Option<String>> {
        let made = mesh_fallback_count();
        if std::mem::replace(&mut self.meshes, made) != made {
            return Ok(Some("a boolean of meshes made this, so its faces are triangles".into()));
        }
        let r = validate_solid(&self.t, *a)?;
        Ok((!r.is_valid()).then(|| format!("{:?}", r.issues.first())))
    }
    fn mesh(&mut self, a: &SolidId, chord: f64, angle: f64) -> Res<Mesh> {
        let m = tessellate_solid_with_tolerance(&self.t, *a, chord, angle)?;
        let points = m.positions.iter().map(|p| [p.x(), p.y(), p.z()]).collect();
        Ok(Mesh { points, triangles: m.indices.as_chunks::<3>().0.to_vec() })
    }
    fn inside(&mut self, a: &SolidId, points: &[Vec3]) -> Res<usize> {
        let (solid, options) = (SolidClassifier::new(&self.t, *a)?, ClassifyOptions::default());
        let mut n = 0;
        for p in points {
            n += usize::from(matches!(
                solid.classify(point(p), &options)?,
                PointClassification::Inside
            ));
        }
        Ok(n)
    }
    fn hits(&mut self, a: &SolidId, rays: &[(Vec3, Vec3)]) -> Res<usize> {
        let solid = SolidClassifier::new(&self.t, *a)?;
        let mut n = 0;
        for (from, to) in rays {
            n += solid.ray_crossings(point(from), direction(to))? as usize;
        }
        Ok(n)
    }
    fn distance(&mut self, a: &SolidId, b: &SolidId) -> Res<f64> {
        Ok(solid_to_solid_distance(&self.t, *a, *b)?.distance)
    }
    fn section(&mut self, a: &SolidId, o: Vec3, n: Vec3) -> Res<f64> {
        // It gives polygons, also where the section has round edges.
        let cut = section(&mut self.t, *a, point(&o), direction(&n))?;
        let mut area = 0.0;
        for f in cut.faces {
            area += face_area(&self.t, f, 1e-6)?;
        }
        Ok(area)
    }
    fn split(&mut self, a: &SolidId, o: Vec3, n: Vec3) -> Res<[SolidId; 2]> {
        let parts = split(&mut self.t, *a, point(&o), direction(&n))?;
        Ok([parts.positive, parts.negative])
    }
    fn cross(&mut self, a: &Sheet, b: &Sheet) -> Res<Vec<Vec<Vec3>>> {
        self.splines = true;
        // Its booleans ask for 32 samples and steps of 0.01 too.
        let found = intersect_nurbs_nurbs(
            &sheet(&a.at, &a.heights)?,
            &sheet(&b.at, &b.heights)?,
            32,
            0.01,
        )?;
        Ok(found
            .iter()
            .map(|c| c.points.iter().map(|p| [p.point.x(), p.point.y(), p.point.z()]).collect())
            .collect())
    }
    fn write_step(&mut self, a: &SolidId) -> Res<Vec<u8>> {
        Ok(write_step(&self.t, &[*a])?.into_bytes())
    }
    fn read_step(&mut self, text: &[u8]) -> Res<SolidId> {
        self.splines = true;
        match read_step(std::str::from_utf8(text)?, &mut self.t)?[..] {
            [id] => Ok(id),
            ref all => Err(Error::Refused(format!("{} solids instead of one", all.len()))),
        }
    }
    fn reset(&mut self) {
        self.t = Topology::new();
        if std::mem::take(&mut self.splines) {
            forget().expect("the two surfaces are valid");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Brepkit { t: Topology::new(), meshes: 0, splines: false }, &args);
}
