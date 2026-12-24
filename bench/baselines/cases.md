# Baseline cases

This page describes the shapes and operations that every kernel in `bench/baselines` runs. It names no kernel, so a new one, Heartwood included, can implement the same cases from it.

Lengths are in millimetres. A box is written as its two opposite corners. A cylinder is written as base centre, axis, radius and height. `z` is the axis when none is given. Every tool that cuts right through a part sticks out by at least 1 mm on both sides.

## Counting faces, edges and vertices

Kernels disagree about closed faces. The counts below are for a kernel that puts one seam edge on a full cylinder and one vertex on a full circle, which is what OCCT does. In that convention a round through hole adds 1 face, 3 edges and 2 vertices to a part. A kernel without seams adds 1 face, 2 edges and 2 vertices, or 0 vertices if its circles have none.

Where the count depends on where the seam falls, the table says "varies".

## Timing rules

1. Time only the kernel operation. Build the inputs outside the timer, and build them again for each repeat.
2. Throw away the first call.
3. Repeat for at least 5 calls. An operation over 3 s gets 3 calls. An operation over 20 s gets one call, and that call is the first one.
4. Report the median and the minimum.
5. Record how many cores other programs were using during the repeats.

## Booleans

| Case | Operation | Exact volume | Faces | Edges | Vertices |
|---|---|---|---|---|---|
| C1 | Box (0,0,0) (100,60,20) minus cylinder (50,30,-5) r 10 h 30 | 120000 - 2000π = 113716.814693 | 7 | 15 | 10 |
| C2 | Box (0,0,0) (10,10,10) plus box (5,5,5) (15,15,15) | 1875 | 12 | 30 | 20 |
| C3 | Box (0,0,0) (20,20,10) plus box (20,5,0) (30,15,10) | 5000 | 12 | 26 | 16 |
| C3/unify | C3 with coplanar faces merged | 5000 | 10 | 24 | 16 |
| C4/N*n*/seq | Plate, holes cut one at a time | 500n² - 45πn² | 6 + n² | 12 + 3n² | 8 + 2n² |
| C4/N*n*/multi | Plate, all holes in one operation | same | same | same | same |
| C5 | C4/N32 minus cylinder (10,10,-1) r 1 h 7 | 367219.702559 | 1031 | 3087 | 2058 |
| C6/common | Cylinders r 5 h 30 on the x and y axes, centred on the origin, intersected | 16·5³/3 = 666.666667 | 4 | varies | varies |
| C6/fuse | The same two, united | 1500π - 2000/3 = 4045.722314 | varies | varies | varies |
| C7 | Cylinder (0,0,-20) r 5 h 40 plus cylinder (-20,0,0) along x, r 3 h 40 | 1360π - I₁ = 4003.195681 | varies | varies | varies |
| C8/sphere-box | Sphere at the origin r 10 minus box (0,0,0) (20,20,20) | 3500π/3 = 3665.191429 | 4 | varies | varies |
| C8/sphere+sphere | Spheres r 10 at (0,0,0) and (12,0,0), united | 8000π/3 - 832π/3 = 7506.312047 | 2 | varies | varies |
| C8/cone-cylinder | Cone, base r 10 at z 0, top r 4 at z 20, minus cylinder (-15,0,8) along x, r 2 h 30 | 1040π - I₂ = 3077.917420 | 4 | varies | varies |
| C8/torus-box | Torus R 10 r 3 about z minus box (0,0,-5) (20,20,5) | 135π² = 1332.396594 | 3 | varies | varies |
| C8/torus*cylinder | The same torus intersected with cylinder (10,0,-5) r 2 h 10 | I₃ = 70.943857 | varies | varies | varies |

The plate in C4 is a box (0,0,0) (10n,10n,5). Its holes are cylinders (10i+5, 10j+5, -1) r 3 h 7 for i and j from 0 to n-1, with j changing fastest. n is 4, 10 and 32.

Three volumes need an integral. `common.py` works them out with Gauss-Legendre quadrature.

- I₁ = ∫ 4 √(25-y²) √(9-y²) dy over -3 to 3 = 269.370327528
- I₂ = ∬ 2 √((10-0.3z)² - y²) dz dy over the disc y² + (z-8)² ≤ 4 = 189.338938840
- I₃ = ∬ 2 √(9 - (ρ-10)²) dA over the disc (x-10)² + y² ≤ 4, with ρ = √(x²+y²)

Areas with a closed form: C1 is 2(6000+2000+1200) - 200π + 400π. C2 is 1050. C3 is 2000. C6/common is 400. C6/fuse is 700π - 400. C9 at level L is 729·(2(20/9)^L + 4(8/9)^L). C12 is 7432.

## C9 Menger sponge

