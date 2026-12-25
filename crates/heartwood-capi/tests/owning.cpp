/* The owning types of heartwood.hpp: what they make, what they release, and what they
 * throw. Compiled and run by c_programs.rs. */
#include <heartwood.hpp>

#include <cmath>
#include <cstdio>

namespace hw = heartwood;

static int failures = 0;

static void check(bool ok, const char *what, int line) {
    if (!ok) {
        failures++;
        std::printf("line %d: %s\n    last error: %s\n", line, what, hw_last_error());
    }
}
#define CHECK(x) check((x), #x, __LINE__)
#define NEAR(a, b) check(std::fabs((a) - (b)) < 1e-9 * (1 + std::fabs(b)), #a " is " #b, __LINE__)

static const double PI = 3.14159265358979323846;

static void bodies() {
    std::string notes = "old";
    hw::Body plate = hw::block(80, 50, 6);
    std::vector<HwFrame> places = {hw::at(10, 10, 6), hw::at(70, 10, 6)};
    hw::Body part = plate.hole(places, hw::counterbore(hw::through(6), 10, 4), &notes);
    NEAR(part.volume(), 24000 - 2 * PI * (9 * 2 + 25 * 4));
    CHECK(notes.empty());
    part = part.hole({hw::at(40, 25, 6)}, hw::countersink(hw::blind(4, 5), 8));
    NEAR(part.volume(), 24000 - 2 * PI * 118 - PI * (4 * 3 + 2.0 / 3 * (4 + 8 + 16)));
    part.check_valid();
    NEAR(hw::block(4, 4, 4).fillet({0}, 1).volume(), 64 - 4 * (1 - PI / 4));
    NEAR(hw::block(4, 4, 4).chamfer({0}, 1).volume(), 62);

    hw::Body same = plate.subtract({hw::sphere(3, hw::at(0, 0, 99))}, &notes);
    CHECK(notes.find("cut changed nothing") != std::string::npos);
    NEAR(same.volume(), plate.volume());

    /* Copies and moves. */
    hw::Body copy = plate;
    hw::Body moved = std::move(copy);
    CHECK(copy.get() == nullptr && moved.get() != plate.get());
    copy = moved;
    copy = std::move(moved);
    const hw::Body &itself = copy;
    copy = itself;
    NEAR(copy.volume(), 24000);
    hw::Body none;
    hw::Body also = none;
    CHECK(also.get() == nullptr);

    NEAR((hw::tube(5, 4, 10) + hw::cylinder(4, 10)).volume(), 250 * PI);
    NEAR((hw::block(4, 4, 4) & hw::block(4, 4, 4, hw::at(2, 2, 2))).volume(), 8);
    NEAR((hw::block(4, 4, 4) - hw::block(4, 4, 4, hw::at(2, 2, 2))).volume(), 56);
    NEAR(hw::block(1, 1, 1).unite({hw::block(1, 1, 1, hw::at(1, 0, 0))}).volume(), 2);
    NEAR(hw::cone(2, 0, 3).scale(2).volume(), 32 * PI);
    NEAR(hw::torus(5, 1).mirror(hw::axis(hw::vec(0, 0, 0), hw::vec(1, 0, 0))).volume(), 10 * PI * PI);
    HwBox box = plate.rotate(hw::axis(hw::vec(0, 0, 0), hw::vec(0, 0, 1)), PI / 2)
                    .translate(50, 0, 0)
                    .bounds();
    NEAR(box.max.y, 80);
    NEAR(plate.place(hw::at(1, 2, 3)).bounds().min.z, 3);

    HwFaceFilter walls = hw_any_face();
    walls.kind = HW_CYLINDER;
    walls.outward = 0;
    CHECK(part.faces(walls).size() == 5 && plate.faces().size() == 6);
    HwEdgeFilter upright = hw_any_edge();
    upright.parallel = hw::vec(0, 0, 1);
    CHECK(part.edges(upright).size() == 4 && part.counts().faces == 15);
}

static void drawings() {
    hw::Profile p({hw_move_to(0, 0), hw_line_to(20, 0), hw_round(3), hw_line_to(20, 10),
                   hw_line_to(0, 10), hw_close()});
    NEAR(p.area(), 200 - (4 - PI) * 9 / 4);
    NEAR(p.extrude(2).volume(), 2 * p.area());
    hw::Profile ring({hw_circle(5, 0, 1)});
    NEAR(ring.revolve(hw::axis(hw::vec(0, 0, 0), hw::vec(0, 1, 0))).volume(), 10 * PI * PI);
    NEAR(ring.extrude_between(-1, 1).volume(), 2 * PI);
    CHECK(ring.extrude_drafted(1, 0.1).volume() < PI);
}

static void errors() {
    size_t before = hw_live_objects();
    try {
        hw::Body b = hw::sphere(-1);
        CHECK(false);
    } catch (const hw::Error &e) {
        CHECK(e.status() == HW_ERROR_ARGUMENT);
        CHECK(std::string(e.what()).find("the radius is -1") != std::string::npos);
    }
    try {
        hw::Profile p({hw_move_to(0, 0), hw_line_to(1, 0)});
        CHECK(false);
    } catch (const hw::Error &e) {
        CHECK(e.status() == HW_ERROR_PROFILE);
    }
    CHECK(hw_live_objects() == before);
}

static void files() {
    hw::Body part = hw::block(4, 3, 2);
    part.save_step("owning.step");
    part.save_native("owning.hw");
    part.save_mesh("owning.stl", HW_FORMAT_STL);
    std::vector<std::string> warnings(1);
    NEAR(hw::load("owning.step", &warnings).at(0).volume(), 24);
    CHECK(warnings.empty());
    NEAR(hw::load("owning.hw").at(0).volume(), 24);
    try {
        hw::load("owning.stl");
        CHECK(false);
    } catch (const hw::Error &e) {
        CHECK(std::string(e.what()).find("this is an STL file") != std::string::npos);
    }
}

int main() {
    bodies();
    drawings();
    errors();
    files();
    CHECK(hw_live_objects() == 0);
    std::printf("%d failures\n", failures);
    return failures != 0;
}
