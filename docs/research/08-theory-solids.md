# The theory of solids and their boundaries

Research note 08, December 2026. It says what a solid is, when a set of faces is the boundary of one, how faces are paired at an edge, which loops belong to one face, and what a boolean has to decide. The table of laws near the end needs no other kernel, and a random test can be built on it.

A kernel stores faces and edges, but its users think of matter in space. Every operation is right or wrong as a statement about sets of points, so the kernel needs to know which set its faces stand for. Without that, `check` can only compare the data with itself, and a wrong solid with tidy data looks right.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood, though much of it is surely known in other words. "Standard" is textbook material. "Measured" says what was run.

## What a solid is

[Requicha 1980](https://doi.org/10.1145/356827.356833) asks for six properties. A solid is rigid. It is three-dimensional everywhere, with no loose parts. It is finite. It stays a solid when it is moved and when booleans are applied. It can be described with finitely many numbers. Its boundary decides what is inside. He proposes the sets that have these properties and calls them **r-sets**: bounded, closed, regular and semianalytic.

- **Regular** means that the set is the closure of its own interior. This excludes loose faces, loose edges and single points.
- **Semianalytic** means that near every point of space the set is a finite combination of conditions "this analytic function is positive" and "this one is zero". This excludes boundaries that wiggle infinitely often.

An r-set may have several separate lumps, and it may touch itself along an edge or at a point. Semianalytic is the condition that makes a finite description possible, because of four facts.

1. The closure and the interior of a semianalytic set are semianalytic ([Bierstone and Milman 1988](http://www.numdam.org/item/PMIHES_1988__67__5_0/), corollary 2.8).
2. A bounded semianalytic set has finitely many connected parts, and each is semianalytic (the same, corollary 2.7).
3. It can be cut into finitely many curved triangles that fit together (Łojasiewicz 1964, second hand).
4. Near each of its points it looks like a cone over a drawing on a small sphere around that point ([Valette 2025](https://arxiv.org/abs/2507.23622), theorem 3.4.1, for a slightly larger class).

Fact 4 is why the neighbourhood of a point is a finite thing. Around an inner point of an edge it is a circle divided into sectors, and every argument with sectors rests on that.

Planes, cylinders, cones, balls and rings are given by polynomials, and a NURBS patch is the image of a box under a quotient of polynomials. So all our exact solids are semialgebraic, a smaller class than semianalytic. **The stored body is not quite such a solid.** A free-form section curve is an approximation, so the faces beside it do not meet exactly. The statements below hold for the exact solid that a body stands for. What holds for the stored body needs one more step, and [note 09](09-theory-tolerances.md) takes it.

## The algebra of solids

The ordinary intersection of two solids can be a loose face. The **regularized** operations avoid this: do the ordinary operation, then take the closure of the interior. Requicha states that the regular subsets of a space form a Boolean algebra under them. Here is a proof that also shows how a test of the laws has to be read.

**Theorem 1 (standard, proof ours).** Any law that holds for the ordinary set operations and the complement within a space W holds exactly for regular closed sets under the regularized operations.

*Proof.* Let N be the points of W that lie on no boundary of the sets in the law. The boundary of a closed set is closed and has no interior, and finitely many such sets together have none either, so N is open and dense. A point of N has a neighbourhood that lies wholly inside or wholly outside each set. On it the regularized operations give the same answer as the ordinary ones. So the two sides X and Y of the law agree on N. Both are regular, so X is the closure of its interior. The interior of X is open, so its part in N is dense in it, and X is the closure of that part. That part lies in Y, and Y is closed, so X lies in Y. In the same way Y lies in X. ∎

The proof needs no general position, no manifold boundary and no connected solids. It also says what is not promised. The laws are equalities of sets of points, and they say nothing about faces and edges.

The complement of a bounded solid is not bounded, so a complement is not a solid here. A block W that contains everything takes its place, and W − A stands for "not A".

## What the boundary looks like

Let X be an r-set, with its boundary cut into faces whose normals point out of X.

**The boundary is two-dimensional everywhere (standard).** Suppose that near some boundary point the boundary were only curves and points. Taking these out of a ball leaves the ball connected, so the rest of it is all inside or all outside. If all inside, the closure fills the ball, and the point is not on the boundary. If all outside, the point is not in the closure of the interior. Neither can be.

**Sheets alternate around a line (standard).** Take a line in the boundary and an inner point of it. Walk around that point on a small circle square to the line. Call each crossing with the boundary a **sheet**. A face whose border runs along the line gives one sheet, and a face that contains the line in its inside gives two. Each sheet changes the side, and after one turn the side is the first one again. So the number of sheets is even, and they alternate: from outside to inside, then from inside to outside. With 2k sheets there are k wedges of material and k wedges of space.

**The boundary decides the inside.** For a boundary with the topology of a sphere this is the theorem of Jordan and Brouwer. In general the number of parts of the complement is one more than the number of independent closed surfaces in the boundary (Alexander duality, standard). A solid whose boundary consists of three separate closed surfaces cuts space into four parts.

The **winding number** of a set of faces about a point is the sum of their solid angles divided by 4π. It is harmonic away from the faces and jumps by one across a face ([Jacobson, Kavan and Sorkine-Hornung 2013](https://doi.org/10.1145/2461912.2461916)). For a closed boundary it is a whole number. [Note 13](13-theory-measures.md) says how to compute it.

## When a set of faces is the boundary of a solid

A checker has to answer this question. Requicha lists seven conditions for boundaries made of triangles, and calls the two that compare edges with edges and faces with faces "computationally unpleasant". [Mäntylä 1986](https://doi.org/10.1145/7529.7530) allows contacts as well, as long as the surface touches itself and does not cross itself. Neither list excludes a shell that points the wrong way, or a lump inside a lump. The following list is complete.

**Theorem 2, the four conditions (ours).** Take finitely many faces, each a piece of one of our surfaces with a chosen normal. Suppose that they satisfy the following.

1. **Closed.** Every edge has two uses, in opposite directions.
2. **Each face is a region.** Its loops bound one connected region of finite size on its surface, to the left of each loop, and they do not cross.
3. **Embedded.** No two faces share a piece of surface. At all but finitely many points of every line where sheets meet, in an edge or inside a face, the sheets alternate.
4. **Each shell faces the right way.** For every shell there is one point just outside one of its faces about which the whole boundary has winding number zero.

Then the points with winding number one, together with their limits, form an r-set, and its boundary is the union of the faces with their normals pointing outwards. Conversely, the boundary of every r-set whose faces lie on our surfaces satisfies all four, if the faces at each edge are paired by material as described below.

*Proof.* By condition 1 the winding number is a whole number away from the faces, and constant on every part of the complement. Crossing a face against its normal raises it by one. For a place on a face, let c be the number just outside.

Walk around a line where sheets meet. Each sheet changes the number by one, and by condition 3 up and down alternate. So the numbers are c, c + 1, c, c + 1 and so on, and the number just outside is the same c for every sheet at that line. A line of contact inside a face therefore does not change c along the face, and finitely many points cannot separate a face. So c is constant on each face. Two faces that share an edge have the same c for the same reason, so c is constant on each shell. By condition 4 it is zero on every shell.

Every part of the complement borders on some face, because lines and points alone do not separate space. So the number is 0 or 1 everywhere. The set U where it is 1 is open, and it is bounded because the number is zero far away. The closure of an open set is regular. Every point inside a face has points with number 1 on one side and points with number 0 on the other, so it is on the boundary of the closure of U. There are no other boundary points, since away from the faces the number is constant.

For the converse, the winding number of a boundary with outward normals is 1 inside and 0 outside, which gives condition 4. The alternation of sheets gives condition 3, and the pairing by material gives condition 1. Condition 2 is the choice of the faces. ∎

What this means for a checker:

- **Condition 4 is one test for each shell, and no random sample.** With conditions 1 to 3 in place, one certain answer for each shell is a proof.
- **Condition 3 is the expensive one, and nothing else replaces it.** Two cubes that overlap satisfy conditions 1 and 2, and condition 4 as well if the test point of each cube lies outside the other.
- **A contact needs no edge.** A ball that touches a plate, a rod that lies on it and a cone on its tip all satisfy condition 3. A rule that forbids every common point of two faces would refuse these solids.
- **The sum of the oriented areas tests condition 1 alone.** The integral of the normal over a closed surface is zero, and by Stokes it is a sum over the edges, in which the two uses cancel. So it is zero for every closed body, right or wrong. It can only find gaps between a face and its own edges.

[Zhou, Grinspun, Zorin and Jacobson 2016](https://doi.org/10.1145/2897824.2925901) use a weaker class as the input of their booleans, meshes whose winding number is constant on each part of the complement. Overlapping lumps are allowed there.

## Two uses at an edge, and the choice of pairs

[Hoffmann, Hopcroft and Karasick 1987](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Hoffmann-IEEE-1989-Robust_set_operations_on_polyhedral_solids.pdf) name three ways to store a boundary. The surface may have to be a manifold in space, which booleans do not preserve. The structure may be a manifold while different parts of it lie at one place in space. Or an edge may have more than two faces. They choose the third, because the second needs much care to keep such parts apart. Heartwood uses the second, as Mäntylä's modeller does.

**Every r-set can be stored with two uses for each edge (ours).** Give each wedge of material at an edge its own copy of the edge, used by the two sheets that bound the wedge. The two uses run in opposite directions. *Proof.* Let e run along the edge, and measure angles around it, so that r(φ) points away from the edge at the angle φ and t(φ) points to growing angles. Then t × e = r. Let the material lie between the angles a and b. The sheet at a has the outward normal −t(a), and the one at b has t(b). A face lies to the left of its use, which means that normal × direction points into the face. So the use at a runs along −e and the one at b along e. ∎

What cannot be stored is a contact without an edge. The set of points is right, but nothing in the structure says that the contact is there.

**There is a choice.** With 2k sheets, a set of pairs is good if the pairs can be pulled apart by an arbitrarily small movement without crossing ([Rossignac and Cardoze 1999](https://doi.org/10.1145/304012.304016)). This is so exactly when no two pairs cross on the circle around the edge. There are 2 such sets for 2 wedges, 5 for 3 and 14 for 4 (the Catalan numbers). The paper picks the set that needs the fewest copies of vertices. It also shows that the best choice for each vertex alone need not be the best for the whole body.

Two of the choices depend on the solid alone (ours):

- **By material:** a pair bounds one wedge of material. This is the boundary that one gets by shrinking the solid a little. Two cubes that share an edge are two shells.
- **By space:** a pair bounds one wedge of empty space. This is the boundary that one gets by growing the solid a little. The same two cubes are one shell.

**The complement exchanges the two.** So a body that is subtracted, and with it turned inside out, changes from one to the other, unless its pairs are made again. This is the one place where a kernel that copies untouched parts goes wrong. Measured: let A be the block with its corner at (3, 2, 4) and sides (1, 2, 1), and B the one with its corner at (4, 0, 4) and sides (1, 2, 2). They touch along an edge. Then W − (A ∪ B) had 3 shells and (W − A) − B had 2.

## When the structure depends only on the solid

If the same solid is to have the same faces and edges, whatever the order of the operations, the structure must be a function of the set of points. A coarsest structure exists. [Requicha and Voelcker 1985](https://doi.org/10.1109/PROC.1985.13108) use maximal faces, which are as large as they can be while the neighbourhood of their inner points stays the same. [Nef polyhedra](https://doc.cgal.org/latest/Nef_3/index.html) take this as their definition of a face. Rossignac and O'Connor give a simplification for a more general structure, with a proof that equal sets get equal results (stated by Rossignac 1996, the proof was not read).

**The coarsest form of a body (ours).** The structure is a function of the solid if these four rules hold.

1. Two faces that meet at an edge, lie on one surface and face the same way are one face, whenever nothing else ends at that edge.
2. Two edges that meet at a vertex and lie on one curve are one edge, whenever nothing else ends at that vertex.
3. Uses at a line are paired by material.
4. At a vertex where a face has several corners, each loop turns so that it encloses one corner of the face.

This is **not proved in full**, and one gap is known. A contact without an edge may separate two pieces of a face in one body and not be recorded in another. Measured: 1,931 pairs of equal solids that came from different orders had different counts of faces, edges, vertices, loops or shells. After both were brought to the coarsest form, 1,905 had equal counts. Four of the other 26 were opened, and each had such a contact.

A kernel may want to keep more edges, because someone put them there and refers to them. Then the structure depends on the history, and two bodies have to be compared in their coarsest form.

## Faces, and the formula of Euler and Poincaré

A face here is a connected region of finite size on one surface, given by its loops. A whole ball and a whole ring have no loop at all, and the side of a rod has two ring edges and no edge along it. So the usual formula, which counts faces as discs, does not apply. The Euler number with compact support does, because it adds up over parts that do not overlap.

**The formula for our faces (ours).** Let V′ count the cones of faces at the vertices, which can be more than the vertices, since two cones may share one. Let E′ count the edges that are not rings. Let L be the number of loops of a face, and g = 1 for a face that contains a handle of its ring and 0 otherwise. With S shells and G handles in all,

    V′ − E′ + Σ (2 − 2g − L) = 2 (S − G).

*Proof.* Glue the faces along the paired uses. The result is a closed surface with S parts and G handles, whose Euler number is 2 (S − G). A vertex counts 1, an open edge −1, a ring edge 0, and the open inside of a face with genus g and L loops counts 2 − 2g − L. ∎

Three examples: a whole ball gives 2 = 2 (1 − 0), a whole ring 0 = 2 (1 − 1), and a rod 0 for its side and 1 for each lid, which is 2 = 2 (1 − 0).

**The formula finds no fault in a closed body.** The proof uses condition 1 alone, so the formula holds for every closed body with some whole number G. It is a way to compute G, and it is no check.

**Turns add up to zero (standard homology).** On a plane or a ball every closed loop bounds something. On a cylinder and a ring it need not: one loop that goes once around a cylinder bounds no region of finite size. If a set of loops bounds a region, its turns add up to zero, counted with signs. On a cylinder these are the turns around the axis. On a ring there are two sums, around the axis and around the tube, and both must be zero. On a cone a single loop may go round, because the tip closes the region. The condition is necessary and does not suffice for a face, but it costs only one addition for each piece of a loop. Measured: it caught 4 of 4 faces on rings whose loops had been grouped wrongly, and it refused nothing right in 1,689 triples of solids.

## Which loops belong to one face

A cut leaves loops on a surface, and the kernel has to find out which of them bound the same region.

Take a plane, a cylinder, a cone or a ball, and cover it with **columns**: parallel lines, rulings, or meridians. Call the direction along a column "up". All columns start at the **low end**. It is a point at infinity on a plane and a cylinder, the tip of a cone, and the south pole of a ball. With both ends added the surface is a sphere, and the low end is one point P of it.

Follow a column up from P to the first place where it meets a loop. If the face lies above that place, call the loop an **end**. If the face lies below, call the loop **open**. Loops that touch are pulled apart a little in thought, so that each one is simple and no two meet.

**Theorem 3 (ours).**

1. Whether a loop is an end does not depend on the column.
2. Each region has exactly one end, or it contains P and has none.
3. In any column, an open loop belongs to the same region as the boundary directly below its lowest place there. If there is nothing below, the region contains P.

*Proof.* (1) A simple loop cuts the sphere into two parts, and one of them holds P. Below the first place where a column meets the loop, the column lies in the part with P. The face lies along the loop on one side only, so it is in the part with P or in the other one, and this does not depend on the column.

(2) Let R be a region. What is left of the sphere without R falls into discs, one for each loop of R. If P is not in R, it lies in exactly one of these discs. The loop of that disc separates R from P, so it is an end. For every other loop of R, P and R are on the same side, so it is open. If P is in R, this holds for all loops of R.

(3) The face lies directly below the lowest place of an open loop. The stretch of the column from there down to the next boundary, or to P, crosses no boundary, so it is all in one region. ∎

So each open loop gives one correct **link**, to the loop below it or to P. **But the links can run in a circle.** Loop X can lie above loop Y in one column, and Y above X in another. Two holes that hook around each other do this, such as a slot in the shape of a C and a bar that reaches into its opening. Each links to the other, neither links to the rim, and the face falls apart.

**Theorem 4, the walk down one column (ours).** Treat each loop i as follows. Pick a column that meets it, and start with the loop at = i. If "at" is an end, stop. Otherwise link it to what lies directly below its lowest place in this column. If the link joined two groups, or reached P, stop. If both were in one group already, let "at" be the loop below, and go on down **the same column**. When all loops have been treated, two loops are in one group exactly when they bound the same region.

*Proof.* Each step goes to a lower place of a column that has finitely many, so the walk stops. All links are correct by Theorem 3, so each group lies in one region.

Suppose that some group at the end has m loops, holds no end, and is not linked to P. The walk for each of its loops visited only loops of this group, because it goes on only to a loop in the same group. So it did not stop at an end, and it did not stop at P. It stopped because a link joined two groups. This happened once for each of the m loops, and each time the joined group became part of this one. But m loops are joined into one group by m − 1 such links and no more. So every group holds an end or is linked to P.

By Theorem 3 a region has one end, or contains P and has none. Two groups of one region would need two ends, or an end beside P, and all loops linked to P are in one group. So each region has exactly one group. ∎

The cost is one column for each loop and one more look for each step of a walk.

*Measured in Python for this note:* 6,278 random faces on planes, cylinders and cones, and 2,666 faces with holes made of hooked walks. The walk was always right, and every region had one end. Without the walk one of the hooked faces was wrong. In the kernel, a plate of 12 × 7 × 1 less a C-shaped slot and a bar came back with two faces for its bottom, of area 84 and −21.5. Its volume, 62.5, was right, and `check` passed it. Of 100 random plates whose links run in a circle, 100 were wrong before the walk was added, and none after.

Texts on polygons avoid the circle in another way. They look to the left from the leftmost corner of each hole, so a link always leads farther left (de Berg and others, chapter 2, from memory). On a cylinder this fails, because loops can climb around it like a staircase, and "farther left" runs in a circle too.

**On a ring** a column is a circle and has no low end. There the regions come from cells (standard). Take a column at every place where a loop turns back or has a corner. Between two neighbouring columns the face falls into cells, each between two neighbouring boundaries. Two cells on both sides of a column are connected exactly when the open stretches that they have on it overlap in more than what edges along the column cover. The regions are the connected groups of cells. This works on every surface, and it needs one column just before and one just after each such place.

## What a boolean has to decide

Requicha and Voelcker base booleans on neighbourhoods. The neighbourhood of a point in A ∩ B is the regularized intersection of its neighbourhoods in A and in B, and the same holds for the other operations. A point is on the boundary of the result when the combined neighbourhood is neither full nor empty.

**One rule gives the whole table (standard).** A point inside a face of A is inside B, outside B, on a face of B with the same normal, or on one with the opposite normal. Let k be 1 where the result has material and 0 where it has none. The face is kept, turned or dropped as k just behind it minus k just in front of it is 1, −1 or 0.

**One test is enough for a whole fragment (standard).** Cut the boundary of A wherever it meets the boundary of B, and take a connected fragment with no point of B's boundary inside. The inside and the outside of B are both open and together cover the fragment, and a connected set is not the union of two separate open parts. So the fragment is wholly inside or wholly outside. The label carries over an edge of A to the next fragment if the edge is not on B's boundary.

The argument needs three things: all crossings were found, the tested point is not on B's boundary, and B is the boundary of a solid. It does **not** need the surfaces to cross at an angle. A contact without crossing means only that both sides of the contact have the same label. This is why [decision 10](../plan.md#decisions) may leave such contacts out.

**Contradictions are a complete test that the labels fit together, and no test that they are right (ours).** Labels are a function on the fragments with known differences across the cuts. Such a function exists exactly when the differences add up to zero around every closed path. If a whole crossing is missed on both faces, nothing contradicts anything. [Note 09](09-theory-tolerances.md) shows the same from the side of volumes.

[Smith 2009](https://www.cl.cam.ac.uk/techreports/UCAM-CL-TR-766.html) goes another way for flat faces. He derives all counts from a few signs and never compares them, and proves in four theorems that the output is closed, even if the coordinates were random. The price is slivers of no thickness at coincident faces. We know of no such theorem for curved faces.

**What a tolerance leaves of this.** [Peters and others 2004](https://arxiv.org/abs/math/0402446) show that for a connected closed surface there is a band around it such that certain approximations within the band can be bent into it. The paper does not say how wide the band is, and an edge or a thin wall makes it narrow. So a kernel with a tolerance can promise at most that its result is the exact result of inputs that were moved by no more than the tolerance. And a contact is not small sideways: a ball of radius R that pokes through a plane by t makes a circle of radius √(2Rt). For R = 1000 and t = 1e-7 that is 0.014, or 140,000 times the tolerance. A crossing that counts as a contact leaves out a lens that is at most the tolerance thick, and up to √(8 R tol) = 0.028 wide.

## A table of laws for a random test

By Theorem 1 these 23 laws hold exactly for all solids A, B and C, with no exception for coincident faces or contacts. W is a block that contains A, B and C with room to spare, and ∅ is the empty body.

| # | Law | What it exercises |
|---|---|---|
| 1 | A ∪ B = B ∪ A | order of the operands |
| 2 | A ∩ B = B ∩ A | order of the operands |
| 3 | (A ∪ B) ∪ C = A ∪ (B ∪ C) | order of three |
| 4 | (A ∩ B) ∩ C = A ∩ (B ∩ C) | order of three |
| 5 | A ∪ A = A | all faces coincide, same side |
| 6 | A ∩ A = A | all faces coincide, same side |
| 7 | A − A = ∅ | all faces coincide, opposite sides |
| 8 | A ∪ (A ∩ B) = A | a part goes back where it came from |
| 9 | A ∩ (A ∪ B) = A | a part is cut out of the whole |
| 10 | A ∩ (B ∪ C) = (A ∩ B) ∪ (A ∩ C) | two pieces that share faces |
| 11 | A ∪ (B ∩ C) = (A ∪ B) ∩ (A ∪ C) | two wholes that share faces |
| 12 | A − B = A ∩ (W − B) | difference against intersection |
| 13 | W − (W − A) = A | a body turned inside out twice |
| 14 | W − (A ∪ B) = (W − A) ∩ (W − B) | voids that meet |
| 15 | W − (A ∩ B) = (W − A) ∪ (W − B) | voids that fill each other |
| 16 | W − (A ∪ B) = (W − A) − B | one cut against two |
| 17 | (A − B) − C = A − (B ∪ C) | one cut against two, such as hooked holes |
| 18 | (A − B) − C = (A − C) − B | order of two cuts |
| 19 | A − (A − B) = A ∩ B | the part that a cut takes |
| 20 | (A − B) ∪ (A ∩ B) = A | cut apart and joined again |
| 21 | (A − B) ∩ B = ∅ | contact from both sides of one surface |
| 22 | (A − B) ∪ B = A ∪ B | a peg in its own hole |
| 23 | (A ∪ B) − B = A − B | a part joined and taken away |

How to run them so that they find faults:

- **Compare random points first.** Each side is an expression, so the formulas of A, B and C say which points are inside. That is the truth, and it judges both sides. Leave out points closer to a surface than about 1e-4.
- **Then compare volume and area.** Equal volumes alone are weak evidence. The plate with the C-shaped slot had the right volume, and note 09 proves that no identity between volumes finds a wrong label.
- **Run `check` on both sides, and the audit on a part of them.**
- **Do not compare counts of faces or edges,** unless both sides are in the coarsest form.
- **Draw small whole numbers for sizes and places.** Then faces coincide and bodies touch. Free positions almost never give a contact, and they avoid corners in special places, such as on the equator of a ring.
- **Run each triple in place and turned by a random angle.** Several faults needed the rounding of a turned model. The law "turning both operands turns the result" belongs into the same test.
- **Use bodies that are already composed for A, B and C in some of the runs.**
- **Count a refusal as a refusal.** It is no broken law, but its share should fall with time.

*Measured on 24 December 2026, on a busy laptop, on commit a18b09d:* 3,000 triples of blocks, rods, cones, balls, rings and triangular prisms with whole sizes broke a law at a random point 198 times, and 2,500 turned triples 22 times. With trial repairs the numbers were 2 and 2. A triple took about 25 ms, so 1,000 triples take 25 seconds on one thread.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| `check` | It tests conditions 1, 2 and 4 fully: two opposite uses, turns that add up to zero, no face that runs to an open end, no edge longer than its period, no loops of one face that cross, and one winding number for each shell. It says that condition 3 is not among them. | Theorem 2 |
| A second, slower function | It adds condition 3, an intersection of the body with itself. | Theorem 2 |
| `closure` in the audit | It is described as a test for gaps between faces and their edges, and never as a proof. | oriented areas |
| `on_shell` in the audit | The point beside a face must not lie on another shell. | condition 4 |
| `covers` in the audit | At a corner whose two directions into the face nearly cancel it gives no answer, and the caller goes on to the next place. | The sign of a sum that is almost zero is noise. A right solid with a corner of no angle was refused. |
| `wedges` | New uses at a line are paired by material, sorted by angle and then by curvature. Two sheets that cannot be told apart are a refusal. | pairing by material |
| `map_fin`, `merge_faces` | Old pairs are kept only while the body keeps its side. Where a body is turned inside out, or an edge gets more than two faces, the uses are paired again. | the complement exchanges the pairings |
| `Chart::groups` | When a link stays within its group, the walk goes on down the same column. | Theorem 4 |
| `torus_links` | Regions on a ring come from cells on both sides of each turning place. | cells on a ring |
| `split` | When a face has one region, that region owns all edges of the face. | Theorem 3, with one region there is nothing to decide |
| `Body::face_bbox`, `Chart::side_by_gap` | A box may be too large and never too small. A point that cannot be decided is taken into the box. On a ring the side comes from a column that is clear of all edges, not from a step of no length. | "Outside" is the answer that does harm: a cut is then missed without an error. |
| `states`, `by_point`, `Around` | A label holds for a whole fragment only if all crossings were found. A point on the boundary of the other body is no witness. | one test for a fragment |
| `Op::keeps`, `decide` | Kept, turned or dropped by the difference of k behind and in front. | the rule for the table |
| `cast` | The sum of signed crossings is 0 or 1. Any other sum is no answer. | Theorem 2 |
| `reaches_out`, `prism` | A solid is bounded and right side out, and infinity is outside. A primitive that is given a clockwise outline turns it round. | bounded r-sets |
| The random tests | The 23 laws, in place and turned, judged by points. | Theorem 1 |

## Ideas beyond the literature

**A coarsest form that people can use.** A function `simplify` that brings a body to the four rules would give three things: equality of two solids without a boolean, a hash that does not depend on the history, and names that survive a change in the order of steps. Contacts without an edge have to be found first. *To refute it:* mark all contacts in the 26 pairs whose counts still differed, and compare again. If one pair still differs, the four rules are not enough.

**A proof for each result, at the price of the cut.** Condition 3 looks like an intersection of everything with everything. After a boolean it is much less. Two faces that both come from A were embedded in A, and the same holds for B, so only pairs of one face from A and one from B are new, and only near the cut. The second look must not use the same boxes or the same test for the side, or it misses the same crossing. *To refute it:* run it on a rod that enters a ring whose box is too small. If the wrong result passes, the second look is not independent.

**Questions with three answers.** Many questions have one harmful wrong answer. If "do not know" were possible everywhere and counted as the harmless side, a box would take the point in, a search would visit the face, and a label would refuse. *To refute it:* let the test for the side of a point give three answers, and count in the 9,000 results of the benchmark's digest how often the third one comes. If more than one face in a thousand gets a larger box, the idea costs too much.

**Pair by space before an outward offset.** Pairing by material is the boundary of the solid shrunk a little, and pairing by space that of the solid grown a little. So an inward offset should start from the first and an outward one from the second. With the wrong one the moved faces cross at a self-touching edge at once. This is a guess. *To refute it:* offset two cubes that share an edge outwards by 0.1 from both pairings. If the one by material needs no extra cut, nothing is gained.

**Shrink a failure with the laws.** When a law breaks, both sides are trees of operations. Replace a part of a tree by an equal, smaller one, keep the change if the law still breaks, and go on. The result is a small failing model, found without any knowledge of geometry. *To refute it:* run it on two failures that were shrunk by hand. If it stops at larger models, it is not worth keeping.

## Sources

Read in full:

- A. Requicha, ["Representations for rigid solids: theory, methods, and systems"](https://doi.org/10.1145/356827.356833), Computing Surveys 12(4), 1980
- A. Requicha, H. Voelcker, ["Boolean operations in solid modeling: boundary evaluation and merging algorithms"](https://doi.org/10.1109/PROC.1985.13108), Proceedings of the IEEE 73(1), 1985
- M. Mäntylä, ["Boolean operations of 2-manifolds through vertex neighborhood classification"](https://doi.org/10.1145/7529.7530), Transactions on Graphics 5(1), 1986
- C. Hoffmann, J. Hopcroft, M. Karasick, ["Robust set operations on polyhedral solids"](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Hoffmann-IEEE-1989-Robust_set_operations_on_polyhedral_solids.pdf), 1989, read as Purdue report 87-723
- J. Rossignac, D. Cardoze, ["Matchmaker: manifold BReps for non-manifold r-sets"](https://doi.org/10.1145/304012.304016), Solid Modeling 1999, read as Georgia Tech report GIT-GVU-99-020
- J. Rossignac, "Specification, representation, and construction of non-manifold geometric structures", SIGGRAPH course 29, 1996. It reports the results of Rossignac and O'Connor on geometric complexes, whose paper was not found.
- Q. Zhou, E. Grinspun, D. Zorin, A. Jacobson, ["Mesh arrangements for solid geometry"](https://doi.org/10.1145/2897824.2925901), SIGGRAPH 2016
- T. Peters and others, ["Computational topology for regular closed sets"](https://arxiv.org/abs/math/0402446), 2004
- C. Hoffmann, J. Rossignac, ["A road map to solid modeling"](https://doi.org/10.1109/2945.489381), 1996

Read in part:

- E. Bierstone, P. Milman, ["Semianalytic and subanalytic sets"](http://www.numdam.org/item/PMIHES_1988__67__5_0/), Publications mathématiques de l'IHÉS 67, 1988, section 2
- G. Valette, ["On subanalytic geometry"](https://arxiv.org/abs/2507.23622), 2025, the statements of chapter 3
- A. Jacobson, L. Kavan, O. Sorkine-Hornung, ["Robust inside-outside segmentation using generalized winding numbers"](https://doi.org/10.1145/2461912.2461916), SIGGRAPH 2013, sections 1 to 4
- J. Smith, ["Towards robust inexact geometric computation"](https://www.cl.cam.ac.uk/techreports/UCAM-CL-TR-766.html), Cambridge report 766, 2009, chapter 4 with its four proofs
- The CGAL manual, [3D boolean operations on Nef polyhedra](https://doc.cgal.org/latest/Nef_3/index.html), the definitions
- N. Patrikalakis, T. Maekawa, [MIT course 2.158J](https://ocw.mit.edu/courses/2-158j-computational-geometry-spring-2003/), lecture 14, on boundary representations

Only the abstract was read, and nothing here rests on it: A. Guéziec, G. Taubin, F. Lazarus, W. Horn, ["Cutting and stitching"](https://doi.org/10.1109/2945.928166), 2001. Łojasiewicz 1964 is quoted through Bierstone and Milman and through Valette.