Start from the box (0,0,0) (27,27,27). For each axis in the order x, y, z, for each level l from 1 to L, let w = 27/3^l. Cut a square prism of side w along that axis from -1 to 28, with its lower corner at (3wi + w, 3wj + w) in the other two coordinates, for i and j from 0 to 3^(l-1) - 1. Skip a prism that lies inside a larger one: this is when, for some k below l-1, both ⌊i/3^k⌋ mod 3 and ⌊j/3^k⌋ mod 3 are 1.

That gives 3, 27 and 219 cuts for L = 1, 2 and 3. The volume is 19683·(20/27)^L: 14580, 10800 and 8000. Level 1 has 30 faces, 72 edges and 40 vertices once coplanar faces are merged. `seq` cuts one prism at a time and `multi` cuts all of them in one operation.

## C10 Tangent and coincident walls

The block is the box (0,0,0) (20,20,10).

| Case | Operation | Exact volume | What is hard |
|---|---|---|---|
| C10/tangent-hole | Block minus cylinder (5,10,-1) r 5 h 12 | 4000 - 250π = 3214.601837 | The hole touches the face x = 0 along a line, so the wall there has no thickness |
| C10/tangent-boss | Block plus cylinder (5,10,10) r 5 h 10 | 4000 + 250π = 4785.398163 | The foot of the boss touches the edge of the top face at one point |
| C10/cyl+cyl-tangent | Cylinders (0,0,0) and (10,0,0) r 5 h 10, united | 500π = 1570.796327 | They touch along a line only |
| C10/cyl-cyl-inner-tangent | Cylinder (0,0,0) r 5 h 10 minus cylinder (2,0,-1) r 3 h 12 | 160π = 502.654825 | They touch along a line from inside |
| C10/coincident-wall | Block with a blind hole (10,10,5) r 5 h 6, minus cylinder (10,10,-1) r 5 h 7 | 3214.601837 | The new wall continues the old one, and the two overlap from z 5 to 6 |
| C10/same-hole-again | Block with a through hole (10,10,-1) r 5 h 12, minus the same cylinder | 3214.601837 | Every tool wall lies on an existing wall |

## C11 Fillets and chamfer

The block is the box (0,0,0) (40,30,20).

- **C11/fillet-box12**: all 12 edges at radius 3. With a, b, c = 34, 24, 14 the volume is abc + 6(ab+bc+ca) + 9π(a+b+c) + 36π = 23340.849375. It has 26 faces, 48 edges and 24 vertices.
- **C11/bracket-fillet1**: an L profile in x and z with corners (0,0) (40,0) (40,8) (8,8) (8,40) (0,40), extruded 30 along y. The inner edge at (8,8) gets radius 6 and the outer edge at (0,0) gets radius 14. The volume is 30·(576 + 36(1-π/4) - 196(1-π/4)) = 16249.911184.
- **C11/bracket-fillet2**: the result of bracket-fillet1 with every edge in the plane y = 0 filleted at radius 2. That outline includes the two arcs from the first fillets. No closed form is given.
- **C11/chamfer-box12**: all 12 edges with a setback of 3 on both faces. The volume is 24000 - 18(a+b+c) - 162 = 22542, because at each corner the three chamfer planes meet in one point and remove ¾·3³. It has 18 faces if they do meet in one point.

## C12 Shell

The C11 block, hollowed inwards with a wall of 2 and the face z = 20 open. The volume is 24000 - 36·26·18 = 7152. It has 11 faces, 24 edges and 16 vertices.

## C13 Free-form slabs

A slab is a bicubic B-spline surface swept by (0,0,-20). Both parameters have the knots 0, 8, 16, 24, 32, 40 with multiplicities 4, 1, 1, 1, 1, 4. Control point (i, j) has x and y at the Greville abscissas i and j, which are 0, 8/3, 8, 16, 24, 32, 112/3 and 40, so x = u and y = v exactly. Its height is 10 + 6(r - 0.5), where r is the next `f64` from splitmix64 with seed 1, taken row by row with j fastest. The slab has volume 32000 whatever the heights are.

- **C13/slab-box**: slab 1 minus box (10,10,5) (30,30,40). The volume is 32000 - 2051.4710275.
- **C13/slab-slab** and **C13/slab+slab**: slab 1 minus, and plus, slab 2. Slab 2 uses seed 2 and is moved by (15,12,22). The overlap is 72.6232471.

Both overlaps come from `c13_volumes.py`. The heights are cubic along every line of the grid, so it integrates them exactly between the places where the slabs cross. The volumes that OCCT reports differ from these by 0.0008, 0.0026 and 0.025 in the order above.

## C14 Nearly flush faces

Box A is (0,0,0) (10,10,10). Box B is united with it, and both are turned by √2 radians about the axis (1,2,3) through the origin. d is 1e-9, 1e-7, 1e-5 and 1e-3.

