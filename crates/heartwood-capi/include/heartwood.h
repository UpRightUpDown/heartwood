/* Heartwood, a boundary representation solid modelling kernel: C interface.
 *
 * Objects
 *   Bodies, profiles, paths, regions, meshes, imports and byte buffers live inside
 *   the library. A pointer to one is a name for it, not an address: do not read
 *   through it. Release every object with hw_free. A name is never given out
 *   twice while a program runs (on 32 bit systems, not before two thousand
 *   million others), so using an object after hw_free, freeing it twice, or
 *   passing an object of another kind gives HW_ERROR_HANDLE.
 *
 *   Objects never change once made. Every operation leaves its inputs alone and
 *   makes a new body, which shares memory with the old one. All functions may be
 *   called from several threads at once, also with the same objects.
 *
 * Results
 *   Functions return HW_OK or the reason why they did nothing. hw_last_error
 *   then has a sentence about it. A function that makes an object sets *out to
 *   NULL when it fails.
 *
 * Lists
 *   Functions that fill an array take its `capacity` and set *count to the full
 *   number of entries. Pass NULL and a capacity of 0 to ask for the number only.
 *   When the array is too small, its entries are filled as far as they go and
 *   the result is HW_ERROR_ROOM.
 *
 * What is checked
 *   Null pointers, pointers that are not aligned, numbers that are not finite,
 *   sizes that are not positive, unknown constants and unknown face, edge and
 *   vertex numbers all give an error. A mistake inside the library does too
 *   (HW_ERROR_INTERNAL).
 *
 * What is undefined behaviour
 *   - A pointer to a structure, array or string that is neither NULL nor valid.
 *   - An array with fewer entries than the count or capacity passed with it.
 *   - A string without a terminating zero.
 *   - Changing an array or structure while a call reads it.
 *   - Using a pointer from hw_mesh_view, hw_mesh_drawing, hw_bytes_view,
 *     hw_import_body or hw_import_warning after hw_free of its object.
 *   - Using the text of hw_last_error after a later call on the same thread has
 *     failed, or after the thread has ended.
 *   The library cannot report running out of memory or stack. The program then
 *   ends. In WebAssembly a mistake inside the library ends the module instance
 *   with a trap; hw_last_error still works after that, nothing else does.
 *
 * Units
 *   Lengths are millimetres by convention, angles are radians. Coordinates and
 *   sizes may be up to HW_REACH. Points closer than HW_TOLERANCE are the same
 *   point, and sizes must be larger than that.
 */
#ifndef HEARTWOOD_H
#define HEARTWOOD_H

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32) && defined(HEARTWOOD_DLL)
#define HW_API __declspec(dllimport)
#else
#define HW_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Grows whenever a function or structure changes in a way that breaks callers. */
#define HW_ABI_VERSION 2

#define HW_TOLERANCE 1e-7
#define HW_REACH 1e7
/* Stands for no face, edge or vertex. */
#define HW_NONE 0xFFFFFFFFu

typedef struct HwBody HwBody;
typedef struct HwProfile HwProfile;
typedef struct HwPath HwPath;
typedef struct HwRegions HwRegions;
typedef struct HwMesh HwMesh;
typedef struct HwImport HwImport;
typedef struct HwBytes HwBytes;

/* ------------------------------------------------------------------ results */

typedef int32_t HwStatus;
#define HW_OK 0
/* An argument is null, not finite, out of range or not a known constant. */
#define HW_ERROR_ARGUMENT 1
/* Not a live object of the right kind. */
#define HW_ERROR_HANDLE 2
/* The body has no face, edge or vertex with this number. */
#define HW_ERROR_NOT_FOUND 3
/* The boolean operation was refused. */
#define HW_ERROR_BOOLEAN 4
/* The drawing is not a profile, or a sketch or offset was refused. */
#define HW_ERROR_PROFILE 5
/* The extrusion, turn or pipe was refused. */
#define HW_ERROR_SWEEP 6
/* hw_check or hw_audit found a fault. */
#define HW_ERROR_INVALID 7
/* The text is not a STEP file. */
#define HW_ERROR_STEP 8
/* A file could not be read or written. */
#define HW_ERROR_FILE 9
/* The mesh would be too large or too fine. */
#define HW_ERROR_TOO_LARGE 10
/* The array is too small for all entries. */
#define HW_ERROR_ROOM 11
/* A mistake inside the library. Please report it with the text. */
#define HW_ERROR_INTERNAL 12

/* HW_ABI_VERSION of the library, to compare with that of the header. */
HW_API uint32_t hw_abi_version(void);
/* Version of the library, such as "0.1.0". */
HW_API const char *hw_version(void);
/* A sentence about the last call on this thread that failed. Never NULL. Take it
 * before the next call, because freeing something can fail too. */
HW_API const char *hw_last_error(void);
/* Releases an object of any kind. NULL is fine. */
HW_API HwStatus hw_free(const void *object);
/* Number of objects that have not been released, for finding leaks. */
HW_API size_t hw_live_objects(void);

/* ------------------------------------------------------------------ numbers */

typedef struct HwVec2 { double x, y; } HwVec2;
typedef struct HwVec3 { double x, y, z; } HwVec3;

/* An empty box has min > max. */
typedef struct HwBox { HwVec3 min, max; } HwBox;

