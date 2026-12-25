/* Heartwood, a boundary representation solid modelling kernel: C interface.
 *
 * Objects
 *   Bodies, profiles, meshes, files and the like live inside the library. A
 *   pointer to one is a name for it, not an address: do not read through it.
 *   Release every object with hw_free. A name is never given out twice while a
 *   program runs (on 32 bit systems, not before two thousand million others), so
 *   using an object after hw_free, freeing it twice, or passing an object of
 *   another kind gives HW_ERROR_HANDLE.
 *
 *   Objects never change once made, except that hw_versions_append adds to a
 *   HwVersions. Every operation leaves its inputs alone and makes a new body, which
 *   shares memory with the old one. All functions may be called from several
 *   threads at once, also with the same objects.
 *
 * Results
 *   Functions return HW_OK or the reason why they did nothing. hw_last_error
 *   then has a sentence about it. A function that makes an object sets *out to
 *   NULL when it fails.
 *
 * Reports
 *   An operation that makes a body from others takes a place for a HwReport after
 *   the one for the body, or NULL. The report says which faces, edges and vertices
 *   of the inputs went on as which of the result.
 *
 * Notes
 *   Some functions do what they were asked and still have something to say, such as
 *   that a cut changed nothing. They take a place for a HwBytes, or NULL. It becomes
 *   NULL when all is well, or a text with one sentence for each line.
 *
 * Lists
 *   Functions that fill an array take its `capacity` and set *count to the full
 *   number of entries. Pass NULL and a capacity of 0 to ask for the number only.
 *   When the array is too small, its entries are filled as far as they go and
 *   the result is HW_ERROR_ROOM.
 *
 * What is checked
 *   Null pointers, pointers that are not aligned, numbers that are not finite,
 *   sizes that are not positive, unknown constants, unknown face, edge and vertex
 *   numbers, and two results with one place all give an error. A mistake inside the library does too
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
#define HW_ABI_VERSION 4

#define HW_TOLERANCE 1e-7
#define HW_REACH 1e7
/* Stands for no face, edge or vertex. */
#define HW_NONE 0xFFFFFFFFu

typedef struct HwBody HwBody;
typedef struct HwProfile HwProfile;
typedef struct HwPath HwPath;
typedef struct HwMesh HwMesh;
typedef struct HwImport HwImport;
typedef struct HwBytes HwBytes;
typedef struct HwVersions HwVersions;
typedef struct HwGroup HwGroup;
typedef struct HwSection HwSection;
typedef struct HwReport HwReport;
typedef struct HwPicture HwPicture;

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
/* The drawing is not a profile. */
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
/* A file of Heartwood or Parasolid is damaged, or its version is not known. */
#define HW_ERROR_DAMAGED 13
/* A distance, a clash, a section or a split could not be worked out. */
#define HW_ERROR_RELATE 14
/* A picture with visible and hidden lines was refused. */
#define HW_ERROR_VIEW 15
/* An offset, a shell, a draft, or a move or deletion of faces was refused. */
#define HW_ERROR_DIRECT 16
/* A fillet or a chamfer was refused. */
#define HW_ERROR_BLEND 17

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
/* What is between two cylinders with one axis, such as a washer or a bush. */
HW_API HwStatus hw_tube(const HwFrame *frame, double outer_radius, double inner_radius,
                        double height, HwBody **out);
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
 * anew. To follow faces through any operation, ask for a report or use
 * hw_tag_faces. */
#define HW_UNION 0
#define HW_SUBTRACT 1
#define HW_INTERSECT 2
HW_API HwStatus hw_boolean(const HwBody *a, const HwBody *b, int32_t operation, HwBody **out,
                           HwReport **report);
/* The three operations without a report. */
HW_API HwStatus hw_union(const HwBody *a, const HwBody *b, HwBody **out);
/* `a` without `b`. */
HW_API HwStatus hw_subtract(const HwBody *a, const HwBody *b, HwBody **out);
HW_API HwStatus hw_intersect(const HwBody *a, const HwBody *b, HwBody **out);
/* Cuts many tools from a body. Tools that are clear of each other are cut
 * together, which is much faster than one by one. */
