// The solver of SolveSpace for sketches with constraints, through its own C interface.
#include "slvs.h"
#include <vector>

#ifdef _WIN32
#define EXPORT extern "C" __declspec(dllexport)
#else
#define EXPORT extern "C"
#endif

// Moves `points` (x and y) and `radii` until all rules hold, and returns SolveSpace's own result.
// A rule has the number of its kind and up to four points or circles in `rules`, and two values.
EXPORT int solve_sketch(double* points, int np, const int* middles, double* radii, int nc, const int* rules, const double* values, int nr) {
    std::vector<Slvs_Param> param;
    std::vector<Slvs_Entity> entity;
    std::vector<Slvs_Constraint> constraint;
    // The plane belongs to group 1, which stays, and the sketch to group 2.
    const Slvs_hEntity origin = 1, normal = 2, plane = 3;
    const double about[] = {0, 0, 0, 1, 0, 0, 0};
    for (double v : about) param.push_back(Slvs_MakeParam(Slvs_hParam(param.size() + 1), 1, v));
    entity.push_back(Slvs_MakePoint3d(origin, 1, 1, 2, 3));
    entity.push_back(Slvs_MakeNormal3d(normal, 1, 4, 5, 6, 7));
    entity.push_back(Slvs_MakeWorkplane(plane, 1, origin, normal));
    auto value = [&](double v) {
        param.push_back(Slvs_MakeParam(Slvs_hParam(param.size() + 1), 2, v));
        return Slvs_hParam(param.size());
    };
    auto next = [&] { return Slvs_hEntity(entity.size() + 1); };
    const Slvs_hEntity point = next();
    for (int i = 0; i < np; i++) {
        Slvs_hParam x = value(points[2 * i]), y = value(points[2 * i + 1]);
        entity.push_back(Slvs_MakePoint2d(next(), 2, plane, x, y));
    }
    const Slvs_hEntity circle = next();     // each circle comes after its radius
    for (int i = 0; i < nc; i++) {
        entity.push_back(Slvs_MakeDistance(next(), 2, plane, value(radii[i])));
        entity.push_back(Slvs_MakeCircle(next(), 2, plane, point + middles[i], normal, next() - 1));
    }
    auto round = [&](int i) { return Slvs_hEntity(circle + 2 * i + 1); };
    auto line = [&](int a, int b) {
        entity.push_back(Slvs_MakeLineSegment(next(), 2, plane, point + a, point + b));
        return Slvs_hEntity(entity.size());
    };
    auto rule = [&](int type, double v, Slvs_hEntity p, Slvs_hEntity q, Slvs_hEntity a, Slvs_hEntity b) {
        constraint.push_back(Slvs_MakeConstraint(Slvs_hConstraint(constraint.size() + 1), 2, type, plane, v, p, q, a, b));
    };
    for (int i = 0; i < nr; i++) {
        const int *r = rules + 5 * i;
        const double *v = values + 2 * i;
        const int a = r[1], b = r[2];
        switch (r[0]) {
            case 0:     // The solver keeps the point where it starts, so it starts at its place.
                param[7 + 2 * a].val = v[0]; param[8 + 2 * a].val = v[1];
                rule(SLVS_C_WHERE_DRAGGED, 0, point + a, 0, 0, 0); break;
            case 1: rule(SLVS_C_HORIZONTAL, 0, point + a, point + b, 0, 0); break;
            case 2: rule(SLVS_C_VERTICAL, 0, point + a, point + b, 0, 0); break;
            case 3: rule(SLVS_C_PT_PT_DISTANCE, v[0], point + a, point + b, 0, 0); break;
            case 4: rule(SLVS_C_DIAMETER, 2 * v[0], 0, 0, round(a), 0); break;
            case 5: rule(SLVS_C_EQUAL_RADIUS, 0, 0, 0, round(a), round(b)); break;
            case 6: rule(SLVS_C_PT_ON_CIRCLE, 0, point + a, 0, round(b), 0); break;
            case 7: { Slvs_hEntity m = line(a, b), n = line(r[3], r[4]); rule(SLVS_C_PERPENDICULAR, 0, 0, 0, m, n); break; }
        }
    }
    Slvs_System sys = {};
    sys.param = param.data(); sys.params = int(param.size());
    sys.entity = entity.data(); sys.entities = int(entity.size());
    sys.constraint = constraint.data(); sys.constraints = int(constraint.size());
    Slvs_Solve(&sys, 2);
    const Slvs_Param* p = param.data() + 7;
    for (int i = 0; i < 2 * np; i++) points[i] = p[i].val;
    for (int i = 0; i < nc; i++) radii[i] = p[2 * np + i].val;
    return sys.result;
}