/* A coordinate frame. `z` and `x` may have any length, and `x` is made square to
 * `z`; y is z cross x. Frames that the library returns have unit vectors that
 * are square to each other. A NULL frame is the world frame. */
typedef struct HwFrame { HwVec3 origin, z, x; } HwFrame;

/* A point and a direction of any length: an axis, a ray, or a plane with its
 * normal. */
typedef struct HwAxis { HwVec3 origin, direction; } HwAxis;

/* p -> m p, with the shift in the last column. */
typedef struct HwTransform { double m[3][4]; } HwTransform;

/* ------------------------------------------------------------------- bodies */

/* A body without faces. */
HW_API HwStatus hw_empty(HwBody **out);
/* Another name for the same body, to be freed on its own. */
HW_API HwStatus hw_copy(const HwBody *body, HwBody **out);
/* A block with one corner at the origin of the frame and sides along its axes. */
HW_API HwStatus hw_block(const HwFrame *frame, double x, double y, double z, HwBody **out);
/* A cylinder standing on the origin of the frame along its z axis. */
HW_API HwStatus hw_cylinder(const HwFrame *frame, double radius, double height, HwBody **out);
/* A cone or frustum along z. One of the radii may be 0. */
HW_API HwStatus hw_cone(const HwFrame *frame, double bottom_radius, double top_radius,
                        double height, HwBody **out);
HW_API HwStatus hw_sphere(const HwFrame *frame, double radius, HwBody **out);
/* A ring about the z axis. `major_radius` is that of the circle in the middle of
 * the tube and must be the larger one. */
HW_API HwStatus hw_torus(const HwFrame *frame, double major_radius, double minor_radius,
                         HwBody **out);
/* A straight prism over a polygon in the x-y plane of the frame, drawn either way
 * around. */
HW_API HwStatus hw_prism(const HwFrame *frame, const HwVec2 *corners, size_t count,
                         double height, HwBody **out);

/* ----------------------------------------------------------------- booleans */

/* The result can have several separate lumps, or none.
 *
 * Faces that a cut does not touch keep their numbers in hw_subtract and
 * hw_subtract_all. In a union this holds for the body with more faces, or the
 * first one when both have the same number. An intersection numbers all its faces
 * anew. To follow faces through any operation, use hw_tag_faces. */
#define HW_UNION 0
#define HW_SUBTRACT 1
#define HW_INTERSECT 2
HW_API HwStatus hw_boolean(const HwBody *a, const HwBody *b, int32_t operation, HwBody **out);
HW_API HwStatus hw_union(const HwBody *a, const HwBody *b, HwBody **out);
/* `a` without `b`. */
HW_API HwStatus hw_subtract(const HwBody *a, const HwBody *b, HwBody **out);
HW_API HwStatus hw_intersect(const HwBody *a, const HwBody *b, HwBody **out);
/* Cuts many tools from a body. Tools that are clear of each other are cut
 * together, which is much faster than one by one. */
HW_API HwStatus hw_subtract_all(const HwBody *body, const HwBody *const *tools, size_t count,
                                HwBody **out);
/* Unites many bodies, neighbours first, which is much faster than one by one. */
HW_API HwStatus hw_union_all(const HwBody *const *bodies, size_t count, HwBody **out);

/* --------------------------------------------------------------- transforms */

HW_API HwStatus hw_translate(const HwBody *body, double x, double y, double z, HwBody **out);
/* Turns by `angle`, right-handed about the axis. */
HW_API HwStatus hw_rotate(const HwBody *body, const HwAxis *axis, double angle, HwBody **out);
/* Scales about a centre, or about the world origin when it is NULL. */
HW_API HwStatus hw_scale(const HwBody *body, const HwVec3 *centre, double factor, HwBody **out);
/* Mirrors in the plane through a point with a normal. */
HW_API HwStatus hw_mirror(const HwBody *body, const HwAxis *plane, HwBody **out);
/* Moves the body so that the world frame lands on `frame`. */
HW_API HwStatus hw_place(const HwBody *body, const HwFrame *frame, HwBody **out);
/* Any mix of the above. The matrix must scale all directions alike and must not
 * shear. Seven digits are enough: its axes may be off by a millionth, and are made
 * square and of one length again. */
HW_API HwStatus hw_transform(const HwBody *body, const HwTransform *transform, HwBody **out);

/* ------------------------------------------------------------------- sweeps */

/* One step of a drawing. Make steps with the functions below. */
#define HW_DRAW_MOVE_TO 0
#define HW_DRAW_LINE_TO 1
#define HW_DRAW_ARC_THROUGH 2
#define HW_DRAW_ARC_TO 3
#define HW_DRAW_TANGENT_ARC_TO 4
#define HW_DRAW_ELLIPSE_ARC_TO 5
#define HW_DRAW_CLOSE 6
#define HW_DRAW_CIRCLE 7
#define HW_DRAW_ELLIPSE 8
#define HW_DRAW_RECTANGLE 9
#define HW_DRAW_ROUNDED_RECTANGLE 10
#define HW_DRAW_SLOT 11

/* Which way around an arc goes, seen against the z axis of the frame. */
#define HW_COUNTERCLOCKWISE 0
#define HW_CLOCKWISE 1

typedef struct HwDraw {
    int32_t kind;
    int32_t turn;
    double v[7];
} HwDraw;