HW_API HwStatus hw_subtract_all(const HwBody *body, const HwBody *const *tools, size_t count,
                                HwBody **out, HwReport **report);
/* Unites many bodies, neighbours first, which is much faster than one by one. */
HW_API HwStatus hw_union_all(const HwBody *const *bodies, size_t count, HwBody **out,
                             HwReport **report);

/* Combines a body with any number of others: joins them, cuts all of them from it, or
 * keeps what all have in common. `notes` tells when a cut or an intersection changed
 * nothing or left nothing, and which of the tools cut nothing. There is no report for
 * booleans yet, so `report` must be NULL. */
HW_API HwStatus hw_boolean_all(const HwBody *body, const HwBody *const *others, size_t count,
                               int32_t operation, HwBody **out, HwReport **report,
                               HwBytes **notes);

/* A round hole as drawings give it. What is 0 is not there. */
typedef struct HwHole {
    double diameter;
    /* From the start to the flat floor, or 0 for a hole through everything below. */
    double depth;
    /* Room for a cylindrical head. */
    double counterbore_diameter;
    double counterbore_depth;
    /* Room for a flat head: the diameter at the start, and the whole angle at the tip
     * of the cone, or 0 for a quarter turn. */
    double countersink_diameter;
    double countersink_angle;
} HwHole;
/* Cuts the same hole at many places. It starts at the origin of a frame and goes
 * against its z axis, as if the frame stood on the face that is drilled. `notes` is as
 * in hw_boolean_all, and `report` must be NULL. */
HW_API HwStatus hw_hole(const HwBody *body, const HwFrame *places, size_t count,
                        const HwHole *hole, HwBody **out, HwReport **report, HwBytes **notes);

/* Rounds edges with one radius, or cuts them off at the same distance on both faces.
 * Edges that go on smoothly from the given ones are taken too, because a blend cannot
 * stop there. An edge that sticks out loses material, and an inner one gets some. What
 * cannot be built exactly is refused with HW_ERROR_BLEND, and hw_last_error names the
 * edge. `report` must be NULL so far. */
HW_API HwStatus hw_fillet(const HwBody *body, const uint32_t *edges, size_t count,
                          double radius, HwBody **out, HwReport **report);
HW_API HwStatus hw_chamfer(const HwBody *body, const uint32_t *edges, size_t count,
                           double distance, HwBody **out, HwReport **report);

/* --------------------------------------------------------------- transforms */

/* A moved body is a copy that shares everything but its place with the old one. So a
 * move takes no longer for a large body than for a small one, and a thousand copies
 * take little memory. Faces, edges and vertices keep their numbers. The mass, the
 * triangles and a STEP file come from the shared body as well. Other functions, such as
 * booleans, move its faces when the first of them needs that. */
HW_API HwStatus hw_translate(const HwBody *body, double x, double y, double z, HwBody **out);
/* Turns by `angle`, right-handed about the axis. More than a full turn is refused,
 * because it is nearly always a number of degrees. */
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

/* Points that share a circle around `center`, level with it, such as the bolts of a
 * flange. The first one lies in the direction `start` from the x axis, and the others
 * follow against the clock. `out` has `count` entries. */
HW_API HwStatus hw_round_points(const HwVec3 *center, double radius, double start, size_t count,
                                HwVec3 *out);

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
#define HW_DRAW_ARC_RADIUS 12
#define HW_DRAW_ROUND 13
#define HW_DRAW_REGULAR_POLYGON 14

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
 * a hole. An error names the first step or segment that is wrong, with its place. */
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

/* ------------------------------------------------------------ edits of faces */

/* These change some faces of a body, and the faces around them follow until they meet
 * again. Edges stay sharp. A face that shrinks to nothing on the way is taken out.
 * Faces, edges and vertices that stay keep their numbers. Where no result is clearly
 * right, the edit is refused with HW_ERROR_DIRECT, and hw_last_error says at which face.
 * Free-form faces cannot be changed, but may lie elsewhere on the body. */

