# Baseline cases

This page describes the shapes and operations that every kernel in `bench/baselines` runs. It names no kernel, so a new one can join from it.

`make_cases.py` writes all of them to [cases.json](cases.json), and every runner reads that file. So no two kernels can disagree about a size or a name. The last section says how to read it.

Lengths are in millimetres. A box is written as its two opposite corners. A cylinder is written as base centre, axis, radius and height. `z` is the axis when none is given. Every tool that cuts right through a part sticks out by at least 1 mm on both sides.

## Counting faces, edges and vertices

Kernels disagree about closed faces. The counts below are for a kernel that puts one seam edge on a full cylinder and one vertex on a full circle, which is what OCCT does. In that convention a round through hole adds 1 face, 3 edges and 2 vertices to a part. A kernel without seams adds 1 face, 2 edges and 2 vertices, or 0 vertices if its circles have none. A kernel that joins faces of one plane has fewer: C3 then has 10 faces, 24 edges and 16 vertices.

Where the count depends on where the seam falls, the table says "varies".

## Timing rules

1. Time only the kernel operation. Build the inputs outside the timer, and build them again for each repeat, so that nothing that a kernel remembers from the last run helps it.
2. Throw away the first call.
3. Repeat for at least 5 calls and 1.5 s. An operation over 3 s gets 3 calls. An operation over 20 s gets one call, and that call is the first one.
4. Record the least and the median, both of the time on the wall and of the processor time of all threads of the process.
5. Freeing the inputs and the result does not count. Neither does what only the runner needs, such as finding an edge by a point.
6. Record how many cores other programs kept busy during the repeats.

Memory is measured in a new process for each case, which first runs one small boolean. Three numbers count:

- The peak is how much the process grows at the most while the operation runs for the first time. The system says so. The gaps in the heap are filled before, so that nothing hides in them.
- The second number is what each further result adds to the heap while the solids that it came from are still there. A kernel whose results share faces with them needs little here.
- The third is what a result takes once those solids are gone. Each result gets operands of its own, which are dropped right after the operation. It is left out where making the operands and the result takes more than 6 s.

The last two are averages over 100 results, or as many as fit into 6 s but at least 10, and fewer only where 10 would take more than 30 s. A kernel needs no part in any of the three.

## Booleans

| Case | Operation | Exact volume | Faces | Edges | Vertices |
|---|---|---|---|---|---|
| C1 | Box (0,0,0) (100,60,20) minus cylinder (50,30,-5) r 10 h 30 | 120000 - 2000π = 113716.814693 | 7 | 15 | 10 |
| C2 | Box (0,0,0) (10,10,10) plus box (5,5,5) (15,15,15) | 1875 | 12 | 30 | 20 |
| C3 | Box (0,0,0) (20,20,10) plus box (20,5,0) (30,15,10) | 5000 | 12 | 26 | 16 |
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
- **C11/bracket-fillet1**: an L profile in x and z with corners (0,0) (40,0) (40,8) (8,8) (8,40) (0,40), extruded 30 along y. The inner edge at (8,8) gets radius 6 and then the outer edge at (0,0) gets radius 14. The volume is 30·(576 + 36(1-π/4) - 196(1-π/4)) = 16249.911184.
- **C11/bracket-fillet2**: the result of bracket-fillet1 with every edge in the plane y = 0 filleted at radius 2. That outline includes the two arcs from the first fillets. At depth t below the face the outline has moved in by d = 2 - √(4-(2-t)²), and its area is A - Ld + 4d², where L = 120 + 10π is its length and the 4 counts its sharp corners. Integrated from 0 to 2 that takes away 126.908693, which leaves 16123.002491.
- **C11/chamfer-box12**: all 12 edges with a setback of 3 on both faces. The volume is 24000 - 18(a+b+c) - 162 = 22542, because at each corner the three chamfer planes meet in one point and remove ¾·3³. It has 18 faces if they do meet in one point. A kernel may also put a small flat triangle at each corner. That gives 22524 and 26 faces, and counts as right.

## C12 Shell

The C11 block, hollowed inwards with a wall of 2 and the face z = 20 open. The volume is 24000 - 36·26·18 = 7152. It has 11 faces, 24 edges and 16 vertices.

## C13 Free-form slabs

A slab is a bicubic B-spline surface swept by (0,0,-20). Both parameters have the knots 0, 8, 16, 24, 32, 40 with multiplicities 4, 1, 1, 1, 1, 4. Control point (i, j) has x and y at the Greville abscissas i and j, which are 0, 8/3, 8, 16, 24, 32, 112/3 and 40, so x = u and y = v exactly. Its height is 10 + 6(r - 0.5), where r is the next `f64` from splitmix64 with seed 1, taken row by row with j fastest. The slab has volume 32000 whatever the heights are.