/* A flat region: closed wires of lines and arcs in the x-y plane of the frame.
 * Wires may be drawn either way around. A wire inside an odd number of others is
 * a hole. Errors name the first segment that is wrong, counted from 0. */
HW_API HwStatus hw_profile(const HwFrame *frame, const HwDraw *steps, size_t count,
                           HwProfile **out);
/* The same drawing on another frame. */
HW_API HwStatus hw_profile_place(const HwProfile *profile, const HwFrame *frame,
                                 HwProfile **out);
HW_API HwStatus hw_profile_area(const HwProfile *profile, double *out);

/* One step of a path in space. Make steps with the functions below. */
#define HW_PATH_LINE_TO 0
#define HW_PATH_ARC_THROUGH 1
#define HW_PATH_TANGENT_ARC_TO 2
#define HW_PATH_CLOSE 3

typedef struct HwStep {
    int32_t kind;
    int32_t unused;
    double v[6];
} HwStep;

/* A chain of lines and arcs in space. A step that fits no arc or has no length is
 * reported by hw_pipe. */
HW_API HwStatus hw_path(const HwVec3 *start, const HwStep *steps, size_t count, HwPath **out);
/* Lines between points with an arc of the given radius at every point between the
 * first and the last. A radius of 0 leaves the corners sharp. */
HW_API HwStatus hw_path_rounded(const HwVec3 *points, size_t count, double radius,
                                HwPath **out);
/* A frame at the start of the path with z along it, for drawing the profile on. */
HW_API HwStatus hw_path_start_frame(const HwPath *path, HwFrame *out);
HW_API HwStatus hw_path_length(const HwPath *path, double *out);

/* Pushes a profile along a vector, which may be at a slant to its plane. */
HW_API HwStatus hw_extrude(const HwProfile *profile, const HwVec3 *along, HwBody **out);
/* Fills the space between two heights over the plane of the profile. Use -h/2 and
 * h/2 to push it to both sides alike. */
HW_API HwStatus hw_extrude_between(const HwProfile *profile, double from, double to,
                                   HwBody **out);
/* Pushes a profile to a height with walls that lean by `draft` radians. A positive
 * draft takes material away with growing distance from the profile. */
HW_API HwStatus hw_extrude_drafted(const HwProfile *profile, double height, double draft,
                                   HwBody **out);
/* Turns a profile about an axis in its plane. */
HW_API HwStatus hw_revolve(const HwProfile *profile, const HwAxis *axis, double angle,
                           HwBody **out);
/* Moves a profile along a path that starts in its plane and square to it. */
HW_API HwStatus hw_pipe(const HwProfile *profile, const HwPath *path, HwBody **out);

/* ----------------------------------------------------------------- sketches */

/* A curve of a sketch, in the x-y plane of a frame. Curves may cross, overlap and
 * touch in any way. The numbers in `v`:
 *
 *   HW_SKETCH_LINE           two points
 *   HW_SKETCH_ARC_THROUGH    start, a point on the way, end
 *   HW_SKETCH_ARC_AROUND     centre, start, end; `turn` says which way around
 *   HW_SKETCH_CIRCLE         centre, radius
 *   HW_SKETCH_ELLIPSE        centre, two half axes, angle of the first one
 *   HW_SKETCH_ELLIPSE_ARC    as above, and the angles where it starts and ends
 *   HW_SKETCH_SPLINE         none: a smooth curve through `points`
 *   HW_SKETCH_CLOSED_SPLINE  none: a smooth closed curve through `points`
 *   HW_SKETCH_BEZIER         none: the curve with the control points `points`
 *
 * The others are 0. `points` and `count` matter for the last three only. */
#define HW_SKETCH_LINE 0
#define HW_SKETCH_ARC_THROUGH 1
#define HW_SKETCH_ARC_AROUND 2
#define HW_SKETCH_CIRCLE 3
#define HW_SKETCH_ELLIPSE 4
#define HW_SKETCH_ELLIPSE_ARC 5
#define HW_SKETCH_SPLINE 6
#define HW_SKETCH_CLOSED_SPLINE 7
#define HW_SKETCH_BEZIER 8
/* Only in results: a free-form curve, see hw_profile_nurbs. */
#define HW_SKETCH_NURBS 9

typedef struct HwCurve2 {
    int32_t kind;
    int32_t turn;
    double v[7];
    const HwVec2 *points;
    size_t count;
} HwCurve2;

/* Cuts curves wherever they meet and finds all bounded regions, numbered from 0,
 * from left to right by their leftmost points. Ends that miss another curve by up
 * to `report` are listed as gaps. Those that miss by up to `close` are moved onto
 * it first; 0 moves nothing. */
HW_API HwStatus hw_sketch_regions(const HwFrame *frame, const HwCurve2 *curves, size_t count,
                                  double report, double close, HwRegions **out);
HW_API HwStatus hw_regions_count(const HwRegions *regions, size_t *out);
/* Area of a region without its holes. */
HW_API HwStatus hw_regions_area(const HwRegions *regions, uint32_t region, double *out);
/* The region around a point, or HW_NONE when it is outside of all or on a curve.
 * `piece` is the piece of a curve that it lies on, or HW_NONE. It may be NULL. */
HW_API HwStatus hw_regions_at(const HwRegions *regions, double x, double y, uint32_t *region,
                              uint32_t *piece);