/* Moves all faces outwards by `distance`, or inwards when it is negative. */
HW_API HwStatus hw_offset_body(const HwBody *body, double distance, HwBody **out);
/* The same for some faces. */
HW_API HwStatus hw_offset_faces(const HwBody *body, const uint32_t *faces, size_t count,
                                double distance, HwBody **out);
/* Hollows a body out and leaves a wall along its faces. The `count` faces in `open` get no
 * wall. Without any the hollow is closed. The wall lies inside of the faces, or outside
 * of them when `thickness` is negative. */
HW_API HwStatus hw_shell(const HwBody *body, const uint32_t *open, size_t count,
                         double thickness, HwBody **out);
/* Tilts faces by `angle`, so that a part comes out of its mould. The direction of `plane`
 * is the one in which it is pulled, and with a positive angle the part gets narrower that
 * way. The faces stay where they are in the plane through the origin of `plane`. */
HW_API HwStatus hw_draft(const HwBody *body, const uint32_t *faces, size_t count,
                         const HwAxis *plane, double angle, HwBody **out);
/* Moves some faces. The transform may turn and shift, and nothing else. */
HW_API HwStatus hw_move_faces(const HwBody *body, const uint32_t *faces, size_t count,
                              const HwTransform *transform, HwBody **out);
/* Takes faces away and lets the ones around them grow until they close the gap. This
 * removes a hole, a pocket, a boss or a chamfer when all of its faces are named. */
HW_API HwStatus hw_delete_faces(const HwBody *body, const uint32_t *faces, size_t count,
                                HwBody **out);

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
/* A box around a body. It is the smallest one for bodies of planes, cylinders and
 * cones. A piece of a ring or of a free-form surface can make it larger. */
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

/* --------------------------------------------------------- distance and clash */

#define HW_APART 0
/* Closer than HW_TOLERANCE, but without any space in common. */
#define HW_TOUCH 1
/* Some space is in both. This holds for a body inside another one as well. */
#define HW_OVERLAP 2
/* Only in hw_group_clashes: there is no answer for this pair, which is rare. */
#define HW_UNCLEAR 3

typedef struct HwDistance {
    /* The least distance, or 0 when the bodies touch or overlap. */
    double distance;
    /* HW_APART, HW_TOUCH or HW_OVERLAP. */
    int32_t clash;
    /* A point of each body at this distance from the other. */
    HwVec3 points[2];
    /* What each point is on, as in HwClosest: HW_FACE, HW_EDGE or HW_VERTEX and its
     * number. HW_NOTHING for a point inside of an overlapping body. */
    int32_t kinds[2];
    uint32_t ids[2];
} HwDistance;
HW_API HwStatus hw_distance(const HwBody *a, const HwBody *b, HwDistance *out);
/* Sets *out to 1 when the bodies are less than `clearance` apart, and to 0 otherwise.
 * It stops as soon as this is known, so it is quicker than hw_distance. */
HW_API HwStatus hw_closer_than(const HwBody *a, const HwBody *b, double clearance,
                               int32_t *out);
/* Sets *out to HW_APART, HW_TOUCH or HW_OVERLAP. */
HW_API HwStatus hw_clash(const HwBody *a, const HwBody *b, int32_t *out);

/* Many bodies that are asked about together, such as the parts of a machine. A
 * question looks only at the few that matter to it. Bodies without faces are left
 * out of all answers. */
HW_API HwStatus hw_group(const HwBody *const *bodies, size_t count, HwGroup **out);
typedef struct HwPair {
    /* Two bodies by their places in the group. `a` is the lower one. */
    size_t a, b;
    HwDistance distance;
} HwPair;
/* All pairs of bodies that touch, overlap or are less than `clearance` apart. The
 * group remembers the last answer, so asking first for the number and then for the
 * pairs costs no more than asking once. */
HW_API HwStatus hw_group_clashes(const HwGroup *group, double clearance, HwPair *out,
                                 size_t capacity, size_t *count);
/* The body of the group that is closest to another body, which need not be in the
 * group. The first point in *out is on the body of the group. */
