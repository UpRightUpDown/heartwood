/* Heartwood for C++11 and later: the C interface with owning types and exceptions.
 *
 *     #include <heartwood.hpp>
 *     namespace hw = heartwood;
 *
 *     hw::Body plate = hw::block(80, 50, 6);
 *     plate = plate.hole({hw::at(10, 10, 6), hw::at(70, 10, 6)}, hw::through(6.6));
 *     plate.save_step("plate.step");
 *
 * An object releases what it holds. A body can be copied, which takes no longer for a
 * large one than for a small one. Every other object can only be moved. A call that the
 * library refuses throws `heartwood::Error` with its sentence and its status.
 *
 * This file has the common calls. Everything else takes `body.get()`, which is the
 * pointer that heartwood.h describes, and `heartwood::check` throws when it fails:
 *
 *     HwDistance d;
 *     hw::check(hw_distance(a.get(), b.get(), &d));
 */
#ifndef HEARTWOOD_HPP
#define HEARTWOOD_HPP

#include "heartwood.h"

#include <initializer_list>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace heartwood {

/* The sentence of the library, and one of the HW_ERROR constants. */
class Error : public std::runtime_error {
  public:
    Error(HwStatus status, const char *text) : std::runtime_error(text), status_(status) {}
    HwStatus status() const noexcept { return status_; }

  private:
    HwStatus status_;
};

/* Throws when a call has failed. */
inline void check(HwStatus status) {
    if (status != HW_OK) {
        throw Error(status, hw_last_error());
    }
}

/* Holds an object of the library and releases it. */
template <class T> class Owner {
  public:
    /* Takes over an object that a function of heartwood.h has made. */
    explicit Owner(T *object = nullptr) noexcept : object_(object) {}
    Owner(Owner &&other) noexcept : object_(other.release()) {}
    Owner &operator=(Owner &&other) noexcept {
        if (this != &other) {
            hw_free(object_);
            object_ = other.release();
        }
        return *this;
    }
    Owner(const Owner &) = delete;
    Owner &operator=(const Owner &) = delete;
    ~Owner() { hw_free(object_); }

    const T *get() const noexcept { return object_; }
    /* Gives the object away. The caller has to release it with hw_free. */
    T *release() noexcept {
        T *object = object_;
        object_ = nullptr;
        return object;
    }
    /* A place for a function that makes an object. What was held before is released. */
    T **put() noexcept {
        hw_free(object_);
        object_ = nullptr;
        return &object_;
    }

  private:
    T *object_;
};

/* ------------------------------------------------------------------ numbers */

inline HwVec3 vec(double x, double y, double z) {
    HwVec3 v;
    v.x = x;
    v.y = y;
    v.z = z;
    return v;
}
/* A frame along the world axes, or with a z and an x axis of its own. */
inline HwFrame at(double x, double y, double z, HwVec3 up = vec(0, 0, 1),
                  HwVec3 right = vec(1, 0, 0)) {
    HwFrame f;
    f.origin = vec(x, y, z);
    f.z = up;
    f.x = right;
    return f;
}
/* A line through a point, or a plane with its normal. */
inline HwAxis axis(HwVec3 origin, HwVec3 direction) {
    HwAxis a;
    a.origin = origin;
    a.direction = direction;
    return a;
}

/* Forms of a hole for `Body::hole`. */
inline HwHole blind(double diameter, double depth) {
    HwHole h;
    h.diameter = diameter;
    h.depth = depth;
    h.counterbore_diameter = h.counterbore_depth = 0;
    h.countersink_diameter = h.countersink_angle = 0;
    return h;
}
inline HwHole through(double diameter) { return blind(diameter, 0); }
inline HwHole counterbore(HwHole h, double diameter, double depth) {
    h.counterbore_diameter = diameter;
    h.counterbore_depth = depth;
    return h;
}
/* The angle is that of the whole cone, or 0 for a quarter turn. */
inline HwHole countersink(HwHole h, double diameter, double angle = 0) {
    h.countersink_diameter = diameter;
    h.countersink_angle = angle;
    return h;
}

/* ------------------------------------------------------------------- bodies */

namespace detail {
/* The entries of an array that a function fills. */
template <class T, class F> std::vector<T> listed(F fill) {
    size_t count = 0;
    check(fill(static_cast<T *>(nullptr), size_t(0), &count));
    std::vector<T> out(count);
    if (count > 0) {
        check(fill(out.data(), count, &count));
    }
    return out;
}
inline std::string text(const HwBytes *bytes) {
    const uint8_t *data = nullptr;
    size_t size = 0;
    check(hw_bytes_view(bytes, &data, &size));
    return std::string(reinterpret_cast<const char *>(data), size);
}
} /* namespace detail */

