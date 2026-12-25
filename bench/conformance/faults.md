# What does not pass the suite, by the file at fault

`faults.py` writes this list from `results/heartwood.json`. There are 96 cases.
The whole input of each one, with its place in space, is in that file under its id.

| File | Cases | Outcome |
|---|---|---|
| `crates/heartwood/src/primitives.rs` | 29 | 29 panic |
| `crates/heartwood/src/intersect/surfaces.rs` | 13 | 1 wrong or unsound, 12 refused |
| `crates/heartwood/src/topo/chart.rs` | 3 | 3 wrong or unsound |
| `crates/heartwood/src/sweep/contact.rs` | 6 | 6 refused |
| `crates/heartwood-step/src/assembly.rs` | 23 | 23 refused |
| `crates/heartwood-step/src/solid.rs` | 22 | 16 wrong or unsound, 6 refused |

## crates/heartwood/src/primitives.rs

### All functions (29 cases)

A size of zero or below zero, or a tube wider than its ring, ends in a panic. The Rust functions return a body and no `Result`, so they have no other way to refuse.

Smallest input: `cylinder(&Frame::WORLD, 0.0, 1.0)`

* `invalid-constructions-86c5170384cc038f`: torus, major 1.5775116220424985, minor 3.155023244084997
* `invalid-constructions-3f88f109adb7f6ff`: torus, major 2.1278059018346958, minor 4.2556118036693915
* `invalid-constructions-601fa64a5e78237b`: torus, major 2.7679179773755447, minor 5.535835954751089
* `invalid-constructions-97b0bf42ceccb176`: torus, major 2.137764316321274, minor 4.275528632642548
* `invalid-sizes-7a6a5e43b33f5a28`: box of 2.2387996602875146 by -1.4177303420033363 by 5.415998648556466
* `invalid-sizes-854a2fd07f3d7251`: cylinder, height 5.32771804727447, radius -1.5319498216708318
* `invalid-sizes-f7d7dc5cd88c821c`: cylinder, height 0, radius 2.529617735981059
* `invalid-sizes-0674a045891e113c`: sphere, radius -4.931749170690505
* `invalid-sizes-487c55545a46a805`: cone, bottom 0, height 4.0077623199510795, top 0
* `invalid-sizes-105d3b9d3a593cc8`: box of 2.864780740560383 by 5.871190661929412 by -3.62811763560396
* `invalid-sizes-007e9df1a7bfb883`: cylinder, height 5.0713362776867905, radius 0
* `invalid-sizes-b29fc5839898bc55`: cylinder, height 0, radius 5.404515249492068
* `invalid-sizes-f910410941d4ebdc`: sphere, radius -3.7034531532553463
* `invalid-sizes-c08fbca9d341bb4c`: cone, bottom 0, height 4.8124749831094835, top 0
* `invalid-sizes-adbbb1ad92239b04`: box of 4.384779750873648 by 0 by 5.994569880985797
* `invalid-sizes-dcc9a9ca9cbb4fb2`: cylinder, height 5.439663592766882, radius 0
* `invalid-sizes-a41b5d55a1fbd322`: cylinder, height 0, radius 2.6107545062720834
* `invalid-sizes-9978f3a83c2c5d2e`: sphere, radius -1.1277666604340844
* `invalid-sizes-b25ccd48b795a670`: cone, bottom 0, height 2.1718176000862757, top 0
* `invalid-sizes-3787e923d4707dbb`: box of 2.225131198265201 by 0 by 2.8056903239087565
* `invalid-sizes-a722faf024d6454f`: cylinder, height 5.787575325288312, radius -4.64648070905955
* `invalid-sizes-31633f749c123774`: cylinder, height 0, radius 2.0337943140301853
* `invalid-sizes-76d6950078bc1e55`: sphere, radius 0
* `invalid-sizes-0a9ca3b1b330ce05`: cone, bottom 0, height 4.082260301578524, top 0
* `invalid-sizes-484624dced212269`: box of 4.328635047526681 by 0 by 2.2933142555232893
* `invalid-sizes-ca8a20e39dfd059b`: cylinder, height 2.874609155969919, radius 0
* `invalid-sizes-bbb6c4703fc5d95a`: cylinder, height 0, radius 3.1059372605809648
* `invalid-sizes-653786ac22928afe`: sphere, radius 0
* `invalid-sizes-7a52037ca7c613df`: cone, bottom 0, height 3.023843002550159, top 0

