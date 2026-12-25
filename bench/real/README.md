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
| `distance` | to a copy beside it | it is not less than the gap between the boxes, and the other kernel finds none that is smaller by more than 0.01 mm |
| `halves`, `join` | a box takes one half away; both halves are joined again | the volumes add up; the union has the old volume and area |
| `drill` | a rod through the middle | the rest and the core add up |
| `slide` | a copy moved along the longest side, so flat faces lie on each other | the rest and the common part add up |
| `shift` | a copy moved in a direction of no meaning | the same |

Every body that comes out also has to pass `check`, and `audit` where auditing the solid itself took less than 1.5 seconds. Volumes may differ by a millionth, and by the area times the distance that the reader says the edges are off their faces, or 1e-6 mm. These rules are in [judge.py](judge.py), and are the same for both kernels.

- **Refused** means that the kernel returned an error. **Wrong** means that it returned a result that does not fit.
- When the volumes of the two kernels differ, OpenCASCADE integrates again with its adaptive method, and both make triangles with a chord of 1/100,000 of the size. That is done for the twelve solids of a file that differ most. The triangles vote for the volume that they come much closer to. Triangles inside a round face fall short of it, by the area times the chord at most. So their vote counts only when that is little beside the difference, or when the last refinement changed their volume by less than a third of the difference. A volume is **wrong** when the triangles of the same kernel speak against it, and those of the other kernel do not contradict them. In every other case it is **unclear**, because both kernels may read an inexact file in their own way.
- Many files have edges that lie off their faces. The reader measures how far and says so. The auditor has no such limit, so it refuses these solids because their boundary has a gap. The table counts that as a refusal of the auditor. The later steps still count the solid as sound, and do not count the same gap in a result.
- When the auditor says that a body winds around a point a wrong number of times, or that a shell is inside out, the runner counts with triangles at the same place and adds what they say.
- A refusal by a boolean names the kinds of surfaces behind it, for example `[cone or torus]`. The error does not say to which of the two bodies the face belongs, so both kinds are named.
- A solid is **sound** when it passes both judges and its volume is not wrong. The later steps in the table count sound solids only.
- Times are taken on one thread, from a body without stored results, with four files at a time on a machine with four cores. Only steps that both kernels finished count. They are good for comparing the kernels with each other, and not with other machines.

## The result

24 December 2026, Heartwood at commit b789916, OpenCASCADE 8.0.1 through `cadquery-ocp` 8.0.1.1.0. The runs took 10,728 files out of 3,942 documents: 7,407 of ABC, 1,990 of FreeCAD, 1,298 of KiCad and 33 of NIST. The files of one document are often one part in many sizes, so both numbers count. No file broke the tool.

- The files hold 45,542 solids. The reader took 44,674 of them, which is 98.1%. It refused 866 with a reason. 1,049 solids of 35 large files were read and not measured, because the time for the file was over.
- 42,758 of the 43,625 measured solids are sound, which is 98.0%. The reader says for 1,353 solids that their edges are off their faces, and the auditor refuses these.
- A solid has 10 faces in the median, 83 at 90%, and 18,400 at most.
- 12,776 solids went through the later steps. Heartwood did every step right for 9,988 of them, and OpenCASCADE for 10,003.
- 7,727 files, which is 72%, went through all steps without a fault of any kind.

| step | tried | right | refused | wrong | late | panic, no memory | unclear | right | OpenCASCADE |
|---|---|---|---|---|---|---|---|---|---|
| `read` | 45,542 | 44,674 | 866 |  | 1 |  | 1 | 98.1% | 99.5% |
| `check` | 43,611 | 43,170 | 441 |  |  |  |  | 99.0% | 99.6% |
| `audit` | 43,595 | 41,589 | 1,715 |  | 291 |  |  | 95.4% |  |
| `mass` | 43,621 | 34,324 |  | 28 | 9 |  | 9,260 | 99.9% | 99.4% |
| `mesh` | 12,286 | 12,071 |  | 204 | 10 | 1 |  | 98.3% | 99.7% |
| `fine` | 12,284 | 12,078 |  | 189 | 16 | 1 |  | 98.3% | 99.1% |
| `save` | 12,283 | 12,282 | 1 |  |  |  |  | 100.0% |  |
| `step` | 12,282 | 12,237 | 13 | 27 |  |  | 5 | 99.7% | 98.9% |
| `turn` | 12,279 | 12,205 |  | 71 |  |  | 3 | 99.4% | 99.4% |
| `section` | 12,279 | 12,166 | 104 | 7 | 1 |  | 1 | 99.1% | 99.5% |
| `distance` | 12,277 | 11,738 | 37 | 2 | 44 |  | 456 | 99.3% | 96.4% |
| `halves` | 12,273 | 11,879 | 244 | 90 | 13 |  | 47 | 97.2% | 91.7% |
| `join` | 11,960 | 11,071 | 824 | 28 | 32 | 1 | 4 | 92.6% | 93.5% |
| `drill` | 12,255 | 12,093 | 78 | 74 |  |  | 10 | 98.8% | 93.9% |
| `slide` | 12,232 | 10,934 | 810 | 139 | 216 | 30 | 103 | 90.1% | 89.1% |
| `shift` | 12,184 | 11,098 | 732 | 42 | 166 |  | 146 | 92.2% | 92.1% |

