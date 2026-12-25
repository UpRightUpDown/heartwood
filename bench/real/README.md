# Real parts

This campaign runs STEP files that people drew through Heartwood and through OpenCASCADE, step by step, and sorts what goes wrong by its cause. All other tests of the project use bodies that our own programs make. Real files have thousands of faces, slivers, free-form blends, and edges that lie off their faces.

## Run it

```sh
R="python3 bench/real/run.py"
tools/remote "$R abc/0/3 --count 500" "$R freecad --first 200 --count 500"      # on GitHub's machines
python bench/real/report.py --causes target/remote/1224-*/run-*.txt            # the table, and the causes over all steps
python bench/real/report.py LOGS                                                # the same causes for each step
python bench/real/report.py --cause "does not close" --most 20 LOGS             # the solids behind a cause
python bench/real/report.py --file 00017234 LOGS                                # all numbers of one file
cargo run --release -p heartwood-bench -- reduced                               # our own small inputs for the faults
```

`run.py` needs Linux, Rust, Python and `7z`. It builds the program, installs OpenCASCADE, downloads its part of the set and starts four files at a time. A set is always mixed in the same way, so `--first` and `--count` name the same files on every machine. Names after the set run only the files that have one of them in their name: `$R abc/0/3 00005797 00006449`. The logs hold all numbers. When a file ran twice, the last log on the line counts. After a change of the rules in `judge.py`, `report.py` judges old runs again.

To repair a fault, get the file and run only the step that fails:

```sh
python -I bench/real/sources.py abc/1/4 EMPTY_DIRECTORY 00017234
cargo run --release -p heartwood-bench -- real FILE --only 0/halves,0/join
```

## The files

We download, measure and forget. No file of others is in this repository.

| Set | Files | Licence | Used |
|---|---|---|---|
| [ABC](https://deep-geometry.github.io/abc-dataset/), models from Onshape | 1,000,000 | The [terms of Onshape](https://www.onshape.com/en/legal/terms-of-use) give anyone who has access to a public document of the free plan the right to use and copy it, unless it has a LICENSE tab from before August 2018. The copyright stays with the authors. | yes |
| [KiCad's 3D models](https://gitlab.com/kicad/libraries/kicad-packages3D) | 7,262 | CC-BY-SA 4.0 with an exception for designs | yes |
| [FreeCAD's parts library](https://github.com/FreeCAD/FreeCAD-library) | 2,911 | CC-BY 3.0 | yes |
| [NIST PMI models](https://www.nist.gov/document/nist-pmi-step-files) | 33 | no restrictions | yes |
| Production models of the CAx-IF test rounds | | only for the test rounds themselves | no |
| Samples of STEP Tools | | all rights reserved | no |

The archive of New York University that hosts ABC was offline for maintenance on 24 December 2026. The files come from a copy on ModelScope, which has the STEP files of the first 30,000 models. Each of the three archives was downloaded once as a whole, and its MD5 is the one that the authors publish. A run downloads one block of an archive, about 230 MB, and checks its index against the archive with the right MD5. The Parasolid files and the statistics of the data set are only at the university, so the third way in a dispute is our own, see below.

## The steps

Each file has a process of its own with 3 GB of memory. A step may take 15 seconds, reading 40, and all steps of one kernel on a file 50. A process that has to be stopped starts again without that step. All solids are read, checked, audited and measured. The two with the most faces go through the other steps.

| Step | What is done | Right when |
|---|---|---|
| `read` | the file is read | every solid that is written in it is there |
| `check`, `audit` | the two judges of the kernel; `BRepCheck_Analyzer` for OpenCASCADE | they find nothing |
| `mass` | volume, area, centre | both kernels agree to 1e-5; triangles settle a dispute |
| `mesh`, `fine` | triangles with a chord of 1/1,000 and 1/10,000 of the size | the mesh is closed, and its volume fits the chord |
| `save` | saved in our own format and loaded | the same bytes again, and the same volume |
| `step` | written as STEP and read | one solid with the same volume and area |
| `turn` | turned by 1 radian about a slanted axis | the same volume and area |
| `section` | the plane through the middle, across the longest side | the area is that of the other kernel or of the triangles |
| `distance` | to a copy beside it | the other kernel finds no smaller distance |
| `halves`, `join` | a box takes one half away; both halves are joined again | the volumes add up; the union has the old volume and area |
| `drill` | a rod through the middle | the rest and the core add up |
| `slide` | a copy moved along the longest side, so flat faces lie on each other | the rest and the common part add up |
| `shift` | a copy moved in a direction of no meaning | the same |

Every body that comes out also has to pass `check`, and `audit` where auditing the solid itself took less than 1.5 seconds. Volumes may differ by a millionth, and by the area times the distance that the reader says the edges are off their faces, or 1e-6 mm. These rules are in [judge.py](judge.py), and are the same for both kernels.

- **Refused** means that the kernel returned an error. **Wrong** means that it returned a result that does not fit.
- When the volumes of the two kernels differ, OpenCASCADE integrates again with its adaptive method, and both make triangles with a chord of 1/100,000 of the size. The triangles vote for the volume that they come much closer to. Triangles inside a round face fall short of it, so their vote counts only when the last refinement changed their volume by less than the kernels differ. Without a vote the verdict is **unclear**. It is also unclear when the triangles of each kernel agree with their own.
- Many files have edges that lie off their faces. The reader measures how far and says so. The auditor has no such limit, so it refuses these solids because their boundary has a gap. The table counts that as a refusal of the auditor. The later steps still count the solid as sound, and do not count the same gap in a result.
- When the auditor says that a body winds around a point a wrong number of times, or that a shell is inside out, the runner counts with triangles at the same place and adds what they say.
- A refusal by a boolean names the kinds of surfaces behind it, for example `[cone or torus]`. The error does not say to which of the two bodies the face belongs, so both kinds are named.
- A solid is **sound** when it passes both judges and its volume is not wrong. The later steps in the table count sound solids only.
- Times are taken on one thread, from a body without stored results, with four files at a time on a machine with four cores. Only steps that both kernels finished count. They are good for comparing the kernels with each other, and not with other machines.
