// The NURBS shells of SolveSpace. Solids start as extruded or turned outlines, as in the program.
// Curves that are not exact are chains of points on both surfaces, within a chord of 0.01 mm.
#include "solvespace.h"
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
using namespace SolveSpace;

#ifdef _WIN32
#define EXPORT extern "C" __declspec(dllexport)
#else
#define EXPORT extern "C"
#endif

struct Solid { SShell shell = {}; ~Solid() { shell.Clear(); } };
static std::string said;
EXPORT const char* message() { return said.c_str(); }

static void start() {
    SS.chordTolCalculated = 0.01;
    SS.maxSegments = 50;
}
// Three points, or four when the middle ones make an arc of a circle.
static SBezier line(Vector a, Vector b) { return SBezier::From(a, b); }
static SBezier arc(Vector a, Vector corner, Vector b, double weight) {
    SBezier s = SBezier::From(a, corner, b);
    s.weight[1] = weight;
    return s;
}
// Lays the curves out in the plane of x and y of the frame, or of x and z for a turned solid.
static void* build(std::vector<SBezier>& curves, const Vector& o, const Vector& x, const Vector& y, const Vector& z, double h, bool turn) {
    SBezierList list = {};
    for (auto& c : curves) {
        for (int i = 0; i <= c.deg; i++)
            c.ctrl[i] = o.Plus(x.ScaledBy(c.ctrl[i].x)).Plus((turn ? z : y).ScaledBy(c.ctrl[i].y));
        c.entity = 0;
        list.l.Add(&c);
    }
    SBezierLoopSetSet loops = {};
    SPolygon polygon = {};
    SEdge open = {};
    Vector apart = {};
    bool closed = false, flat = false;
    loops.FindOuterFacesFrom(&list, &polygon, NULL, SS.ChordTolMm(), &closed, &open, &flat, &apart, NULL);
    if (!closed || !flat || loops.l.n != 1) throw std::runtime_error("the outline is not one closed loop");
    auto s = std::make_unique<Solid>();
    RgbaColor grey = RgbaColor::From(128, 128, 128);
    if (turn) s->shell.MakeFromRevolutionOf(loops.l.First(), o, z, grey, &SK, NULL);
    else s->shell.MakeFromExtrusionOf(loops.l.First(), {0, 0, 0}, z.ScaledBy(h), grey);
    s->shell.MergeCoincidentSurfaces();
    loops.Clear();
    polygon.Clear();
    list.Clear();
    Platform::FreeAllTemporary();
    return s.release();
}
template <class F> static void* guarded(F f) {
    try { start(); return f(); }
    catch (const std::exception& e) { said = e.what(); }
    catch (...) { said = "unknown exception"; }
    return nullptr;
}

// Kinds: 0 a polygon with `n` corners, 1 cylinder, 2 cone, 3 ball, 4 torus. The frame has 12 numbers.
EXPORT void* shape(int kind, const double* p, int n, double h, const double* f) {
    return guarded([&]() -> void* {
        auto at = [&](int i) { return Vector::From(f[i], f[i + 1], f[i + 2]); };
        const double half = sqrt(0.5);
        std::vector<SBezier> c;
        auto v = [](double a, double b) { return Vector::From(a, b, 0); };
        // Quarters of a circle around (x, y), from quarter `from` to quarter `to`.
        auto round = [&](double x, double y, double r, int from, int to) {
            const double cs[] = {1, 0, -1, 0, 1}, sn[] = {0, 1, 0, -1, 0};
            for (int q = from; q < to; q++) {
                int i = (q + 4) % 4;
                c.push_back(arc(v(x + r * cs[i], y + r * sn[i]), v(x + r * (cs[i] + cs[i + 1]), y + r * (sn[i] + sn[i + 1])),
                                v(x + r * cs[i + 1], y + r * sn[i + 1]), half));
            }
        };
        if (kind == 0) for (int i = 0; i < n; i++) c.push_back(line(v(p[2 * i], p[2 * i + 1]), v(p[2 * ((i + 1) % n)], p[2 * ((i + 1) % n) + 1])));
        if (kind == 1) round(0, 0, p[0], 0, 4);
        if (kind == 2) {
            Vector q[] = {v(0, 0), v(p[0], 0), v(p[1], h), v(0, h)};
            for (int i = 0; i < 4; i++) c.push_back(line(q[i], q[(i + 1) % 4]));
        }
        if (kind == 3) { round(0, 0, p[0], -1, 1); c.push_back(line(v(0, p[0]), v(0, -p[0]))); }
        if (kind == 4) round(p[0], 0, p[1], 0, 4);
        return build(c, at(0), at(3), at(6), at(9), h, kind >= 2);
    });
}
EXPORT void* combine(int op, Solid* const* all, int count) {
    return guarded([&]() -> void* {
        if (count != 2) throw std::runtime_error("only two at a time");
        auto s = std::make_unique<Solid>();
        if (op == 0) s->shell.MakeFromUnionOf(&all[0]->shell, &all[1]->shell);
        else if (op == 1) s->shell.MakeFromIntersectionOf(&all[0]->shell, &all[1]->shell);
        else s->shell.MakeFromDifferenceOf(&all[0]->shell, &all[1]->shell);
        Platform::FreeAllTemporary();
        if (s->shell.booleanFailed) throw std::runtime_error("SolveSpace says that the boolean failed");
        return s.release();
    });
}
// The volume of a mesh of the shell, and how many surfaces and curves it has.
EXPORT int measure(Solid* s, double* volume, int* counts) {
    start();
    SMesh m = {};
    s->shell.TriangulateInto(&m);
    *volume = m.CalculateVolume();
    counts[0] = s->shell.surface.n;
    counts[1] = s->shell.curve.n;
    int n = m.l.n;
    m.Clear();
    Platform::FreeAllTemporary();
    return n;
}
EXPORT void drop_solid(Solid* s) { delete s; }
