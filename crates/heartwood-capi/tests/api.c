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
        OK(hw_boolean(a, b, op, &c));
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
    OK(hw_subtract_all(a, (const HwBody *const *)tools, 2, &c));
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
    OK(hw_union_all((const HwBody *const *)list, 3, &c));
    NEAR(volume(c), 15 + 8, 1e-12);
    OK(hw_free(c));
    OK(hw_union_all(NULL, 0, &c));
    NEAR(volume(c), 0, 0);
    OK(hw_free(list[1]));
    SAYS(hw_union_all((const HwBody *const *)list, 3, &a), HW_ERROR_HANDLE, "body 1 is not a live");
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
         "the radius is 3, but half of the shorter side is 2.5");

    /* Errors name the place. */
    d[0] = hw_move_to(0, 0);
    d[1] = hw_line_to(1, 0);
    FAILS(hw_profile(NULL, d, 2, &p), HW_ERROR_PROFILE);
    CHECK(p == NULL);
    CHECK(strstr(hw_last_error(), "wire 0 is not closed") != NULL);
}

static HwCurve2 curve2(int kind, double a, double b, double c, double d) {
    HwCurve2 s;
    memset(&s, 0, sizeof s);
    s.kind = kind;
    s.v[0] = a;
    s.v[1] = b;
    s.v[2] = c;
    s.v[3] = d;
    return s;
}