HW_API HwStatus hw_group_nearest(const HwGroup *group, const HwBody *body, size_t *index,
                                 HwDistance *out);
/* The body of the group that is closest to a point. The distance is 0 for a point
 * inside of a body. Both functions give HW_ERROR_NOT_FOUND for a group without
 * faces. */
HW_API HwStatus hw_group_closest(const HwGroup *group, const HwVec3 *point, size_t *index,
                                 HwClosest *out);

/* ----------------------------------------------------------------- topology */

/* Faces, edges and vertices have numbers, which can have gaps. The notes at the
 * booleans, the transforms and the edits of faces say which of them stay the same in a
 * result. Other operations give new numbers. */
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

/* --------------------------------------------------------- choosing many of them */

/* Stands for any kind, side or bend in the filters below. */
#define HW_ANY -1

/* What faces have to be like. All conditions that are set have to hold. Fill the
 * filter with hw_any_face, and then set what matters. */
typedef struct HwFaceFilter {
    /* HW_PLANE and so on, or HW_ANY. */
    int32_t kind;
    /* As in HwFace, or HW_ANY. 0 finds the walls of holes. */
    int32_t outward;
    /* Flat faces whose outward normal has this direction. Zero stands for all. */
    HwVec3 normal;
    /* Cylinders, cones and tori whose axis runs this way, either way around. */
    HwVec3 axis;
    /* Cylinders and spheres with this radius, and tori with such a tube, or 0. */
    double radius;
    /* Faces that go through this point, to a millionth, or NULL. */
    const HwVec3 *touching;
    /* Faces with this number from hw_tag_faces, or NULL. */
    const uint64_t *tag;
} HwFaceFilter;
/* The faces that fit, in the order of their numbers. None is no error. */
HW_API HwStatus hw_find_faces(const HwBody *body, const HwFaceFilter *filter, uint32_t *ids,
                              size_t capacity, size_t *count);

/* How two faces meet at an edge. The rim of a box is convex, and the foot of a wall on
 * a floor is concave. Smooth faces go on without a bend. */
#define HW_CONCAVE 0
#define HW_CONVEX 1
#define HW_SMOOTH 2

/* The same for edges, with hw_any_edge. */
typedef struct HwEdgeFilter {
    /* HW_LINE and so on, or HW_ANY. */
    int32_t kind;
    /* HW_CONCAVE, HW_CONVEX, HW_SMOOTH or HW_ANY. */
    int32_t bend;
    /* Straight edges that run this way, either way around. */
    HwVec3 parallel;
    /* Circles and ellipses around an axis that runs this way. */
    HwVec3 axis;
    /* Circles with this radius, or 0. */
    double radius;
    /* Edges that go through this point, to a millionth, or NULL. */
    const HwVec3 *touching;
    /* Edges of any of these faces, or NULL. */
    const uint32_t *faces;
    size_t face_count;
    /* 1 for the edges that have one of these faces on both sides. */
    int32_t both;
} HwEdgeFilter;
HW_API HwStatus hw_find_edges(const HwBody *body, const HwEdgeFilter *filter, uint32_t *ids,
                              size_t capacity, size_t *count);

/* ------------------------------------------------------------------- reports */

/* What an operation did to its inputs. The functions take HW_FACE, HW_EDGE or
 * HW_VERTEX as `kind`. An input is named by its place among the arguments, from 0:
 * the tools of hw_subtract_all come after the body, as 1, 2 and so on. */

/* The report of a step that keeps all numbers, such as a move, a mirror, a scale or
 * hw_tag_faces. Use it to start a chain of reports with hw_report_then. */
HW_API HwStatus hw_report_same(const HwBody *body, HwReport **out);
/* What became of a face, edge or vertex of an input: nothing when it is gone, and
 * several numbers when it was split. */
HW_API HwStatus hw_report_after(const HwReport *report, int32_t kind, size_t input, uint32_t id,
                                uint32_t *ids, size_t capacity, size_t *count);
typedef struct HwOrigin { uint32_t input, id; } HwOrigin;
/* What a face, edge or vertex of the result was before: nothing when it is new, and
 * several when they were joined. */