/* A solid. It never changes: every operation makes a new one.
 *
 * The calls that cut take a place for notes. It gets a sentence when a tool cut
 * nothing, or when nothing is left, and is empty when all is well. */
class Body : public Owner<HwBody> {
  public:
    using Owner<HwBody>::Owner;
    /* A constructor without arguments is not inherited. */
    Body() = default;
    Body(Body &&) noexcept = default;
    Body &operator=(Body &&) noexcept = default;
    Body(const Body &other) : Owner<HwBody>() {
        if (other.get()) {
            check(hw_copy(other.get(), put()));
        }
    }
    Body &operator=(const Body &other) {
        Body copy(other);
        return *this = std::move(copy);
    }

    /* HW_UNION, HW_SUBTRACT or HW_INTERSECT with any number of bodies at once. */
    Body combine(const std::vector<Body> &others, int32_t operation,
                 std::string *notes = nullptr) const {
        std::vector<const HwBody *> list;
        for (const Body &b : others) {
            list.push_back(b.get());
        }
        Body out;
        Owner<HwBytes> said;
        check(hw_boolean_all(get(), list.data(), list.size(), operation, out.put(), nullptr,
                             said.put()));
        tell(said, notes);
        return out;
    }
    Body unite(const std::vector<Body> &others) const { return combine(others, HW_UNION); }
    Body subtract(const std::vector<Body> &tools, std::string *notes = nullptr) const {
        return combine(tools, HW_SUBTRACT, notes);
    }
    Body intersect(const std::vector<Body> &others, std::string *notes = nullptr) const {
        return combine(others, HW_INTERSECT, notes);
    }
    /* Holes go against the z axis of their frames, as if these stood on the face. */
    Body hole(const std::vector<HwFrame> &places, const HwHole &form,
              std::string *notes = nullptr) const {
        Body out;
        Owner<HwBytes> said;
        check(hw_hole(get(), places.data(), places.size(), &form, out.put(), nullptr, said.put()));
        tell(said, notes);
        return out;
    }
    /* The edges that go on smoothly from these are rounded or cut off with them. */
    Body fillet(const std::vector<uint32_t> &edges, double radius) const {
        Body out;
        check(hw_fillet(get(), edges.data(), edges.size(), radius, out.put(), nullptr));
        return out;
    }
    Body chamfer(const std::vector<uint32_t> &edges, double distance) const {
        Body out;
        check(hw_chamfer(get(), edges.data(), edges.size(), distance, out.put(), nullptr));
        return out;
    }

    Body translate(double x, double y, double z) const {
        Body out;
        check(hw_translate(get(), x, y, z, out.put()));
        return out;
    }
    /* The angle is in radians. */
    Body rotate(const HwAxis &about, double angle) const {
        Body out;
        check(hw_rotate(get(), &about, angle, out.put()));
        return out;
    }
    Body scale(double factor, HwVec3 centre = vec(0, 0, 0)) const {
        Body out;
        check(hw_scale(get(), &centre, factor, out.put()));
        return out;
    }
    Body mirror(const HwAxis &plane) const {
        Body out;
        check(hw_mirror(get(), &plane, out.put()));
        return out;
    }
    /* Moves the body so that the world frame lands on `frame`. */
    Body place(const HwFrame &frame) const {
        Body out;
        check(hw_place(get(), &frame, out.put()));
        return out;
    }

    HwMass mass() const {
        HwMass m;
        heartwood::check(hw_mass(get(), &m));
        return m;
    }
    double volume() const { return mass().volume; }
    HwBox bounds() const {
        HwBox b;
        heartwood::check(hw_bounds(get(), &b));
        return b;
    }
    HwCounts counts() const {
        HwCounts c;
        heartwood::check(hw_counts(get(), &c));
        return c;
    }
    /* The numbers of the faces and edges that a filter lets through. */
    std::vector<uint32_t> faces(const HwFaceFilter &filter = hw_any_face()) const {
        return detail::listed<uint32_t>([&](uint32_t *ids, size_t room, size_t *count) {
            return hw_find_faces(get(), &filter, ids, room, count);
        });
    }
    std::vector<uint32_t> edges(const HwEdgeFilter &filter = hw_any_edge()) const {
        return detail::listed<uint32_t>([&](uint32_t *ids, size_t room, size_t *count) {
            return hw_find_edges(get(), &filter, ids, room, count);
        });
    }
    /* Throws when the body has a fault. */
    void check_valid(double tolerance = 1e-6) const {
        heartwood::check(hw_check(get(), tolerance));
    }

