# The brep-conformance suite

[brep-conformance](https://github.com/springcraft-ai/brep-conformance) is a test
suite for solid modelling kernels, written by the authors of springrep. It has
5,217 cases with known answers and publishes the results of seven kernels. None
of its cases were written by the authors of Heartwood, so what fails here is
news.

This folder holds an adapter: a small program that answers the requests of the
suite with calls of Heartwood. The suite is under MIT or Apache-2.0. The adapter
uses its published crate `brep-protocol`, and no code of the suite was copied.

## Repeat it

```
git clone https://github.com/springcraft-ai/brep-conformance ../suite
cargo build --release --manifest-path ../suite/Cargo.toml -p brep-conformance
python run.py ../suite
```

This takes about a minute with three threads. Add `--nist DIR` for the 33 files
of NIST that the script `nist/fetch.py` of the suite downloads. The outcome is in
[results/heartwood.json](results/heartwood.json), with the input of each case
that does not pass.

## The result

Suite 3.1.1 at commit 18fe12f8, on 24 December 2026, Heartwood at commit a18b09d.
The other rows are the run that the suite published on 23 December 2026. A case
is "offered" when the kernel has every function that the case calls. A kernel
that has few functions can score high in the last column, so read both.

| kernel | passed | of all 5,217 | offered | of the offered |
|---|---|---|---|---|
| springrep 2.6.1 | 5,217 | 100% | 5,217 | 100% |
| next.BREP 0.40.0 | 5,196 | 99.6% | 5,210 | 99.7% |
| SolidCraft 0.69.1 | 3,792 | 72.7% | 4,651 | 81.5% |
| OpenCASCADE 8.0.2 | 3,727 | 71.4% | 4,776 | 78.0% |
| cad-kernel 0.42.1 | 3,003 | 57.6% | 3,674 | 81.7% |
| arris 0.15.0 | 2,915 | 55.9% | 3,767 | 77.4% |
| **Heartwood** | **1,952** | **37.4%** | **2,083** | **93.7%** |
| anvil-brep 0.2.0 | 1,333 | 25.6% | 2,698 | 49.4% |

The suite judges every kernel to 1e-7 mm. Most of what Heartwood lacks is one
group: 3,134 cases need fillets, chamfers, shells, offsets, drafts, lofts,
screws, splines or conics in a profile, sections, distances or the closest point
of a solid.

## What does not pass, by cause

131 cases. The names in brackets are ids in the results file.

**Wrong answers of the kernel**

1. *Meshes of spherical faces that run through a pole.* The body is right and its
   volume is exact, but the mesh lacks most of the solid: a mesh of 100.8 mm³ for
   a half ball of 2,091 mm³. Four cases of
   `sphere-cut-beside-or-through-a-pole`, `ball-beside-rod-aac6c3c7be12ce8f` and
   `far-from-origin-a7a8e666fa41aa0c`. It is not rare: of 2,400 half balls of
   radius 10 mm, cut by a plane at 0, 1e-6 or 0.01 mm from the axis of the ball
   and meshed to 0.05 and 0.1 mm, 978 had a wrong mesh. The mesh is closed, so
   nothing warns the caller.
2. *Rods whose radii differ by a hair.* The union and the common part of two
   crossing rods do not add up to the rods: 3.6e-3 mm³ too much
   (`rods-a-hair-apart-b495133249d617c3`). In
   `rods-a-hair-apart-0ba0a5bb6dc4e184` the volume changes by 4e-4 mm³ when both
   rods are moved together.
3. *Profiles that touch the axis they turn about.* Three cases of
   `revolve-tangent-to-axis`. The volume is wrong by 1.9e-2 mm³, the area by
   4.9e-3 mm², or the check of the kernel finds a face whose loops do not bound
   one region.
4. *A STEP round trip that loses a hole.* A hole that ends a hair below the far
   face comes back from the file with 785 mm³ less
   (`hole-near-breaking-ed193c5fd2fe9394`).
5. *Input that should be refused.* A profile whose hole lies outside its outline
   is taken (4 cases). A STEP file whose void lies outside its shell is read and
   found valid, and an assembly file with a missing part is read without it.

**Panics where an error is due**

6. *Two cones or a cone and a ball that touch at the apex.* `an intersection
   curve needs two points`, in all booleans (9 cases of
   `cone-at-its-apex-or-along-a-line`).
7. *Sizes of zero or below, and a torus that crosses its axis.* The functions of
   `primitives` use `assert!`, so a wrong size stops the program (29 cases).

**Refused with an error**

8. *Sectors of a ball that share their apex.* `contradictory evidence about face
   0 of the first or second body` (12 cases of `cones-sharing-an-apex`).
9. *Boxes whose faces are a hair apart.* The same message (3 cases of
   `box-faces-a-hair-apart`).
10. *A profile with a hole that touches its outline in one point* (6 cases).
11. *A torus whose tube just reaches the axis.* It can be made, but not read back
    from STEP (8 cases of `horn-torus-by-revolve`).

**STEP files of others**

12. *Tessellated solids of AP242* are not read (21 cases).
13. *Files with rounded coordinates.* Of the 33 files of NIST 9 pass, 17 are read
    but have gaps between faces and edges that the check does not allow at
    1e-7 mm, 6 are refused because an edge lies 0.01 mm or more off its face, and
    one is tessellated. The gaps are in the files, not in the reading: with a
    check at 1e-5 mm 13 files pass, at 1e-3 mm 20, and at 0.02 mm all 26 that
    are read. springrep passes all of them because it repairs what it reads.
14. *A free-form wall read from a file* whose edge is 6.2e-6 mm off its surface
    (`fixture-slab-read-9348a489e59025c8`).
15. *An edge of length zero* (1 case).

## Faults found beside the score

`python run.py ../suite --probe --family queries/closest-point,constructions/`
also offers three functions that the adapter puts together from several calls.
The rule of the suite forbids that, so it gives no score. It found more:

* `query::closest_point` and `closest_many` give a wrong point when the question
  lies on the axis of a cylinder, a cone or a torus. For the point 4 mm below the
  middle of a cylinder's floor the answer is not on the cylinder at all. 14 of 30
  cases fail. A test of 5,600 points for each shape against closed forms showed
  1,322 wrong answers for the torus, 131 for the cylinder, 38 for the cone and
  none for the block and the ball.
* `sweep::extrude_surface` refuses 29 of 52 free-form height fields with "does
  not leave the plane of the profile", although a height field never turns back.
  Its test is safe but too careful for steep surfaces.
* The area of a solid with a free-form top is wrong by 2.7e-3 mm² of 301.7 mm²
  in one of the 14 cases that could be built. The volume is exact.
* A free-form top that dips 0.01 to 0.05 mm below its floor is taken, and the
  result has a hole there, where the suite wants a refusal (4 cases). This is a
  matter of the adapter's own construction and not a fault.

## Decisions

* *The adapter calls the Rust interface.* The C interface turns a panic into an
  error, and the 38 crashes would count as refusals. The Rust interface is the
  one that a Rust program uses, so its panics belong in the result.
* *Only functions that Heartwood has as one call are offered.* The suite asks for
  this. The closest point of a solid could be built from two calls and would add
  30 cases to the offered ones. It stays in the probe.
* *A crate of its own.* The adapter depends on `brep-protocol`, which nothing
  else in the project needs, so it is not part of the main workspace. The other
  way was to write the line protocol again, which gives no advantage.
* *STEP files are written to 1e-7 mm.* The default of the writer is 1e-6 mm. The
  suite judges to 1e-7 mm, and the other adapters set their writers in the same
  way.
