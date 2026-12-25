// CGAL: with NEF its Nef polyhedra, which are exact, and otherwise the booleans of its polygon mesh
// processing, which have exact decisions and rounded corners.
#include "bridge.h"
#include <CGAL/Surface_mesh.h>
#include <CGAL/Polygon_mesh_processing/corefinement.h>
#include <CGAL/Polygon_mesh_processing/triangulate_faces.h>

template <class Mesh> static Mesh build(const Triangles& t) {
    Mesh m;
    using P = typename Mesh::Point;
    std::vector<typename Mesh::Vertex_index> v;
    for (size_t i = 0; i < t.points.size(); i += 3) v.push_back(m.add_vertex(P(t.points[i], t.points[i + 1], t.points[i + 2])));
    for (size_t i = 0; i < t.corners.size(); i += 3) m.add_face(v[t.corners[i]], v[t.corners[i + 1]], v[t.corners[i + 2]]);
    return m;
}
template <class Mesh> static Triangles take(Mesh m) {
    Triangles t;
    if (!CGAL::is_triangle_mesh(m)) CGAL::Polygon_mesh_processing::triangulate_faces(m);
    std::vector<uint32_t> number(m.num_vertices() + m.number_of_removed_vertices());
    for (auto v : m.vertices()) {
        number[v] = uint32_t(t.points.size() / 3);
        for (int k = 0; k < 3; k++) t.points.push_back(CGAL::to_double(m.point(v)[k]));
    }
    for (auto f : m.faces()) for (auto v : m.vertices_around_face(m.halfedge(f))) t.corners.push_back(number[v]);
    return t;
}

#ifdef NEF
#include <CGAL/Exact_predicates_exact_constructions_kernel.h>
#include <CGAL/Nef_polyhedron_3.h>
#include <CGAL/Nef_nary_union_3.h>
#include <CGAL/boost/graph/convert_nef_polyhedron_to_polygon_mesh.h>
using K = CGAL::Exact_predicates_exact_constructions_kernel;
using Nef = CGAL::Nef_polyhedron_3<K>;
struct Solid { Nef nef; };

std::unique_ptr<Solid> make_solid(const Triangles& t) {
    auto m = build<CGAL::Surface_mesh<K::Point_3>>(t);
    return std::unique_ptr<Solid>(new Solid{Nef(m)});
}
static Nef unite(const std::vector<const Solid*>& all, size_t from) {
    if (all.size() - from == 1) return all[from]->nef;
    CGAL::Nef_nary_union_3<Nef> u;
    for (size_t i = from; i < all.size(); i++) u.add_polyhedron(all[i]->nef);
    return u.get_union();
}
std::unique_ptr<Solid> make_boolean(Op op, const std::vector<const Solid*>& all) {
    const Nef& a = all[0]->nef;
    return std::unique_ptr<Solid>(new Solid{op == UNITE ? (all.size() == 2 ? a + all[1]->nef : unite(all, 0))
                                            : op == CUT ? a - unite(all, 1) : a * all[1]->nef});
}
Triangles triangles(const Solid& s) {
    CGAL::Surface_mesh<K::Point_3> m;
    CGAL::convert_nef_polyhedron_to_polygon_mesh(s.nef, m, true);
    return take(m);
}

#else
#include <CGAL/Exact_predicates_inexact_constructions_kernel.h>
using K = CGAL::Exact_predicates_inexact_constructions_kernel;
using Mesh = CGAL::Surface_mesh<K::Point_3>;
namespace PMP = CGAL::Polygon_mesh_processing;
struct Solid { Mesh mesh; };

std::unique_ptr<Solid> make_solid(const Triangles& t) { return std::unique_ptr<Solid>(new Solid{build<Mesh>(t)}); }
std::unique_ptr<Solid> make_boolean(Op op, const std::vector<const Solid*>& all) {
    if (all.size() != 2) throw std::invalid_argument("only two at a time");
    // It cuts its operands in place, so they are copies.
    Mesh a = all[0]->mesh, b = all[1]->mesh, out;
    bool ok = op == UNITE ? PMP::corefine_and_compute_union(a, b, out)
            : op == CUT ? PMP::corefine_and_compute_difference(a, b, out)
                        : PMP::corefine_and_compute_intersection(a, b, out);
    if (!ok) throw std::runtime_error("the result is no closed manifold");
    return std::unique_ptr<Solid>(new Solid{std::move(out)});
}
Triangles triangles(const Solid& s) { return take(s.mesh); }
#endif
void destroy(Solid* s) { delete s; }
