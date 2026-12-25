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

Suite 3.1.1 at commit 18fe12f8, on 24 December 2026, Heartwood at commit 3e52f69
of the branch `kernel`, on a machine with Linux.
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
| **Heartwood** | **2,013** | **38.6%** | **2,113** | **95.3%** |
| anvil-brep 0.2.0 | 1,333 | 25.6% | 2,698 | 49.4% |

The suite judges every kernel to 1e-7 mm. Most of what Heartwood lacks is one
group: 3,104 cases need fillets, chamfers, shells, offsets, drafts, lofts,
screws, splines or conics in a profile, or the closest point of a solid.

The first run was made on the same day with commit a18b09d. It passed 1,952 of
2,083 offered cases. Commits 86fa1c4, b8b63ab and 7e14cb7 passed 2,004 of 2,113.
The repairs came from these lists.

The suite works out some of its inputs with the mathematics library of the
system, so the last digits of a few inputs differ between Windows and Linux. That
changed how two cases failed, and not which ones.

## What does not pass, by cause

100 cases. The names in brackets are ids in the results file, which has the full
input of each.

**Wrong answers of the kernel**

1. *Rods whose radii differ by a hair* (1 case). The union and the common part of
   two crossing rods of radius 2 mm do not add up to the rods. They have 3.6e-3
   mm³ too much, where 3e-4 is allowed (`rods-a-hair-apart-b495133249d617c3`).
2. *Profiles that touch the axis they turn about* (3 cases). A circle of radius
   1.419 around the point (1.419, 0), turned about z by a quarter turn, has a
   volume that is wrong by 3.1e-3 mm³ and an area that is wrong by 4.9e-3 mm². At
   half a turn and radius 3.357 the volume is wrong by 1.9e-2 mm³. The full turn
   is right (`tangent-to-axis-85b0289eb88fa73f`).
3. *A hole outside its profile is taken* (4 cases). It should be refused
   (`invalid-constructions-f2895929e4dd1cc6`).

**Panics where an error is due**

4. *Sizes of zero or below, and a torus that crosses its axis* (29 cases). The
   functions of `primitives` use `assert!`, so a wrong size stops the program.

**Refused with an error**

5. *Sectors of a ball that share their apex* (12 cases). `contradictory evidence
   about face 0 of the first or second body`. The input is a ball of radius 5 of
   which only a cone around z is kept, 0.5 radians to each side, and the same solid
   leaning by 0.22 radians about the common apex
   (`sectors-sharing-apex-3c3aeebf9718d58e`).
6. *A profile with a hole that touches its outline in one point* (6 cases). A
   square with a side of 8.27 and a round hole of radius 2.07 that touches the
   middle of one side (`touching-curved-profiles-aac09ee1f9c24e1d`).

**STEP files of others**

7. *Tessellated solids of AP242* are not read (20 cases, and one file of NIST).
8. *Files with rounded coordinates* (20 of the 33 files of NIST). Nine files
   pass. 15 are read, but the check finds an edge between 6e-7 and 6e-4 mm off its
   face, or in one file a vertex 3.5e-3 mm off the end of its edge, where the suite
   allows 1e-7 mm. Five are refused because an edge lies 0.010 to 0.051 mm off its
   face. The gaps are in the files, not in the reading. springrep passes all of
   them because it repairs what it reads.
9. *Files that the reader does not understand* (3 files of NIST). One does not say
   which units its solids have (`step-nist-4c2326f19ebfb030`), one has a
   `SHAPE_REPRESENTATION_WITH_PARAMETERS` (`step-nist-8c6dd7112abb12f2`), and in one
   the loops of a face contradict its normal (`step-nist-53c0c2454cdccaca`).
10. *A free-form wall read from a file* whose edge is 6.2e-6 mm off its surface
    (`fixture-slab-read-9348a489e59025c8`).

## What the repairs since the first run have settled

* Meshes of spherical faces that run through a pole. Of 2,400 half balls of
  radius 10 mm, in random directions, cut by a plane at 0, 1e-6 or 0.01 mm from
  the axis of the ball and meshed to 0.05 and 0.1 mm, 978 had a wrong mesh. Now
  none has.
* The closest point on a cylinder, a cone and a torus from a point on the axis.
  Of 5,600 questions for each shape, 1,322 were answered wrongly for the torus,
  131 for the cylinder and 38 for the cone. Now none is, and all 30 cases of the
  suite pass in the probe described below.
* A hole that ends a hair below the far face and was lost in a STEP file, a void
  outside its shell, an assembly that lacks a part, an edge of length zero, a ring
  whose tube just reaches the axis, and boxes whose faces are a hair apart.
* Two cones or a cone and a ball that touch at the apex (9 cases). Every boolean
  of them ended in a panic, "an intersection curve needs two points". The shortest
  input is a cone with its tip in the origin, 7.975 high, with a radius of 4.886 at
  the top and leaning by 9.7 degrees, and a ball of radius 1.845 right below the
  tip (`cones-touching-f5f797d7ba321cf7`).

## Faults found beside the score

`python run.py ../suite --probe --family queries/closest-point,constructions/`
also offers two functions that the adapter puts together from several calls. The
rule of the suite forbids that, so it gives no score. It found more:

* The area of a solid with a free-form top is wrong in 9 of the 52 height fields,
  by 4e-4 to 2.1e-3 mm² in the cases that the program prints, where the suite
  allows 1.7e-4. The volumes are exact. Before the
  repairs of the splines, `sweep::extrude_surface` refused 29 of the 52 with
  "does not leave the plane of the profile", so these areas were not seen.
* A free-form top that dips 0.01 to 0.05 mm below its floor is taken, and the
  result has a hole there, where the suite wants a refusal (6 cases). This is a
  matter of the adapter's own construction and not a fault.

## Decisions

* *An assembly that lacks a part counts as refused.* The reader of Heartwood gives
  the parts that the file has and warns of the one that it lacks. A stricter rule,
  by which any warning is a refusal, was tried as well. It refused 7 more files of
  NIST for loose curves and open surfaces beside the solid. Each of these files has
  one solid, so none can be lost without notice.
* *The adapter calls the Rust interface.* The C interface turns a panic into an
  error, and the 29 crashes would count as refusals. The Rust interface is the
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
