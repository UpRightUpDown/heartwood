# How Heartwood works

This page explains the ideas behind the kernel, for people who want to change it or judge it. The [plan](plan.md) has the decisions with the options that were turned down, and the [research notes](research) have the sources.

## The model

A solid is described by its boundary: faces, edges and vertices. A face is a region of a surface, an edge is a piece of a curve, and a vertex is a point. All three live in tables in a `Body`, and other parts refer to them by number.

A solid is bounded, and all of its faces look outwards, so infinity is always outside. It may have several separate lumps and hollows, and it may touch itself along an edge or at a point. Loose faces and loose edges are not part of any solid. There is no solid for "everything except this part". To get the space around a part, subtract the part from a block that is larger. [Note 08](research/08-theory-solids.md) has the exact definition and the conditions under which faces bound a solid.

Four things differ from most kernels.

**No seams.** Many kernels unroll a cylinder into a rectangle and so need a line where it was cut open. That line is an edge that nothing in the part calls for. Every operation has to carry it along, and it is a common cause of failures. In Heartwood the side of a cylinder has two round edges and nothing else, and a whole sphere has no edge at all. The [layout of a face](../crates/heartwood/src/topo/chart.rs) makes this possible. To find out whether a point is in a face, it follows a column of the surface upwards to the first piece of boundary. The direction of that piece says on which side the face is. That needs no unrolling.

**Every edge has two uses.** Exactly two faces meet at an edge, one on each side. Where four faces meet along one line, there are two edges in the same place. This makes every body a closed surface by construction, and a loop around a face never has to choose where to go next.

**Curves between surfaces are exact.** Where a cylinder leaves another cylinder, the common curve has no simple formula. The usual way is to fit a spline to it and to remember how far off it is. The next operation then starts from something that is slightly wrong. A [`SectionCurve`](../crates/heartwood/src/geom/section.rs) instead keeps the two surfaces and a rough guide. When a point is asked for, the guide gives a first guess and a few steps of Newton's method move it onto both surfaces.

**Versions share memory.** The tables are cut into chunks. Copying a body copies three pointers. A change copies the chunk it touches and no other. So a program can keep hundreds of versions for undo, and a small cut in a large body takes a small time. Faces keep their numbers from one version to the next unless they change.

Equal parts of an assembly share even more. A [`Placed`](../crates/heartwood/src/placed.rs) copy is a body and the motion that puts it in its place, so 1,000 bolts take the memory of one. Their mass and their triangles come from the shared body. A copy gets faces of its own only when an operation needs them.

The [file format of Heartwood](../crates/heartwood/src/save.rs) keeps this sharing. A file can hold every version of a body, and saving after a small change adds a few hundred bytes to it.

## Geometry as signed distance

Planes, cylinders, cones, spheres and tori all know the signed distance from a point to themselves. Nearly everything in the kernel is built on that one function:

- Where does a curve cross a surface? Take the distance along the curve, `g(t)`, and find its zeros.
- Do they cross, touch or run together? Look at the sign of `g` at its turning points. Between two of them `g` only rises or only falls, so the signs there settle all three questions at once, and the answers cannot contradict each other.
- Where do two surfaces meet? Put the points of one into the distance of the other. For the pairs that matter most this gives a formula. For the others it gives a polynomial over the surface.

The zeros of such a polynomial are found with [proof](../crates/heartwood/src/intersect/net.rs). In Bernstein form, a polynomial lies between its smallest and its largest control value. If all of them have one sign, there is no zero in that cell. If all control values of a derivative have one sign, the zeros in the cell form a single line. A cell where neither holds is split. Small loops cannot be missed, because nothing is sampled.

Free-form surfaces have no signed distance with a formula. There, [bounds on the direction of the normals](../crates/heartwood/src/intersect/free/mod.rs) take the place of control values, and cells are split until each is proved empty or simple.

## Booleans

A union, subtraction or intersection has four steps.