"Right" leaves out the unclear ones. "Late" means that the step did not end in 15 seconds, or that the time for the file was over. OpenCASCADE has no auditor, and it does not know our format. A solid that is not sound does not count from `mesh` on, for either kernel.

### Times

Both kernels on one thread, in milliseconds, over the solids where both came to an end.

| step | median | OpenCASCADE | times faster | slowest | OpenCASCADE |
|---|---|---|---|---|---|
| `read` | 1.25 | 39.6 | 32 | 5,854 | 37,788 |
| `check` | 0.0398 | 2.95 | 74 | 1,780 | 8,161 |
| `mass` | 0.0117 | 2.62 | 224 | 14,815 | 6,877 |
| `mesh` | 0.18 | 10.8 | 60 | 13,555 | 5,301 |
| `fine` | 0.289 | 26.3 | 91 | 14,237 | 14,901 |
| `step` | 0.713 | 38.1 | 53 | 4,503 | 14,121 |
| `turn` | 0.0286 | 0.532 | 19 | 11 | 426 |
| `section` | 0.175 | 12 | 69 | 4,513 | 5,087 |
| `distance` | 0.114 | 85.6 | 751 | 12,363 | 15,004 |
| `halves` | 0.548 | 35.1 | 64 | 10,506 | 13,939 |
| `join` | 0.471 | 19 | 40 | 14,627 | 14,990 |
| `drill` | 0.313 | 36.1 | 115 | 1,150 | 10,201 |
| `slide` | 2.52 | 140 | 56 | 12,325 | 14,919 |
| `shift` | 1.71 | 104 | 61 | 13,844 | 14,942 |

Heartwood is faster in the median by 19 to 750 times. That is not so for its slowest solids: 321 files have a boolean that does not end in 15 seconds.

## What goes wrong, by cause

The order is by the number of files with a solid that the cause hits. "Small input" names a case of `heartwood-bench reduced` that shows the same fault. "Ours" and "the file's" say whose fault it is.

### More than 100 files