HW_API HwStatus hw_report_before(const HwReport *report, int32_t kind, uint32_t id,
                                 HwOrigin *out, size_t capacity, size_t *count);
/* Faces of the result that were a face of an input and have another border or
 * another surface now. New faces are not among them. */
HW_API HwStatus hw_report_changed(const HwReport *report, uint32_t *faces, size_t capacity,
                                  size_t *count);
/* The whole report at once: `count` things of an input with numbers from `before` on
 * went on as things of the result with numbers from `after` on. Some of the numbers
 * may belong to nothing. */
typedef struct HwRun { uint32_t input, before, after, count; } HwRun;
HW_API HwStatus hw_report_runs(const HwReport *report, int32_t kind, HwRun *out,
                               size_t capacity, size_t *count);
/* The tolerance that the operation worked with. It is larger than usual when the
 * usual one did not give a sound result. */
HW_API HwStatus hw_report_tolerance(const HwReport *report, double *out);
/* Two steps as one, where the result of the first was input `input` of the second.
 * The inputs are then those of the first step, followed by the other inputs of the
 * second. */
HW_API HwStatus hw_report_then(const HwReport *first, const HwReport *second, size_t input,
                               HwReport **out);

/* ---------------------------------------------------------------------- tags */

/* Writes a number of your own on faces. Faces that are cut from them later inherit
 * it, so it tells where a face came from. NULL stands for all faces. Numbers of
 * faces, edges and vertices stay. */
HW_API HwStatus hw_tag_faces(const HwBody *body, const uint32_t *faces, size_t count,
                             uint64_t tag, HwBody **out);

/* ------------------------------------------------------------------- meshes */