/* One or several regions as a profile. Curves between two of them vanish. */
HW_API HwStatus hw_regions_profile(const HwRegions *regions, const uint32_t *which, size_t count,
                                   HwProfile **out);

/* A piece of a curve between two places where curves meet or end. A piece that
 * several curves share has a row for each of them, with the same number. */
typedef struct HwPiece {
    uint32_t piece;
    uint32_t curve;
    /* Whether the piece runs the way the curve does. */
    int32_t forward;
    /* Whether it bounds nothing. */
    int32_t loose;
    /* The regions beside it, or HW_NONE. */
    uint32_t left;
    uint32_t right;
    /* Numbers of the places at its ends. Pieces that meet have the same. */
    uint32_t points[2];
    HwVec2 start;
    HwVec2 end;
} HwPiece;
HW_API HwStatus hw_regions_pieces(const HwRegions *regions, HwPiece *pieces, size_t capacity,
                                  size_t *count);

/* An end of a curve that nearly reaches another one. */
typedef struct HwGap {
    uint32_t curve;
    /* Whether it is the start of the curve and not its end. */
    int32_t at_start;
    uint32_t other;
    /* Whether it was closed. */
    int32_t closed;
    /* Which end of the other curve is near, 0 for the start and 1 for the end, or -1
     * when it is a place between them. */
    int32_t other_end;
    int32_t unused;
    /* The end, and the closest place on the other curve. */
    HwVec2 from;
    HwVec2 to;
    double size;
} HwGap;
HW_API HwStatus hw_regions_gaps(const HwRegions *regions, HwGap *gaps, size_t capacity,
                                size_t *count);

/* The shape of a segment of a profile, or of a piece of a sketch, for drawing it. In
 * `v` are the numbers that HwCurve2 has for that kind, and `turn` says which way it
 * runs from `start` to `end`. The kinds are HW_SKETCH_LINE, HW_SKETCH_ARC_AROUND,
 * HW_SKETCH_CIRCLE, HW_SKETCH_ELLIPSE_ARC and HW_SKETCH_NURBS, which has no numbers
 * in `v`. */
typedef struct HwSegment {
    int32_t kind;
    int32_t turn;
    /* The closed boundary of the profile that it belongs to, and whether that is a
     * hole. The region is always to the left of the way that the segment runs.
     * HW_NONE for a piece. */
    uint32_t wire;
    int32_t hole;
    /* Where it came from. In a profile of a sketch, `curve` is the number of the curve
     * and `segment` that of the piece. In a profile that was drawn they are the wire
     * and the segment of it, in the order of drawing. After hw_profile_boolean the
     * curves of the second profile have numbers from 1 + the largest `curve` in the
     * first one on. */
    uint32_t curve;
    uint32_t segment;
    /* Whether hw_profile_offset made it for the corner after that segment. */
    int32_t corner;
    int32_t unused;
    HwVec2 start;
    HwVec2 end;
    double v[7];
} HwSegment;
/* The shapes of all pieces, in the order of their numbers. */
HW_API HwStatus hw_regions_segments(const HwRegions *regions, HwSegment *segments,
                                    size_t capacity, size_t *count);
/* The segments of all boundaries of a profile, one boundary after another. */
HW_API HwStatus hw_profile_segments(const HwProfile *profile, HwSegment *segments,
                                    size_t capacity, size_t *count);
/* A free-form piece or segment in numbers: the degree p, the number n of its control
 * points, n + p + 1 knots, and then x, y and the weight of every control point. */
HW_API HwStatus hw_regions_nurbs(const HwRegions *regions, uint32_t piece, double *numbers,
                                 size_t capacity, size_t *count);
HW_API HwStatus hw_profile_nurbs(const HwProfile *profile, uint32_t segment, double *numbers,
                                 size_t capacity, size_t *count);

/* Moves the boundary of a profile outwards, or inwards when `distance` is negative.
 * Parts may join, split and vanish. When nothing is left, *out is NULL and the
 * status HW_OK. Corners are round when `sharp` is 0. Otherwise they are sharp
 * unless their tip would be farther from the old corner than `sharp` times the
 * distance. `tolerance` bounds the error for ellipses and splines; 0 stands for
 * 1e-8. Lines and arcs are exact. */
HW_API HwStatus hw_profile_offset(const HwProfile *profile, double distance, double sharp,
                                  double tolerance, HwProfile **out);
/* HW_UNION, HW_SUBTRACT or HW_INTERSECT of two profiles in one plane. When nothing
 * is left, *out is NULL and the status HW_OK. */
HW_API HwStatus hw_profile_boolean(const HwProfile *a, const HwProfile *b, int32_t operation,
                                   HwProfile **out);

/* ------------------------------------------------- measurements and checks */

/* Mass properties with density 1. */
typedef struct HwMass {
    double volume;
    double area;
    HwVec3 centroid;
    /* Inertia tensor about the centroid, along the world axes. */
    double inertia[3][3];
    /* Estimated absolute error of the volume. */
    double error;
} HwMass;
HW_API HwStatus hw_mass(const HwBody *body, HwMass *out);
/* The smallest box around a body. */
HW_API HwStatus hw_bounds(const HwBody *body, HwBox *out);