## crates/heartwood/src/intersect/surfaces.rs

### `ruled` with `Rulings` (12 cases)

Two cones with a common apex meet in rulings. On each ruling the equation has the roots 0 and 0, because both constant terms vanish, so `b * b - a * c` is zero everywhere and has no change of sign. The function gives no curve and the apex twice. The labels then contradict each other, which is why the boolean refuses. The rulings are where `a` is zero. With the second apex 1e-8 higher there is no curve either, with 1e-7 there is one or none, and from 1e-6 on the answer is right.

Smallest input: `cone(f, 0, 5 tan 0.5, 5)` in the origin along z, and the same one leaning by 0.22 about its apex. Half angles of 0.4 and 0.7 with a lean of 0.5 fail as well.

* `sectors-sharing-apex-3c3aeebf9718d58e`: half angles 0.5 and 0.5, lean 0.25, apex at [3.2542742013475774, -1.7963133058429124, -1.626798024996985]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-e2207707d02697c6`: half angles 0.4 and 0.7, lean 0.5, apex at [0.6273238578111098, -3.6801230807578325, -4.896346579895299]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-f7d6143c0394bd73`: half angles 1 and 0.6, lean 0.7, apex at [-4.569276533163339, 4.118440070381949, -2.786782500346068]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-b81dcf690beabf0a`: half angles 1.2 and 1, lean 0.7, apex at [-3.3390579320136817, -3.6235852069803065, -0.49888721897841215]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-c6bb40b0d65b78bf`: half angles 0.5 and 0.5, lean 0.5, apex at [2.9661893929555454, -2.184506708625368, 3.162234163507545]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-f352a9ebbd80a05b`: half angles 0.4 and 0.7, lean 0.7, apex at [4.734492465586172, -2.413625437512711, -0.027762444457046342]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-ebff774ea655fb5a`: half angles 1 and 0.6, lean 1, apex at [0.001897214144435111, 1.7793340225666476, -3.433045875528137]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-f42d31acb016cb6c`: half angles 1.2 and 1, lean 1.2, apex at [-0.3930011088739649, 4.317553066221141, 4.400896981929538]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-a58f03e87e99142e`: half angles 0.5 and 0.5, lean 0.75, apex at [1.8855786033058948, 4.985190178298023, -0.0931342652793079]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-426c5064df48e093`: half angles 0.4 and 0.7, lean 0.9, apex at [2.6178740226464203, 2.313256266548912, 1.9621964236328928]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-b90d6601875f8b47`: half angles 1 and 0.6, lean 1.3, apex at [3.370071432186675, -0.39325548947028466, 1.0218598007819368]. Says: failed: contradictory evidence about face 0 of the first body
* `sectors-sharing-apex-cc230d3c9d542f20`: half angles 1.2 and 1, lean 1.7, apex at [-1.7558906417098221, 1.5434466038341323, 0.3440133915575476]. Says: failed: contradictory evidence about face 0 of the first body

### `cylinder_cylinder`, then `trace` in `intersect/branches.rs` (1 case)

Two crossing cylinders whose radii differ by more than 0.2 and at most 1 times `TOL`. Below that range they are cut in two ellipses, above it in two loops, and both are right. Between them the tracer joins the loops in two points, although they pass each other 3e-4 mm apart, and gives four arcs. One of these is 5.8e-3 longer than its mirror images. The volume is wrong by up to 6e-3 and `check` and `audit` find nothing, but `Mass::error` says 1e-3 to 1e-2. Away from the origin 79 of 200 pairs in random directions fail with a difference of 3e-8, and 65 of 200 with 1e-7. In the origin none does, so rounding decides. The mesh of such a union with an angle of 0.02 took more than 45 s, and once its volume was half of the right one.

Smallest input: `f = Frame::from_z((-0.8139993921669708, -2.429201055396807, -2.1976366406640553), (-0.7175568317259043, 0.3747958395613925, -0.5870607054563889))`, a cylinder of radius 2.00000003 about `f.z` and one of radius 2 about `f.x`, both 10 long and centred.