    /* A STEP file with one part. */
    void save_step(const std::string &path, const HwStepOptions *options = nullptr) const {
        const HwBody *one = get();
        heartwood::check(hw_step_save(&one, 1, options, path.c_str(), nullptr));
    }
    /* A file in Heartwood's own format, which keeps every bit. */
    void save_native(const std::string &path) const {
        const HwBody *one = get();
        heartwood::check(hw_native_save(&one, 1, nullptr, path.c_str()));
    }
    /* A mesh file in one of the HW_FORMAT constants. */
    void save_mesh(const std::string &path, int32_t format, double chord = 0.01,
                   double angle = 0.5) const {
        HwMeshOptions options;
        options.chord = chord;
        options.angle = angle;
        Owner<HwMesh> mesh;
        heartwood::check(hw_mesh(get(), &options, mesh.put()));
        const HwMesh *one = mesh.get();
        heartwood::check(hw_mesh_save(&one, 1, format, path.c_str()));
    }

  private:
    static void check(HwStatus status) { heartwood::check(status); }
    static void tell(const Owner<HwBytes> &said, std::string *notes) {
        if (notes) {
            *notes = said.get() ? detail::text(said.get()) : std::string();
        }
    }
};

inline Body operator+(const Body &a, const Body &b) { return a.combine({b}, HW_UNION); }
inline Body operator-(const Body &a, const Body &b) { return a.combine({b}, HW_SUBTRACT); }
inline Body operator&(const Body &a, const Body &b) { return a.combine({b}, HW_INTERSECT); }

inline Body block(double x, double y, double z, const HwFrame &frame = at(0, 0, 0)) {
    Body out;
    check(hw_block(&frame, x, y, z, out.put()));
    return out;
}
inline Body cylinder(double radius, double height, const HwFrame &frame = at(0, 0, 0)) {
    Body out;
    check(hw_cylinder(&frame, radius, height, out.put()));
    return out;
}
inline Body tube(double outer_radius, double inner_radius, double height,
                 const HwFrame &frame = at(0, 0, 0)) {
    Body out;
    check(hw_tube(&frame, outer_radius, inner_radius, height, out.put()));
    return out;
}
inline Body cone(double bottom_radius, double top_radius, double height,
                 const HwFrame &frame = at(0, 0, 0)) {
    Body out;
    check(hw_cone(&frame, bottom_radius, top_radius, height, out.put()));
    return out;
}
inline Body sphere(double radius, const HwFrame &frame = at(0, 0, 0)) {
    Body out;
    check(hw_sphere(&frame, radius, out.put()));
    return out;
}
inline Body torus(double major_radius, double minor_radius, const HwFrame &frame = at(0, 0, 0)) {
    Body out;
    check(hw_torus(&frame, major_radius, minor_radius, out.put()));
    return out;
}

/* ------------------------------------------------------------------- sweeps */

/* A flat drawing in the x-y plane of a frame, from the steps of heartwood.h:
 *
 *     hw::Profile p({hw_circle(0, 0, 10), hw_circle(0, 0, 6)});
 *     hw::Body ring = p.extrude(3);
 */
class Profile : public Owner<HwProfile> {
  public:
    explicit Profile(const std::vector<HwDraw> &steps, const HwFrame &frame = at(0, 0, 0)) {
        check(hw_profile(&frame, steps.data(), steps.size(), put()));
    }
    double area() const {
        double out = 0;
        check(hw_profile_area(get(), &out));
        return out;
    }
    Body extrude(double height) const { return extrude_between(0, height); }
    Body extrude_between(double from, double to) const {
        Body out;
        check(hw_extrude_between(get(), from, to, out.put()));
        return out;
    }
    /* The walls lean by `draft` radians. */
    Body extrude_drafted(double height, double draft) const {
        Body out;
        check(hw_extrude_drafted(get(), height, draft, out.put()));
        return out;
    }
    Body revolve(const HwAxis &about, double angle = 6.283185307179586) const {
        Body out;
        check(hw_revolve(get(), &about, angle, out.put()));
        return out;
    }
};

/* The bodies of a STEP file or of a file of Heartwood. `warnings` gets a sentence for
 * everything that was left out or looks wrong. */
inline std::vector<Body> load(const std::string &path,
                              std::vector<std::string> *warnings = nullptr) {
    Owner<HwImport> file;
    check(hw_import_load(path.c_str(), file.put()));
    size_t count = 0, said = 0;
    check(hw_import_counts(file.get(), &count, &said));
    std::vector<Body> out;
    for (size_t i = 0; i < count; i++) {
        Body b;
        check(hw_import_body(file.get(), i, b.put(), nullptr));
        out.push_back(std::move(b));
    }
    if (warnings) {
        warnings->clear();
        for (size_t i = 0; i < said; i++) {
            const char *line = nullptr;
            check(hw_import_warning(file.get(), i, &line));
            warnings->push_back(line);
        }
    }
    return out;
}

} /* namespace heartwood */

#endif
