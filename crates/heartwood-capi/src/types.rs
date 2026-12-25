//! Structures and constants, the same as in the header. A test compares them.
#![allow(missing_docs)]

use crate::args::{In, List, Text};
use heartwood::math::{Aabb, Frame, Vec3};

pub type HwStatus = i32;

macro_rules! constants {
    ($t:ty: $($name:ident = $value:expr),+ $(,)?) => {
        $(pub const $name: $t = $value;)+
    };
}
constants! { HwStatus:
    HW_OK = 0,
    HW_ERROR_ARGUMENT = 1,
    HW_ERROR_HANDLE = 2,
    HW_ERROR_NOT_FOUND = 3,
    HW_ERROR_BOOLEAN = 4,
    HW_ERROR_PROFILE = 5,
    HW_ERROR_SWEEP = 6,
    HW_ERROR_INVALID = 7,
    HW_ERROR_STEP = 8,
    HW_ERROR_FILE = 9,
    HW_ERROR_TOO_LARGE = 10,
    HW_ERROR_ROOM = 11,
    HW_ERROR_INTERNAL = 12,
    HW_ERROR_DAMAGED = 13,
    HW_ERROR_RELATE = 14,
    HW_ERROR_VIEW = 15,
    HW_ERROR_DIRECT = 16,
    HW_ERROR_BLEND = 17,
}
constants! { i32:
    HW_UNION = 0,
    HW_SUBTRACT = 1,
    HW_INTERSECT = 2,
    HW_DRAW_MOVE_TO = 0,
    HW_DRAW_LINE_TO = 1,
    HW_DRAW_ARC_THROUGH = 2,
    HW_DRAW_ARC_TO = 3,
    HW_DRAW_TANGENT_ARC_TO = 4,
    HW_DRAW_ELLIPSE_ARC_TO = 5,
    HW_DRAW_CLOSE = 6,
    HW_DRAW_CIRCLE = 7,
    HW_DRAW_ELLIPSE = 8,
    HW_DRAW_RECTANGLE = 9,
    HW_DRAW_ROUNDED_RECTANGLE = 10,
    HW_DRAW_SLOT = 11,
    HW_DRAW_ARC_RADIUS = 12,
    HW_DRAW_ROUND = 13,
    HW_DRAW_REGULAR_POLYGON = 14,
    HW_COUNTERCLOCKWISE = 0,
    HW_CLOCKWISE = 1,
    HW_PATH_LINE_TO = 0,
    HW_PATH_ARC_THROUGH = 1,
    HW_PATH_TANGENT_ARC_TO = 2,
    HW_PATH_CLOSE = 3,
    HW_OUTSIDE = 0,
    HW_INSIDE = 1,
    HW_ON_BOUNDARY = 2,
    HW_NOTHING = 0,
    HW_FACE = 1,
    HW_EDGE = 2,
    HW_VERTEX = 3,
    HW_APART = 0,
    HW_TOUCH = 1,
    HW_OVERLAP = 2,
    HW_UNCLEAR = 3,
    HW_PLANE = 0,
    HW_CYLINDER = 1,
    HW_CONE = 2,
    HW_SPHERE = 3,
    HW_TORUS = 4,
    HW_NURBS_SURFACE = 5,
    HW_LINE = 0,
    HW_CIRCLE = 1,
    HW_ELLIPSE = 2,
    HW_PARABOLA = 3,
    HW_HYPERBOLA = 4,
    HW_INTERSECTION = 5,
    HW_NURBS_CURVE = 6,
    HW_SHARP = 0,
    HW_OUTLINE = 1,
    HW_SMOOTH = 2,
    HW_PICTURE_SVG = 0,
    HW_PICTURE_DXF = 1,
    HW_FORMAT_STL = 0,
    HW_FORMAT_STL_TEXT = 1,
    HW_FORMAT_OBJ = 2,
    HW_FORMAT_PLY = 3,
    HW_FORMAT_GLB = 4,
    HW_AP214 = 0,
    HW_AP242 = 1,
    HW_MILLIMETRES = 0,
    HW_CENTIMETRES = 1,
    HW_METRES = 2,
    HW_INCHES = 3,
    HW_ANY = -1,
    HW_CONCAVE = 0,
    HW_CONVEX = 1,
}
pub const HW_NONE: u32 = u32::MAX;