* `rods-a-hair-apart-b495133249d617c3`: cylinder, height 10, radius 2.0000001; cylinder, height 10.000000199999999, radius 2. Says: B3 |a∪b| + |a∩b| − |a| − |b| = 3.568e-3; volume off by 3.568e-3 of 3.018e-4 mm³ allowed

## crates/heartwood/src/topo/chart.rs

### `regions`, and `torus_face` in `mass.rs` (3 cases)

A circle that touches the axis, turned by less than a whole turn, gives a ring whose tube reaches the axis. Its two boundary circles run through the point on the axis, where the angle about the axis means nothing. `regions` puts the two loops into two groups, so `check` refuses a right body. For half a turn `mass` gives half of the volume as well. Turned in space, such a ring can pass the check with a volume that is off by 3e-3 to 2e-2 mm³. A circle 1e-9 off the axis works for every angle. I expect the fault where both files ask for the angle of a point, but did not step through it.

Smallest input: Radius 1 about (1, 0), turned by π/2 (the check fails), by π (the check fails and the volume is 4.93 in place of 9.87) and by 3π/2 (right in the origin, not when turned).

* `tangent-to-axis-85b0289eb88fa73f`: circle of radius 1.4192891085604868 about (1.4192891085604868, 0), turned by 1.5707963267948966. Says: B0 a; volume off by 3.097e-3 of 3.502e-3 mm³ allowed; area off by 4.882e-3 of 3.254e-5 mm² allowed
* `tangent-to-axis-cb0284aa689a3c06`: circle of radius 3.3569528444442156 about (3.3569528444442156, 0), turned by 3.141592653589793. Says: B0 a; volume off by -1.914e-2 of 3.763e-3 mm³ allowed
* `tangent-to-axis-c3ce32ef108aea44`: circle of radius 1.1507099512900953 about (1.1507099512900953, 0), turned by 4.71238898038469. Says: B0 a; volume off by -4.807e-3 of 3.517e-3 mm³ allowed

## crates/heartwood/src/sweep/contact.rs

### `check` with `touch` (6 cases)

A hole that touches the outline in one point is refused as if it crossed it. The solid is sound: along that line two walls meet and four faces. A block with the same hole cut by a boolean gives it, with the right volume. A gap of 1.1e-7 is taken.

Smallest input: A square from (0, 0) to (8, 8) and a circle of radius 2 about (2, 4).

* `touching-curved-profiles-aac09ee1f9c24e1d`: square from (0, 0) to (8.268929022943361, 8.268929022943361), circle of radius 2.0672322557358402 about (2.0672322557358402, 4.1344645114716805), 7.494611997186602 high. Says: making an operand: invalid: segment 3 of wire 0 runs into segment 0 of wire 1
* `touching-curved-profiles-b019e9b48b4516ed`: square from (0, 0) to (8.017637159512132, 8.017637159512132), circle of radius 2.004409289878033 about (2.004409289878033, 4.008818579756066), 5.042651949358106 high. Says: making an operand: invalid: segment 3 of wire 0 runs into segment 0 of wire 1
* `touching-curved-profiles-e7f6d78a612d71b1`: square from (0, 0) to (17.39139412966428, 17.39139412966428), circle of radius 4.34784853241607 about (4.34784853241607, 8.69569706483214), 3.407003497028164 high. Says: making an operand: invalid: segment 3 of wire 0 runs into segment 0 of wire 1
* `touching-curved-profiles-43818557efcfd159`: square from (1.3460273210722937, 0) to (17.49835517393982, 16.152327852867526), circle of radius 4.038081963216881 about (5.384109284289175, 8.076163926433763), turned by 6.283185307179586. Says: making an operand: invalid: segment 3 of wire 0 runs into segment 0 of wire 1
* `touching-curved-profiles-e4e8e16fb50f1581`: square from (0, 0) to (10.079502925537227, 10.079502925537227), circle of radius 2.5198757313843068 about (2.5198757313843068, 5.0397514627686135), 6.901633898289067 high. Says: making an operand: invalid: segment 3 of wire 0 runs into segment 0 of wire 1
* `touching-curved-profiles-f01df5a83f836b79`: square from (0, 0) to (19.43922029494447, 19.43922029494447), circle of radius 4.859805073736117 about (4.859805073736117, 9.719610147472235), 4.592435326940111 high. Says: making an operand: invalid: segment 3 of wire 0 runs into segment 0 of wire 1

