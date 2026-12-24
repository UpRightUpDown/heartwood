# The theory of structures, threads and names

Research note 15, December 2026. It says how fast operations on a large body can be, what it costs to keep old versions, when threads leave a result unchanged, and what an operation has to report so that a name survives a rebuild. [Note 06](06-performance.md) has the machine side of the same questions.

People change large bodies in small steps. They drill one hole into a part with 100,000 faces, look at a preview, undo it, and change a number at the start. If each step costs as much as the whole body, the program is slow for the parts where speed matters most. And if a handle or a name moves to another face without a word, the next feature lands in the wrong place, and no check of the solid can see it.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood. n is the number of faces of the larger body, m that of the smaller one, and c the number of faces that change. Logarithms are to base 2.

## How to state a bound for a kernel

A bound in n alone says little, because a small hole in a large body changes almost nothing. A useful bound counts the input, the output and the change.

- **Work** W is the number of steps on one thread. **Span** D is the number of steps with as many threads as one likes.
- With p threads a computation takes at most W/p + D steps ([Brent 1974](https://doi.org/10.1145/321812.321815), not read, quoted by every parallel paper below).
- **Transfers** count cache lines. Walking n items that lie side by side costs n/B transfers, where B items fit into a line. Following n pointers to places that are not in the cache costs n.

## A small cut in a large body

**Proposition 1 (ours).** Let a cut touch c faces of a body with n faces.

- (a) In a model where programs compare coordinates, some cuts need at least log n comparisons.
- (b) Suppose the box tree over the faces is balanced, and the search for the box of the tool visits O(log n + c) nodes. Then the cut can be made with O(log n + c log n) steps and O(c log n) new memory, with the old version still there.

*Proof.* (a) Take a plate with n separate posts in a row. "Which post does this tool hit" has n answers, and a comparison has two outcomes. (b) Keep faces, edges, vertices and boxes in balanced trees, and copy the path from the root to each leaf that changes. A path has O(log n) nodes. ∎

The condition on the search in (b) is a condition, and it can fail. **A box tree has no bound that holds for every input.** [Arge, de Berg, Haverkort and Yi 2004](https://drops.dagstuhl.de/entities/document/10.4230/DagSemProc.04301.3) show that for each packed tree of three common kinds there is an input with nothing to report on which the search visits all nodes. One of the kinds is the tree that a greedy rule builds from the top. Their own tree needs O((n/B)^(1−1/d) + t/B) transfers in d dimensions for a window with t results, and no tree of boxes does better in the worst case. We know no proof that few overlaps between the boxes are enough.

**Proposition 2, a boolean with many crossings (ours).** Let K be the number of pairs of faces whose boxes overlap, and S the cost of finding them. Let e count the edges and pieces of all faces that the cut touches. If each pair of faces costs a constant, a boolean can be done in O(S + K + e log e) steps.

*Proof.* Every node lies on a piece of an edge or of a section curve, and each piece ends at two nodes, so there are O(e) nodes and pieces. Sorting the nodes along their curves costs O(e log e). Walking the loops visits each piece once for each side. Finding which region holds which loop is a sweep over the pieces, again O(e log e). ∎

This is a target. It shows which products must not appear: curves times the nodes of a face, tools times tools, pieces times faces away from the cut, and loops squared.

K can be larger than the number of crossings without limit. A bar that lies diagonally across a plate has a box that covers the plate, so K is n while the bar crosses two faces. The remedy is known: split long things, or test inner boxes of the tree against the surface of the tool.

In the plane the question is settled. All k crossings among n segments take O(n log n + k) steps ([Chazelle and Edelsbrunner 1992](https://doi.org/10.1145/147508.147511)). No bound for space was found that is as tight and also practical.

## A union of many bodies

A union can have far more faces than its parts. For k convex polyhedra with n faces in all it has O(k³ + kn log k) features, and examples nearly reach that ([Aronov, Sharir and Tagansky 1997](https://doi.org/10.1137/S0097539793250755)). So no method is near-linear for every input.

**Proposition 3 (ours).** Take N bodies of constant size whose union has O(N) faces at every stage.

1. Joined in a balanced tree, where each join copies the smaller side, the work is O(N log N), and it is that large when the bodies are apart.
2. If each copy runs on one thread, the span is of the order N. With equal costs for each face, the speed-up can never pass (log N)/2.
3. Joined one by one, with a cost in proportion to the result, the work is of the order N².

*Proof.* Each of the log N levels copies half the faces. The last join copies N/2 faces, the one before it N/4, and so on. So the longest chain adds up to N, against a work of (N/2) log N. In (3), step i costs a fixed part of i. ∎

For 4,096 bodies the limit in (2) is 6, on any number of threads. Measured on 1,024 blocks that touch, the limit was 8.1, because blocks that touch lose faces and the late joins are cheaper.

Better is possible. [Blelloch, Ferizovic and Sun 2016](https://arxiv.org/abs/1602.02120) unite two ordered sets with m ≤ n entries in O(m log(n/m + 1)) work and O(log n log m) span, and prove that no method with comparisons does less work. They join whole subtrees and copy no entries.

## Shells, volume and box after a change

**Shells.** Faces are the nodes of a graph and shared edges its links. [Holm, de Lichtenberg and Thorup 2001](https://doi.org/10.1145/502090.502095) keep the connected parts of a changing graph in O(log² n) amortised time for each change. Amortised costs do not survive when a program can go back to an old version and pay the dear step again. A simpler method fits a kernel better.

**Proposition 4 (ours).** After a cut, start a search from each of the c new or changed faces, and advance the searches in turns, one step each. Join two searches when they meet. Stop when at most one is still open. This finds every new shell, and it costs O(c·s) steps, where s is the number of steps that the last search but one takes until it ends or meets another.

*Proof.* A new shell holds a changed face, because a connected part without one was a part before. So each new shell has a search in it. A search that ends has seen its whole shell. When one search is left open, it is in the only shell that was not seen to its end. All open searches have taken the same number of steps, up to one, so none took more than s + 1. ∎

For a hole through a plate the changed faces lie side by side, and s is a small constant. The worst cases are a cut through the middle and a cut through one side of a ring, where s is about n/2.

**Volume and box.** Mass is a sum over faces. With a tree of partial sums, c changes cost O(c log n). A box is a sum with "the larger of" in place of "plus". It cannot be taken back when a face goes, so it needs partial results too.

**Lemma 5 (ours, elementary).** Let a face have the area vector **A**, the integral of n dA, and the share V(o) = ⅓ · integral of (x − o)·n dA of the volume. Then V(o′) = V(o) − ⅓ (o′ − o)·**A**. First and second moments change in the same way, by polynomials in o′ − o with moments of lower degree of the same face. *Proof:* put x − o′ = (x − o) − (o′ − o) into the integral. ∎ So a new reference point needs no new integration, if the area vectors are kept. For a closed body they add up to zero.

## Keeping old versions

[Driscoll, Sarnak, Sleator and Tarjan 1989](https://doi.org/10.1016/0022-0000(89)90034-2) give three general ways to keep all versions of a linked structure:

| Method | Memory for each changed field | Time to read a field | Conditions |
|---|---|---|---|
| Fat nodes | O(1) | O(log v) with v versions | None |
| Node copying | O(1) amortised | O(1) | Only the newest version changes. Each node has a bounded number of links into it |
| Node splitting | O(1) amortised | O(1) | Any version may change. The same bound on links |

A fourth way, path copying, works on trees. It costs a path of new nodes for each change and nothing extra for a reader.

**Three limits that are often left out (ours).**

1. *A bounded number of links.* A face with 10,000 loops that is one record is a node without a bound, and each change to it copies all of it.
2. *Amortised means along a line of versions.* If a program goes back to the version just before the dear step and edits it again, it pays the dear step again. Previews and undo do this all the time. The way out is to work the dear part out once and keep it with the **old** version, so that every later edit of that version finds it. Measured on a body with 55,296 faces: a preview from a version whose box tree was due for a new build cost 30 ms each time, and 0.35 ms from other versions.
3. *A shared pointer costs a transfer.* A pointer with a counter keeps the counter beside the data. Copying a list of P such pointers writes to P counters in P different cache lines, and dropping the old list writes them all again.

**Proposition 6 (ours).** Take a store that is a list of pointers to chunks of 32 entries, in which H handles were ever handed out and none is used twice. While an old version is kept, the first change costs H/32 counter writes. E edits in a row, each from a version that is kept and each with c new entries, cost E·H/32 + c·E²/64 counter writes. With a tree of nodes of width w in place of the list, one change costs O(w log_w H).

*Proof.* The first write after a clone copies the list. At edit i the list has (H + ci)/32 places. Sum over i. A tree copies one node of w pointers on each of its levels. ∎

The second term grows with the square of the number of edits, although the body may stay the same size. Measured for one change and the end of the old version: with 16,384 chunks a single list took 333 µs, and a tree of width 64 took 2.8 µs. With 256 chunks it was 5.8 against 1.8 µs.

**Emptiness (ours).** A chunk stays in memory while one of its 32 entries lives. If each batch of 32 new handles leaves one survivor, an entry costs 32 times its share of a full chunk. No theorem about versions protects against this, because those theorems count changes and not live entries. Only moving the survivors helps. That changes handles, so whoever does it has to hand out a map from old to new. A block of 6 faces after 60,000 edits took 196,700 bytes, and 5,576 as a fresh copy.

## A point in a face with many loops

[Sarnak and Tarjan 1986](https://doi.org/10.1145/6138.6151) answer in O(log e) time from O(e) memory for a face with e edges. Sweep a line over the face, keep the edges that it meets in a search tree, and keep all versions of the tree. The question finds its version by the first coordinate and its place by the second. Edges may not cross.

This fits columns on every kind of surface (ours). On planes, cylinders and cones it applies as it stands. A torus and a closed spline surface have no lowest edge in a column. There one cuts the column at a fixed height, and an edge that passes this height counts twice. A cheaper step on such surfaces needs no order at all: a stretch of border runs over a range of the column's parameter, and a column at a meets exactly the stretches whose range holds a. That is a search in one dimension. For n loops spread evenly it leaves about √n stretches.

A grid with a fixed number of squares for each edge gives constant time only if the edges are spread evenly. A few thousand edges in one corner can all lie in one square.

## Threads

**Proposition 7 (ours, after [Blelloch, Fineman, Gibbons and Shun 2012](https://www.cs.cmu.edu/~guyb/papers/BFGS12.pdf)).** Suppose each parallel step is "apply f to each item and put the results in the order of the items" or "do these two things and return both". Suppose f reads only its item and values that no longer change. Then the result does not depend on the number of threads or on their timing.

*Proof.* By induction over how the steps are nested. A step without parallel parts is a function of its input. A parallel step puts together values that are the same for any timing, in an order that the input fixes. ∎

A value that is worked out once and kept does no harm, if whoever comes first would store the same value. **A counter that decides between two ways to answer breaks the assumption.** Then the result is the same only if both ways always agree, and that has to be proved for each pair of ways. The safe form: the fast way returns candidates only, and one exact function decides in both cases.

The scheduler that steals work ends in an expected W/p + O(D) steps ([Blumofe and Leiserson 1999](https://doi.org/10.1145/324133.324234), not read). That leaves out the cost of waking a sleeping thread, some tens of microseconds, which decides whether a stage of 200 µs is worth sharing.

## Answering again after a change

[Acar 2005](https://www.cs.cmu.edu/~rwh/students/acar.pdf) records what a computation read, and runs only the parts again whose inputs changed. The cost is about the distance between the old and the new record. Two consequences for a kernel (ours):

- A sum in one long loop is not stable: every partial sum after the change is different. A sum over a balanced tree is, with a distance of O(log n).
- The tree must not depend on n. If items are grouped by their place in a dense list, one insertion moves all groups. Handles that never move give fixed groups. So the rule never to use a handle twice, which costs memory in Proposition 6, is what makes sums over chunks stable.

## Names that survive a change of parameters

A user puts a fillet on an edge, goes back, and changes a dimension of the first sketch. The program builds the model again and must find "that edge". Handles do not help, because the second model was built from nothing. The question has two halves: what should happen, and what an operation must report.

### What should happen

Raghothama and Shapiro give the only precise answer that was found (["Boundary representation deformation in parametric solid modeling"](https://doi.org/10.1145/293145.293148), 1998). Small changes of the parameters should give small changes of the boundary. A name is a map g from the cells of the old boundary to those of the new one that comes from a continuous movement. Every such map satisfies two conditions:

1. **Star condition.** The star of a cell is the cell with all cells whose border contains it. If a vertex lies on an edge, its image must lie on the image of the edge, or be the same cell: g(St(σ)) ⊆ St(g(σ)).
2. **Orientation condition.** The border of the image is the image of the border, with signs: ∂g(σ) = g(∂σ).

Both can be checked in linear time without geometry. The paper names three limits. The conditions are necessary and not sufficient. They do not say how to find g. And they do not say which map is meant: a cube has 24 turns onto itself that satisfy them.

A cell may collapse onto a smaller one. The opposite movement makes one cell into many, and then no map exists in that direction, only a relation. So **a face that splits has no single successor**, and a program that gives it one has made a choice without support from the theory.

*An example (ours).* A plate of 100 × 20 × 10 has holes at 15, 45 and 85, and a slot of width 4 crosses it at x. The top splits into a left and a right part. For x = 36 the right part holds two holes, and for x = 52 the left part does. Both models have 13 faces. The map that sends left to left breaks the star condition at one pair of neighbours, and that one is real, because the hole at 45 has moved to the other side. The map that follows "the part with the most holes" breaks it at six. So neighbours give the right answer, and a count of loops moves a boss from the right half to the left.

### What programs do

[Kripac 1997](https://doi.org/10.1016/S0010-4485(96)00040-1) keeps a graph in which each face points to the faces it came from. [Capoyleas, Chen and Hoffmann 1996](https://docs.lib.purdue.edu/cstech/1114/) name a face by its sketch element, an edge by its two faces, and settle ties by neighbours and orientation. They say that the method is not complete: two edges with equal surroundings stay equal. [Marcheix 2005](https://doi.org/10.1109/CAD-CG.2005.12) shows by example that a search in Kripac's graph can lose parts of a split face, and measures how many of the old neighbours are found again. One remark there deserves to be a rule: naming returns several candidates with a measure, and the operation decides. Painting a face takes all parts. A boss that stands on it takes one.

*How much history alone gives (measured, ours).* After 200 random edits of a body with 162 faces:

| Name | Entities | Share their name with another |
|---|---|---|
| Face by its origin | 2,153 | 1,775 |
| Face by its origin and its neighbours | 2,153 | 2 |
| Edge by the origins of its two faces | 6,768 | 2,400 |
| Edge by its faces, its end faces and its direction | 6,768 | 4 |
| Vertex by its faces | 4,500 | 364 |
| Vertex by its faces in order | 4,500 | 12 |

The edits split the same bricks again and again, so a usual part has fewer doubles. History finds the candidates, and one look at the neighbours chooses.

### What an operation must report

| Fact | Used for | Known only during the operation |
|---|---|---|
| The parents of each face, edge and vertex | History | Yes. Afterwards one can only guess from geometry |
| Which pair of faces made a new edge | Names of section edges | Yes |
| Which segment of a sketch made a face of a sweep | First names | Yes |
| Neighbours and orientation | Telling the parts of a split apart | No, the body has them |

**Proposition 8 (ours).** Let handles never be used twice along a line of versions. Let an operation report the relation "came from" for faces, edges and vertices: all pairs (old, new), where a thing that is not listed has only itself as parent, and where things without a parent are listed as new and things without a successor as gone. Then:

1. a thing that is not listed is the same thing under the same handle;
2. the reports of two steps combine into one from their lists alone, in O((r + s) log(r + s) + t) steps for lists of the lengths r and s and a result of the length t, without a look at any body;
3. combining is associative, so a run of steps can be combined in any order of brackets.

*Proof.* (1) is the definition. As no handle is used twice, a new thing cannot have the handle of a dead one. (2) Let z be a thing after the second step with the parents P₂(z), which is {z} if z is not listed. Its parents before the first step are the union of P₁(y) over all y in P₂(z). Only listed things take part, so sort both lists by the version in the middle and join them. (3) Composing relations is associative. ∎

A simulation of 3,000 chains of three random steps, with splits, merges, births and deaths, found no chain where the order of brackets mattered or where the combined report differed from the origins carried along. One bad case remains: a face that merges from 100 and then splits into 100 gives 10,000 pairs. That is a true fact about the relation, and a store of names can keep the two lists apart.

The size of a report follows the change and not the body: 20 to 31 entries for each random edit, for bodies with 162 to 6,000 faces.

**Patents.** US patent 8,983,804 covers replaying steps from stored partial results ([decision 11](../plan.md#decisions)). A report is a list of facts about one operation and replays nothing. US patent 6,445,388, on names for lofted features, came up in a search. Nobody checked whether it is in force.

## Claims that are weaker than people say

- "Keeping versions costs O(1) for each change" holds for linked structures with a bounded number of links into each node, and amortised.
- "A tree of boxes answers in O(log n)" has no proof without a condition on the input. [Aila, Karras and Laine 2013](https://doi.org/10.1145/2492045.2492056) also show that the usual measure of quality does not fully predict the speed of real trees. It assumes long rays from outside, and a boolean searches with small boxes.
- "Persistent naming is solved by history" is contradicted by each of the papers above. History finds the candidates, and a perfect symmetry cannot be resolved at all.
- "Threads give the same result as one thread" holds for results that are collected in order. It does not hold for counters that choose a method.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| `topo/store.rs` | A write copies a path whose nodes have a bounded width. A handle is never used twice, also when the counter runs out | Propositions 6 and 8 |
| `Index::refresh` in `bvh.rs` | A tree that is due is built once and kept with the old version | Amortised costs |
| `face_pairs`, `add_far_faces` | The work follows the faces near the tool and not those in its box | Propositions 1 and 2 |
| `cut_section`, `close_edges`, `clear_batch`, `by_point` | No list is searched in full for each item of another list | Proposition 2 |
| `Chart::column` on balls, tori and closed splines | A question about one point does not walk every edge | Point in a face |
| `Body::shells`, `bbox`, `mass` | Partial results are kept, and only the changed parts are worked out again | Proposition 4, Lemma 5 |
| `union_all`, `copy_far` | The last join decides the span | Proposition 3 |
| `par.rs` | Results are put together in the order of the items | Proposition 7 |
| The counters named `asked` | They choose speed only. The same exact function decides both ways | Proposition 7 |
| Every hash map | It is looked up and never walked, or it is sorted after the walk | Proposition 7 |
| `Report`, `Links` in `report.rs` | Each part of a split and each parent of a merge has a link, also the part that kept the handle | Names, Proposition 8 |
| `Report::then` | Combines two reports from the lists alone, and refuses steps that do not follow each other | Proposition 8 |

## Ideas beyond the literature

1. **Chunks that can be shared under other numbers.** A union of bodies that are apart copies every face of the smaller one, only because faces hold edge numbers and these change. Give each block of the store an offset for faces, edges and vertices, so that a face holds numbers relative to its block. Then a union takes over whole blocks, and so do patterns and pasted copies. This is the join of whole subtrees, brought to tables with cross references. *To refute it:* measure the share of a union of separate bodies that goes into copying. Below a third, stop. Then add an offset to every read of a handle and time the mesh and the mass. More than 5 percent slower, stop.
2. **Handles that do not depend on coordinates.** New vertices are numbered along a direction in space, so two of them change numbers when a parameter moves one past the other. Sort new things by their parents instead: a vertex by its edge and face, a section edge by its two faces, and only equal ones by place. Then two rebuilds with the same structure give the same handles. *To refute it:* over 300 values of one parameter, count the names that sit on another handle without a change of structure. The count must become 0.
3. **Continuity as a test for booleans.** When a parameter moves by a small step, the boundary may only change by a map that satisfies both conditions, except where features touch. The report gives the map. So move one of two bodies by 1e-3, 1e-4 and 1e-5 mm and check the conditions. This needs no exact volume and no second kernel, and it is independent of the inside test. *To refute it:* run it on an old version of the kernel with the random inputs that were repaired since. If it finds none of them, it adds nothing.
4. **Certain names from many small steps.** Let a rebuild follow the parameter in small steps from the old value to the new one, and combine the reports. Where each step has a map with both conditions, the combined map is the continuous movement that Raghothama and Shapiro ask for. Where a step has none, that step holds the event, and the program can show it: "at x = 42 the slot reaches the second hole". *To refute it:* the plate above from 36 to 52. The left part must stay the left part, and only the passage over the hole at 45 may be reported. It must rebuild from the start at each step. Stored partial results would come close to the patent above.

## Sources

Read in full or in the theorems used here:

- L. Arge, M. de Berg, H. Haverkort, K. Yi, ["The priority R-tree"](https://drops.dagstuhl.de/entities/document/10.4230/DagSemProc.04301.3), 2004, theorems 2 and 3
- B. Chazelle, H. Edelsbrunner, ["An optimal algorithm for intersecting line segments in the plane"](https://doi.org/10.1145/147508.147511), 1992
- G. Blelloch, D. Ferizovic, Y. Sun, ["Parallel ordered sets using join"](https://arxiv.org/abs/1602.02120), 2016
- N. Sarnak, R. Tarjan, ["Planar point location using persistent search trees"](https://doi.org/10.1145/6138.6151), 1986, read as a report of 1985
- G. Blelloch, J. Fineman, P. Gibbons, J. Shun, ["Internally deterministic parallel algorithms can be fast"](https://www.cs.cmu.edu/~guyb/papers/BFGS12.pdf), 2012
- V. Capoyleas, X. Chen, C. Hoffmann, ["Generic naming in generative, constraint-based design"](https://docs.lib.purdue.edu/cstech/1114/), 1996, read as report CSD-TR-94-011

Read in part:

- J. Holm, K. de Lichtenberg, M. Thorup, ["Poly-logarithmic deterministic fully-dynamic algorithms for connectivity"](https://doi.org/10.1145/502090.502095), 2001, introduction and section 3
- J. Driscoll, N. Sarnak, D. Sleator, R. Tarjan, ["Making data structures persistent"](https://doi.org/10.1016/0022-0000(89)90034-2), 1989, sections 1 to 3
- U. Acar, ["Self-adjusting computation"](https://www.cs.cmu.edu/~rwh/students/acar.pdf), thesis, 2005, the chapters on change propagation and stability
- S. Raghothama, V. Shapiro, ["Boundary representation deformation in parametric solid modeling"](https://doi.org/10.1145/293145.293148), 1998, 20 of 28 pages, and ["Consistent updates in dual representation systems"](https://doi.org/10.1145/304012.304019), 1999, read as a report to section 4
- D. Marcheix, ["A persistent naming of shells"](https://doi.org/10.1109/CAD-CG.2005.12), 2005, to section 5.2
- T. Aila, T. Karras, S. Laine, ["On quality metrics of bounding volume hierarchies"](https://doi.org/10.1145/2492045.2492056), 2013, first pages

Only the abstract was read: Aronov, Sharir and Tagansky 1997, and Kripac 1997, whose method is known here through Marcheix. Not read, and quoted from other papers or from memory: Brent 1974, and Blumofe and Leiserson 1999. The way to keep a dear step with the old version is Okasaki's, from "Purely functional data structures", 1998, which was not read either.