static void sketches(void) {
    HwCurve2 c[6];
    HwVec2 wave[4] = {{0, 1}, {3, 2}, {6, 0.5}, {10, 1}};
    HwRegions *r;
    HwPiece pieces[32];
    HwGap gaps[4];
    HwSegment sides[32];
    double numbers[64];
    HwProfile *p, *q, *s;
    HwBody *b;
    uint32_t left, right, piece, both[2];
    size_t n;
    double x, y;

    /* A rectangle of lines that run over, cut in two, with a circle in one half. */
    c[0] = curve2(HW_SKETCH_LINE, -1, 0, 11, 0);
    c[1] = curve2(HW_SKETCH_LINE, 10, -1, 10, 6);
    c[2] = curve2(HW_SKETCH_LINE, 11, 5, -1, 5);
    c[3] = curve2(HW_SKETCH_LINE, 0, 6, 0, -1);
    c[4] = curve2(HW_SKETCH_LINE, 6, 0, 6, 5);
    c[5] = curve2(HW_SKETCH_CIRCLE, 3, 2.5, 1, 0);
    OK(hw_sketch_regions(NULL, c, 6, 0.01, 0, &r));
    OK(hw_regions_count(r, &n));
    CHECK(n == 3);
    OK(hw_regions_at(r, 1, 1, &left, NULL));
    OK(hw_regions_at(r, 9, 1, &right, &piece));
    CHECK(left != right && right != HW_NONE && piece == HW_NONE);
    OK(hw_regions_area(r, left, &x));
    NEAR(x, 30 - PI, 1e-12);
    OK(hw_regions_at(r, 6, 1, &both[0], &piece));
    CHECK(both[0] == HW_NONE && piece != HW_NONE);
    both[0] = left;
    both[1] = right;
    OK(hw_regions_profile(r, both, 2, &p));
    OK(hw_extrude_between(p, 0, 2, &b));
    NEAR(volume(b), 2 * (50 - PI), 1e-10);
    OK(hw_free(b));
    OK(hw_regions_pieces(r, NULL, 0, &n));
    CHECK(n <= 32);
    OK(hw_regions_pieces(r, pieces, 32, &n));
    for (x = 0; n > 0; n--) x += pieces[n - 1].loose;
    CHECK(x == 8);
    both[1] = 7;
    SAYS(hw_regions_profile(r, both, 2, &q), HW_ERROR_NOT_FOUND, "there is no region 7");
    OK(hw_free(r));

    /* The boundary moves in, the hole grows, and nothing is left. */
    OK(hw_profile_offset(p, -0.5, 0, 0, &q));
    OK(hw_profile_area(q, &x));
    NEAR(x, 36 - 2.25 * PI, 1e-7);
    OK(hw_profile_offset(p, 1, 10, 0, &s));
    OK(hw_profile_area(s, &y));
    NEAR(y, 84, 1e-10);
    /* Four sides without their corners, and an arc around each corner when round. */
    OK(hw_profile_segments(s, sides, 32, &n));
    CHECK(n == 4 && sides[0].kind == HW_SKETCH_LINE && !sides[0].corner);
    OK(hw_free(s));
    OK(hw_profile_offset(p, 1, 0, 0, &s));
    OK(hw_profile_segments(s, sides, 32, &n));
    CHECK(n == 8);
    for (x = 0; n > 0; n--) {
        x += sides[n - 1].corner;
        CHECK(sides[n - 1].corner == (sides[n - 1].kind == HW_SKETCH_ARC_AROUND));
        CHECK(sides[n - 1].curve < 4 && !sides[n - 1].hole);
    }
    CHECK(x == 4);
    SAYS(hw_profile_nurbs(s, 0, NULL, 0, &n), HW_ERROR_NOT_FOUND, "no free-form curve");
    OK(hw_profile_area(q, &x));
    OK(hw_free(s));
    OK(hw_profile_boolean(p, q, HW_INTERSECT, &s));
    OK(hw_profile_area(s, &y));
    NEAR(y, x, 1e-7);
    OK(hw_free(s));
    OK(hw_profile_boolean(q, p, HW_SUBTRACT, &s));
    CHECK(s == NULL);
    OK(hw_free(q));
    OK(hw_profile_offset(p, -3, 0, 0, &q));
    CHECK(q == NULL);
    OK(hw_free(p));

    /* A spline as a side, and an end that misses it. */
    c[0] = curve2(HW_SKETCH_SPLINE, 0, 0, 0, 0);
    c[0].points = wave;
    c[0].count = 4;
    c[1] = curve2(HW_SKETCH_LINE, 0, 1, 0, 5);
    c[2] = curve2(HW_SKETCH_LINE, 0, 5, 10, 5);
    c[3] = curve2(HW_SKETCH_LINE, 10, 5, 10, 1.001);
    OK(hw_sketch_regions(NULL, c, 4, 0.01, 0, &r));
    OK(hw_regions_count(r, &n));
    CHECK(n == 0);
    OK(hw_regions_gaps(r, gaps, 4, &n));
    CHECK(n == 1 && !gaps[0].closed && gaps[0].other_end == 1);
    NEAR(gaps[0].size, 0.001, 1e-9);
    OK(hw_free(r));
    OK(hw_sketch_regions(NULL, c, 4, 0.01, 0.01, &r));
    OK(hw_regions_count(r, &n));
    CHECK(n == 1);
    OK(hw_regions_gaps(r, gaps, 4, &n));
    CHECK(n == 1 && gaps[0].closed);
    OK(hw_regions_segments(r, sides, 32, &n));
    CHECK(n == 4 && sides[0].kind == HW_SKETCH_NURBS && sides[0].curve == 0);
    OK(hw_regions_nurbs(r, 0, numbers, 64, &n));
    CHECK(n == 2 + (size_t)(numbers[0] + numbers[1] + 1 + 3 * numbers[1]));
    NEAR(numbers[n - 3], 10, 1e-9);
    OK(hw_free(r));
    c[1].v[2] = 0;
    c[1].v[3] = 1;
    SAYS(hw_sketch_regions(NULL, c, 4, 0.01, 0, &r), HW_ERROR_PROFILE, "curve 1 has no length");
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
    OK(hw_step_read(data, size, &import));
    OK(hw_import_counts(import, &bodies, &warnings));
    CHECK(bodies == 2 && warnings == 0);
    OK(hw_import_body(import, 1, &b, &text));
    CHECK(text != NULL);
    OK(hw_free(import)); /* the body stays */
    NEAR(volume(b), 6, 1e-10);
    OK(hw_free(b));
    OK(hw_step_save((const HwBody *const *)list, 2, NULL, "two.step", NULL));
    OK(hw_step_load("two.step", &import));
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
    OK(hw_step_read(data, size, &import));
    SAYS(hw_import_save(import, &opt, "again.step", NULL), HW_ERROR_ARGUMENT, "names of its own");
    OK(hw_import_save(import, NULL, "again.step", &notes));
    CHECK(notes == NULL);
    OK(hw_free(import));
    OK(hw_step_load("again.step", &import));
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

    FAILS(hw_step_read((const uint8_t *)"solid", 5, &import), HW_ERROR_STEP);
    FAILS(hw_step_load("missing.step", &import), HW_ERROR_FILE);
    CHECK(strstr(hw_last_error(), "missing.step") != NULL);
    /* A solid that makes no sense becomes a warning. */
    text = "ISO-10303-21;HEADER;ENDSEC;DATA;#1=MANIFOLD_SOLID_BREP('x',#2);ENDSEC;"
           "END-ISO-10303-21;";
    OK(hw_step_read((const uint8_t *)text, strlen(text), &import));
    OK(hw_import_counts(import, &bodies, &warnings));
    CHECK(bodies == 0 && warnings > 0);
    OK(hw_import_warning(import, 0, &text));
    CHECK(strlen(text) > 10);
    OK(hw_free(import));
    OK(hw_free(bytes));
    OK(hw_free(list[0]));
    OK(hw_free(list[1]));
}

int main(void) {
    CHECK(hw_abi_version() == HW_ABI_VERSION);
    CHECK(strlen(hw_version()) >= 5);
    primitives();
    booleans();
    transforms();
    sweeps();
    sketches();
    questions();
    topology();
    meshes();
    files();
    CHECK(hw_live_objects() == 0);
    printf("%d failures\n", failures);
    return failures != 0;
}