#define HW_OUTSIDE 0
#define HW_INSIDE 1
#define HW_ON_BOUNDARY 2
typedef struct HwPlace {
    int32_t side;
    /* The face that a point on the boundary is on, or HW_NONE. */
    uint32_t face;
} HwPlace;
/* Tells for each point whether it is inside, outside, or within `tolerance` of a
 * face. `out` has `count` entries. */
HW_API HwStatus hw_locate(const HwBody *body, const HwVec3 *points, size_t count,
                          double tolerance, HwPlace *out);

#define HW_NOTHING 0
#define HW_FACE 1
#define HW_EDGE 2
#define HW_VERTEX 3
typedef struct HwClosest {
    HwVec3 point;
    double distance;
    /* HW_FACE, HW_EDGE or HW_VERTEX, or HW_NOTHING for an empty body. */
    int32_t kind;
    uint32_t id;
} HwClosest;
/* The closest place of the boundary to each point. `out` has `count` entries. */
HW_API HwStatus hw_closest(const HwBody *body, const HwVec3 *points, size_t count,
                           HwClosest *out);

typedef struct HwHit {
    /* The hit is at origin + t * direction. */
    double t;
    HwVec3 point;
    /* HW_NONE when hw_first_hits found no hit. */
    uint32_t face;
    /* 1 when the ray goes into the body here, 0 when it comes out. */
    int32_t enters;
} HwHit;
/* The first place where each ray goes into or out of the body. `out` has `count`
 * entries. */
HW_API HwStatus hw_first_hits(const HwBody *body, const HwAxis *rays, size_t count, HwHit *out);
/* All places where rays go into or out of the body, in order along each ray. The
 * hits of ray i are hits[starts[i]] up to hits[starts[i + 1]]. `starts` has
 * `count` + 1 entries, or is NULL. `total` is the number of hits. */
HW_API HwStatus hw_ray_hits(const HwBody *body, const HwAxis *rays, size_t count, size_t *starts,
                            HwHit *hits, size_t capacity, size_t *total);

/* Checks topology and geometry. Gaps up to `tolerance` are accepted. */
HW_API HwStatus hw_check(const HwBody *body, double tolerance);
/* Checks by solid angles, independently of how the kernel tells inside from
 * outside, that a body is closed and nowhere inside out. Much slower than
 * hw_check. */
HW_API HwStatus hw_audit(const HwBody *body);
/* Checks a boolean result against its inputs at random points, at most ten
 * million. */
HW_API HwStatus hw_audit_boolean(const HwBody *a, const HwBody *b, const HwBody *result,
                                 int32_t operation, size_t samples, uint64_t seed);

/* ----------------------------------------------------------------- topology */

/* Faces, edges and vertices have numbers, which can have gaps. The notes at the
 * booleans say which of them stay the same in a result. Other operations give new
 * numbers, and so do transforms when there are gaps. */
typedef struct HwCounts { uint32_t faces, edges, vertices; } HwCounts;
HW_API HwStatus hw_counts(const HwBody *body, HwCounts *out);
HW_API HwStatus hw_faces(const HwBody *body, uint32_t *ids, size_t capacity, size_t *count);
HW_API HwStatus hw_edges(const HwBody *body, uint32_t *ids, size_t capacity, size_t *count);
typedef struct HwVertex {
    uint32_t id;
    HwVec3 point;
    /* Radius of the ball in which the curves of the vertex meet. */
    double tolerance;
} HwVertex;
HW_API HwStatus hw_vertices(const HwBody *body, HwVertex *out, size_t capacity, size_t *count);
HW_API HwStatus hw_vertex(const HwBody *body, uint32_t id, HwVertex *out);
/* The number of the connected shell, from 0, that each face belongs to, in the
 * order of hw_faces. */
HW_API HwStatus hw_shells(const HwBody *body, uint32_t *shells, size_t capacity, size_t *count);

#define HW_PLANE 0
#define HW_CYLINDER 1
#define HW_CONE 2
#define HW_SPHERE 3
#define HW_TORUS 4
/* A free-form surface. It has no numbers, and its frame says nothing. */
#define HW_NURBS_SURFACE 5
/* Numbers that a kind does not have are 0. */
typedef struct HwSurface {
    int32_t kind;
    /* Plane: z is the normal. Others: z is the axis, and the origin the centre of
     * a sphere or torus. */
    HwFrame frame;
    /* Cylinder and sphere; cone: at the origin of the frame; torus: the circle in
     * the middle of the tube. */
    double radius;
    /* Torus: the tube. */
    double minor_radius;
    /* Cone: the angle between the axis and the wall. It opens towards z. */
    double half_angle;
} HwSurface;

typedef struct HwFace {
    HwSurface surface;
    /* 1 when the outward normal points along z of a plane or away from the axis or
     * centre, 0 when it points the other way, as in a hole. */
    int32_t outward;
    /* Number of closed boundary loops. A whole sphere has none. */
    uint32_t loops;
    /* The number that hw_tag_faces gave, or 0. */
    uint64_t tag;
    HwBox bounds;
} HwFace;
HW_API HwStatus hw_face(const HwBody *body, uint32_t face, HwFace *out);
HW_API HwStatus hw_face_area(const HwBody *body, uint32_t face, double *out);
/* A point well inside the face and the outward unit normal there. */
HW_API HwStatus hw_face_point(const HwBody *body, uint32_t face, HwVec3 *point, HwVec3 *normal);
/* The outward unit normal of the face's surface at the place closest to a point. */
HW_API HwStatus hw_face_normal(const HwBody *body, uint32_t face, const HwVec3 *point,
                               HwVec3 *normal);