1. **The cut boundary of a face does not close.** 703 files, 336 documents. In `join` 614, `slide` 65, `halves` 46. 9 of 10 of these solids have a torus. 284 files are FreeCAD's screws ISO 4762, whose heads have a rounded rim. The union refuses when a round rim and its two tangent neighbours were cut through the axis. Small input: `disc with a rim`. Smallest files: 00007590, 00019949. Suspected: `split_face` and `trace` in `boolean/split.rs`. Ours.
2. **The auditor finds a gap where the reader has said how far the edges are off.** 632 files, 463 documents, 1,353 solids. `audit_body` in `audit.rs` takes no tolerance, and its limit is about 1e-6 mm times the size. Most of these solids are as good as their files. But at least 9 of the 28 wrong volumes of cause 21 are among them, so a tolerance for the auditor must follow the measured distance and not switch the test off. Ours.
3. **Contradictory evidence about a face.** 589 files, 290 documents. In `shift` 259, `join` 184, `slide` 146. Two shapes make up most of it. The shafts of 169 screws are cones that get thinner by 0.001 mm, and they meet their own copy. Discs and tubes whose rim is rounded over the whole height are cut and joined. Small inputs: `cone that is nearly a cylinder`, `disc rounded over its whole height`, `tube with a round edge`. Smallest files: 00012585, 00003096. Suspected: `states` in `boolean/label.rs`. Ours.
4. **It could not work out where two surfaces meet.** 516 files, 398 documents. In `slide` 364, `shift` 216, `section` 76, `halves` 63. Where the log names the pair, it is a plane or a cylinder with a free-form surface, two free-form surfaces, two tori, or a cylinder and a torus. Suspected: `intersect/surfaces.rs`, which returns `Unknown`. Ours.
5. **The same words, but each pair of surfaces alone is no problem.** 351 files, 240 documents. In `shift` 240, `slide` 209, `halves` 75. Only the later runs tell this apart from cause 4, so part of cause 4 belongs here. The refusal comes from `boolean/arrange.rs:963`: an open curve lies in both faces and crosses no edge. In the smallest files a plane through the axis cuts a turned body that is one free-form face, so the curve probably ends in the poles, and a pole is no edge. Smallest files: 00029037, 00019102 and 00009777 with one face, 00015236 with two. The small input `egg` is such a body. It does not refuse there, but returns a part with a face whose area comes out as 0. Ours.
6. **A boolean does not end in time.** 321 files, 260 documents. In `slide` 216, `shift` 166, `join` 32, `halves` 13. All of these solids have free-form faces. The programs were stopped in `draw` and `refine` of `intersect/free/curves.rs`, in `explore` of `intersect/free/cells.rs`, in `add_zone` of `contact.rs`, and in `agrees_at` of `geom/free.rs`. Examples: 00014243, 00006449. Ours.
7. **The auditor does not end in time.** 272 files, 165 documents. The solids have 383 faces in the median. Its time grows with the faces times the points it looks at. Smallest: 00015000. Ours.
8. **The mesh has faces that cross themselves, and says so.** 184 files, 156 documents. 00009388 is a disc with a bite of its own radius and has 4 faces. The area of its mesh is too large by the area of the bite. A disc of the same size that we made ourselves is right, so it needs the rounded numbers of the file. In 00021342 the corners lie 1.3e-8 mm beside the ends of the arcs. Others: 00013271, 00008299, 00017962. Suspected: `fans` in `mesh/face.rs`, and `mesh_free`. Ours.
9. **An edge is off its face, and the reader says nothing.** 156 files, 123 documents, 306 solids. With the gaps that the auditor finds for the same reason it is 168 files. The edges are off by 4e-6 to 0.038 mm, 1.6e-5 in the median. `settle_edges` in `heartwood-step/src/solid.rs:1373` returns at once when a solid has no free-form face and no spline edge, and never measures lines and circles. It matters: an edge 0.00009 mm off a flat cone changes the volume by 0.5% (00029511), and one 0.0032 mm off a cylinder by 2.8% (00028864). Small input: `plane lies beside its edges`. Smallest file: 00015253. The file's fault that they are off, ours that nobody says so.
10. **An offset of a free-form surface is not supported.** 156 files, 136 documents, 272 solids are not read. Example: 00007135. A missing function of the reader.
11. **The auditor sees a body wind around a point the wrong number of times, or a shell inside out.** 116 files, 104 documents, and in 56 of them it is about the solid as it was read. **This is a false alarm.** The later runs counted with triangles in the same place, 54 times, and never found anything wrong. The volumes add up as well. `solid_angle` in `audit.rs` decides with one ray whether a face covers a point, and one wrong hit is exactly one turn. Examples: 00024693, 00003888. Ours.
12. **The loops of a face do not bound one region.** 101 files, 9 documents. In `slide` 97, nearly all of them pin sockets of KiCad. The volumes are right. The underside is several faces in one plane, and the face that joins them keeps a loop of two edges without any width between them. Smallest file: `Dir_D.step` of FreeCAD with 26 faces, a plate on two walls. We could not make a small input that shows it. Suspected: the part of `boolean/split.rs` that joins faces in one plane. Ours.

### 20 to 100 files

