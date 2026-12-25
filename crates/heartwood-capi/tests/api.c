/* Uses every part of the interface on bodies with known sizes. Compiled and run
 * by c_programs.rs. */
#include <heartwood.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define PI 3.14159265358979323846
#define COUNT(a) (sizeof(a) / sizeof((a)[0]))

static int failures = 0;

static void check(int ok, const char *what, int line) {
    if (!ok) {
        failures++;
        printf("line %d: %s\n    last error: %s\n", line, what, hw_last_error());
    }
}
#define CHECK(x) check((x) != 0, #x, __LINE__)
#define OK(x) check((x) == HW_OK, #x, __LINE__)
#define FAILS(x, status) check((x) == (status), #x " gives " #status, __LINE__)
/* The call fails, and the error has this text in it. */
#define SAYS(x, status, text)                                                          \
    check((x) == (status) && strstr(hw_last_error(), (text)) != NULL, #x " says " text, \
          __LINE__)
#define NEAR(a, b, tol) near((a), (b), (tol), #a, __LINE__)

static void near(double a, double b, double tol, const char *what, int line) {
    if (!(fabs(a - b) <= tol)) {
        failures++;
        printf("line %d: %s is %.15g, not %.15g\n", line, what, a, b);
    }
}

static double volume(const HwBody *b) {
    HwMass m;
    m.volume = -1;
    OK(hw_mass(b, &m));
    OK(hw_check(b, 1e-7));
    return m.volume;
}

static HwVec3 vec(double x, double y, double z) {
    HwVec3 v;
    v.x = x;
    v.y = y;
    v.z = z;
    return v;
}
static HwAxis axis(HwVec3 o, HwVec3 d) {
    HwAxis a;
    a.origin = o;
    a.direction = d;
    return a;
}

static void primitives(void) {
    HwFrame f;
    HwBody *b;
    HwVec2 ell[6] = {{0, 0}, {4, 0}, {4, 1}, {1, 1}, {1, 3}, {0, 3}};
    HwMass m;
    HwBox box;
    f.origin = vec(1, 2, 3);
    f.z = vec(0, 0, 5);
    f.x = vec(0, 2, 1); /* made square to z */

    OK(hw_block(NULL, 2, 3, 4, &b));
    NEAR(volume(b), 24, 1e-12);
    OK(hw_mass(b, &m));
    NEAR(m.area, 52, 1e-12);
    NEAR(m.centroid.y, 1.5, 1e-12);
    NEAR(m.inertia[0][0], 24.0 * (9 + 16) / 12, 1e-10);
    NEAR(m.inertia[1][0], 0, 1e-12);
    OK(hw_free(b));
    OK(hw_block(&f, 2, 3, 4, &b));
    OK(hw_bounds(b, &box));
    /* x points along world y, so y points along world -x. */
    NEAR(box.min.x, -2, 1e-12);
    NEAR(box.max.y, 4, 1e-12);
    NEAR(box.max.z, 7, 1e-12);
    OK(hw_free(b));
    OK(hw_cylinder(&f, 2, 5, &b));
    NEAR(volume(b), 20 * PI, 1e-10);
    OK(hw_free(b));
    OK(hw_cone(&f, 3, 0, 4, &b));
    NEAR(volume(b), 12 * PI, 1e-10);
    OK(hw_free(b));
    OK(hw_sphere(&f, 3, &b));
    NEAR(volume(b), 36 * PI, 1e-10);
    OK(hw_free(b));
    OK(hw_torus(&f, 5, 2, &b));
    NEAR(volume(b), 40 * PI * PI, 1e-9);
    OK(hw_free(b));
    OK(hw_prism(&f, ell, COUNT(ell), 2, &b));
    NEAR(volume(b), 12, 1e-12);
    OK(hw_free(b));
    OK(hw_empty(&b));
    NEAR(volume(b), 0, 0);
    OK(hw_bounds(b, &box));
    CHECK(box.min.x > box.max.x);
    OK(hw_free(b));
}

static void booleans(void) {
    HwBody *a, *b, *c, *tools[2], *list[3];
    int32_t op;
    double want[3] = {8 + 8 - 1, 8 - 1, 1};
    OK(hw_block(NULL, 2, 2, 2, &a));
    OK(hw_translate(a, 1, 1, 1, &b));
    for (op = HW_UNION; op <= HW_INTERSECT; op++) {
        OK(hw_boolean(a, b, op, &c, NULL));
        NEAR(volume(c), want[op], 1e-12);
        OK(hw_audit_boolean(a, b, c, op, 200, 1));
        FAILS(hw_audit_boolean(a, b, c, (op + 1) % 3, 200, 1), HW_ERROR_INVALID);
        OK(hw_audit(c));
        OK(hw_free(c));
    }
    OK(hw_union(a, b, &c));
    NEAR(volume(c), want[0], 1e-12);
    OK(hw_free(c));
    OK(hw_intersect(a, b, &c));
    NEAR(volume(c), want[2], 1e-12);
    OK(hw_free(c));
    OK(hw_cylinder(NULL, 0.25, 9, &tools[0]));
    OK(hw_translate(tools[0], 1.5, 0.5, -1, &tools[1]));
    OK(hw_free(tools[0]));
    OK(hw_translate(tools[1], -1, 1, 0, &tools[0]));
    OK(hw_subtract_all(a, (const HwBody *const *)tools, 2, &c, NULL));
    NEAR(volume(c), 8 - 2 * PI / 8, 1e-12);
    OK(hw_free(c));
    /* A copy lives on by itself. */
    OK(hw_copy(a, &c));
    OK(hw_free(a));
    NEAR(volume(c), 8, 1e-12);
    FAILS(hw_free(a), HW_ERROR_HANDLE);
    FAILS(hw_subtract(a, b, &a), HW_ERROR_HANDLE);
    CHECK(a == NULL);
    OK(hw_free(c));
    OK(hw_free(b));
    OK(hw_free(tools[0]));
    OK(hw_free(tools[1]));

    /* Many at once. The third block stands apart. */
    OK(hw_block(NULL, 2, 2, 2, &list[0]));
    OK(hw_translate(list[0], 1, 1, 1, &list[1]));
    OK(hw_translate(list[0], 9, 0, 0, &list[2]));
    OK(hw_union_all((const HwBody *const *)list, 3, &c, NULL));
    NEAR(volume(c), 15 + 8, 1e-12);
    OK(hw_free(c));
    OK(hw_union_all(NULL, 0, &c, NULL));
    NEAR(volume(c), 0, 0);
    OK(hw_free(list[1]));
    SAYS(hw_union_all((const HwBody *const *)list, 3, &a, NULL), HW_ERROR_HANDLE,
         "body 1 is not a live");
    OK(hw_free(c));
    OK(hw_free(list[0]));
    OK(hw_free(list[2]));
    OK(hw_free(NULL));
}

