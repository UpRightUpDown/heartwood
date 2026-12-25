# Notes on the repairs of the STEP reader and writer

This is a draft from the branch `interfaces-repair`, written when the work stopped. The choices belong into `docs/plan.md` once somebody has looked at them.

## What is left

1. Short entity names (`MNSLBR`, `CLSSHL`, `ADVFC`, `ABSR`) are neither read nor named. The test `short_names_are_understood_or_named` in `tests/review_step.rs` is ignored for that reason.
2. Colours and layers are dropped without a warning, and the documentation does not say so.
3. `COMPOSITE_CURVE` and a `FACE` that has only a `POLY_LOOP` are refused.
4. `split_uses` in `solid.rs` grows with the square of the number of uses.
5. Nobody has checked which of the eleven faults put in on purpose still go unnoticed by the tests.
6. `fit.rs::span` gives up silently after ten halvings. An edge that runs into the tip of a cone was fitted to 4e-5 where 5e-7 was claimed.
7. Reading `bench/baselines/steps/wavy-5.step` and `wavy-6.step` took 3.4 ms and 2.7 ms before the merge with `kernel`. The goal is about 1.5 ms. The times after the merge are not known.
8. With four or five decimals, a few free-form parts with a pole are refused because "the boundary of this face does not close on its surface".
9. After the merge, these were not run again: the conformance suite, the comparison of volumes with OpenCASCADE, the validity of written files, the digest, and random tests with new seeds.

## Faults outside the reader

1. A slanted cut of a cone keeps a relative error of 8e-7 in its volume where the plane is within 1e-7 of the slope of the cone.
2. `free_face` in `mass.rs` gives an area of -27 instead of 234 for a face next to a fold.
3. `mass` takes 3 to 12 seconds for some bodies whose edges are off their faces, and 2.4 seconds where the volume is zero.
4. An elbow of 90 degrees of a torus that touches itself cannot be laid out.
5. `check` does not notice a normal that contradicts the loops of its face. It could ask `Chart::bounded`.
6. `relate::clash` takes 41 seconds for two free-form shells, one inside the other.
7. Narrow cylinder faces with loose vertices can have a negative area.
8. `check` in `heartwood-io` and `size` in `heartwood-xt` use `major + minor` as the size of a torus, which is too small for a barrel.
9. `given::Sewn` does not pass on the gap of the vertices.
10. A free-form face with an edge over a pole, and no vertex there, is measured wrongly.
11. The audit reports a winding of 2 for a free-form ball of radius 10 minus a rod of radius 5 at x = 5, read from its file.
12. `sizes_are_larger_than_zero` in `break_save.rs` failed for a torus whose major radius is zero, before the merge.
13. `EdgeGeom::off` looks at 17 even places first. It misses a surface that is exact in all of them and off between them.
14. The test `test_bodies` of the Python package expects that `check` refuses `loose.step`. Its edges state their gap now, so it passes, and the test needs another file.

## Limits of the reader and the writer

- Pieces of a rim that are splines are not joined again.
- A face of a closed free-form surface that overlaps itself all round gets no seam. The writer says so.

## Choices

- **Sides of faces.** Whether the loops can bound a face is decided from its structure, not from areas or volumes. A normal is turned only where a neighbour proves that it is wrong. When most loops contradict the normals, the loops are turned with a warning, and after that no normal may contradict them.
- **Features and parts.** A feature holds no part of its own. The representations of a product are joined, unless one places the other. A solid in another unit is another solid.
- **Shells.** `relate` decides which shell lies inside which, and points decide it for two free-form shells, with a warning. A shell inside another one is a hollow only if the file calls it so or its normals say so. Hollows inside hollows and shells that cross are refused. A shell that is listed twice counts once, with a warning.
- **How far an edge may be off.** 0.01 mm or 2e-5 of the size, and up to 2e-4 of the size if the file states such an accuracy. An edge between exact surfaces that is worked out anew may be off by 1e-3 of the size, but by no more than ten times the first limit. A vertex may be off by 1e-3 of the size. The reader keeps this limit, with half as much again between the places that it looked at, and `verify` only runs `check`.
- **Edges that are worked out anew.** An edge moves by no more than ten times its error, keeps its direction, and stays as it is near a pole. Where two exact surfaces only touch, it becomes their line or circle of contact.
- **Poles.** An edge or a vertex is moved to a pole that it misses by no more than four times the measured error, or if a line on a cone changes its angle at the tip. An edge over a pole gets a vertex there.
- **Solids that `check` refuses** are left out with a warning. The option `check: false` keeps them. A solid whose volume is not above zero is left out too. For a free-form solid the volume is computed only where a face reaches far beyond all edges, because it would double the time otherwise.
- **Torus.** A face that reaches the tip of a spindle torus becomes free-form. The inner part of such a torus is written with `.F.` and the opposite normal.
- **Seams.** A seam stays 1e-5 mm, or twice the tolerance of the file, away from holes that it does not cross, if it can. A ring without a straight seam gets seams from hole to hole and stays one face, instead of being cut in two.
- **Names.** The name of a solid comes before that of its part. A solid that is shared under several names has none of its own.
- **Triangles only.** Closed triangles become a solid with flat faces, with a warning. Triangles on one plane within single precision become one face. An exact solid of the same part comes before its triangles.
- **Units.** A solid in no representation has the units of the file, if the file has only one set of them.
