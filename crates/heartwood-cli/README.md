# heartwood-cli

The program `heartwood` measures, checks, converts and combines STEP files in the
shell. `plate.step` in these examples is a plate with one hole, and `pin.step` a pin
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
```

To install the program, run `cargo install --path crates/heartwood-cli`.

## Commands

| Command | What it does |
|---|---|
| `info FILE...` | Shows the size, volume, area, centroid, inertia and validity of every solid. With `--json` it prints a list with an entry for each file. |
| `check FILE...` | Checks every solid, and then audits it by solid angles. `--quick` leaves the audit out. |
| `convert INPUT OUTPUT` | Writes a STEP, STL, OBJ, PLY or GLB file. |
| `boolean OPERATION FILE FILE... -o OUTPUT` | Does `union`, `subtract` or `intersect`. |

`heartwood help COMMAND` lists the options of a command. The ending of a file names its
format, and `--format` overrides that. A `-` stands for standard input or output:

```sh
curl -s "$URL" | heartwood convert - - --format stl > part.stl
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | All is well. |
| 1 | A solid has a fault, or part of a file could not be read. `convert` and `boolean` still write the rest. |
| 2 | The command could not do its work: a wrong option, a file that cannot be read or written, or an operation that the kernel refused. |
| 3 | The kernel made a mistake. |

Results go to standard output, and everything else to standard error.
