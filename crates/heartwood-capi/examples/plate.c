/* A plate with rounded corners and four holes, saved as STEP and STL. */
#include <heartwood.h>
#include <stdio.h>
#include <stdlib.h>

/* Ends the program with the kernel's own words when something goes wrong. */
static void must(HwStatus status) {
    if (status != HW_OK) {
        fprintf(stderr, "%s\n", hw_last_error());
        exit(1);
    }
}

int main(void) {
    HwDraw steps[5];
    HwVec3 up = {0, 0, 6};
    HwProfile *profile;
    HwBody *plate;
    HwMesh *mesh;
    HwMass mass;
    int i;

    steps[0] = hw_rounded_rectangle(-40, -25, 40, 25, 8);
    for (i = 0; i < 4; i++) {
        steps[i + 1] = hw_circle(i & 1 ? 30 : -30, i & 2 ? 15 : -15, 3);
    }
    must(hw_profile(NULL, steps, 5, &profile));
    must(hw_extrude(profile, &up, &plate));
    must(hw_mass(plate, &mass));
    printf("volume %.3f mm3, area %.3f mm2\n", mass.volume, mass.area);

    must(hw_mesh(plate, NULL, &mesh));
    must(hw_step_save((const HwBody *const *)&plate, 1, NULL, "plate.step", NULL));
    must(hw_mesh_save((const HwMesh *const *)&mesh, 1, HW_FORMAT_STL, "plate.stl"));

    hw_free(mesh);
    hw_free(plate);
    hw_free(profile);
    return hw_live_objects() == 0 ? 0 : 1;
}