static void transforms(void) {
    HwBody *a, *b;
    HwBox box;
    HwAxis z = axis(vec(1, 0, 0), vec(0, 0, 1));
    HwAxis plane = axis(vec(0, 0, 0), vec(1, 0, 0));
    HwVec3 centre = vec(1, 2, 3);
    HwFrame f = {{5, 0, 0}, {1, 0, 0}, {0, 1, 0}};
    /* Mirrors in x, doubles, and shifts by 10 along y. */
    HwTransform t = {{{-2, 0, 0, 0}, {0, 2, 0, 10}, {0, 0, 2, 0}}};
    double digits[3][4] = {{0.8660254, -0.5, 0, 0},
                           {0.3213938, 0.5566704, -0.7660444, 0},
                           {0.3830222, 0.6634139, 0.6427876, 0}};
    HwMass m;
    OK(hw_block(NULL, 1, 2, 3, &a));
    OK(hw_rotate(a, &z, PI / 2, &b));
    OK(hw_bounds(b, &box));
    NEAR(box.min.x, -1, 1e-12);
    NEAR(box.min.y, -1, 1e-12);
    OK(hw_free(b));
    OK(hw_scale(a, &centre, 2, &b));
    NEAR(volume(b), 48, 1e-10);
    OK(hw_bounds(b, &box));
    NEAR(box.min.z, -3, 1e-12);
    OK(hw_free(b));
    OK(hw_mirror(a, &plane, &b));
    NEAR(volume(b), 6, 1e-12);
    OK(hw_bounds(b, &box));
    NEAR(box.min.x, -1, 1e-12);
    OK(hw_free(b));
    OK(hw_place(a, &f, &b));
    OK(hw_bounds(b, &box));
    NEAR(box.max.x, 8, 1e-12);
    OK(hw_free(b));
    OK(hw_transform(a, &t, &b));
    NEAR(volume(b), 48, 1e-10);
    OK(hw_bounds(b, &box));
    NEAR(box.min.x, -2, 1e-12);
    NEAR(box.max.y, 14, 1e-12);
    OK(hw_free(b));
    t.m[0][1] = 0.5;
    SAYS(hw_transform(a, &t, &b), HW_ERROR_ARGUMENT, "at most 1e-6 is allowed");
    /* Turned by 30 degrees and then by 50, with seven digits. The size stays. */
    memcpy(t.m, digits, sizeof digits);
    OK(hw_mass(a, &m));
    OK(hw_transform(a, &t, &b));
    NEAR(volume(b), m.volume, 1e-12 * m.volume);
    OK(hw_free(b));
    OK(hw_free(a));
}

static void sweeps(void) {
    HwDraw d[8];
    HwStep s[3];
    HwProfile *p, *q;
    HwPath *path;
    HwBody *b;
    HwFrame f;
    HwVec3 v = vec(1, 0, 4);
    HwVec3 corners[3] = {{0, 0, 0}, {20, 0, 0}, {20, 20, 0}};
    HwAxis y = axis(vec(0, 0, 0), vec(0, 1, 0));
    double x;

    /* A slot by hand with a hole: two lines and two half circles. */
    d[0] = hw_move_to(0, -1);
    d[1] = hw_line_to(4, -1);
    d[2] = hw_tangent_arc_to(4, 1);
    d[3] = hw_line_to(0, 1);
    d[4] = hw_arc_to(0, 0, 0, -1, HW_COUNTERCLOCKWISE);
    d[5] = hw_close();
    d[6] = hw_circle(4, 0, 0.5);
    OK(hw_profile(NULL, d, 7, &p));
    OK(hw_profile_area(p, &x));
    NEAR(x, 8 + PI * 0.75, 1e-12);
    OK(hw_extrude_between(p, -1, 2, &b));
    NEAR(volume(b), 3 * (8 + PI * 0.75), 1e-11);
    OK(hw_free(b));
    OK(hw_free(p));

    d[0] = hw_rectangle(1, 0, 3, 2);
    OK(hw_profile(NULL, d, 1, &p));
    OK(hw_extrude(p, &v, &b));
    NEAR(volume(b), 16, 1e-12);
    OK(hw_free(b));
    OK(hw_extrude_drafted(p, 1, atan(0.5), &b));
    /* A frustum from 2 x 2 to 1 x 1. */
    NEAR(volume(b), (4 + 1 + 2) / 3.0, 1e-12);
    OK(hw_free(b));
    OK(hw_revolve(p, &y, 2 * PI, &b));
    NEAR(volume(b), PI * (9 - 1) * 2, 1e-10);
    OK(hw_free(b));
    OK(hw_revolve(p, &y, PI / 3, &b));
    NEAR(volume(b), PI * 8 * 2 / 6, 1e-10);
    OK(hw_free(b));
    OK(hw_free(p));

    /* The other ways to draw. */
    d[0] = hw_move_to(1, 0);
    d[1] = hw_arc_through(0, 1, -1, 0);
    d[2] = hw_close();
    OK(hw_profile(NULL, d, 3, &p));
    OK(hw_profile_area(p, &x));
    NEAR(x, PI / 2, 1e-12);
    OK(hw_free(p));
    d[0] = hw_move_to(2, 0);
    d[1] = hw_ellipse_arc_to(0, 0, 2, 1, 0, -2, 0, HW_CLOCKWISE);
    OK(hw_profile(NULL, d, 3, &p));
    OK(hw_profile_area(p, &x));
    NEAR(x, PI, 1e-12);
    OK(hw_free(p));
    d[0] = hw_ellipse(0, 0, 20, 10, 0.3);
    d[1] = hw_slot(-5, 0, 5, 0, 1);
    OK(hw_profile(NULL, d, 2, &p));
    OK(hw_profile_area(p, &x));
    NEAR(x, 200 * PI - 20 - PI, 1e-9);
    OK(hw_free(p));

    /* A tube around a bend, drawn on the start of the path. */
    OK(hw_path_rounded(corners, 3, 5, &path));
    OK(hw_path_length(path, &x));
    NEAR(x, 15 + 15 + 2.5 * PI, 1e-12);
    OK(hw_path_start_frame(path, &f));
    NEAR(f.z.x, 1, 1e-15);
    d[0] = hw_circle(0, 0, 2);
    d[1] = hw_circle(0, 0, 1);
    OK(hw_profile(NULL, d, 2, &p));
    OK(hw_profile_place(p, &f, &q));
    OK(hw_pipe(q, path, &b));
    NEAR(volume(b), 3 * PI * x, 1e-9);
    OK(hw_free(b));
    OK(hw_free(p));
    OK(hw_free(path));
    s[0] = hw_path_line_to(10, 0, 0);
    s[1] = hw_path_arc_through(10 + 5 * sin(1.0), 5 - 5 * cos(1.0), 0, 15, 5, 0);
    s[2] = hw_path_tangent_arc_to(20, 10, 0);
    OK(hw_path(&corners[0], s, 3, &path));
    OK(hw_path_length(path, &x));
    NEAR(x, 10 + 5 * PI, 1e-9);
    OK(hw_pipe(q, path, &b));
    NEAR(volume(b), 3 * PI * x, 1e-8);
    OK(hw_free(b));
    OK(hw_free(path));
    OK(hw_free(q));

    /* Degrees in place of radians. */
    d[0] = hw_circle(5, 0, 1);
    OK(hw_profile(NULL, d, 1, &p));
    SAYS(hw_revolve(p, &y, 360, &b), HW_ERROR_SWEEP,
         "the angle is 360 radians, but a full turn is 6.28");
    SAYS(hw_extrude_drafted(p, 1, 5, &b), HW_ERROR_SWEEP, "the draft is 5 radians");
    OK(hw_free(p));
    d[0] = hw_rounded_rectangle(1, 1, 11, 6, 3);
    SAYS(hw_profile(NULL, d, 1, &p), HW_ERROR_PROFILE,
         "is 3, but may be at most half of the shorter side, which is 2.5");

    /* Errors name the place. */
    d[0] = hw_move_to(0, 0);
    d[1] = hw_line_to(1, 0);
    FAILS(hw_profile(NULL, d, 2, &p), HW_ERROR_PROFILE);
    CHECK(p == NULL);
    CHECK(strstr(hw_last_error(), "wire 0 is not closed") != NULL);
}

