# Heartwood for Python

Solid modelling with exact boundaries, from Python 3.10 on. The package uses only
the standard library and the shared library of Heartwood.

```python
import heartwood as hw

outline = hw.Profile().rectangle((-40, -25), (40, 25), radius=8)
for x in (-30, 30):
    for y in (-15, 15):
        outline.circle((x, y), 3)
plate = hw.extrude(outline, 6)

pin = hw.cylinder(8, 20)
part = plate + pin - hw.sphere(5, at=(0, 0, 20))
print(f"{part.volume:.1f} mm3")

part.save("part.step")
part.save("part.stl", chord=0.05)
```

It prints `25544.9 mm3`.

## Get started

1. Build the shared library: `cargo build --release -p heartwood-capi`.
2. Add this directory to `PYTHONPATH`, or run `pip install -e python`.

The package looks for the library in the variable `HEARTWOOD_LIBRARY`, next to its
own files, and then in `target/release` and `target/debug` of the project.

## Bodies

A `Body` never changes. `a + b`, `a - b` and `a & b` give new bodies, as do
`translate`, `rotate`, `scale`, `mirror`, `place` and `transform`. Python releases
the memory of a body when nothing uses it any more.

`block`, `cylinder`, `cone`, `sphere`, `torus` and `prism` take a place `at`, which
is a point or a `Frame`. `extrude`, `revolve` and `pipe` make bodies from a
`Profile`.

When the kernel refuses something, you get an exception with its reason, such as
`BooleanError` or `ProfileError`. All of them are a `HeartwoodError`.

## Faces, edges and vertices

`body.faces`, `body.edges` and `body.vertices` hold objects with a number `id`. When
you cut something from a body, the faces that the cut does not touch keep their
numbers, and `body.face(id)` finds them again. An intersection numbers all faces
anew. To follow faces through any operation, give them a number of your own with
`body.tag`.

```python
import heartwood as hw

part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
hole = next(f for f in part.faces if f.kind == "cylinder")
assert hole.surface.radius == 2
assert [edge.kind for edge in hole.edges] == ["circle", "circle"]
assert {f.kind for f in hole.neighbors} == {"plane"}
```

## Meshes

The buffers of a `Mesh` are `memoryview` objects into the memory of the kernel.
`numpy.asarray(mesh.positions)` makes an array of one without a copy.

```python
import heartwood as hw

mesh = hw.sphere(10).mesh(chord=0.1)
assert mesh.is_closed
assert mesh.positions.shape[1] == 3
assert len(mesh.triangles) == len(mesh.triangle_faces) == len(mesh)
```

## Test the package

To run the tests, use `python -m unittest discover -s python/tests -t python`.
`cargo test -p heartwood-capi --test python` builds the library and runs them too.
