# 21. Files of Parasolid

Parasolid is the kernel inside SolidWorks, NX, Solid Edge and Onshape. Its files hold exact bodies, as text (`.x_t`, `.xmt_txt`) or as bytes (`.x_b`, `.xmt_bin`). `crates/heartwood-xt` reads them. This note says what that is allowed by, where each fact about the format comes from, how it was tested, and what nobody has confirmed yet.

## What the publisher allows

The source is the *Parasolid XT Format Reference*, April 2008, by Siemens Product Lifecycle Management Software Inc. ([copy](https://ww3.cad.de/foren/ubb/uploads/schulze/XT_Format_April_2008_tcm73-62642.pdf)). An edition by UGS from October 2006 has the same structure ([copy](http://www.13thmonkey.org/documentation/CAD/Parasolid-XT-format-reference.pdf)). The machine on which the reader was built could not open either of them. A colleague read the edition of 2008 on another machine and reported the following.

- **An independent reader is what the manual was published for.** Its introduction says that the format is published so that programs can get at the models without the Parasolid kernel, and that the manual is meant for people who write translators.
- **The text of the manual is protected.** It may not be copied without permission. This repository therefore has no sentence, table or figure of it. The names of nodes and fields in the code are facts of the format: files carry them in their own schema.
- **Nothing forbids a reader.** There is a clause about export, which concerns software of Siemens, and a disclaimer of warranty.
- **It advises against a writer** unless a copy of Parasolid is at hand to check the files.

No code of another reader or converter was opened. The search for test files showed the names of several in lists of results, and they were left alone.

## Where the facts come from

This matters, because the reference was not at hand:

1. **From memory of the published reference**: the node types and fields of schema version 13006, the types of values, the meaning of geometry and topology. Excerpts that a search engine quoted confirmed some of it, such as the fields of `CYLINDER` and `BLENDED_EDGE`, the two flags that turn a face, and the rule that a solid lies behind its faces.
2. **From real files**: everything in point 1 was compared with 283 files, and where the two disagreed the files won. Two things were wrong in memory: the radius of a cone grows along its axis, and an intersection curve has a field more in new versions.
3. **From the schema that files carry**: files of newer versions say how their schema differs from version 13006. This gave the layouts of versions 19008 to 35102, which are needed for files that do not carry it.
4. **From old files alone**: the layouts of versions 1012 to 10004 are not in the reference. They were worked out from 134 files, most of them from the 1990s, by finding fields under which every number of every file has a place. The names of some fields in them are guesses, and those fields are not used.

A version between two known ones is read only if both store a type in the same way. Otherwise the file is refused with the version and the type.

## The format in short

A header for people ends with `**END_OF_HEADER`. `T` or `PS` then says whether text or bytes follow. After the version of the modeller come the name of the schema, for a file with its own schema the number of node types, and the size of the user fields. Then come nodes until one of type 1 with the number 0. A node has its type, the length of its list if it ends in one, its number, and its fields. The first node of each type brings the changes of its layout: copy, delete, insert and append a field.

- Line breaks in a text mean nothing, not even within a number. `?` is a missing number, or a whole missing vector.
- In bytes, numbers have the high byte first. Pointers have one added, so 1 is none. A missing number is -3.14158e13.
- Lengths are metres and angles are radians.

## From nodes to a solid

The material is where a `REGION` says `S`. Its shells list their faces, and the normal of a face, turned by the senses of the face and of its surface, points away from the material. A fin names the vertex that it runs to. Before version 9 fins have no sense, and an edge names the fin that runs along it.

The sewing is that of `heartwood-step`: `heartwood_step::given` takes faces and edges from any source. Seams go, creased surfaces are cut, and each edge becomes the exact curve between its two surfaces where they cross.

**Intersection curves.** The file has a few points on them, at angles of up to about 0.4 to each other. A spline through these can stray by several thousandths of the size, which is too far to find the right exact curve. So points between them are moved onto both surfaces until the spline is within 0.001 mm, and the exact section curve takes its place.

**Rolling-ball blends.** If the centre of the ball moves on a line or circle, the blend is a cylinder or a ring. Otherwise the ball is placed by Newton's method so that its centre has the distance *r* from both surfaces, and the surface is the arc between the two feet. A spline of degree 7 follows it. The first goal is 1e-9 mm, a hundredth of the kernel's tolerance, and then 1e-7 and 1e-5 mm, each of which may be missed by a factor of ten. The warning for a body names the largest error of its blends. It is measured in the middle of the grid cells and of their edges. That is a sample and no bound. The edges of a blend are the feet themselves.

**Tolerant edges** have no curve of their own, but one in the parameters of each of the two surfaces. One of them is put into space, and the exact curve replaces it where the surfaces cross.

## How it was tested

- 24 tests build files from nodes and compare volumes with closed forms: blocks, hollows, cones, rings, tori that fold over their axis, a rational patch, and a blend around an ellipse. Each is read at the origin, turned and 460 m away, as text and as bytes, and with its nodes in reverse.
- 283 real files from public repositories, none of which is kept here. 31 of them are second copies of others: 142 of the [NIST design repository](https://github.com/usnistgov/engineering-design-models) (public domain, Parasolid 2 to 9), 79 [electronic parts](https://github.com/wkpviana/Electronic_3D_Parts) (GPL 3, Parasolid 30 in the form of 20, each with a STEP file), and 62 from projects of PSAS, AmboVent, Antdroid, Ansys and SCOREC (Parasolid 10 to 35, mostly from SolidWorks). SCOREC names no licence for its files, so they were only read.
- The ABC data set could not be reached from the machine. The STEP files of the electronic parts and of two assemblies of AmboVent took its place.
- 42,000 damaged copies of the smaller files: cut off, with numbers swapped, made huge or strange, bytes flipped, parts missing or doubled. None panicked under a limit of 4 GB of memory. The slowest took 0.6 s more than the sound file.

| | files | parsed | bodies | solids, all valid |
|---|---|---|---|---|
| Parasolid 2 to 9 | 142 | 132 | 132 | 128 |
| Parasolid 10 to 35 | 62 | 62 | 234 | 220 |
| Electronic parts | 79 | 79 | 79 | 79 |
| Together | 283 | 273 | 445 | 427 |

**Against STEP.** The files with a STEP twin place 271 solids. 260 of them agree with one in the STEP file in volume, area and centre of mass to 1e-6, and in the number of faces when halves of one face count once. Three more agree to 1.5e-10 but differ by one face. The other eight have no partner, because the STEP reader refuses or misses them: tori that fold over their axis, and sizes below zero that SolidWorks writes for some of them. No solid that is in both differs in size or place.

**Time.** The median is 0.8 ms per file, with a release build and four files at once. 32 MB took 8.4 s of processor time in total. Most of that went into the splines of bodies with general blends, up to 1.5 s for one file.

Why bodies and files were left out, by how often:

| | |
|---|---|
| 9 files | node types 40, 103 and 104 of versions 3000 and 4039, whose layout in these versions is not known |
| 5 bodies | sheets, which Heartwood does not have |
| 4 bodies | blends along an edge that stays |
| 3 bodies | intersection curves without any points, in files of the 1990s |
| 2 bodies | an edge that is 0.018 mm and 5.8 mm away from its face |
| 2 bodies | blends whose path turns too sharply for a spline within 1e-4 mm |
| 1 body | an edge that is 2.5e-4 mm off, more than the file says |
| 1 body | solids mixed with sheets |
| 1 file | version 5041, of which there is one file only |

## Not confirmed by a real file

The reader rests on these, or ignores them, and no file has shown whether that is right:

1. In bytes, the number of a node from 32767 on is written as `-(n mod 32767) - 1` and then `n / 32767`.
2. In bytes, a user field takes four bytes, a letter of type `w` two, and an interval two numbers. The only modern binary file has none of them.
3. The truth value after the description of a new type was always true. What false means is unknown, and it is ignored.
4. A file that starts with `B` is taken for the form of one machine and refused.
5. A transform with a scale other than 1: the reader takes `x' = scale * R x + t`. The matrix row by row is confirmed. The flag (0, 1 and 3 were seen) is ignored.
6. The perspective vector was always missing. Anything but zero is refused.
7. The offset of an `OFFSET_SURF` counts along the normal that the parameters of its base give, not turned by the sense of the base. No face lay on such a surface. `true_offset`, `check` and `scale` are ignored.
8. `range` of a blend: only its size is used as the radius. Both signs occur in all pairs. A `range` of 0 is refused.
9. `thumb_weight` other than 1, and `boundary`, `start` and `end` of a blend other than 0, did not occur. The first is refused, the others are ignored.
10. `boundary` of a `BLEND_BOUND`, which was 0 or 1, is not used. The surface closest to the curve counts instead.
11. The type `B` of a `LIMIT` occurred only in files that are refused for other reasons, and `term_use` was `F` or `?`. Both are ignored.
12. The base curve of a `TRIMMED_CURVE` with the sense `-`: only the sense of the trimmed curve counts. Its points and parameters are not used, because the vertices say the same.
13. Periodic B-splines have as many knots as others. One curve was like that, and no surface.
14. `start`, `end` and their parameters in a `SPUN_SURF` were always missing and are ignored, as is `scale` of a `SPUN_SURF` or `SWEPT_SURF`.
15. The parameters of a sphere (longitude, then latitude from the x axis) matter only for a curve drawn in it, which did not occur.
16. A cone with a negative sine of its half angle is turned over. None had one.
17. Body type 2 is a wire. Types 1, 3 and 6 were seen.
18. `SDL/TYSA_UNAME` holds a name in wide letters. It did not occur.
19. The oldest files give a body a `KEY`, which is taken for its name.
20. The layouts of the types 85, 87, 88, 89, 90, 91, 120 and 130. Files with them parse only if these are right or if the file carries its schema.
21. `HELIX_CU_FORM` and `HELIX_SU_FORM` have fields for a gap, a pitch and a tolerance. The names are from memory. They are not used.

## What a writer would take

The reference advises against writing without Parasolid at hand, so there is none. It would need:

- the topology that Heartwood does not store: regions, fins with their partners, the chains of curves and surfaces, and the lists of attributes;
- charts for section curves, with their errors, which the kernel can compute;
- a decision for tangent edges of free-form faces, which would have to be tolerant edges with curves in both surfaces;
- above all a judge. This reader accepts files that Parasolid may not, so a round trip through it proves little. A licence for Parasolid, or a program that has it and can check a body, is the real cost. The code itself is of the size of `heartwood-step/src/write.rs`.