/* NULL options stand for a chord of 0.01 and an angle of 0.5. */
typedef struct HwMeshOptions {
    /* Largest distance between a triangle and the true surface. The mesh says how
     * far off it is at most, see HwMeshView. */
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
    /* No triangle is further from the true surface than this, bad faces aside. It
     * is at most the chord that was asked for, except next to an edge that is
     * itself off its surface, as imported ones can be. */
    double deviation;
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

/* NULL options and numbers that are 0 stand for an image of 640 by 480 pixels, seen
 * from the front, the right and above. */
typedef struct HwImageOptions {
    /* In pixels, at most 4096. */
    uint32_t width, height;
    /* The direction from the bodies to the eye. */
    HwVec3 from;
    /* What points up in the image. Zero stands for z, or for y in a view along z. */
    HwVec3 up;
} HwImageOptions;
/* An image of some bodies in the format PNG, with a transparent background. */
HW_API HwStatus hw_image(const HwBody *const *bodies, size_t count,
                           const HwImageOptions *options, HwBytes **out);

/* --------------------------------------------------------- sections and splits */

/* What a plane cuts out of a body: closed outlines in the plane. The section lies
 * right below the plane, on the side against the normal. So a plane in the top of a
 * block gives the top, and one in the bottom gives nothing. */
HW_API HwStatus hw_section(const HwBody *body, const HwAxis *plane, HwSection **out);
HW_API HwStatus hw_section_area(const HwSection *section, double *out);
/* A frame in the plane, with z along the normal. */
HW_API HwStatus hw_section_frame(const HwSection *section, HwFrame *out);
typedef struct HwSectionCurve {
    /* The curve runs from `start` to `end`: a line along z of its frame, and other
     * curves towards y, which is z cross x, where they cross the axis x of the frame. */
    HwCurve curve;
    HwVec3 start, end;
    /* The face that the plane cuts here. */
    uint32_t face;
    /* The number of the outline, from 0. The curves of an outline follow each other,
     * with the body on their left when seen against the normal. */
    uint32_t outline;
    /* 1 for the outline of a hole. It comes after the outline around it. */
    int32_t hole;
} HwSectionCurve;
HW_API HwStatus hw_section_curves(const HwSection *section, HwSectionCurve *out,
                                  size_t capacity, size_t *count);
/* A chain of points along curve `index`, for drawing it, ends included. */
HW_API HwStatus hw_section_line(const HwSection *section, size_t index,
                                const HwMeshOptions *options, HwVec3 *points, size_t capacity,
                                size_t *count);
/* The section as a profile. Refused when it has a curve that a profile cannot have,
 * which is any but lines, circles and ellipses. */
HW_API HwStatus hw_section_profile(const HwSection *section, HwProfile **out);

/* Cuts a body in two. `below` is the part against the normal of the plane, and
 * `above` the part on its side. Either can be empty or have several lumps. The two
 * need places of their own. */
HW_API HwStatus hw_split(const HwBody *body, const HwAxis *plane, HwBody **below,
                         HwBody **above);

/* ----------------------------------------------------------------- pictures */

/* Bodies as lines in a plane, seen from far away, each line visible or hidden as a
 * whole. The lines are exact. Where several fall onto each other, one of them stands
 * for all: a visible one before a hidden one, then a sharp edge before an outline and
 * an outline before a smooth edge, then the one that is closest to the viewer. */
typedef struct HwViewOptions {
    /* Where the viewer looks, from the viewer to the bodies. */
    HwVec3 direction;
    /* What is upwards in the picture. When it lies along the direction, another
     * axis takes its place. */
    HwVec3 up;
    /* How far points and straight lines in hw_picture_points and in files may be from
     * a curve. */
    double tolerance;
    /* 1 leaves out hidden lines. */
    int32_t no_hidden;
    /* 1 leaves out edges where faces go on smoothly. */
    int32_t no_smooth;
} HwViewOptions;
/* `places` has a transform for each body, as for hw_transform, or is NULL when each
 * body stays where it is. Many places of one body cost no copies of it. Without
 * options the picture is seen from above, from the front and from the right side at
 * once, with a tolerance of 0.01 and all lines. Refused when it is not certain what is
 * visible, and when a body is not closed. Bodies that reach into each other are drawn
 * without the curve in which they meet. */
HW_API HwStatus hw_draw(const HwBody *const *bodies, const HwTransform *places, size_t count,
                        const HwViewOptions *options, HwPicture **out);

/* What a line shows: a bend between two faces, or the place where a curved face turns
 * away from the viewer. HW_SMOOTH stands for an edge between faces without a bend. */
#define HW_SHARP 0
#define HW_OUTLINE 1
typedef struct HwPictureLine {
    /* HW_LINE, HW_CIRCLE, HW_ELLIPSE, HW_NURBS_CURVE, or HW_INTERSECTION for any
     * other curve. hw_picture_points gives points of all of them. */
    int32_t shape;
    /* HW_SHARP, HW_OUTLINE or HW_SMOOTH. */
    int32_t kind;
    int32_t visible;
    /* The number of the body in the array, and its edge or, for an outline, its face. */
    uint32_t body;
    /* HW_EDGE or HW_FACE. */
    int32_t on;
    uint32_t id;
    /* In the picture x runs to the right and y upwards. A point of space has the
     * products with these two directions as its place. */
    HwVec2 start, end;
    /* For circles and ellipses, and otherwise 0. `tilt` is the angle of the longer
     * axis. The line begins at `angle`, counted from this axis against the clock, and
     * turns by `turn`, which is below 0 when it runs with the clock. */
    HwVec2 center;
    double radius, minor_radius, tilt, angle, turn;
} HwPictureLine;
HW_API HwStatus hw_picture_lines(const HwPicture *picture, HwPictureLine *out, size_t capacity,
                                 size_t *count);
/* A chain of points along line `index`, ends included. */
HW_API HwStatus hw_picture_points(const HwPicture *picture, size_t index, HwVec2 *points,
                                  size_t capacity, size_t *count);
#define HW_PICTURE_SVG 0
#define HW_PICTURE_DXF 1
/* The picture as a file. */
HW_API HwStatus hw_picture_bytes(const HwPicture *picture, int32_t format, HwBytes **out);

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

/* Reads all solids of a STEP file or a Parasolid file (.x_t, .x_b), or the bodies of
 * the last version in a file of Heartwood. The first bytes tell which it is. A solid
 * that cannot be read becomes a warning, and the others are still there. The import
 * holds a solid once, however often the parts of the file place it. */
HW_API HwStatus hw_import_read(const uint8_t *data, size_t size, HwImport **out);
HW_API HwStatus hw_import_load(const char *path, HwImport **out);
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

/* A file in Heartwood's own format, which brings back every bit of a body, with the
 * numbers and tags of its faces. The usual ending is .hw. `names` is NULL or has a
 * name for every body. */
HW_API HwStatus hw_native_bytes(const HwBody *const *bodies, size_t count,
                                const char *const *names, HwBytes **out);
HW_API HwStatus hw_native_save(const HwBody *const *bodies, size_t count,
                               const char *const *names, const char *path);

/* A file of Heartwood that holds many versions of a model, such as the steps of its
 * history. Each version has any number of bodies. What versions have in common is in
 * the file once, so a version takes little room after a small change.
 *
 * Opens a file. Where there is none, a new one starts, and it appears on the disk
 * with its first version. */
HW_API HwStatus hw_versions_open(const char *path, HwVersions **out);
HW_API HwStatus hw_versions_count(const HwVersions *versions, size_t *count);
/* The bodies of one version, counted from 0. A warning says when the end of the file
 * is damaged. */
HW_API HwStatus hw_versions_get(const HwVersions *versions, size_t index, HwImport **out);
/* Adds a version at the end of the file, over what is damaged there. When it fails,
 * the file is as it was. Take the last version from this object and change that:
 * bodies that did not come from it are written as if all of them were new. Fails when
 * somebody else has changed the file in the meantime. */
HW_API HwStatus hw_versions_append(const HwVersions *versions, const HwBody *const *bodies,
                                   size_t count, const char *const *names);

/* ------------------------------------------- filters, and steps of drawings and paths */

/* A filter that every face passes. */
static inline HwFaceFilter hw_any_face(void) {
    HwFaceFilter f;
    f.kind = HW_ANY;
    f.outward = HW_ANY;
    f.normal.x = f.normal.y = f.normal.z = 0;
    f.axis = f.normal;
    f.radius = 0;
    f.touching = NULL;
    f.tag = NULL;
    return f;
}
/* A filter that every edge passes. */
static inline HwEdgeFilter hw_any_edge(void) {
    HwEdgeFilter f;
    f.kind = HW_ANY;
    f.bend = HW_ANY;
    f.parallel.x = f.parallel.y = f.parallel.z = 0;
    f.axis = f.parallel;
    f.radius = 0;
    f.touching = NULL;
    f.faces = NULL;
    f.face_count = 0;
    f.both = 0;
    return f;
}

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
/* The arc to (x, y) with a radius. Two arcs go that way around: the short one, which
 * is no more than a half circle, or with `large` = 1 the other one. */
static inline HwDraw hw_arc_radius(double x, double y, double radius, int32_t turn,
                                   int32_t large) {
    return hw_draw_step(HW_DRAW_ARC_RADIUS, turn, x, y, radius, large ? 1 : 0, 0, 0, 0);
}
/* Rounds the corner at the end of the line before it, or at the start of the wire when
 * it follows hw_move_to. The next step has to be a line as well, or hw_close. */
static inline HwDraw hw_round(double radius) {
    return hw_draw_step(HW_DRAW_ROUND, 0, radius, 0, 0, 0, 0, 0, 0);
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
/* A polygon with equal sides, from 3 to 1000. Its size is the width across flats,
 * which is the diameter of the circle inside, or the width across corners, which is
 * that of the circle around it. The other one is 0. The first corner lies in the
 * direction `tilt` from the x axis. A `radius` larger than 0 rounds the corners. */
static inline HwDraw hw_regular_polygon(double cx, double cy, int32_t sides, double across_flats,
                                        double across_corners, double tilt, double radius) {
    return hw_draw_step(HW_DRAW_REGULAR_POLYGON, 0, cx, cy, sides, across_flats, across_corners,
                        tilt, radius);
}
/* The outline of a disc that moves from (x0, y0) to (x1, y1). Its length over all is
 * their distance and twice the radius. */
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
