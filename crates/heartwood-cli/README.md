# heartwood-cli

The program `heartwood` measures, checks, converts, compares and combines STEP files and
Heartwood's own files in the shell. `plate.step` in these examples is a plate with one hole, and `pin.step` a pin
that stands in it.

```console
$ heartwood info plate.step
plate.step: 1 solid
  solid "Plate"
    counts    7 faces, 14 edges, 8 vertices, 1 shell
    surfaces  6 planes, 1 cylinder
    box       0 0 0 to 80 50 6
    size      80 50 6 mm
    volume    23528.7611 mm3
    area      9591.41593 mm2
    centroid  40.4005641 25 3
    inertia   5067641.04 0 0 mm5, about the centroid
              0 12675370.3 0
              0 0 17601838.7
    valid     yes
$ heartwood check plate.step pin.step
plate.step: solid "Plate": valid
pin.step: solid "Pin": valid
$ heartwood boolean subtract plate.step pin.step -o part.step
subtract: volume 22322.3895 mm3
part.step: 1 solid, 8 faces
$ heartwood convert part.step part.stl --chord 0.05
part.stl: 1 solid, 228 triangles
$ heartwood convert kit.step inches.step --unit in
inches.step: 5 solids, 19 faces
```

`kit.step` is an assembly of a plate and four pins. The new file has the same names, the
same parts in each other and the same places, and holds the pin once.

```console
$ heartwood distance pin.step pair.step
pin.step: solid "Pin" and pair.step: solid 2 "Pair": 37.0208288 mm apart, from 43.1696306 20.8351406 0 to 11.5613885 1.56182227 0
$ heartwood section plate.step --at 0,0,3 -o cut.svg
plate.step: solid "Plate"
    area      3921.46018 mm2
    outlines  1 outline, 1 hole
    curves    4 lines, 1 circle
$ heartwood plate.step drawing.svg
drawing.svg: 17 lines, 6 of them hidden
```

Two holes for screws with a cylindrical head, from the top of the plate:

```console
$ heartwood hole plate.step --at "40,10;40,40" --diameter 5.5 --counterbore 10,5.4 -o drilled.step
drilled.step: 1 solid, 13 faces
$ heartwood image drilled.step -o drilled.png
```

To install the program, run `cargo install --path crates/heartwood-cli`.

## Commands

| Command | What it does |
|---|---|
| `info FILE...` | Shows the size, volume, area, centroid, inertia and validity of every solid, and the sum of all. `--density 7850` adds the mass in kilograms for a material with that many kilograms per cubic metre. With `--json` it prints a list with an entry for each file. |
| `check FILE...` | Checks every solid, and then audits it by solid angles. `--quick` leaves the audit out. |
| `convert INPUT OUTPUT` | Writes a file of Heartwood, a STEP, STL, OBJ, PLY or GLB file. `convert INPUT -o OUTPUT` means the same. |
| `hole FILE -o OUTPUT` | Drills a round hole at one place or many. `--at 10,20` starts at the top of the solids, and `--at 10,20,5` at that point. Put a semicolon between several places. The hole goes through everything below, or to a `--depth`. `--counterbore 10,5.4` makes room for a cylindrical head, and `--countersink 10,90` for a flat one. `--normal` says what the drilled face looks to. |
| `image FILE -o IMAGE` | Draws the solids as a PNG image. `--from` is the direction to the eye. |
| `versions FILE...` | Lists the versions in files of Heartwood. |
| `distance FILE FILE` | Shows the least distance between the solids of two files, and where it is. |
| `clash FILE...` | Lists all solids that touch or overlap, in one file or in several. `--clearance 0.5` lists those that are closer than that as well. |
| `section FILE` | Cuts the solids with a plane. `--at` and `--normal` say where it is. `-o cut.svg` draws the cut. |
| `draw FILE DRAWING` | Draws the solids with visible and hidden lines, into an SVG or a DXF file. `--view` takes a side such as `top`, or the direction to look along. `heartwood part.step drawing.svg` means the same. |
| `boolean OPERATION FILE FILE... -o OUTPUT` | Does `union`, `subtract` or `intersect`. What is left of a solid keeps its name. |

Lengths are millimetres, whatever the unit of a STEP file is, and angles are degrees.
`--unit` chooses the unit of a STEP file that is written.

`info` and `check` look at a solid that an assembly places many times once, in its first
place. In some files the edges lie a little beside their faces. The program then checks a
solid with the tolerance that its edges need, and prints that tolerance. With
`--tolerance` you choose it yourself.

Files of Parasolid (`.x_t`, `.x_b`) can be read everywhere, but not written.

`convert`, `boolean` and `hole` check every solid before they write it. When one has a
fault, or when nothing is left, they say so, write nothing and end with 1. `--force`
writes the file anyway. A cut that changed nothing is no fault, and gets a line that says
which tool missed.

`heartwood help COMMAND` lists the options of a command. The ending of a file names its
format, and `--format` overrides that. A `-` stands for standard input or output:

```sh
curl -s "$URL" | heartwood convert - - --format stl > part.stl
```

A file that ends in `.hw` is in Heartwood's own format. It brings back every bit, with the
numbers and tags of faces, which STEP forgets. It holds the solids of an assembly in their
places, but not the assembly itself. Such a file can have many versions of a model. The
commands take the last one, and `--version 1` the first.

A result is written to a new file, which takes the name of the old one when it is
complete. When something goes wrong, the old file is as it was.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | All is well. |
| 1 | A solid has a fault, nothing is left, two solids clash, part of a file could not be read, or something had to be guessed, such as the unit of a file that names none. What could be read is still written, but a solid with a fault only with `--force`. |
| 2 | The command could not do its work: a wrong option, a file that cannot be read or written, or an operation that the kernel refused. |
| 3 | The kernel made a mistake. |

Results go to standard output, and everything else to standard error.
