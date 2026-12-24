// "Interactive and Robust Mesh Booleans" by Cherchi, Pellacini, Attene and Livesu.
#ifdef _MSC_VER
#define NOMINMAX
#endif
#include "booleans.h"
#undef min
#undef max
#include "bridge.h"

struct Solid : Triangles {};

std::unique_ptr<Solid> make_solid(const Triangles& t) { return std::unique_ptr<Solid>(new Solid{t}); }
std::unique_ptr<Solid> make_boolean(Op op, const std::vector<const Solid*>& all) {
    if (all.size() > NBIT) throw std::invalid_argument("more than 32 solids at once");
    std::vector<double> points;
    std::vector<uint> corners, labels;
    for (uint i = 0; i < all.size(); i++) {
        uint first = uint(points.size() / 3);
        points.insert(points.end(), all[i]->points.begin(), all[i]->points.end());
        for (uint c : all[i]->corners) corners.push_back(first + c);
        labels.insert(labels.end(), all[i]->corners.size() / 3, i);
    }
    auto out = std::make_unique<Solid>();
    std::vector<uint> tris;
    std::vector<std::bitset<NBIT>> marks;
    booleanPipeline(points, corners, labels, op == UNITE ? UNION : op == CUT ? SUBTRACTION : INTERSECTION, out->points, tris, marks);
    out->corners.assign(tris.begin(), tris.end());
    return out;
}
Triangles triangles(const Solid& s) { return s; }
void destroy(Solid* s) { delete s; }