static void questions(void) {
    HwBody *b;
    HwVec3 p[3] = {{1, 1, 1}, {5, 1, 1}, {2, 1, 1}};
    HwPlace place[3];
    HwClosest closest[3];
    HwAxis rays[3];
    HwHit first[3], hits[4];
    size_t starts[4], total;
    rays[0] = axis(vec(-1, 1, 1), vec(2, 0, 0));
    rays[1] = axis(vec(-1, 1, 1), vec(-1, 0, 0));
    rays[2] = axis(vec(1, 1, 1), vec(0, 0, 1));
    OK(hw_block(NULL, 2, 2, 2, &b));
    OK(hw_locate(b, p, 3, 1e-9, place));
    CHECK(place[0].side == HW_INSIDE && place[0].face == HW_NONE);
    CHECK(place[1].side == HW_OUTSIDE);
    CHECK(place[2].side == HW_ON_BOUNDARY && place[2].face != HW_NONE);
    OK(hw_closest(b, p, 3, closest));
    NEAR(closest[1].distance, 3, 1e-12);
    CHECK(closest[1].kind == HW_FACE && closest[1].id == place[2].face);
    OK(hw_first_hits(b, rays, 3, first));
    NEAR(first[0].t, 0.5, 1e-12);
    CHECK(first[0].enters && first[1].face == HW_NONE && !first[2].enters);
    OK(hw_ray_hits(b, rays, 3, starts, hits, 4, &total));
    CHECK(total == 3 && starts[0] == 0 && starts[1] == 2 && starts[2] == 2 && starts[3] == 3);
    NEAR(hits[1].t, 1.5, 1e-12);
    FAILS(hw_ray_hits(b, rays, 3, NULL, hits, 1, &total), HW_ERROR_ROOM);
    CHECK(total == 3);
    OK(hw_ray_hits(b, rays, 3, NULL, NULL, 0, &total));
    p[1].y = NAN;
    FAILS(hw_locate(b, p, 3, 1e-9, place), HW_ERROR_ARGUMENT);
    CHECK(strstr(hw_last_error(), "point 1") != NULL);
    OK(hw_free(b));
}

static void topology(void) {
    HwBody *block, *drill, *b, *t;
    HwCounts n;
    uint32_t faces[16], edges[32], shells[16];
    HwVertex vertices[16], one;
    HwFin fins[16];
    size_t i, k, count, rings = 0;
    HwFace f;
    HwEdge e;
    HwVec3 p, q, line[128];
    HwMeshOptions fine = {0.001, 0.2};
    double area, sum = 0;
    HwMass m;
    HwMesh *mesh;
    OK(hw_block(NULL, 4, 4, 2, &block));
    OK(hw_cylinder(NULL, 1, 9, &drill));
    OK(hw_translate(drill, 2, 2, -1, &t));
    OK(hw_free(drill));
    OK(hw_tag_faces(t, NULL, 0, 7, &drill));
    OK(hw_free(t));
    OK(hw_subtract(block, drill, &b));
    OK(hw_counts(b, &n));
    CHECK(n.faces == 7 && n.edges == 14 && n.vertices == 8);
    OK(hw_faces(b, NULL, 0, &count));
    CHECK(count == 7);
    OK(hw_faces(b, faces, COUNT(faces), &count));
    OK(hw_shells(b, shells, COUNT(shells), &count));
    CHECK(count == 7 && shells[0] == 0 && shells[6] == 0);
    for (i = 0; i < 7; i++) {
        OK(hw_face(b, faces[i], &f));
        OK(hw_face_area(b, faces[i], &area));
        sum += area;
        OK(hw_face_edges(b, faces[i], fins, COUNT(fins), &count));
        OK(hw_face_point(b, faces[i], &p, &q));
        NEAR(q.x * q.x + q.y * q.y + q.z * q.z, 1, 1e-12);
        if (f.surface.kind == HW_CYLINDER) {
            NEAR(f.surface.radius, 1, 1e-15);
            CHECK(!f.outward && f.loops == 2 && f.tag == 7 && count == 2);
            p = vec(9, 2, 1);
            OK(hw_face_normal(b, faces[i], &p, &q));
            NEAR(q.x, -1, 1e-15); /* towards the axis, out of the material */
        } else {
            CHECK(f.surface.kind == HW_PLANE && f.tag == 0);
            CHECK(count == (f.loops == 2 ? 5u : 4u));
        }
    }
    OK(hw_mass(b, &m));
    NEAR(sum, m.area, 1e-10);
    OK(hw_edges(b, edges, COUNT(edges), &count));
    CHECK(count == 14);
    for (i = 0; i < 14; i++) {
        OK(hw_edge(b, edges[i], &e));
        CHECK(e.faces[0] != HW_NONE && e.faces[1] != HW_NONE && e.faces[0] != e.faces[1]);
        for (k = 0; k < 2; k++) {
            /* The left face runs along the edge, the right one against it. */
            size_t j, found = 0;
            OK(hw_face_edges(b, e.faces[k], fins, COUNT(fins), &count));
            for (j = 0; j < count; j++) {
                found += fins[j].edge == edges[i] && fins[j].forward == (k == 0);
            }
            CHECK(found == 1);
        }
        OK(hw_edge_point(b, edges[i], 0, &p, NULL));
        NEAR(p.x, e.start.x, 1e-12);
        OK(hw_edge_point(b, edges[i], 1, &p, &q));
        NEAR(p.y, e.end.y, 1e-12);
        OK(hw_edge_line(b, edges[i], &fine, line, COUNT(line), &count));
        if (e.curve.kind == HW_CIRCLE) {
            rings++;
            NEAR(e.curve.radius, 1, 1e-15);
            OK(hw_edge_length(b, edges[i], &area));
            NEAR(area, 2 * PI, 1e-13);
            CHECK(e.vertices[0] == HW_NONE && count > 30);
        } else {
            CHECK(e.curve.kind == HW_LINE && count == 2);
            OK(hw_vertex(b, e.vertices[1], &one));
            CHECK(one.id == e.vertices[1]);
            NEAR(one.point.z, e.end.z, 0);
        }
    }
    CHECK(rings == 2);
    OK(hw_vertices(b, vertices, COUNT(vertices), &count));
    CHECK(count == 8 && vertices[0].id < vertices[7].id);
    FAILS(hw_vertices(b, vertices, 3, &count), HW_ERROR_ROOM);
    FAILS(hw_face(b, 999, &f), HW_ERROR_NOT_FOUND);
    FAILS(hw_edge(b, HW_NONE, &e), HW_ERROR_NOT_FOUND);
    FAILS(hw_vertex(b, 999, &one), HW_ERROR_NOT_FOUND);
    /* The top is found from anywhere above it, the wall from inside the hole. */
    p = vec(2, 2, 1);
    q = vec(0.1, 0, 3);
    OK(hw_find_face(b, NULL, &q, &faces[0]));
    OK(hw_find_face(b, &p, &q, &faces[1]));
    OK(hw_find_face(b, &p, NULL, &faces[2]));
    CHECK(faces[0] == faces[1] && faces[0] != faces[2]);
    OK(hw_face(b, faces[0], &f));
    CHECK(f.surface.kind == HW_PLANE && f.bounds.min.z == 2);
    OK(hw_face(b, faces[2], &f));
    CHECK(f.surface.kind == HW_CYLINDER);
    /* The three edges at a corner are told apart by their direction. */
    p = vec(4, 4, 2);
    q = vec(0, -1, 0.2);
    OK(hw_find_edge(b, &p, &q, &edges[0]));
    OK(hw_edge(b, edges[0], &e));
    CHECK(e.curve.kind == HW_LINE && e.bounds.min.x == 4 && e.bounds.min.z == 2);
    OK(hw_edge_length(b, edges[0], &area));
    NEAR(area, 4, 1e-14);
    p = vec(2, 2, 3);
    OK(hw_find_edge(b, &p, NULL, &edges[0]));
    OK(hw_edge(b, edges[0], &e));
    CHECK(e.curve.kind == HW_CIRCLE && e.bounds.min.z == 2);
    FAILS(hw_find_face(b, NULL, NULL, &faces[0]), HW_ERROR_ARGUMENT);
    FAILS(hw_find_edge(b, NULL, &q, &edges[0]), HW_ERROR_ARGUMENT);
    OK(hw_mesh(b, NULL, &mesh));
    SAYS(hw_mass((const HwBody *)mesh, &m), HW_ERROR_HANDLE, "the body is a mesh, but a body is needed");
    OK(hw_free(mesh));
    SAYS(hw_check(b, -1), HW_ERROR_ARGUMENT, "the tolerance is -1, but must be zero or more");
    SAYS(hw_translate(b, 1e300, 0, 0, &t), HW_ERROR_ARGUMENT, "the shift is 1e300, beyond");

    /* The four sides are not touched by the drill and keep their numbers. */
    for (i = 2; i < 6; i++) {
        OK(hw_face(b, (uint32_t)i, &f));
    }
    OK(hw_free(block));
    OK(hw_free(drill));
    OK(hw_free(b));
}