13. **The reader refuses a solid because an edge is too far from its face.** 94 files, 71 documents, 241 solids. The limit `MAX_GAP` is 0.01 mm. 220 of 249 refusals are about less than 0.05 mm, and the worst about 5 mm. Example: 00009210. The file's.
14. **The reader refuses a solid because "the knots do not increase".** 90 files, 75 documents, 106 solids. In all 7 files that we looked at, the file names one knot twice in a row instead of giving it a higher multiplicity. The reader could add them up. Example: 00006257. Suspected: `heartwood-step/src/nurbs.rs:87`. The file breaks the standard, and nothing is lost by accepting it.
15. **The result does not close along an edge.** 68 files, 65 documents. In `halves` 30, `slide` 26, `shift` 13. Small input: `pin in a blind slot`. Smallest files: 00017983, 00006295. Ours.
16. **A face covers the outside of its loops.** 67 files, 63 documents, 12 of them in results. 6 of these solids also have a wrong volume, so some of the alarms are true. Small input: `egg`. Ours.
17. **The volume changes when the solid is turned or written to STEP.** 65 files, 56 documents. 97 of 119 times the solid has a free-form face, and the area stays the same to 1e-7. A closed solid cannot do that, so these faces do not close, or their integral is not as exact as it says. Smallest: 00019114 with 6 faces changes by 5e-6 when it is turned, and 00014815 by 6e-4. Suspected: `free_face` in `mass.rs`. Ours.
18. **An edge of the result is off its face.** 54 files, 4 documents, 6e-6 to 3.3e-5 mm. In `drill` 51, all but one of them FreeCAD's screws: the curve between a cylinder and a cone that is nearly a cylinder. Small input: `shaft that gets thinner`. Ours.
19. **The boundary of a result has a gap.** 50 files, 48 documents. In `halves` 39. Smallest: 00014243, 00029912. **A vertex is off the end of an edge** in 29 files, mostly on curves of free-form faces. **The two parts do not add up** in 31 files, for example 00006834 with 6 faces and 00029485 with 8. Ours.
20. **The distance** does not end in time in 42 files (00009287), and says that it could not be settled in 34 files (00024686). Two files of one document have a smaller distance than Heartwood says: 18.9 mm and not 20.3 mm in 00014682. Ours.
21. **The volume is wrong.** 27 files, 21 documents, 28 solids. The triangles of Heartwood itself stand against its volume, and OpenCASCADE agrees with them. The volume is off by 0.016% to 43%, and by 0.25% in the median. There are three groups.
    - 9 solids have edges off their faces, where the reader says nothing or names too small a distance (cause 9). `check` finds them, but only if someone calls it.
    - 18 have free-form faces, and `audit` refuses 17 of them. Examples: 00018698 solid 8 (1,844.9 instead of 1,646.0) and 00007736 (14,152 instead of 14,165). Suspected: `free_face` in `mass.rs`.
    - One passes both judges and has no free-form face at all: 00024345 solid 5, with 42 planes, 304 cylinders and 32 cones, comes out as 17,026 instead of 15,541. **It matters most, because nothing warns.** The same part is in 00009969.

    A torus whose two radii are equal belongs here too, although OpenCASCADE had no time to confirm it in the files 00021577 and 00024306. `torus_face` in `mass.rs` gives 749.9 instead of 972.5 for the small input `half a ring without a hole`, and both judges pass it. Ours.
22. **A panic: index out of bounds in `geom/section.rs`.** 26 files, 24 documents, in `slide`. `refine_end` adds a node each time, and its foot only when there is one, so the list of feet gets too short. Smallest: 00002740. Ours.
23. **The volume of the mesh is another** in 22 files (00008579, 00005931), partly the torus of cause 21. **The mesh does not end in time** in 18 files (00009779). Ours.

### Fewer than 20 files

- The mesh of 9 LEDs of KiCad, one document, is open. In the flat side the circle of the pin touches a vertex where the file has two vertices in one place. `LED_D3.0mm_Blue.step`.
- The mesh of KiCad's `Crystal_DS10_D1.0mm_L4.3mm_Vertical.step` uses all memory, in `densities` and `settle` of `mesh/rows.rs`. So does the slide of 00015020.
- The reader cannot read what the writer wrote, in 13 files: the knots do not increase (00007964, 00019918), or an edge is too far off its face (00027945, 00013844).
- Integrating the volume takes too long in 8 files (00010750, 00003038).
- The reader refuses solids because a boundary does not close on its surface (8 files, 00013052), an edge has no length (5, 00014671), faces do not close (4, 00002985), faces bound a negative volume (4, 00023488), faces disagree about the outside (3, KiCad's Kagnex terminal blocks), a torus meets itself (2), a hollow lies outside (2), a line of the file is missing (1), or a size is out of range (1).
- The area of a section is wrong in 7 files (`key-ring-18_9mm.step`, 00004287).
- Two files hold faces without a boundary that the reader returns as solids without an end: 00005797 and `T8_leadscrew_150mm.step`. It should leave them out.
- `save` writes a file for 00014795 that `load` calls damaged.
- One slide panics in `clamp` because a bound is not a number.

### What stays unclear

- For 793 solids the volumes differ, and the triangles are not fine enough to tell. The difference is 6e-5 of the volume in the median, and above 0.001 for 55 of them. 510 more solids are beyond the twelve disputes that are settled in each file. Most of both have free-form faces or edges off their faces.
- For 81 solids only the triangles of one kernel tell, and they agree with their own. For 4 solids each kernel has triangles that agree with it: 00028886 solid 0 and 00005640 solid 10 differ by 40% and 12%.
- OpenCASCADE had no time for 6,957 solids of 19 files, did not read 28 files with 726 solids, and has no partner for 182 solids. Their volume is judged by nothing but `check` and `audit`.
- The distances of 27 solids differ by less than 0.001 mm. OpenCASCADE measures to the edges of the file, which may lie beside the surfaces.

### What to know about the numbers

- The false alarms of the auditor (cause 11) count against the step in which they came. The real results are a little better than the table.
- The two pilot runs allowed 15 seconds for a step and 75 for a file, and later runs 15 and 50. The kinds of surfaces are in the logs of the later runs only.
- 178 files ran a second time, after a mistake of the tool was repaired. The second result counts.