- **C13/slab-box**: slab 1 minus box (10,10,5) (30,30,40). The volume is 32000 - 2051.4710275.
- **C13/slab-slab** and **C13/slab+slab**: slab 1 minus, and plus, slab 2. Slab 2 uses seed 2 and is moved by (15,12,22). The overlap is 72.6232471662.
- **C13/slab\*slab**: what the two have in common.

Both overlaps come from `slab_overlaps` in `common.py`. The heights are cubic along every line of the grid, so it integrates them exactly between the places where the slabs cross. Halving its steps moves the second one by less than 1e-8.

## C14 Nearly flush faces

Box A is (0,0,0) (10,10,10). Box B is united with it, and both are turned by √2 radians about the axis (1,2,3) through the origin. d is 1e-9, 1e-7, 1e-5 and 1e-3, and the names say so: `C14/gap/1e-9`.

- **gap**: B is (2,2,10+d) (8,8,16+d). The volume is 1216.
- **overlap**: B is (2,2,10-d) (8,8,16). The volume is 1216.
- **step**: B is (5,0,0) (15,10,10+d). The volume is 1500 + 100d.

A kernel may join the bodies when d is under its tolerance. For d up to 1e-5 the volume must be right to about 36d for `gap` and `overlap` and 100d for `step`.

## C15 Tessellation

Mesh a part with a chord tolerance of 0.01 and an angle tolerance of 0.5 radians. Report the number of triangles and the volume of the mesh. The parts are the C4/N32 plate, the ball of C8/sphere-box and the ring of C8/torus-box after their cuts, slab 1 of C13, the rounded block of C11/fillet-box12 and the bracket of C11/bracket-fillet2. The first three need nothing but primitives and a boolean, so every kernel can make them.

## C16 Queries

- **C16/mass**: the volume of the C4/N32 plate and of the bracket.
- **C16/points**: 100000 points in the bounding box grown by 5% on each side, classified as in or out. Coordinates come from splitmix64 with seed 16, in the order x, y, z.
- **C16/rays**: one ray from each of those points, reporting all hits. The direction takes the next two `f64` values p and q after all the points: z = 2p - 1, angle 2πq.

The parts for points and rays are the C4/N10 plate, the ring of C15 with the box (-13,-13,-3) (13,13,3), and the bracket. Formulas give the right numbers without a kernel: 54187 points inside the plate, 24839 inside the ring, and 151471 hits on the plate.

## C17 STEP

- **C17/export**: write the C4/N32 plate to a STEP file, disk included.
- **C17/import**: read back the file that the same kernel wrote.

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

### Time

Each of the three operations runs once without counting and then five times, always on new solids. Its time is the least of the five. The table shows the median over all operations of all pairs, the time from which the slowest 1% start, and the slowest.

### Pass rule

A pair is refused if an operation reports an error, crashes, or gives no answer in time. It is rejected if the kernel gives a result and says itself that it is no good: its own validity check turns the result down, it lists places that it could not work out, or it fell back to a mesh and lost the exact faces. Otherwise, the pair is wrong if any of these holds:

- |vol A + vol B - vol(A∪B) - vol(A∩B)| is over 1e-5·(vol A + vol B).
- |vol A - vol(A∩B) - vol(A-B)| is over 1e-5·(vol A + vol B).
- vol(A∩B) is off the reference by more than 5e-3 of the smaller solid, or 1e-2 for a mesh kernel.

A kernel that measures its own exact results with a mesh gets 1e-2 in each of these rules. `measures_to` in `kernels.json` says which ones do.

The last rule matters because a kernel that misses an intersection altogether passes the two identities: it returns both solids as the union and nothing as the intersection. The reference uses no solid kernel. `gen_pairs.py` lays an 800 x 800 grid of lines over one solid and adds up the exact interval each line spends inside both. For two tori it samples along the lines.

## C19 Distances

The least distance between two solids. A turn is written as a point on its axis, the direction of the axis and an angle in radians. It comes after a move.

