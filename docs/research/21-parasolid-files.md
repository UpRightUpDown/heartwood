# 21. Files of Parasolid

Parasolid is the kernel inside SolidWorks, NX, Solid Edge and Onshape. Its files hold exact bodies, as text (`.x_t`, `.xmt_txt`) or as bytes (`.x_b`, `.xmt_bin`). `crates/heartwood-xt` reads them. This note says what that is allowed by, where each fact about the format comes from, how it was tested, and what nobody has confirmed yet.

## What the publisher allows

The source is the *Parasolid XT Format Reference*, April 2008, by Siemens Product Lifecycle Management Software Inc. ([copy](https://ww3.cad.de/foren/ubb/uploads/schulze/XT_Format_April_2008_tcm73-62642.pdf)). An edition by UGS from October 2006 has the same structure ([copy](http://www.13thmonkey.org/documentation/CAD/Parasolid-XT-format-reference.pdf)). The machine on which the reader was built could not open either of them, so the edition of 2008 was read on another machine afterwards. It says the following.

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

## What the reference says about the open points

The reader was built from memory and from files, and 21 facts were left that no file could confirm. They were then looked up in the edition of 2008. Four were wrong in the reader and are repaired, each with a test:

- **User fields** stand only behind nodes that Parasolid shows to its users. The reference has a table of these types. The reader expected them behind every node. For a type that came later than the reference it is not known, so a file with user fields and such a node is refused.
- **A motion** is `x' = (R x + t) * scale`. The reader did not scale the shift.
- **The distance of an `OFFSET_SURF`** counts along the normal that the sense of its base gives. The reader left the sense out.
- **The truth value behind the description of a new type** belongs to its last field and says whether the values of a list are written. A type without a list has none. The reader expected one behind every new type, and all new types of the real files have a list.

These are confirmed: how the number of a node from 32767 on is written in bytes, a user field of four bytes, the file that starts with `B` as the form of one machine, the perspective vector that is always missing, `thumb_weight` that is always 1, the `boundary` of a blend that is always 0, the positive sense of every trimmed curve, body type 2 as a wire, and `scale` in swept, spun and offset surfaces as a value for internal use. The parameters of planes, cylinders, spheres and tori are those that the reader uses.

Three more things are worth knowing:

- **Cones.** The reference says that the axis points away from the half of the cone in use, which means that the radius shrinks along the axis. In all 308 cones of the real files it grows along the axis, and solids with such cones have the volume of their STEP twins. The files win.
- **Blends with one edge that stays.** One of the two surfaces of such a blend is a second blend with a radius of zero. Its path is the edge, and its two surfaces are those of the faces beside the edge. This explains the four bodies that are left out, and a ball that touches one surface and passes through a curve would read them.
- **The side of a blend.** The centre of the ball is off each surface by `range`, along the normal that the sense of the surface gives. The reader takes the side from the path itself, which says the same.

These are still open:

1. Periodic B-splines. One curve was like that, and no surface.
2. The layouts of versions before 13006, which come from files alone. In the oldest files a body has a `KEY`, which is taken for its name.
3. `HELIX_CU_FORM` and `HELIX_SU_FORM`, which are read and not used, because the spline beside them says the same.

## What a writer would take

The reference advises against writing without Parasolid at hand, so there is none. It would need:

- the topology that Heartwood does not store: regions, fins with their partners, the chains of curves and surfaces, and the lists of attributes;
- charts for section curves, with their errors, which the kernel can compute;
- a decision for tangent edges of free-form faces, which would have to be tolerant edges with curves in both surfaces;
- above all a judge. This reader accepts files that Parasolid may not, so a round trip through it proves little. A licence for Parasolid, or a program that has it and can check a body, is the real cost. The code itself is of the size of `heartwood-step/src/write.rs`.