static void meshes(void) {
    HwBody *b;
    HwMesh *pair[2];
    const HwMesh **many;
    HwMeshView v;
    HwDrawing d;
    HwMeshMeasure m;
    HwMeshOptions fine = {1e-4, 0.5}, tiny = {1e-13, 0.5}, bad = {0, 0.5};
    HwBytes *bytes;
    const uint8_t *data;
    size_t i, first, count, size, sum = 0;
    int32_t format;
    OK(hw_cylinder(NULL, 2, 3, &b));
    OK(hw_mesh(b, &fine, &pair[0]));
    OK(hw_mesh_measure(pair[0], &m));
    CHECK(m.closed);
    NEAR(m.volume, 12 * PI, 0.01);
    NEAR(m.area, 20 * PI, 0.01);
    OK(hw_mesh_view(pair[0], &v));
    CHECK(v.bad_face_count == 0 && v.triangle_count > 100);
    CHECK(v.deviation > 0.0 && v.deviation <= fine.chord * (1.0 + 1e-9));
    for (i = 0; i < 3 * v.triangle_count; i++) {
        CHECK(v.triangles[i] < v.position_count && v.triangle_normals[i] < v.normal_count);
    }
    OK(hw_mesh_drawing(pair[0], &d));
    CHECK(d.index_count == 3 * v.triangle_count && d.vertex_count > v.position_count);
    for (i = 0; i < d.index_count; i++) {
        uint32_t k = d.indices[i];
        CHECK(k < d.vertex_count && d.faces[k] == v.triangle_faces[i / 3]);
        CHECK(d.positions[3 * k] == (float)v.positions[3 * v.triangles[i]]);
        CHECK(d.normals[3 * k + 2] == v.normals[3 * v.triangle_normals[i] + 2]);
    }
    for (i = 0; i < 3; i++) {
        OK(hw_mesh_range(pair[0], (uint32_t)i, &first, &count));
        CHECK(first == sum && v.triangle_faces[first] == i);
        sum += count;
    }
    CHECK(sum == v.triangle_count);
    /* One face alone: the round wall. */
    OK(hw_mesh_face(b, 0, &fine, &pair[1]));
    OK(hw_mesh_measure(pair[1], &m));
    CHECK(!m.closed);
    NEAR(m.area, 12 * PI, 0.01);
    OK(hw_mesh_range(pair[1], 0, &first, &count));
    CHECK(first == 0 && count > 100);
    /* The same mesh so often that the file would have gigabytes. */
    count = 1 + 50000000 / v.position_count;
    many = (const HwMesh **)malloc(count * sizeof *many);
    CHECK(many != NULL);
    for (i = 0; i < count; i++) {
        many[i] = pair[0];
    }
    FAILS(hw_mesh_bytes(many, count, HW_FORMAT_GLB, &bytes), HW_ERROR_TOO_LARGE);
    free((void *)many);
    for (format = HW_FORMAT_STL; format <= HW_FORMAT_GLB; format++) {
        OK(hw_mesh_bytes((const HwMesh *const *)pair, 1, format, &bytes));
        OK(hw_bytes_view(bytes, &data, &size));
        CHECK(size > 1000 && data[size] == 0);
        if (format == HW_FORMAT_STL) {
            CHECK(size == 84 + 50 * v.triangle_count);
        }
        if (format == HW_FORMAT_GLB) {
            CHECK(memcmp(data, "glTF", 4) == 0);
        }
        OK(hw_free(bytes));
    }
    OK(hw_mesh_save((const HwMesh *const *)pair, 2, HW_FORMAT_OBJ, "pair.obj"));
    FAILS(hw_mesh_save((const HwMesh *const *)pair, 2, HW_FORMAT_OBJ, "no/such/place.obj"),
          HW_ERROR_FILE);
    OK(hw_free(pair[1]));
    FAILS(hw_mesh(b, &bad, &pair[1]), HW_ERROR_ARGUMENT);
    OK(hw_free(pair[0]));
    OK(hw_free(b));
    OK(hw_sphere(NULL, 3, &b));
    FAILS(hw_mesh(b, &tiny, &pair[1]), HW_ERROR_TOO_LARGE);
    OK(hw_free(b));
}

static void files(void) {
    HwBody *list[2], *b;
    const char *names[2] = {"Pin", "Plate"}, *name;
    HwStepOptions opt = {"Two parts", "2026-01-31T12:00:00", 0, HW_AP242, HW_INCHES, NULL};
    double tolerance;
    HwBytes *bytes, *notes;
    HwImport *import;
    const uint8_t *data;
    const char *text;
    size_t size, bodies, warnings;
    OK(hw_cylinder(NULL, 2, 3, &list[0]));
    OK(hw_block(NULL, 1, 2, 3, &list[1]));
    OK(hw_step_bytes((const HwBody *const *)list, 2, &opt, &bytes, &notes));
    CHECK(notes == NULL);
    OK(hw_bytes_view(bytes, &data, &size));
    CHECK(strstr((const char *)data, "2026-01-31T12:00:00") != NULL);
    CHECK(strstr((const char *)data, "Two parts") != NULL);
    OK(hw_import_read(data, size, &import));
    OK(hw_import_counts(import, &bodies, &warnings));
    CHECK(bodies == 2 && warnings == 0);
    OK(hw_import_body(import, 1, &b, &text));
    CHECK(text != NULL);
    OK(hw_free(import)); /* the body stays */
    NEAR(volume(b), 6, 1e-10);
    OK(hw_free(b));
    OK(hw_step_save((const HwBody *const *)list, 2, NULL, "two.step", NULL));
    OK(hw_import_load("two.step", &import));
    OK(hw_import_body(import, 0, &b, NULL));
    NEAR(volume(b), 12 * PI, 1e-9);
    OK(hw_free(b));
    FAILS(hw_import_body(import, 2, &b, NULL), HW_ERROR_NOT_FOUND);
    FAILS(hw_import_warning(import, 0, &text), HW_ERROR_NOT_FOUND);
    OK(hw_free(import));
    SAYS(hw_step_save((const HwBody *const *)list, 2, NULL, ".", NULL), HW_ERROR_FILE,
         "this is a folder");

    /* Names, and an import that is written again as it is. */
    OK(hw_free(bytes));
    opt.names = names;
    OK(hw_step_bytes((const HwBody *const *)list, 2, &opt, &bytes, NULL));
    OK(hw_bytes_view(bytes, &data, &size));
    OK(hw_import_read(data, size, &import));
    SAYS(hw_import_save(import, &opt, "again.step", NULL), HW_ERROR_ARGUMENT, "names of its own");
    OK(hw_import_save(import, NULL, "again.step", &notes));
    CHECK(notes == NULL);
    OK(hw_free(import));
    OK(hw_import_load("again.step", &import));
    OK(hw_import_counts(import, &bodies, &warnings));
    CHECK(bodies == 2 && warnings == 0);
    for (size = 0; size < 2; size++) {
        OK(hw_import_body(import, size, &b, &name));
        CHECK(strcmp(name, names[size]) == 0);
        OK(hw_import_tolerance(import, size, &tolerance));
        CHECK(tolerance >= 0 && tolerance < 1e-9);
        OK(hw_free(b));
    }
    NEAR(tolerance, 0, 1e-9);
    FAILS(hw_import_tolerance(import, 2, &tolerance), HW_ERROR_NOT_FOUND);
    OK(hw_free(bytes));
    OK(hw_import_bytes(import, NULL, &bytes, NULL));
    OK(hw_free(import));

    FAILS(hw_import_read((const uint8_t *)"solid", 5, &import), HW_ERROR_STEP);
    FAILS(hw_import_load("missing.step", &import), HW_ERROR_FILE);
    CHECK(strstr(hw_last_error(), "missing.step") != NULL);
    /* A solid that makes no sense becomes a warning. */
    text = "ISO-10303-21;HEADER;ENDSEC;DATA;#1=MANIFOLD_SOLID_BREP('x',#2);ENDSEC;"
           "END-ISO-10303-21;";
    OK(hw_import_read((const uint8_t *)text, strlen(text), &import));
    OK(hw_import_counts(import, &bodies, &warnings));
    CHECK(bodies == 0 && warnings > 0);
    OK(hw_import_warning(import, 0, &text));
    CHECK(strlen(text) > 10);
    OK(hw_free(import));
    OK(hw_free(bytes));
    OK(hw_free(list[0]));
    OK(hw_free(list[1]));
}