| Case | First solid | Second solid | Distance |
|---|---|---|---:|
| boxes | Box (0,0,0) (10,10,10) | Box (20,3,4) (30,13,14), turned about (25,8,9) (1,2,3) by 1 | 6.3478184640 |
| rods | Cylinder (0,0,0) r 2 h 20 | Cylinder (9,0,0) r 3 h 20, turned about (9,0,10) (1,0.2,0) by 0.8 | 3.8252260813 |
| rings | Torus R 10 r 3 | Torus R 8 r 2, moved to (3,2,9), turned about that point (1,0.3,0) by 0.4 | 1.24632819 |
| cone-ring | Cone (0,0,0) r₁ 4 r₂ 1 h 9 | Torus R 8 r 2, moved to (14,2,9), turned about that point (1,0.3,0) by 1.1 | 2.99933518 |
| slab-ball | C13 slab 1 | Sphere (17,21,19) r 3 | 6.37800833 |
| slab-ring | C13 slab 1 | Torus R 8 r 2, moved to (20,20,20), turned about that point (1,0.3,0) by 0.4 | 4.87140401 |
| slab-slab | C13 slab 1 | C13 slab 2, moved by (5,3,26) | 2.81082101 |
| plate10-pin | C4/N10 plate | Cylinder (45,45,-5) r 2.5 h 20, in one of the holes | 0.5 |
| plate10-plate10 | C4/N10 plate | The same, turned about (50,50,0) (0,0,1) by 0.3 and moved up by 7 | 2 |
| random | The first solid of each generic pair of C18 | The second one, moved by (12,0,0) | |

There is no formula for the five with a ring or a slab. OpenCASCADE and Heartwood agree on the numbers here. A distance is measured between two points that exist, so of two different answers the larger one is wrong.

Each case also has a form that ends in `/again`: the same question about the same solids for the second time. A kernel may remember what it found out about them, and here that is allowed to help. C19/random is one time for all 250 pairs, and its number is the sum of the distances. No formula gives that sum. Heartwood and springrep, which share no code, agree on 15 digits of it, so theirs is taken as the right one.

## C20 Assembly

1000 parts on a grid, 10 by 10 by 10. Part (i, j, k) stands at (10i, 10j, 4k), and (i + 2j + 3k) mod 3 says what it is:

| Kind | Part |
|---|---|
| 0 | Box (0,0,0) (10,10,3) minus cylinder (5,5,-1) r 2 h 5 |
| 1 | Cylinder (5,5,-1) r 2 h 5 |
| 2 | Cylinder (5,5,-2) r 1.9 h 6 |

Find all pairs that are less than 0.2 apart. There are 864. A kernel without a call for that tests the boxes of all pairs first, which is not timed.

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

The area of the cut is (6000 - 100π)√1.01 for block-hole and 102400 - 9216π for plate32. The other four come from `common.py`, which adds up the triangles and hexagons in which the plane cuts each cube of the sponge, uses the closed form of a strip of a circle for the holes of the plate, and integrates over rings for the torus and over y for the slab. OpenCASCADE returns the curves and no face. Its runner makes faces of them after the clock has stopped, to check their area.

## C23 A history of features

The base is the box (0,0,0) (200,100,20). Feature k stands at x = 10(k mod 20) + 5 and y = 10⌊k/20⌋ + 5. Its kind is k mod 4:

| k mod 4 | Feature | Change of the volume |
|---|---|---|
| 0 | Minus cylinder (x,y,-1) r 3 h 22, a through hole | -180π |
| 1 | Plus cylinder (x,y,20) r 3 h 5, a boss that touches the top | +45π |
| 2 | Minus box (x-3,y-3,12) (x+3,y+3,21), a pocket | -288 |
| 3 | Minus cone (x,y,14) r 1 at its base and 5 at the top, h 8, a countersink | -42π |

- **C23/H*n*/build**: the first n features one after another, for n = 50, 100 and 200.
- **C23/H*n*/change**: feature 4 gets the radius 3.5. No kernel here keeps a history, so a program has to run the changed feature and all that follow it again, on the body as it was after feature 3. That body is not part of the time.

## C24 An assembly

The part is the C4/N4 plate with its 16 holes. Copy k of 1000 stands at x = 60(k mod 10), y = 60(⌊k/10⌋ mod 10), z = 20⌊k/100⌋ and is turned by 0.1k radians about z.

- **C24/place**: make the 1000 placed copies.
- **C24/mass**: add up the volumes of 1000 copies that nobody has asked for their volume before. A kernel whose copies share one solid may measure that solid once, as a move does not change a volume.

## C25 Free-form parts that were moved

A field is what lies between a flat floor and the free-form surface of C13 with the same seed, with all heights 10 higher. Field 1 stands on z = -10. Field 2 hangs upside down over it: its frame has the origin (15,52,31), the x axis (1,0,0) and the z axis (0,0,-1). Then everything is turned by √2 radians about the axis (1,2,3) and moved by (120,-80,45), so that no number is a round one.

