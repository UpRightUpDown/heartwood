/* SISL: the curves in which two bicubic surfaces with 8 x 8 control points meet. */
#include <stdlib.h>
#include "sisl.h"

#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT
#endif

typedef struct { SISLIntcurve** curves; int count, status; } Found;

/* Knots, and points along the first parameter first. `status` is negative after a failure. */
EXPORT Found* cross(const double* knots, const double* a, const double* b, double tolerance) {
    Found* f = calloc(1, sizeof(Found));
    SISLSurf* s = newSurf(8, 8, 4, 4, (double*)knots, (double*)knots, (double*)a, 1, 3, 0);
    SISLSurf* t = newSurf(8, 8, 4, 4, (double*)knots, (double*)knots, (double*)b, 1, 3, 0);
    int points = 0;
    double *p = NULL, *q = NULL;
    /* First which curves there are, and then each of them. */
    s1859(s, t, 0.0, tolerance, &points, &p, &q, &f->count, &f->curves, &f->status);
    for (int i = 0; i < f->count && f->status >= 0; i++) s1310(s, t, f->curves[i], tolerance, 0.0, 1, 0, &f->status);
    free(p);
    free(q);
    freeSurf(s);
    freeSurf(t);
    return f;
}
EXPORT int status(const Found* f) { return f->status; }
EXPORT int count(const Found* f) { return f->count; }
/* `n` points along a curve. Returns 0 if it has none. */
EXPORT int sample(const Found* f, int which, int n, double* out) {
    SISLCurve* c = f->curves[which]->pgeom;
    int left = 0, bad = 0;
    if (!c) return 0;
    double from = c->et[c->ik - 1], to = c->et[c->in];
    for (int i = 0; i < n; i++) {
        s1227(c, 0, from + (to - from) * i / (n - 1), &left, out + 3 * i, &bad);
        if (bad < 0) return 0;
    }
    return 1;
}
EXPORT void drop(Found* f) {
    if (f->curves) freeIntcrvlist(f->curves, f->count);
    free(f);
}