/* The face that somebody means who points at it.
 *
 * With a `point` it is the face closest to it. With a direction `facing` as well,
 * only faces count whose outward normal at their closest place is less than 45
 * degrees away from it. With a direction alone it is the face that reaches
 * farthest that way. When two are equally close, such as at a common edge, the one
 * that points more along `facing` counts, and then the one with the lower number.
 * HW_ERROR_NOT_FOUND when no face points that way. */
HW_API HwStatus hw_find_face(const HwBody *body, const HwVec3 *point, const HwVec3 *facing,
                             uint32_t *face);

typedef struct HwFin {
    uint32_t edge;
    /* The boundary loop of the face, from 0. */
    uint32_t loop;
    /* 1 when the loop runs along the edge, 0 when it runs against it. */
    int32_t forward;
} HwFin;
/* The edges around a face, loop by loop and in order. Seen from outside the body,
 * the face is on the left. */
HW_API HwStatus hw_face_edges(const HwBody *body, uint32_t face, HwFin *out, size_t capacity,
                              size_t *count);

#define HW_LINE 0
#define HW_CIRCLE 1
#define HW_ELLIPSE 2
#define HW_PARABOLA 3
#define HW_HYPERBOLA 4
/* The curve in which two surfaces meet. It has no numbers. */
#define HW_INTERSECTION 5
/* A free-form curve. It has no numbers. */
#define HW_NURBS_CURVE 6
/* Numbers that a kind does not have are 0. */
typedef struct HwCurve {
    int32_t kind;
    /* Line: z is the direction. Others: z is square to the plane of the curve, and
     * x is its main axis. */
    HwFrame frame;
    /* Circle; ellipse and hyperbola: the half axis along x. */
    double radius;
    /* Ellipse and hyperbola: the half axis along y. */
    double minor_radius;
    /* Parabola: the distance from the vertex, at the origin, to the focus. */
    double focal;
} HwCurve;

typedef struct HwEdge {
    HwCurve curve;
    HwVec3 start, end;
    /* Vertices at the start and end. Both are HW_NONE for a closed edge, such as
     * the rim of a cylinder. */
    uint32_t vertices[2];
    /* The faces that meet here. Seen from outside the body and looking along the
     * edge, the first one is on the left. */
    uint32_t faces[2];
    HwBox bounds;
} HwEdge;
HW_API HwStatus hw_edge(const HwBody *body, uint32_t edge, HwEdge *out);
/* The point after a fraction from 0 to 1 of an edge's parameter, and the unit
 * tangent there. `tangent` may be NULL. */
HW_API HwStatus hw_edge_point(const HwBody *body, uint32_t edge, double fraction, HwVec3 *point,
                              HwVec3 *tangent);

HW_API HwStatus hw_edge_length(const HwBody *body, uint32_t edge, double *out);
/* The edge closest to a point. With a direction `along`, only edges count that run
 * less than 45 degrees away from it at their closest place, either way around.
 * `along` may be NULL. The rest is as in hw_find_face. */
HW_API HwStatus hw_find_edge(const HwBody *body, const HwVec3 *point, const HwVec3 *along,
                             uint32_t *edge);

/* Writes a number of your own on faces. Faces that are cut from them later inherit
 * it, so it tells where a face came from. NULL stands for all faces. Numbers of
 * faces, edges and vertices stay. */
HW_API HwStatus hw_tag_faces(const HwBody *body, const uint32_t *faces, size_t count,
                             uint64_t tag, HwBody **out);

/* ------------------------------------------------------------------- meshes */

/* NULL options stand for a chord of 0.01 and an angle of 0.5. */
typedef struct HwMeshOptions {
    /* Largest distance between a triangle and the true surface. */
    double chord;
    /* Largest turn from one point of an edge to the next, at least 0.0001. */
    double angle;
} HwMeshOptions;
/* Triangulates a body. The mesh of a valid body is closed. */
HW_API HwStatus hw_mesh(const HwBody *body, const HwMeshOptions *options, HwMesh **out);
/* Triangulates one face alone. Its rim can have other points than in the mesh of
 * the whole body; use hw_mesh_range to take a face from that. */
HW_API HwStatus hw_mesh_face(const HwBody *body, uint32_t face, const HwMeshOptions *options,
                             HwMesh **out);
/* A chain of points along an edge for drawing it, ends included. */
HW_API HwStatus hw_edge_line(const HwBody *body, uint32_t edge, const HwMeshOptions *options,
                             HwVec3 *points, size_t capacity, size_t *count);

/* The mesh itself. The pointers belong to the mesh and are valid until it is
 * freed. Corners of triangles run anticlockwise when seen from outside. */
typedef struct HwMeshView {
    /* x, y, z of every point. All triangles that meet at a point share it. */
    const double *positions;
    size_t position_count;
    /* x, y, z of outward unit normals of the true surface. */
    const float *normals;
    size_t normal_count;
    /* Three indices into the points for every triangle. */
    const uint32_t *triangles;
    /* Three indices into the normals for every triangle. */
    const uint32_t *triangle_normals;
    /* The face of every triangle. */
    const uint32_t *triangle_faces;
    size_t triangle_count;
    /* Faces that could not be meshed properly. Their triangles may overlap. */
    const uint32_t *bad_faces;
    size_t bad_face_count;
} HwMeshView;
HW_API HwStatus hw_mesh_view(const HwMesh *mesh, HwMeshView *out);