/* Files in the format of Heartwood, and files that grow by a version at a time. */
static void versions(void) {
    HwBody *list[2], *b, *c;
    const char *names[2] = {"Pin", "Plate"}, *name;
    HwBytes *bytes;
    HwImport *import;
    HwVersions *file, *other;
    HwFace face;
    const uint8_t *data;
    uint8_t *damaged;
    size_t size, bodies, warnings, count, i;
    uint32_t top;
    HwVec3 up = vec(0, 0, 1);
    OK(hw_cylinder(NULL, 2, 3, &b));
    OK(hw_tag_faces(b, NULL, 0, 77, &list[0]));
    OK(hw_free(b));
    OK(hw_block(NULL, 9, 9, 3, &list[1]));
    OK(hw_native_bytes((const HwBody *const *)list, 2, names, &bytes));
    OK(hw_bytes_view(bytes, &data, &size));
    OK(hw_import_read(data, size, &import));
    OK(hw_import_counts(import, &bodies, &warnings));
    CHECK(bodies == 2 && warnings == 0);
    OK(hw_import_body(import, 0, &b, &name));
    CHECK(strcmp(name, "Pin") == 0);
    OK(hw_find_face(b, NULL, &up, &top));
    OK(hw_face(b, top, &face));
    CHECK(face.tag == 77);
    OK(hw_free(b));
    OK(hw_free(import));
    damaged = (uint8_t *)malloc(size);
    CHECK(damaged != NULL);
    memcpy(damaged, data, size);
    damaged[size / 2] ^= 1;
    FAILS(hw_import_read(damaged, size, &import), HW_ERROR_NOT_FOUND);
    damaged[8] = 200;
    SAYS(hw_import_read(damaged, size, &import), HW_ERROR_DAMAGED, "a newer version");
    free(damaged);
    OK(hw_free(bytes));
    OK(hw_native_save((const HwBody *const *)list, 1, NULL, "one.hw"));
    OK(hw_import_load("one.hw", &import));
    OK(hw_import_body(import, 0, NULL, &name));
    CHECK(name[0] == 0);
    OK(hw_free(import));

    remove("model.hw");
    OK(hw_versions_open("model.hw", &file));
    OK(hw_versions_count(file, &count));
    CHECK(count == 0);
    SAYS(hw_versions_get(file, 0, &import), HW_ERROR_NOT_FOUND, "model.hw: the file holds no");
    for (i = 0; i < 3; i++) {
        OK(hw_versions_append(file, (const HwBody *const *)&list[1], 1, &names[1]));
        OK(hw_translate(list[0], 2.5 + 2 * (double)i, 4, 0, &b));
        OK(hw_subtract(list[1], b, &c));
        OK(hw_free(b));
        OK(hw_free(list[1]));
        list[1] = c;
    }
    OK(hw_versions_append(file, (const HwBody *const *)list, 2, names));
    OK(hw_versions_open("model.hw", &other));
    OK(hw_versions_append(other, NULL, 0, NULL));
    SAYS(hw_versions_append(file, NULL, 0, NULL), HW_ERROR_FILE, "has changed since it was opened");
    OK(hw_versions_count(other, &count));
    CHECK(count == 5);
    OK(hw_versions_get(other, 3, &import));
    OK(hw_import_body(import, 1, &b, &name));
    CHECK(strcmp(name, "Plate") == 0);
    NEAR(volume(b), volume(list[1]), 0);
    OK(hw_free(b));
    OK(hw_free(import));
    OK(hw_free(other));
    OK(hw_free(file));
    OK(hw_step_save((const HwBody *const *)list, 1, NULL, "step.hw", NULL));
    FAILS(hw_versions_open("step.hw", &file), HW_ERROR_DAMAGED);
    OK(hw_free(list[0]));
    OK(hw_free(list[1]));
}

static void relations(void) {
    HwBody *list[3], *below, *above;
    HwGroup *group;
    HwSection *section;
    HwProfile *profile;
    HwDistance d;
    HwPair pairs[4];
    HwClosest closest;
    HwSectionCurve curves[8];
    HwFrame frame;
    HwVec3 p = vec(20, 1, 4), line[200];
    HwAxis plane = axis(vec(0, 0, 1), vec(0, 0, 2));
    HwAxis top = axis(vec(0, 0, 9), vec(0, 0, 1));
    size_t count, i;
    int32_t answer;
    double area;
    OK(hw_block(NULL, 4, 4, 4, &list[0]));
    OK(hw_translate(list[0], 4, 0, 0, &list[1]));
    OK(hw_translate(list[0], 10, 0, 1, &list[2]));
    OK(hw_distance(list[0], list[2], &d));
    NEAR(d.distance, 6, 1e-12);
    CHECK(d.clash == HW_APART && d.points[0].x == 4 && d.points[1].x == 10);
    CHECK(d.kinds[0] != HW_NOTHING && d.ids[0] != HW_NONE);
    OK(hw_clash(list[0], list[1], &answer));
    CHECK(answer == HW_TOUCH);
    OK(hw_clash(list[0], list[0], &answer));
    CHECK(answer == HW_OVERLAP);
    OK(hw_closer_than(list[0], list[2], 6.1, &answer));
    CHECK(answer == 1);
    OK(hw_closer_than(list[0], list[2], 6, &answer));
    CHECK(answer == 0);
    SAYS(hw_closer_than(list[0], list[2], -1, &answer), HW_ERROR_ARGUMENT,
         "the clearance is -1, but must be zero or more");

    OK(hw_group((const HwBody *const *)list, 3, &group));
    OK(hw_group_clashes(group, 0, NULL, 0, &count));
    CHECK(count == 1);
    FAILS(hw_group_clashes(group, 7, pairs, 1, &count), HW_ERROR_ROOM);
    OK(hw_group_clashes(group, 7, pairs, 4, &count));
    CHECK(count == 3 && pairs[0].a == 0 && pairs[0].b == 1 && pairs[2].b == 2);
    NEAR(pairs[2].distance.distance, 2, 1e-12);
    OK(hw_group_nearest(group, list[2], &i, &d));
    CHECK(i == 2 && d.clash == HW_OVERLAP);
    OK(hw_group_closest(group, &p, &i, &closest));
    CHECK(i == 2 && closest.kind == HW_FACE);
    NEAR(closest.distance, 6, 1e-12);
    OK(hw_free(group));
    OK(hw_group(NULL, 0, &group));
    FAILS(hw_group_closest(group, &p, &i, &closest), HW_ERROR_NOT_FOUND);
    OK(hw_free(group));

    /* A square tube with a round hole. */
    OK(hw_cylinder(NULL, 1, 9, &below));
    OK(hw_translate(below, 2, 2, -1, &above));
    OK(hw_free(below));
    OK(hw_free(list[1]));
    OK(hw_subtract(list[0], above, &list[1]));
    OK(hw_free(above));
    OK(hw_section(list[1], &plane, &section));
    OK(hw_section_area(section, &area));
    NEAR(area, 16 - PI, 1e-12);
    OK(hw_section_frame(section, &frame));
    CHECK(frame.z.z == 1 && frame.origin.z == 1);
    OK(hw_section_curves(section, curves, 8, &count));
    CHECK(count == 5 && curves[4].hole == 1 && curves[4].outline == 1 && curves[0].hole == 0);
    CHECK(curves[4].curve.kind == HW_CIRCLE && curves[4].curve.frame.z.z == -1);
    for (i = 0; i < 4; i++) {
        /* Each line starts where the one before it ends. */
        HwVec3 a = curves[i].end, b = curves[(i + 1) % 4].start;
        CHECK(curves[i].curve.kind == HW_LINE && a.x == b.x && a.y == b.y);
        NEAR((a.x - curves[i].start.x) / 4, curves[i].curve.frame.z.x, 1e-15);
    }
    OK(hw_section_line(section, 4, NULL, line, 200, &count));
    CHECK(count > 20);
    /* Around a hole the outline runs clockwise. */
    CHECK((line[0].x - 2) * (line[1].y - 2) - (line[0].y - 2) * (line[1].x - 2) < 0);
    FAILS(hw_section_line(section, 5, NULL, line, 200, &count), HW_ERROR_NOT_FOUND);
    OK(hw_section_profile(section, &profile));
    OK(hw_profile_area(profile, &area));
    NEAR(area, 16 - PI, 1e-12);
    OK(hw_free(profile));
    OK(hw_free(section));
    OK(hw_split(list[1], &plane, &below, &above));
    NEAR(volume(below), 16 - PI, 1e-12);
    NEAR(volume(above), 3 * (16 - PI), 1e-11);
    OK(hw_free(below));
    OK(hw_free(above));
    /* A plane that misses the body. */
    OK(hw_section(list[1], &top, &section));
    OK(hw_section_curves(section, NULL, 0, &count));
    CHECK(count == 0);
    OK(hw_free(section));
    OK(hw_empty(&above));
    SAYS(hw_distance(above, list[0], &d), HW_ERROR_RELATE, "has no faces");
    OK(hw_free(above));
    for (i = 0; i < 3; i++) {
        OK(hw_free(list[i]));
    }
}