## crates/heartwood-step/src/assembly.rs

### The list of kinds that are not read (21 cases)

`TESSELLATED_SOLID` is not read. The suite asks for a solid with flat faces from a file that has only the triangles of a prism.

Smallest input: Any file of `step/read-tessellated-ap242`. Each has one upright prism on a regular polygon of 3 to 8 corners.

* `step-tessellated-47053efde7cc850d`
* `step-tessellated-240d6769a3dddf07`
* `step-tessellated-5cdece9be0930b84`
* `step-tessellated-64bbaed8434b16b2`
* `step-tessellated-5daa974b278b4392`
* `step-tessellated-2061ae100039dd59`
* `step-tessellated-2dcf507ae3edbefb`
* `step-tessellated-80dea04497bc271b`
* `step-tessellated-1c6a7c3cc5e805c5`
* `step-tessellated-491707ffda4c68ea`
* `step-tessellated-b47ac4e60961acd7`
* `step-tessellated-27b00c679d14b75a`
* `step-tessellated-f27288f3d42a07f8`
* `step-tessellated-676ad8162b1e6876`
* `step-tessellated-afdcf5e1b4606a39`
* `step-tessellated-0b817bd55d2735ec`
* `step-tessellated-1752a09795e2c145`
* `step-tessellated-3787beb977aa4a04`
* `step-tessellated-b4b7ba818d63d316`
* `step-tessellated-5c0670f9586195e6`
* `step-nist-521a271867ce2368`: `ap242/nist_ftc_08_asme1_ap242-e1-tg.stp`

### The function that asks for "a representation" (1 case)

`SHAPE_REPRESENTATION_WITH_PARAMETERS` is a kind of `SHAPE_REPRESENTATION` and is not known as one.

* `step-nist-8c6dd7112abb12f2`: `ap242/nist_ctc_05_asme1_ap242-e1.stp`. Says: failed: expected a representation but found SHAPE_REPRESENTATION_WITH_PARAMETERS

### The solids in no representation (1 case)

The file names no representation for its two solids, so the reader assumes the units of the first context and warns. The solids are read. The adapter counts the warning as a refusal, because the units are a guess.

* `step-nist-4c2326f19ebfb030`: `ap203/nist_ctc_04_asme1_rd.stp`. Says: failed: 2 solids are in no representation, so its units are not known; those of the first one are assumed

## crates/heartwood-step/src/solid.rs

### `settle_face` with `too_far` (5 cases)

An edge of the file lies farther than `MAX_GAP` (0.01 mm) from the surface of its face, because the file has few digits. The others in this list repair such an edge by cutting the two surfaces again.

* `step-nist-ed3e28bbfa2a9bdd`: `ap203-pmi/nist_ctc_02_asme1_ap203.stp`. Says: failed: solid #380 was left out: this edge lies 0.010 mm away from the surface of its face
* `step-nist-f4a014a69543532f`: `ap203/nist_ctc_02_asme1_rc.stp`. Says: failed: solid #20700 was left out: this edge lies 0.028 mm away from the surface of its face
* `step-nist-85dffaceafcfbb7f`: `ap242/nist_ctc_04_asme1_ap242-e1.stp`. Says: failed: solid #17366 was left out: this edge lies 0.051 mm away from the surface of its face
* `step-nist-f57dc5ebb8c0539a`: `ap242/nist_ftc_07_asme1_ap242-e2.stp`. Says: failed: solid #13272 was left out: this edge lies 0.032 mm away from the surface of its face
* `step-nist-929023a20ca7bd13`: `ap242/nist_ftc_11_asme1_ap242-e2.stp`. Says: failed: solid #1299 was left out: this edge lies 0.012 mm away from the surface of its face

### `finish` with `judge` (16 cases)