/* The mesh in the form that graphics cards take: one normal for each vertex and
 * single precision. Points on edges are repeated for each face. The pointers
 * belong to the mesh and are valid until it is freed. */
typedef struct HwDrawing {
    const float *positions;
    const float *normals;
    /* The face of every vertex, for finding out what was clicked. */
    const uint32_t *faces;
    size_t vertex_count;
    /* Three for every triangle, in the order of hw_mesh_view. */
    const uint32_t *indices;
    size_t index_count;
} HwDrawing;
HW_API HwStatus hw_mesh_drawing(const HwMesh *mesh, HwDrawing *out);

/* The triangles of one face: `count` of them from number `first`. */
HW_API HwStatus hw_mesh_range(const HwMesh *mesh, uint32_t face, size_t *first, size_t *count);

typedef struct HwMeshMeasure {
    double volume;
    double area;
    /* 1 when every triangle has a neighbour at each side. */
    int32_t closed;
} HwMeshMeasure;
HW_API HwStatus hw_mesh_measure(const HwMesh *mesh, HwMeshMeasure *out);

/* -------------------------------------------------------------------- files */

/* Paths and other strings are UTF-8. A function that writes a file makes a new one
 * in the same folder and then renames it, so an old file stays as it was when
 * something goes wrong. */

#define HW_FORMAT_STL 0
#define HW_FORMAT_STL_TEXT 1
#define HW_FORMAT_OBJ 2
#define HW_FORMAT_PLY 3
#define HW_FORMAT_GLB 4
/* The contents of a mesh file. Several meshes stay apart in GLB and are joined in
 * the other formats. */
HW_API HwStatus hw_mesh_bytes(const HwMesh *const *meshes, size_t count, int32_t format,
                              HwBytes **out);
HW_API HwStatus hw_mesh_save(const HwMesh *const *meshes, size_t count, int32_t format,
                             const char *path);

#define HW_AP214 0
#define HW_AP242 1
/* The unit of length in the file. The numbers of bodies are millimetres. */
#define HW_MILLIMETRES 0
#define HW_CENTIMETRES 1
#define HW_METRES 2
#define HW_INCHES 3
/* NULL options stand for all defaults. */
typedef struct HwStepOptions {
    /* Name of the product, or of the assembly when there are `names`. NULL stands
     * for "Part". */
    const char *name;
    /* Time for the file header, such as "2026-01-31T12:00:00", or NULL for now. In
     * WebAssembly, which has no clock, NULL gives 1970. */
    const char *time;
    /* How far a B-spline may lie from the exact intersection curve that it stands
     * for, or 0 for 1e-6. */
    double tolerance;
    /* HW_AP214 or HW_AP242. */
    int32_t schema;
    /* HW_MILLIMETRES, HW_CENTIMETRES, HW_METRES or HW_INCHES. */
    int32_t unit;
    /* NULL, or a name for every body. Each body then becomes a part of its own, and
     * several of them an assembly. Without names all bodies are one part. */
    const char *const *names;
} HwStepOptions;
/* The contents of a STEP file with some bodies. `notes` may be NULL. Otherwise it
 * becomes NULL when all is well, or a text with a line for each face that other
 * systems may reject. */
HW_API HwStatus hw_step_bytes(const HwBody *const *bodies, size_t count,
                              const HwStepOptions *options, HwBytes **out, HwBytes **notes);
HW_API HwStatus hw_step_save(const HwBody *const *bodies, size_t count,
                             const HwStepOptions *options, const char *path, HwBytes **notes);

/* Bytes that the library made. A zero follows the last one, so text can be used as
 * a string. */
HW_API HwStatus hw_bytes_view(const HwBytes *bytes, const uint8_t **data, size_t *size);

/* Reads all solids of a STEP file. A solid that cannot be read becomes a warning,
 * and the others are still there. The import holds a solid once, however often the
 * parts of the file place it. */
HW_API HwStatus hw_step_read(const uint8_t *data, size_t size, HwImport **out);
HW_API HwStatus hw_step_load(const char *path, HwImport **out);
/* `bodies` counts every place of every solid. */
HW_API HwStatus hw_import_counts(const HwImport *import, size_t *bodies, size_t *warnings);
/* A solid in one of its places, to be freed on its own, and its name, which belongs
 * to the import. `out` and `name` may be NULL. The body is made by this call, so
 * take the bodies one after the other when there is not enough memory for all. */
HW_API HwStatus hw_import_body(const HwImport *import, size_t index, HwBody **out,
                               const char **name);
/* How far an edge of this body is from its faces at most. It is close to 0 for most
 * files. Use the larger one of 1e-6 and this number in hw_check. */
HW_API HwStatus hw_import_tolerance(const HwImport *import, size_t index, double *out);
/* A sentence about something that was left out or looks wrong. It belongs to the
 * import. */
HW_API HwStatus hw_import_warning(const HwImport *import, size_t index, const char **text);
/* A STEP file with everything that the import holds: the parts, their names and
 * their places, and every solid once. `names` in the options must be NULL. The rest
 * is as in hw_step_bytes and hw_step_save. */