static void reports(void) {
    HwBody *a, *b, *c;
    HwReport *same, *both, *none;
    HwOrigin from[2];
    HwRun runs[2];
    uint32_t to[2];
    size_t count;
    double tolerance;
    OK(hw_block(NULL, 1, 2, 3, &a));
    OK(hw_report_same(a, &same));
    OK(hw_report_after(same, HW_FACE, 0, 3, to, 2, &count));
    CHECK(count == 1 && to[0] == 3);
    OK(hw_report_after(same, HW_FACE, 1, 3, to, 2, &count));
    CHECK(count == 0);
    OK(hw_report_before(same, HW_EDGE, 11, from, 2, &count));
    CHECK(count == 1 && from[0].input == 0 && from[0].id == 11);
    OK(hw_report_runs(same, HW_VERTEX, runs, 2, &count));
    CHECK(count == 1 && runs[0].before == 0 && runs[0].after == 0 && runs[0].count >= 8);
    OK(hw_report_changed(same, NULL, 0, &count));
    CHECK(count == 0);
    OK(hw_report_tolerance(same, &tolerance));
    NEAR(tolerance, HW_TOLERANCE, 0);
    FAILS(hw_report_after(same, HW_NOTHING, 0, 3, to, 2, &count), HW_ERROR_ARGUMENT);
    OK(hw_translate(a, 1, 0, 0, &b));
    OK(hw_report_then(same, same, 0, &both));
    SAYS(hw_report_then(same, same, 1, &none), HW_ERROR_ARGUMENT, "is not the result of the first");
    CHECK(none == NULL);
    /* The kernel gives none for its operations yet. */
    SAYS(hw_boolean(a, b, HW_UNION, &c, &none), HW_ERROR_ARGUMENT, "no report yet");
    CHECK(c == NULL && none == NULL);
    OK(hw_free(same));
    OK(hw_free(both));
    OK(hw_free(a));
    OK(hw_free(b));
}

static void pictures(void) {
    HwViewOptions top = {{0, 0, -1}, {0, 1, 0}, 0.01, 0, 0};
    HwTransform places[2] = {{{{1, 0, 0, 0}, {0, 1, 0, 0}, {0, 0, 1, 0}}},
                             {{{1, 0, 0, 9}, {0, 1, 0, 0}, {0, 0, 1, 0}}}};
    const HwBody *pair[2];
    HwBody *rod;
    HwPicture *picture;
    HwPictureLine lines[8];
    HwVec2 points[400];
    HwBytes *bytes;
    const uint8_t *data;
    size_t count, size, i;
    int visible = 0;

    OK(hw_cylinder(NULL, 2, 5, &rod));
    /* From a slant a rod has two circles and two outlines, and half of the lower circle
     * is hidden. */
    pair[0] = pair[1] = rod;
    OK(hw_draw(pair, NULL, 1, NULL, &picture));
    OK(hw_picture_lines(picture, lines, 8, &count));
    CHECK(count == 5);
    for (i = 0; i < count; i++) {
        visible += lines[i].visible;
        CHECK((lines[i].kind == HW_OUTLINE) == (lines[i].on == HW_FACE));
        CHECK(lines[i].shape == (lines[i].kind == HW_OUTLINE ? HW_LINE : HW_ELLIPSE));
    }
    CHECK(visible == 4);
    OK(hw_free(picture));

    /* Two copies from above are two circles. */
    OK(hw_draw(pair, places, 2, &top, &picture));
    OK(hw_picture_lines(picture, lines, 8, &count));
    CHECK(count == 2 && lines[0].shape == HW_CIRCLE && lines[1].body == 1);
    NEAR(lines[1].center.x, 9, 1e-12);
    NEAR(lines[1].radius, 2, 1e-12);
    NEAR(fabs(lines[1].turn), 2 * PI, 1e-12);
    OK(hw_picture_points(picture, 1, points, 400, &count));
    CHECK(count > 20);
    NEAR(points[count / 3].x, 9 + 2 * cos(lines[1].angle + lines[1].turn * (double)(count / 3) / (double)(count - 1)), 1e-12);
    FAILS(hw_picture_points(picture, 2, points, 400, &count), HW_ERROR_NOT_FOUND);
    OK(hw_picture_bytes(picture, HW_PICTURE_SVG, &bytes));
    OK(hw_bytes_view(bytes, &data, &size));
    CHECK(size > 100 && memcmp(data, "<svg ", 5) == 0);
    OK(hw_free(bytes));
    FAILS(hw_picture_bytes(picture, 2, &bytes), HW_ERROR_ARGUMENT);
    OK(hw_free(picture));

    top.direction.z = 0;
    SAYS(hw_draw(pair, NULL, 1, &top, &picture), HW_ERROR_ARGUMENT, "no direction");
    top.direction.z = 1;
    top.tolerance = 0;
    FAILS(hw_draw(pair, NULL, 1, &top, &picture), HW_ERROR_ARGUMENT);
    OK(hw_free(rod));
}

static HwFrame at(double x, double y, double z) {
    HwFrame f;
    f.origin = vec(x, y, z);
    f.z = vec(0, 0, 1);
    f.x = vec(1, 0, 0);
    return f;
}

static double area(const HwDraw *steps, size_t count) {
    HwProfile *p;
    double x = -1;
    OK(hw_profile(NULL, steps, count, &p));
    if (p) {
        OK(hw_profile_area(p, &x));
        OK(hw_free(p));
    }
    return x;
}