- **gap**: B is (2,2,10+d) (8,8,16+d). The volume is 1216.
- **overlap**: B is (2,2,10-d) (8,8,16). The volume is 1216.
- **step**: B is (5,0,0) (15,10,10+d). The volume is 1500 + 100d.

A kernel may join the bodies when d is under its tolerance. The volume must still be right to about 36d for `gap` and `overlap` and 100d for `step`.

## C15 Tessellation

Mesh the C11 rounded block and the C11/bracket-fillet2 part with a chord tolerance of 0.01 and an angle tolerance of 0.5 radians. Report the triangle count and the volume of the mesh.

## C16 Queries

- **Mass properties**: the volume and the area of the C4/N32 plate and of the C11/bracket-fillet2 part.
- **Points**: 100000 points in the bounding box grown by 5% on each side, classified as in or out. Coordinates come from splitmix64 with seed 16, in the order x, y, z.
- **Rays**: one ray from each of those points, reporting all hits. The direction takes the next two `f64` values p and q after all the points: z = 2p - 1, angle 2πq.

The parts for points and rays are the C4/N10 plate and the C11/bracket-fillet2 part.

## C17 STEP

Write the C4/N32 plate to a STEP file and read it back, disk included.

## C18 Random pairs

500 pairs of primitives. For each pair, compute A∪B, A∩B and A-B. `pairs.json` holds the pairs, so a kernel can read them from there and skip the generator. The generator is here so that Rust can make the same ones.

### splitmix64

The state `s` is a 64-bit unsigned integer that starts at the seed. All arithmetic wraps.

```
next_u64:  s = s + 0x9E3779B97F4A7C15
           z = s
           z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
           z = (z ^ (z >> 27)) * 0x94D049BB133111EB
           return z ^ (z >> 31)
f64:       (next_u64 >> 11) * 2^-53
below(n):  next_u64 mod n
```

### One pair

Pair i, from 0 to 499, has its own generator with the seed 0x4845415254574F44 + i. Even i is a generic pair and odd i is a lattice pair. Solid A is drawn first, then solid B. The draws for one solid are in this order:

1. The kind: below(5) picks box, cylinder, sphere, cone, torus.
2. The sizes, from the table.
3. The rotation.
4. The offset t₀: three values, 6·f64 - 3 for generic and below(7) - 3 for lattice.

| Kind | Sizes | Generic | Lattice |
|---|---|---|---|
| box | x, y, z | 2 + 8·f64 each | 1 + below(6) each |
| cylinder | r, h | 1 + 3·f64, 2 + 8·f64 | 1 + below(3), 1 + below(6) |
| sphere | r | 1 + 4·f64 | 1 + below(4) |
| cone | r₁ at the base, r₂ at the top, h | 1 + 3·f64, r₁(0.2 + 0.6·f64), 2 + 8·f64 | 2 + below(3), 1 + below(r₁ - 1), 1 + below(6) |
| torus | R, r | 2 + 3·f64, R(0.2 + 0.5·f64) | 3 + below(3), 1 + below(2) |

In its own frame a box has one corner at the origin, a cylinder and a cone have their base centre there, and a sphere and a torus are centred there. Axes are along z.

A generic rotation draws a, b, c as f64 and uses the unit quaternion x = √(1-a) sin 2πb, y = √(1-a) cos 2πb, z = √a sin 2πc, w = √a cos 2πc.

A lattice rotation is entry below(24) of this list. Take the axis orders 012, 021, 102, 120, 201, 210. For each, take the sign masks 0 to 7, where bit k makes row k negative. Row r has its one non-zero value in column p[r]. Keep the matrices with determinant +1.

The final translation is t₀ - R·c, where c is ⌊size/2⌋ along each axis for a box, (0, 0, ⌊h/2⌋) for a cylinder or a cone, and zero otherwise. This moves the middle of the solid near the origin so that most pairs overlap. 173 of the 500 pairs have no overlap in volume. Some of those touch.

### Pass rule

A pair fails if any of these holds:

- An operation reports an error, crashes, or prints nothing for 30 s.
- The kernel's own validity check rejects a result.
- |vol A + vol B - vol(A∪B) - vol(A∩B)| is over 1e-5·(vol A + vol B).
- |vol A - vol(A∩B) - vol(A-B)| is over 1e-5·(vol A + vol B).
- vol(A∩B) is off the reference by more than 5e-3 of the smaller solid, or 1e-2 for a mesh kernel.

The last rule matters because a kernel that misses an intersection altogether passes the two identities: it returns both solids as the union and nothing as the intersection. The reference uses no solid kernel. `gen_pairs.py` lays an 800 x 800 grid of lines over one solid and adds up the exact interval each line spends inside both. For two tori it samples along the lines.

## C19 Distances

The least distance between two solids, with the points it is measured between. A turn is written as a point on its axis, the direction of the axis and an angle in radians. It comes after a move.