HW_API HwStatus hw_import_bytes(const HwImport *import, const HwStepOptions *options,
                                HwBytes **out, HwBytes **notes);
HW_API HwStatus hw_import_save(const HwImport *import, const HwStepOptions *options,
                               const char *path, HwBytes **notes);

/* ------------------------------------------------- steps of drawings and paths */

static inline HwDraw hw_draw_step(int32_t kind, int32_t turn, double a, double b, double c,
                                  double d, double e, double f, double g) {
    HwDraw s;
    s.kind = kind;
    s.turn = turn;
    s.v[0] = a;
    s.v[1] = b;
    s.v[2] = c;
    s.v[3] = d;
    s.v[4] = e;
    s.v[5] = f;
    s.v[6] = g;
    return s;
}
/* Starts a wire. */
static inline HwDraw hw_move_to(double x, double y) {
    return hw_draw_step(HW_DRAW_MOVE_TO, 0, x, y, 0, 0, 0, 0, 0);
}
static inline HwDraw hw_line_to(double x, double y) {
    return hw_draw_step(HW_DRAW_LINE_TO, 0, x, y, 0, 0, 0, 0, 0);
}
/* The arc through (mx, my) to (x, y). */
static inline HwDraw hw_arc_through(double mx, double my, double x, double y) {
    return hw_draw_step(HW_DRAW_ARC_THROUGH, 0, mx, my, x, y, 0, 0, 0);
}
/* The arc around (cx, cy) to (x, y). The whole circle when that is where the wire
 * is now. */
static inline HwDraw hw_arc_to(double cx, double cy, double x, double y, int32_t turn) {
    return hw_draw_step(HW_DRAW_ARC_TO, turn, cx, cy, x, y, 0, 0, 0);
}
/* The arc to (x, y) that goes on in the direction of the segment before it. */
static inline HwDraw hw_tangent_arc_to(double x, double y) {
    return hw_draw_step(HW_DRAW_TANGENT_ARC_TO, 0, x, y, 0, 0, 0, 0, 0);
}
/* An arc of the ellipse around (cx, cy) with half axes a and b, the first of them
 * turned by `tilt` from the x axis, to (x, y). Both ends must lie on it. */
static inline HwDraw hw_ellipse_arc_to(double cx, double cy, double a, double b, double tilt,
                                       double x, double y, int32_t turn) {
    return hw_draw_step(HW_DRAW_ELLIPSE_ARC_TO, turn, cx, cy, a, b, tilt, x, y);
}
/* Ends the wire, with a line back to its start unless it is there already. */
static inline HwDraw hw_close(void) {
    return hw_draw_step(HW_DRAW_CLOSE, 0, 0, 0, 0, 0, 0, 0, 0);
}
/* The steps from here on each add a whole wire. */
static inline HwDraw hw_circle(double cx, double cy, double radius) {
    return hw_draw_step(HW_DRAW_CIRCLE, 0, cx, cy, radius, 0, 0, 0, 0);
}
static inline HwDraw hw_ellipse(double cx, double cy, double a, double b, double tilt) {
    return hw_draw_step(HW_DRAW_ELLIPSE, 0, cx, cy, a, b, tilt, 0, 0);
}
/* Between two opposite corners. */
static inline HwDraw hw_rectangle(double x0, double y0, double x1, double y1) {
    return hw_draw_step(HW_DRAW_RECTANGLE, 0, x0, y0, x1, y1, 0, 0, 0);
}
static inline HwDraw hw_rounded_rectangle(double x0, double y0, double x1, double y1,
                                          double radius) {
    return hw_draw_step(HW_DRAW_ROUNDED_RECTANGLE, 0, x0, y0, x1, y1, radius, 0, 0);
}
/* The outline of a disc that moves from (x0, y0) to (x1, y1). */
static inline HwDraw hw_slot(double x0, double y0, double x1, double y1, double radius) {
    return hw_draw_step(HW_DRAW_SLOT, 0, x0, y0, x1, y1, radius, 0, 0);
}

static inline HwStep hw_path_step(int32_t kind, double a, double b, double c, double d, double e,
                                  double f) {
    HwStep s;
    s.kind = kind;
    s.unused = 0;
    s.v[0] = a;
    s.v[1] = b;
    s.v[2] = c;
    s.v[3] = d;
    s.v[4] = e;
    s.v[5] = f;
    return s;
}
static inline HwStep hw_path_line_to(double x, double y, double z) {
    return hw_path_step(HW_PATH_LINE_TO, x, y, z, 0, 0, 0);
}
/* The arc through (mx, my, mz) to (x, y, z). */
static inline HwStep hw_path_arc_through(double mx, double my, double mz, double x, double y,
                                         double z) {
    return hw_path_step(HW_PATH_ARC_THROUGH, mx, my, mz, x, y, z);
}
/* The arc to (x, y, z) that goes on in the direction of the step before it. */
static inline HwStep hw_path_tangent_arc_to(double x, double y, double z) {
    return hw_path_step(HW_PATH_TANGENT_ARC_TO, x, y, z, 0, 0, 0);
}
/* Joins the end of the path to its start, with a line unless they meet already.
 * Must be the last step. */
static inline HwStep hw_path_close(void) {
    return hw_path_step(HW_PATH_CLOSE, 0, 0, 0, 0, 0, 0);
}

#ifdef __cplusplus
}
#endif

#endif