/* Many bodies at once, and what is said when a tool does nothing. */
static void combinations(void) {
    HwBody *plate, *list[3], *b;
    HwBytes *notes;
    const HwBody *tools[3];
    const uint8_t *text;
    HwFrame f;
    size_t i, size;
    OK(hw_block(NULL, 40, 20, 5, &plate));
    for (i = 0; i < 3; i++) {
        f = at(10.0 + 25.0 * (double)i, 10, 0);
        OK(hw_cylinder(&f, 2, 5, &list[i]));
        tools[i] = list[i];
    }
    OK(hw_boolean_all(plate, tools, 2, HW_SUBTRACT, &b, NULL, &notes));
    CHECK(notes == NULL);
    NEAR(volume(b), 4000 - 40 * PI, 1e-9);
    OK(hw_free(b));
    OK(hw_boolean_all(plate, tools, 3, HW_SUBTRACT, &b, NULL, &notes));
    OK(hw_bytes_view(notes, &text, &size));
    CHECK(strstr((const char *)text, "tool 2 of 3, counted from 0, cut nothing") != NULL);
    CHECK(strlen((const char *)text) == size);
    OK(hw_free(notes));
    OK(hw_free(b));
    /* Nobody has to listen. */
    OK(hw_boolean_all(plate, tools, 3, HW_UNION, &b, NULL, NULL));
    NEAR(volume(b), 4000 + 20 * PI, 1e-9);
    OK(hw_free(b));
    OK(hw_boolean_all(plate, tools, 2, HW_INTERSECT, &b, NULL, &notes));
    CHECK(notes != NULL);
    OK(hw_free(notes));
    OK(hw_free(b));
    OK(hw_boolean_all(plate, NULL, 0, HW_SUBTRACT, &b, NULL, &notes));
    CHECK(notes == NULL);
    OK(hw_free(b));
    SAYS(hw_boolean_all(plate, tools, 1, 3, &b, NULL, NULL), HW_ERROR_ARGUMENT, "operation 3");
    SAYS(hw_boolean_all(plate, tools, 1, HW_UNION, &b, NULL, (HwBytes **)&b), HW_ERROR_ARGUMENT,
         "the same place");
    for (i = 0; i < 3; i++) {
        OK(hw_free(list[i]));
    }
    OK(hw_free(plate));
}

static void holes(void) {
    HwBody *plate, *b;
    HwBytes *notes;
    HwHole h = {4, 0, 0, 0, 0, 0};
    HwFrame places[2];
    HwVec3 ring[4];
    places[0] = at(5, 5, 6);
    places[1] = at(15, 5, 6);
    OK(hw_block(NULL, 20, 10, 6, &plate));
    OK(hw_hole(plate, places, 2, &h, &b, NULL, &notes));
    CHECK(notes == NULL);
    NEAR(volume(b), 1200 - 2 * PI * 4 * 6, 1e-9);
    OK(hw_free(b));
    h.depth = 5;
    h.counterbore_diameter = 7;
    h.counterbore_depth = 2;
    OK(hw_hole(plate, places, 1, &h, &b, NULL, NULL));
    NEAR(volume(b), 1200 - PI * (12.25 * 2 + 4 * 3), 1e-9);
    OK(hw_free(b));
    h.countersink_diameter = 7;
    SAYS(hw_hole(plate, places, 1, &h, &b, NULL, NULL), HW_ERROR_ARGUMENT, "not both");
    h.counterbore_diameter = h.counterbore_depth = 0;
    OK(hw_hole(plate, places, 1, &h, &b, NULL, NULL));
    NEAR(volume(b), 1200 - PI * (0.5 * (12.25 + 7 + 4) + 4 * 3.5), 1e-9);
    OK(hw_free(b));
    h.countersink_angle = 90;
    SAYS(hw_hole(plate, places, 1, &h, &b, NULL, NULL), HW_ERROR_ARGUMENT, "is 90 radians");
    h.countersink_diameter = 0;
    SAYS(hw_hole(plate, places, 1, &h, &b, NULL, NULL), HW_ERROR_ARGUMENT,
         "the diameter of the countersink is 0");
    /* The second hole starts at the bottom and goes down from there. */
    h.countersink_angle = 0;
    places[1] = at(15, 5, 0);
    OK(hw_hole(plate, places, 2, &h, &b, NULL, &notes));
    CHECK(notes != NULL);
    OK(hw_free(notes));
    OK(hw_free(b));
    OK(hw_free(plate));

    OK(hw_round_points(&places[0].origin, 2, PI / 2, 4, ring));
    NEAR(ring[0].x, 5, 1e-15);
    NEAR(ring[0].y, 7, 1e-15);
    NEAR(ring[1].x, 3, 1e-15);
    NEAR(ring[3].z, 6, 0);
    OK(hw_tube(NULL, 5, 4, 10, &b));
    NEAR(volume(b), 90 * PI, 1e-9);
    OK(hw_free(b));
    SAYS(hw_tube(NULL, 4, 5, 10, &b), HW_ERROR_ARGUMENT, "larger than the inner radius of 5");
}

static void blends(void) {
    HwBody *block, *b, *round;
    HwReport *report = NULL;
    HwEdgeFilter upright;
    HwVec3 top;
    uint32_t ids[4], rim;
    size_t n;
    upright = hw_any_edge();
    upright.parallel = vec(0, 0, 1);
    OK(hw_block(NULL, 20, 10, 5, &block));
    OK(hw_find_edges(block, &upright, ids, 4, &n));
    CHECK(n == 4);
    OK(hw_chamfer(block, ids, 4, 2, &b, NULL));
    NEAR(volume(b), 5 * (200 - 4 * 2), 1e-9);
    OK(hw_free(b));
    OK(hw_fillet(block, ids, 4, 2, &round, NULL));
    NEAR(volume(round), 5 * (200 - 4 * (4 - PI)), 1e-9);
    /* One edge of the upper rim brings the seven others with it. */
    top = vec(10, 0, 5);
    OK(hw_find_edge(round, &top, NULL, &rim));
    OK(hw_chamfer(round, &rim, 1, 1, &b, NULL));
    /* The outline shrinks with the height: 0.5 of its length, and a cone in each corner. */
    NEAR(volume(b), volume(round) - (0.5 * (44 + 4 * PI) - PI / 3), 1e-9);
    OK(hw_check(b, 1e-9));
    OK(hw_free(b));
    OK(hw_fillet(block, NULL, 0, 1, &b, NULL));
    NEAR(volume(b), 1000, 1e-12);
    OK(hw_free(b));
    SAYS(hw_fillet(block, ids, 4, 6, &b, NULL), HW_ERROR_BLEND, "edge");
    SAYS(hw_fillet(block, ids, 4, -1, &b, NULL), HW_ERROR_ARGUMENT, "the radius");
    SAYS(hw_chamfer(block, ids, 4, 0, &b, NULL), HW_ERROR_ARGUMENT, "the distance");
    SAYS(hw_fillet(block, ids, 4, 1, &b, &report), HW_ERROR_ARGUMENT, "no report");
    ids[0] = 99;
    SAYS(hw_fillet(block, ids, 1, 1, &b, NULL), HW_ERROR_NOT_FOUND, "no edge 99");
    OK(hw_free(round));
    OK(hw_free(block));
}