The solid is given out with an edge up to 6e-4 mm off its face, or a vertex off the end of its edge. The reader checks with the width of the worst gap and is content, but the kernel's `check` at 1e-7 is not, and an edge has no tolerance of its own that could say so. Cutting the two surfaces again would put the edge on both. The gaps are in the files: OpenCASCADE finds them 4e-6 to 7e-6 mm wide in the free-form wall of the suite too.

* `fixture-slab-read-9348a489e59025c8`: `slab-with-spline-top.stp` of the suite. Says: B22 read: ; edge 4 is 6.2e-6 off face 1; 1 checker issues, 0 allowed
* `step-nist-340c3e24e32fe4c4`: `ap203-pmi/nist_ctc_01_asme1_ap203.stp`. Says: Q2 edge 127 is 3.8e-4 off face 19; 1 checker issues, 0 allowed
* `step-nist-33db9c42986be45a`: `ap203-pmi/nist_ctc_03_asme1_ap203.stp`. Says: Q2 edge 88 is 4.6e-6 off face 8; 1 checker issues, 0 allowed
* `step-nist-06332686eb8050d0`: `ap203-pmi/nist_ctc_05_asme1_ap203.stp`. Says: Q2 edge 85 is 2.4e-4 off face 10; 1 checker issues, 0 allowed
* `step-nist-6a5e20922f2546f9`: `ap203/nist_ctc_01_asme1_rd.stp`. Says: Q2 edge 127 is 3.8e-4 off face 19; 1 checker issues, 0 allowed
* `step-nist-142dd325c6ba7ca2`: `ap203/nist_ctc_03_asme1_rc.stp`. Says: Q2 edge 88 is 4.6e-6 off face 8; 1 checker issues, 0 allowed
* `step-nist-566c61cea38d278d`: `ap203/nist_ctc_05_asme1_rd.stp`. Says: Q2 a vertex is 3.5e-3 off the end of edge 98; 1 checker issues, 0 allowed
* `step-nist-f687fa81520fec68`: `ap203/nist_ftc_07_asme1_rd.stp`. Says: Q2 edge 148 is 8.7e-6 off face 56; 1 checker issues, 0 allowed
* `step-nist-73748c262f5a4032`: `ap203/nist_ftc_08_asme1_rc.stp`. Says: Q2 edge 539 is 5.6e-6 off face 114; 1 checker issues, 0 allowed
* `step-nist-89609bd25df7d312`: `ap203/nist_ftc_10_asme1_rb.stp`. Says: Q2 edge 280 is 6.2e-5 off face 94; 1 checker issues, 0 allowed
* `step-nist-711211a84687c35e`: `ap242/nist_ctc_01_asme1_ap242-e1.stp`. Says: Q2 edge 86 is 1.5e-4 off face 9; 1 checker issues, 0 allowed
* `step-nist-264596b9e39e0c88`: `ap242/nist_ctc_02_asme1_ap242-e2.stp`. Says: Q2 edge 165 is 3.7e-4 off face 11; 1 checker issues, 0 allowed
* `step-nist-072b06aa2f173c2f`: `ap242/nist_ftc_06_asme1_ap242-e2.stp`. Says: Q2 edge 4 is 6.4e-7 off face 1; 1 checker issues, 0 allowed
* `step-nist-0866b1245a77b73e`: `ap242/nist_ftc_10_asme1_ap242-e2.stp`. Says: Q2 edge 74 is 3.0e-4 off face 13; 1 checker issues, 0 allowed
* `step-nist-cbfc2ece3a8c5289`: `ap242/nist_stc_08_asme1_ap242-e3.stp`. Says: Q2 edge 391 is 1.2e-5 off face 61; 1 checker issues, 0 allowed
* `step-nist-0d71dc2f20d8aa0d`: `ap242/nist_stc_10_asme1_ap242-e2.stp`. Says: Q2 edge 47 is 5.8e-4 off face 1; 1 checker issues, 0 allowed

### `finish` (1 case)

A face whose loops and normal do not fit. I did not find out whether the file or the reader is wrong.

* `step-nist-53c0c2454cdccaca`: `ap242/nist_stc_07_asme1_ap242-e3.stp`. Says: failed: solid #210 was left out: the loops of this face and its normal contradict each other
