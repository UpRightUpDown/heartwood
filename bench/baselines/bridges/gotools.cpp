// GoTools, which builds on SISL: the curves in which two bicubic surfaces with 8 x 8 control points
// meet. The functions are the same as in sisl.c.
#include "GoTools/geometry/ParamCurve.h"
#include "GoTools/geometry/SplineSurface.h"
#include "GoTools/intersections/IntersectionCurve.h"
#include "GoTools/intersections/IntersectionPoint.h"
#include "GoTools/intersections/SfSfIntersector.h"
#include "GoTools/intersections/SplineSurfaceInt.h"
#include <iostream>
#include <memory>
#include <vector>

#ifdef _WIN32
#define EXPORT extern "C" __declspec(dllexport)
#else
#define EXPORT extern "C"
#endif

struct Found { std::vector<std::shared_ptr<Go::ParamCurve>> curves; int status = 0; };

EXPORT Found* cross(const double* knots, const double* a, const double* b, double tolerance) {
    auto* f = new Found;
    // It tells the screen about each step, which would cost it time.
    std::streambuf* screen = std::cout.rdbuf(nullptr);
    try {
        auto surface = [&](const double* c) {
            std::shared_ptr<Go::ParamSurface> s(new Go::SplineSurface(8, 8, 4, 4, knots, knots, c, 3));
            return std::shared_ptr<Go::ParamGeomInt>(new Go::SplineSurfaceInt(s));
        };
        Go::SfSfIntersector work(surface(a), surface(b), tolerance);
        work.compute();
        std::vector<std::shared_ptr<Go::IntersectionPoint>> points;
        std::vector<std::shared_ptr<Go::IntersectionCurve>> curves;
        work.getResult(points, curves);
        for (auto& c : curves) f->curves.push_back(c->getCurve());
    } catch (...) { f->status = -1; }
    std::cout.rdbuf(screen);
    return f;
}
EXPORT int status(const Found* f) { return f->status; }
EXPORT int count(const Found* f) { return int(f->curves.size()); }
EXPORT int sample(const Found* f, int which, int n, double* out) {
    auto& c = f->curves[which];
    if (!c) return 0;
    Go::Point p(3);
    for (int i = 0; i < n; i++) {
        c->point(p, c->startparam() + (c->endparam() - c->startparam()) * i / (n - 1));
        for (int k = 0; k < 3; k++) out[3 * i + k] = p[k];
    }
    return 1;
}
EXPORT void drop(Found* f) { delete f; }