| Case | First solid | Second solid | Distance |
|---|---|---|---:|
| boxes | Box (0,0,0) (10,10,10) | Box (20,3,4) (30,13,14), turned about (25,8,9) (1,2,3) by 1 | 6.3478184640 |
| rods | Cylinder (0,0,0) r 2 h 20 | Cylinder (9,0,0) r 3 h 20, turned about (9,0,10) (1,0.2,0) by 0.8 | 3.8252260813 |
| rings | Torus R 10 r 3 | Torus R 8 r 2, moved to (3,2,9), turned about that point (1,0.3,0) by 0.4 | see below |
| cone-ring | Cone (0,0,0) r₁ 4 r₂ 1 h 9 | Torus R 8 r 2, moved to (14,2,9), turned about that point (1,0.3,0) by 1.1 | see below |
| plate10-pin | C4/N10 plate | Cylinder (45,45,-5) r 2.5 h 20, in one of the holes | 0.5 |
| plate10-plate10 | C4/N10 plate | The same, turned about (50,50,0) (0,0,1) by 0.3 and moved up by 7 | 2 |
| slab-ball | C13 slab 1 | Sphere (17,21,19) r 3 | see below |
| slab-ring | C13 slab 1 | Torus R 8 r 2, moved to (20,20,20), turned about that point (1,0.3,0) by 0.4 | see below |
| slab-slab | C13 slab 1 | C13 slab 2, moved by (5,3,26) | see below |
| random | The first solid of each generic pair of C18 | The second one, moved by (12,0,0) | |

Where the table gives no distance there is no formula, and the kernels are compared with each other. A distance is measured between two points that exist, so of two different answers the larger one is wrong.

C19/random is one time for all 250 pairs.

## C20 Assembly

1000 parts on a grid, 10 by 10 by 10. Part (i, j, k) stands at (10i, 10j, 4k), and (i + 2j + 3k) mod 3 says what it is:

| Kind | Part |
|---|---|
| 0 | Box (0,0,0) (10,10,3) minus cylinder (5,5,-1) r 2 h 5 |
| 1 | Cylinder (5,5,-1) r 2 h 5 |
| 2 | Cylinder (5,5,-2) r 1.9 h 6 |

Find all pairs that are less than 0.2 apart. A kernel without a call for that tests the boxes of all pairs first, which is not timed.

## C21 Sections and C22 splits

C21 finds the curves in which a plane cuts a solid. C22 cuts the solid in two along the plane. The volumes of the parts have to add up.

| Case | Solid | Point of the plane | Normal |
|---|---|---|---|
| block-hole | C1 | (50,30,10) | (0,0.1,1) |
| torus | Torus R 10 r 3 | (0,0,1) | (0.3,0.2,1) |
| plate32 | C4/N32 plate | (0,0,2.5) | (0,0,1) |
| plate32-across | C4/N32 plate | (160,160,2.5) | (1,0.3,0.2) |
| menger2 | C9/L2 | (13.5,13.5,13.5) | (1,1,1) |
| slab | C13 slab 1 | (20,20,0) | (1,0.3,0.1) |

## C23 Lofts

| Case | Operation | Exact volume |
|---|---|---|
| C23/ruled | Solid with straight walls between two regular hexagons square to z: corners at radius 10 at z 0, the first at angle 0, and corners at radius 6 at z 15, the first at angle 0.35 | 15/6·(A(0) + 4A(½) + A(1)), with A(t) the area of the polygon whose corners are that far between the two = 2498.860 |
| C23/smooth | Smooth solid through five circles about z with radii 10, 14, 8, 12, 10 at z 0, 10, 20, 30, 40 | depends on how the kernel runs through the sections |

## C24 Sweeps along a curve

The path is a cubic B-spline with the poles (-12,1,0), (-8,3,-1), (-3,-4,1), (1,2,4), (5,5,1), (9,0,-2), (12,3,0) and the knots 0, 1, 2, 3, 4, of multiplicity 4 at both ends. The section does not turn about the path (a rotation-minimising frame). Both profiles have their centroid on the path, so the volume is their area times its length.

| Case | Profile | Exact volume |
|---|---|---|
| C24/round | Circle of radius 1 | π·L |
| C24/bar | Rectangle 2 x 1.4, whose long side starts square to z | 2.8·L |

## C25 Springs and threads

| Case | Operation | Exact volume |
|---|---|---|
| C25/spring | Circle of radius 1 square to a helix about z of radius 10 and pitch 4, for 5 turns | 5π·√((20π)² + 4²) = 988.96 |
| C25/thread | Trapezoid (9,-0.8), (10,-0.3), (10,0.3), (9,0.8), given as (x, z), about z with pitch 2, for 10 turns | 20π·(0.6·9.5 + 0.5·(9 + ⅓)) = 651.36 |
