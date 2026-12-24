// The booleans of geogram by Bruno Lévy, which are exact inside and round the corners at the end.
#include "bridge.h"
#include <geogram/basic/common.h>
#include <geogram/basic/command_line.h>
#include <geogram/basic/command_line_args.h>
#include <geogram/basic/logger.h>
#include <geogram/basic/process.h>
#include <cstdlib>
#include <geogram/mesh/mesh.h>
#include <geogram/mesh/mesh_surface_intersection.h>
using namespace GEO;

struct Solid { Mesh mesh; };

static void start() {
    static bool done = false;
    if (done) return;
    done = true;
    initialize(GEOGRAM_INSTALL_NONE);
    CmdLine::import_arg_group("standard");
    CmdLine::import_arg_group("algo");
    Logger::instance()->set_quiet(true);
    if (const char* n = std::getenv("BENCH_THREADS")) {
        Process::set_max_threads(index_t(std::atoi(n)));
        Process::enable_multithreading(std::atoi(n) > 1);
    }
}
std::unique_ptr<Solid> make_solid(const Triangles& t) {
    start();
    auto s = std::make_unique<Solid>();
    Mesh& m = s->mesh;
    m.vertices.set_dimension(3);
    m.vertices.create_vertices(index_t(t.points.size() / 3));
    std::copy(t.points.begin(), t.points.end(), m.vertices.point_ptr(0));
    m.facets.create_triangles(index_t(t.corners.size() / 3));
    for (index_t c = 0; c < t.corners.size(); c++) m.facet_corners.set_vertex(c, t.corners[c]);
    m.facets.connect();
    return s;
}
std::unique_ptr<Solid> make_boolean(Op op, const std::vector<const Solid*>& all) {
    // Each solid has one bit of 32 in its expressions.
    if (all.size() > 32) throw std::invalid_argument("more than 32 solids at once");
    auto s = std::make_unique<Solid>();
    if (all.size() == 2) {
        mesh_boolean_operation(s->mesh, all[0]->mesh, all[1]->mesh, op == UNITE ? "A+B" : op == CUT ? "A-B" : "A*B");
        return s;
    }
    Mesh& m = s->mesh;
    m.vertices.set_dimension(3);
    Attribute<index_t> bit(m.facets.attributes(), "operand_bit");
    std::string text;
    for (size_t i = 0; i < all.size(); i++) {
        const Mesh& a = all[i]->mesh;
        index_t v = m.vertices.create_vertices(a.vertices.nb()), f = m.facets.create_triangles(a.facets.nb());
        std::copy(a.vertices.point_ptr(0), a.vertices.point_ptr(0) + 3 * a.vertices.nb(), m.vertices.point_ptr(v));
        for (index_t t : a.facets) {
            for (index_t k = 0; k < 3; k++) m.facets.set_vertex(f + t, k, v + a.facets.vertex(t, k));
            bit[f + t] = index_t(1) << i;
        }
        text += (i ? op == CUT ? "-" : op == UNITE ? "+" : "*" : "") + ("x" + std::to_string(i));
    }
    MeshSurfaceIntersection x(m);
    x.set_radial_sort(true);
    x.set_verbose(false);
    x.intersect();
    x.classify(text);
    x.simplify_coplanar_facets();
    return s;
}
Triangles triangles(const Solid& s) {
    Triangles t;
    const Mesh& m = s.mesh;
    for (index_t v : m.vertices) for (index_t k = 0; k < 3; k++) t.points.push_back(m.vertices.point_ptr(v)[k]);
    for (index_t f : m.facets)
        for (index_t k = 1; k + 1 < m.facets.nb_vertices(f); k++)
            for (index_t c : {index_t(0), k, k + 1}) t.corners.push_back(m.facets.vertex(f, c));
    return t;
}
void destroy(Solid* s) { delete s; }
