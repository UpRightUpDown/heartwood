// The few functions through which mesh_kernels.py talks to a mesh kernel written in C++. Each kernel
// has a file of its own that defines `Solid` and the four functions at the end.
#pragma once
#include <cstdint>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#ifdef _WIN32
#define EXPORT extern "C" __declspec(dllexport)
#else
#define EXPORT extern "C"
#endif

struct Solid;
struct Triangles {
    std::vector<double> points;
    std::vector<uint32_t> corners;
};
enum Op { UNITE = 0, COMMON = 1, CUT = 2 };

std::unique_ptr<Solid> make_solid(const Triangles&);
// Takes two solids or more. A kernel without an operation on many throws.
std::unique_ptr<Solid> make_boolean(Op, const std::vector<const Solid*>&);
Triangles triangles(const Solid&);
void destroy(Solid*);

static std::string said;
template <class F> static auto guarded(F f) -> decltype(f()) {
    try { return f(); }
    catch (const std::exception& e) { said = e.what(); }
    catch (...) { said = "unknown exception"; }
    return nullptr;
}
EXPORT const char* message() { return said.c_str(); }
EXPORT void* solid(const double* p, int points, const uint32_t* t, int count) {
    return guarded([&]() -> void* { return make_solid({{p, p + 3 * points}, {t, t + 3 * count}}).release(); });
}
// Not called `boolean`, which is a type in the headers of Windows.
EXPORT void* combine(int op, const Solid* const* all, int count) {
    return guarded([&]() -> void* { return make_boolean(Op(op), {all, all + count}).release(); });
}
// Not called `read`, which is a function of the system on Linux.
EXPORT void* triangles_of(const Solid* s) { return guarded([&]() -> void* { return new Triangles(triangles(*s)); }); }
EXPORT int points(const Triangles* t, double* out) {
    if (out) std::copy(t->points.begin(), t->points.end(), out);
    return int(t->points.size() / 3);
}
EXPORT int corners(const Triangles* t, uint32_t* out) {
    if (out) std::copy(t->corners.begin(), t->corners.end(), out);
    return int(t->corners.size() / 3);
}
EXPORT void drop_solid(Solid* s) { destroy(s); }
EXPORT void drop_triangles(Triangles* t) { delete t; }
