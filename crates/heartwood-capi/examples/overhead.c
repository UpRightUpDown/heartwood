/* Times short calls through the C interface, to compare with overhead.rs. */
#include <heartwood.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double now(void) {
    struct timespec t;
    timespec_get(&t, TIME_UTC);
    return (double)t.tv_sec + 1e-9 * (double)t.tv_nsec;
}

static HwBody *a, *b;

static void counts(void) {
    HwCounts c;
    hw_counts(a, &c);
}
static void copy(void) {
    HwBody *c;
    hw_copy(a, &c);
    hw_free(c);
}
static void unite(void) {
    HwBody *c;
    if (hw_union(a, b, &c) != HW_OK) {
        exit(1);
    }
    hw_free(c);
}

/* The fastest of many rounds, which is the one that nothing disturbed. */
static void measure(const char *name, void (*f)(void), int calls) {
    double best = 1e9;
    int round, i;
    for (round = 0; round < 200; round++) {
        double t = now();
        for (i = 0; i < calls; i++) {
            f();
        }
        t = (now() - t) / calls;
        best = t < best ? t : best;
    }
    printf("%-10s %9.3f us\n", name, 1e6 * best);
}

int main(void) {
    HwFrame f = {{1, 1, 1}, {0, 0, 1}, {1, 0, 0}};
    hw_block(NULL, 2, 2, 2, &a);
    hw_block(&f, 2, 2, 2, &b);
    measure("counts", counts, 10000);
    measure("copy", copy, 10000);
    measure("union", unite, 100);
    hw_free(a);
    hw_free(b);
    return 0;
}