- **C25/field-box**: field 1 minus the box (10,10,5) (30,30,40), moved with it. The box takes 2051.4710275.
- **C25/field-field** and **C25/field+field**: field 1 minus, and plus, field 2. The overlap is 14.5727786833.

## C26 Stacks of boxes

All boxes are united in one operation. They touch and never overlap, so a kernel that is told this may glue them.

- **C26/grid*n***: n³ cubes of 10 that share whole faces, for n = 3, 6 and 10. The volume is 1000n³. They come with x fastest and z slowest.
- **C26/grid7x4x4**: the same with 7, 4 and 4 cubes along x, y and z. It is the smallest stack that Heartwood could not join before 24 December 2026.
- **C26/wall*n***: a wall of n rows of n bricks of 20 x 10 x 8, for n = 6 and 20. Every second row stands 10 further along x, so faces share only a part. The volume is 1600n².

## C27 STEP files with rounded numbers

Many programs write 5 or 6 decimals, and then faces, edges and corners no longer meet exactly. `make_steps.py` made four files with OpenCASCADE and rounded the points in them. They are in `steps/`, so every kernel reads the same ones.

- **bracket**: the L of C11 without fillets, with the holes (25,15,-1) r 4 h 10 along z and (-1,15,28) r 5 h 10 along x. The volume is 17280 - 328π.
- **wavy**: a field as in C25 with seed 3, standing on z = 0, with the holes (12,12,-1) r 3 h 40 along z and (-1,25,6) r 3 h 42 along x.

Both are turned by 0.7 radians about the axis (3,1,2) and moved by (31.4159,-27.1828,14.1421).

- **C27/read/PART-DIGITS**: read the file.
- **C27/cut/PART-DIGITS**: cut one more hole into the part that was read, at (33,8,-1) r 3 h 10 in the bracket and at (28,12,-1) r 3 h 40 in the wavy part, before the turn. Reading is not part of the time.

The volume may be off by 1e-5, as rounding moves the faces.

## C28 Two free-form surfaces

Libraries for splines have no solids, so here the work is only to find the curves in which two surfaces of C13 meet. It starts from the control points. The first surface has seed 1.

- **C28/crossing**: the second has seed 2 and is moved by (15,12,2). These are the curves that C13/slab-slab needs.
- **C28/roof**: the second has seed 2 and hangs upside down at (15,52,21), as in C25.

The number to compare is the length of all curves together, measured along the points that a kernel returns. Its reference follows the zeros of the difference of the two heights in steps of 0.04, which is good to 1e-5. A kernel may cut a curve into pieces.

## How to read cases.json

`groups` has lists of solids by name. A solid has a `kind`, its place `at` with the axes `x` and `z` where they are not those of the world, and its sizes. `prism` has an outline in x and y, `slab` is a slab of C13 and `field` one of C25, both with the heights of the control points, first index along x.

`cases` has the cases. `make` names the groups whose solids the case starts from. They get the numbers 0, 1, 2 and so on, and the result of each step gets the next number. The steps in `before` are not timed, those in `timed` are. A step is a name with its arguments:

| Step | Meaning |
|---|---|
| `["cut", a, b]`, `["union", a, b]`, `["common", a, b]` | One boolean |
| `["chain", a, [["cut", b], ["union", c]]]` | Several, each on the result of the one before |
| `["cut_all", a, [from, to]]`, `["union_all", [from, to]]` | One operation on many solids; `to` is not among them |
| `["fillet", a, points, r]`, `["chamfer", a, points, d]`, `["shell", a, points, t]` | The points name edges, and open faces for the shell |
| `["move_all", a, places]` | A copy of a at each place |
| `["volume", a]`, `["volume_all", [from, to]]` | Volumes |
| `["mesh", a, chord, angle]` | Triangles |
| `["points", a, {...}]`, `["rays", a, {...}]` | The questions of C16: the seed, how many, and the box |
| `["distance", a, b]`, `["distance_all", [from, to], [from, to]]` | The least distance; the sum of it over pairs of solids |
| `["clashes", [from, to], d]` | How many pairs are less than d apart |
| `["section", a, point, normal]`, `["split", a, point, normal]` | The cut of a plane, and the two parts on both sides of it |
| `["save", a]`, `["load"]`, `["load", file]` | STEP |
| `["cross", surface, surface]` | The curves of C28. A `sheet` is a surface with the heights of its control points |

`volume` is the right volume, `tol` says how far off the result may be as a fraction, `also` lists other volumes that are right, and `inside`, `hits`, `curves` and `close` are the right counts. `large` marks the cases that also run on 2 and 4 threads. `touching` says that solids only touch, with whole `faces` or `parts` of them.