macro_rules! structs {
    ($($name:ident { $($field:ident: $t:ty),+ $(,)? })+) => {
        $(#[repr(C)]
        #[derive(Clone, Copy)]
        pub struct $name { $(pub $field: $t),+ })+

        /// Name, size, and the name, offset and size of every field, for comparing
        /// with the header.
        pub fn layouts() -> Vec<(&'static str, usize, Vec<(&'static str, usize, usize)>)> {
            fn size<S, T>(_: fn(&S) -> &T) -> usize {
                size_of::<T>()
            }
            vec![$((
                stringify!($name),
                size_of::<$name>(),
                vec![$((
                    stringify!($field),
                    std::mem::offset_of!($name, $field),
                    size(|s: &$name| &s.$field),
                )),+],
            )),+]
        }
    };
}
structs! {
    HwVec2 { x: f64, y: f64 }
    HwVec3 { x: f64, y: f64, z: f64 }
    HwBox { min: HwVec3, max: HwVec3 }
    HwFrame { origin: HwVec3, z: HwVec3, x: HwVec3 }
    HwAxis { origin: HwVec3, direction: HwVec3 }
    HwTransform { m: [[f64; 4]; 3] }
    HwDraw { kind: i32, turn: i32, v: [f64; 7] }
    HwStep { kind: i32, unused: i32, v: [f64; 6] }
    HwMass { volume: f64, area: f64, centroid: HwVec3, inertia: [[f64; 3]; 3], error: f64 }
    HwPlace { side: i32, face: u32 }
    HwClosest { point: HwVec3, distance: f64, kind: i32, id: u32 }
    HwHit { t: f64, point: HwVec3, face: u32, enters: i32 }
    HwDistance { distance: f64, clash: i32, points: [HwVec3; 2], kinds: [i32; 2], ids: [u32; 2] }
    HwPair { a: usize, b: usize, distance: HwDistance }
    HwSectionCurve {
        curve: HwCurve,
        start: HwVec3,
        end: HwVec3,
        face: u32,
        outline: u32,
        hole: i32,
    }
    HwRun { input: u32, before: u32, after: u32, count: u32 }
    HwOrigin { input: u32, id: u32 }
    HwCounts { faces: u32, edges: u32, vertices: u32 }
    HwSurface { kind: i32, frame: HwFrame, radius: f64, minor_radius: f64, half_angle: f64 }
    HwFace { surface: HwSurface, outward: i32, loops: u32, tag: u64, bounds: HwBox }
    HwFin { edge: u32, r#loop: u32, forward: i32 }
    HwCurve { kind: i32, frame: HwFrame, radius: f64, minor_radius: f64, focal: f64 }
    HwEdge {
        curve: HwCurve,
        start: HwVec3,
        end: HwVec3,
        vertices: [u32; 2],
        faces: [u32; 2],
        bounds: HwBox,
    }
    HwVertex { id: u32, point: HwVec3, tolerance: f64 }
    HwMeshOptions { chord: f64, angle: f64 }
    HwHole {
        diameter: f64,
        depth: f64,
        counterbore_diameter: f64,
        counterbore_depth: f64,
        countersink_diameter: f64,
        countersink_angle: f64,
    }
    HwFaceFilter {
        kind: i32,
        outward: i32,
        normal: HwVec3,
        axis: HwVec3,
        radius: f64,
        touching: In<HwVec3>,
        tag: In<u64>,
    }
    HwEdgeFilter {
        kind: i32,
        bend: i32,
        parallel: HwVec3,
        axis: HwVec3,
        radius: f64,
        touching: In<HwVec3>,
        faces: List<u32>,
        face_count: usize,
        both: i32,
    }
    HwImageOptions { width: u32, height: u32, from: HwVec3, up: HwVec3 }
    HwMeshView {
        positions: *const f64,
        position_count: usize,
        normals: *const f32,
        normal_count: usize,
        triangles: *const u32,
        triangle_normals: *const u32,
        triangle_faces: *const u32,
        triangle_count: usize,
        bad_faces: *const u32,
        bad_face_count: usize,
        deviation: f64,
    }
    HwDrawing {
        positions: *const f32,
        normals: *const f32,
        faces: *const u32,
        vertex_count: usize,
        indices: *const u32,
        index_count: usize,
    }
    HwMeshMeasure { volume: f64, area: f64, closed: i32 }
    HwViewOptions {
        direction: HwVec3,
        up: HwVec3,
        tolerance: f64,
        no_hidden: i32,
        no_smooth: i32,
    }
    HwPictureLine {
        shape: i32,
        kind: i32,
        visible: i32,
        body: u32,
        on: i32,
        id: u32,
        start: HwVec2,
        end: HwVec2,
        center: HwVec2,
        radius: f64,
        minor_radius: f64,
        tilt: f64,
        angle: f64,
        turn: f64,
    }
    HwStepOptions {
        name: Text,
        time: Text,
        tolerance: f64,
        schema: i32,
        unit: i32,
        names: List<Text>,
    }
}

impl From<Vec3> for HwVec3 {
    fn from(p: Vec3) -> HwVec3 {
        HwVec3 { x: p.x, y: p.y, z: p.z }
    }
}
impl From<Aabb> for HwBox {
    fn from(b: Aabb) -> HwBox {
        HwBox { min: b.min.into(), max: b.max.into() }
    }
}
impl From<&Frame> for HwFrame {
    fn from(f: &Frame) -> HwFrame {
        HwFrame { origin: f.o.into(), z: f.z.into(), x: f.x.into() }
    }
}