1. [Arrange](../crates/heartwood/src/boolean/arrange.rs). Find everything the two boundaries have in common. Pairs of faces that may meet come from box trees. First each pair of surfaces is compared as a whole: are they the same? Then edges are put against faces, and each contact becomes a node with a number. Then faces are put against faces, and the curves between nodes become pieces.
2. [Split](../crates/heartwood/src/boolean/split.rs). Cut the faces along the pieces that run through them.
3. [Label](../crates/heartwood/src/boolean/label.rs). Say for each part whether it is inside, outside or on the other solid.
4. [Sew](../crates/heartwood/src/boolean/sew.rs). Join the parts that are kept, and merge neighbours that lie on one surface.

What makes this reliable is that no question is asked twice. Rounding errors do harm when one part of a program finds that a point is inside a face and another part finds that it is not. Here a contact is measured once, and every later step uses its number.

Two surfaces can also touch along a line without crossing, like a rod that lies on a table. The kernel makes no edge there, because neither solid is cut. So the edges of a result can depend on the order of the operations, although the solid is the same. Two curved surfaces that touch stay within the tolerance over a strip, and that strip is wider than the tolerance: for a rod of radius R it is √(8·R·1e-7) mm wide, which is 0.003 mm for a radius of 10 mm.

What makes it honest is the labels. A cut edge says on which side each of its neighbours lies, and most parts have several cut edges. So most labels are worked out more than once. If two answers differ, something was measured wrongly. The kernel then tries again with a tolerance that is ten times larger, ten times smaller and a hundred times larger, and after that it returns an error. It does not repair the result.

## Sweeps

A [sweep](../crates/heartwood/src/sweep/mod.rs) moves a flat profile and writes the solid that it passes through. It makes the faces, edges and vertices directly, without a boolean.

- An extrusion, a turn, and a pipe along lines and arcs have exact walls. A plane, cylinder, cone, sphere or torus is used wherever the wall is one, and a rational free-form surface everywhere else.
- Along a spline or a helix no surface of that kind is exact. There the [motion](../crates/heartwood/src/sweep/motion.rs) of the profile is replaced by polynomials of degree seven. What each of them leaves over is a polynomial too, and its control values bound the error for every point of its part of the wall. Pieces are split until that bound is below 1e-9 mm. The bound is for each piece, seen from the section where it starts.
- A sweep that runs into itself is refused. While every point of the profile moves away from the plane that an earlier section lies in, no later section can meet that one. That settles most of a sweep [in one step](../crates/heartwood/src/sweep/onward.rs). The rest is settled [wall by wall](../crates/heartwood/src/sweep/apart.rs), and what cannot be proved clear is refused too, with an error that says so.

## Drawings

A drawing shows a body as lines in a plane, each cut into visible and hidden parts. The module [`view`](../crates/heartwood/src/view/mod.rs) finds where curved faces turn away from the viewer, with formulas for simple surfaces and a proven search on free-form ones. Then it counts the faces in front of each line once, and carries this number along the line from crossing to crossing. A second count at the far end has to agree, otherwise the drawing is refused. [Note 19](research/19-drawings.md) has the reasons.

## Speed

- Faces far from the cut are never visited. The cost of a cut follows the size of the cut.
- Many tools are cut in one pass. Drilling 1,024 holes one after another would visit the plate 1,024 times.
- Work goes to other threads only when it takes longer than waking them.
- What was worked out about a face, such as its volume integral or its layout, stays with the face and is shared by all versions that have it.

## One tolerance

Two points closer than 1e-7 mm are the same point. Bodies have to lie within 10 km of the origin, because farther out the numbers of a computer are too coarse for that tolerance.

The edges of a file with few decimals lie farther off their faces than that. Each edge states how far, and everything within three times this gap touches the edge. Edges that the kernel makes are exact and have no gap. The [plan](plan.md#edges-that-are-off-their-faces) has the reasons and the rules.

## The same result everywhere

The same input gives the same bits on every machine and with any number of threads. The kernel uses its own functions for sine, cosine and the like, because those of the system differ in the last digit. An [automated check](../clippy.toml) keeps the others out.

## The checks

`check` looks at the structure of a body: loops close, every edge has its two uses, and corners lie on their curves and surfaces.

`audit` looks at the meaning. It picks points and works out whether they are inside with solid angles, straight from the surfaces and edges. The rest of the kernel does this with rays and face layouts. The two ways share no code, so a mistake in one shows in the other. Every random test uses both.