/* Round corners, arcs by radius, and regular polygons. */
static void shapes(void) {
    HwDraw d[12];
    HwProfile *p;
    const double quarter = 1 - PI / 4;
    d[0] = hw_move_to(0, 0);
    d[1] = hw_line_to(10, 0);
    d[2] = hw_round(2);
    d[3] = hw_line_to(10, 5);
    d[4] = hw_line_to(0, 5);
    d[5] = hw_round(1);
    d[6] = hw_close();
    NEAR(area(d, 7), 50 - 5 * quarter, 1e-12);
    /* The start of a wire is a corner too, whether the last line leads there or not. */
    d[0] = hw_move_to(0, 0);
    d[1] = hw_round(2);
    d[2] = hw_line_to(10, 0);
    d[3] = hw_line_to(10, 5);
    d[4] = hw_line_to(0, 5);
    d[5] = hw_close();
    NEAR(area(d, 6), 50 - 4 * quarter, 1e-12);
    d[5] = hw_line_to(0, 0);
    d[6] = hw_close();
    NEAR(area(d, 7), 50 - 4 * quarter, 1e-12);
    /* Corners that use up a whole side. */
    d[0] = hw_move_to(0, 0);
    d[1] = hw_round(2.5);
    d[2] = hw_line_to(10, 0);
    d[3] = hw_line_to(10, 5);
    d[4] = hw_line_to(0, 5);
    d[5] = hw_round(2.5);
    d[6] = hw_close();
    NEAR(area(d, 7), 50 - 12.5 * quarter, 1e-12);
    d[5] = hw_round(2.6);
    SAYS(hw_profile(NULL, d, 7, &p), HW_ERROR_PROFILE, "the corner at (0, 0) has no room");
    /* A corner beside an arc. */
    d[0] = hw_move_to(0, 0);
    d[1] = hw_line_to(10, 0);
    d[2] = hw_round(1);
    d[3] = hw_arc_through(12, 2, 10, 4);
    d[4] = hw_close();
    SAYS(hw_profile(NULL, d, 5, &p), HW_ERROR_PROFILE, "only a corner between two lines can");
    d[1] = hw_arc_through(5, -1, 10, 0);
    SAYS(hw_profile(NULL, d, 5, &p), HW_ERROR_PROFILE, "right after the line that leads to it");
    d[1] = hw_line_to(10, 0);
    d[3] = hw_line_to(20, 0);
    SAYS(hw_profile(NULL, d, 5, &p), HW_ERROR_PROFILE, "run straight on");

    d[0] = hw_move_to(0, 0);
    d[1] = hw_arc_radius(6, 0, 3, HW_CLOCKWISE, 0);
    d[2] = hw_close();
    NEAR(area(d, 3), 4.5 * PI, 1e-12);
    d[1] = hw_arc_radius(6, 0, 2, HW_CLOCKWISE, 0);
    SAYS(hw_profile(NULL, d, 3, &p), HW_ERROR_PROFILE, "the radius must be at least 3");

    d[0] = hw_regular_polygon(1, 2, 6, 18, 0, 0, 0);
    NEAR(area(d, 1), sqrt(3) / 2 * 324, 1e-10);
    d[0] = hw_regular_polygon(1, 2, 6, 0, 10, 0.2, 0);
    NEAR(area(d, 1), sqrt(3) * 1.5 * 25, 1e-10);
    d[0] = hw_regular_polygon(1, 2, 4, 10, 0, 0, 2);
    NEAR(area(d, 1), 100 - 16 * quarter, 1e-10);
    d[0] = hw_regular_polygon(1, 2, 2, 10, 0, 0, 0);
    SAYS(hw_profile(NULL, d, 1, &p), HW_ERROR_ARGUMENT, "has 2 sides");
    d[0] = hw_regular_polygon(1, 2, 6, 10, 10, 0, 0);
    SAYS(hw_profile(NULL, d, 1, &p), HW_ERROR_ARGUMENT, "and not both");
    d[0] = hw_regular_polygon(1, 2, 6, 10, 0, 0, 5);
    SAYS(hw_profile(NULL, d, 1, &p), HW_ERROR_PROFILE, "must be less than 5");
}

static size_t found_faces(const HwBody *b, HwFaceFilter f) {
    size_t n = 99;
    OK(hw_find_faces(b, &f, NULL, 0, &n));
    return n;
}
static size_t found_edges(const HwBody *b, HwEdgeFilter f) {
    size_t n = 99;
    OK(hw_find_edges(b, &f, NULL, 0, &n));
    return n;
}

/* A block with a boss and a hole: 20 x 10 x 5, a boss of radius 3 and height 4, and a
 * hole of radius 1 through both. */
static void choices(void) {
    HwBody *block, *boss, *drill, *joined, *b, *tagged;
    HwFaceFilter f;
    HwEdgeFilter e;
    HwVec3 p;
    HwFrame place = at(10, 5, 0);
    uint64_t tag = 7;
    uint32_t top, ids[9];
    size_t n;
    OK(hw_block(NULL, 20, 10, 5, &block));
    OK(hw_cylinder(&place, 3, 9, &boss));
    OK(hw_cylinder(&place, 1, 9, &drill));
    OK(hw_union(block, boss, &joined));
    OK(hw_subtract(joined, drill, &b));
    CHECK(found_faces(b, hw_any_face()) == 9 && found_edges(b, hw_any_edge()) == 16);

    f = hw_any_face();
    f.kind = HW_CYLINDER;
    CHECK(found_faces(b, f) == 2);
    f.outward = 0;
    CHECK(found_faces(b, f) == 1);
    f = hw_any_face();
    f.radius = 3;
    CHECK(found_faces(b, f) == 1);
    f = hw_any_face();
    f.normal = vec(0, 0, 9);
    CHECK(found_faces(b, f) == 2);
    f.normal = vec(0, 0.1, 9);
    CHECK(found_faces(b, f) == 0);
    p = vec(1, 1, 5);
    f.normal = vec(0, 0, 9);
    f.touching = &p;
    CHECK(found_faces(b, f) == 1);
    OK(hw_find_faces(b, &f, &top, 1, &n));
    f = hw_any_face();
    f.axis = vec(0, 0, -1);
    CHECK(found_faces(b, f) == 2);
    OK(hw_tag_faces(b, &top, 1, tag, &tagged));
    f = hw_any_face();
    f.tag = &tag;
    CHECK(found_faces(tagged, f) == 1 && found_faces(b, f) == 0);

    e = hw_any_edge();
    e.parallel = vec(0, 0, -2);
    CHECK(found_edges(b, e) == 4);
    e = hw_any_edge();
    e.kind = HW_CIRCLE;
    CHECK(found_edges(b, e) == 4);
    e.radius = 3;
    CHECK(found_edges(b, e) == 2);
    e.bend = HW_CONCAVE;
    CHECK(found_edges(b, e) == 1);
    e.bend = HW_CONVEX;
    CHECK(found_edges(b, e) == 1);
    e = hw_any_edge();
    e.axis = vec(0, 0, 1);
    CHECK(found_edges(b, e) == 4);
    /* All edges around the top, and those of its corners. */
    e = hw_any_edge();
    e.faces = &top;
    e.face_count = 1;
    CHECK(found_edges(b, e) == 5);
    e.kind = HW_LINE;
    CHECK(found_edges(b, e) == 4);
    e.kind = HW_ANY;
    e.both = 1;
    CHECK(found_edges(b, e) == 0);
    f = hw_any_face();
    OK(hw_find_faces(b, &f, ids, 9, &n));
    e.faces = ids;
    e.face_count = n;
    CHECK(found_edges(b, e) == 16);
    e = hw_any_edge();
    p = vec(20, 10, 2.5);
    e.touching = &p;
    CHECK(found_edges(b, e) == 1);

    ids[0] = 99;
    e.faces = ids;
    e.face_count = 1;
    SAYS(hw_find_edges(b, &e, NULL, 0, &n), HW_ERROR_NOT_FOUND, "no face 99");
    f.kind = 9;
    SAYS(hw_find_faces(b, &f, NULL, 0, &n), HW_ERROR_ARGUMENT, "no kind of surface 9");
    OK(hw_free(block));
    OK(hw_free(boss));
    OK(hw_free(drill));
    OK(hw_free(joined));
    OK(hw_free(b));
    OK(hw_free(tagged));
}

static void images(void) {
    HwBody *b;
    const HwBody *one;
    HwBytes *png;
    const uint8_t *data;
    size_t size;
    HwImageOptions o = {90, 60, {0, 0, 1}, {0, 0, 0}};
    OK(hw_block(NULL, 20, 10, 5, &b));
    one = b;
    OK(hw_image(&one, 1, NULL, &png));
    OK(hw_bytes_view(png, &data, &size));
    CHECK(size > 1000 && memcmp(data, "\x89PNG", 4) == 0 && data[18] == 640 / 256);
    OK(hw_free(png));
    /* From above, y is up. */
    OK(hw_image(&one, 1, &o, &png));
    OK(hw_free(png));
    o.width = 5000;
    SAYS(hw_image(&one, 1, &o, &png), HW_ERROR_ARGUMENT, "5000 pixels, but may be at most 4096");
    OK(hw_free(b));
}

int main(void) {
    CHECK(hw_abi_version() == HW_ABI_VERSION);
    CHECK(strlen(hw_version()) >= 5);
    primitives();
    booleans();
    transforms();
    sweeps();
    questions();
    topology();
    meshes();
    files();
    versions();
    relations();
    images();
    reports();
    combinations();
    holes();
    blends();
    shapes();
    choices();
    pictures();
    CHECK(hw_live_objects() == 0);
    printf("%d failures\n", failures);
    return failures != 0;
}
