# Review of the direct edits

Review of the branch `direct-preview` at 76863de, December 2026: `crates/heartwood/src/direct`, and the changes in `math/poly.rs`, `topo/body.rs` and `audit.rs`. It was read against notes 05, 08 and 12 and decision 11. The tests are in `crates/heartwood/tests/review_direct.rs`. Those that show a fault are ignored, with the fault as the reason:

```sh
cargo test --release -p heartwood --test review_direct -- --ignored
```

**What became of it.** The review is about the state at 76863de. Of the 16 findings, 15 are repaired, and their tests run with all the others. Finding 9 is open, because it lies in `intersect/surfaces.rs`. Two repairs differ from what is proposed below. `turning_points_of` is again as it was before the change of finding 16, so charts of faces with a hyperbola edge take long again. `audit` still misses the small lens in the middle of a ring that runs through itself (finding 6), but the direct edits refuse such a ring themselves.

**Grade: 6 of 10.** Flat bodies, and plates with holes, pockets and bosses, are very good: no wrong volume in about 170,000 edits, over sizes from 0.1 mm to 30 m, up to 1 km from the origin, turned and mirrored. The one exception is drafts that lose a face on the way (finding 13). Bodies with ball faces are not ready: about one random part in forty panics or comes back wrong, for example as a ball 240 times as large as the part. The causes are few, and trial repairs of a few lines removed four of them, and all 35 tests of the branch still passed. `check` and `audit` both pass two of the wrong kinds, so the random tests of the branch could not see them.

The three things to do first:

1. Decide `is_small` without the sign of a tiny area (finding 1).
2. Check the sign of every shell of every result, also when no face was touched (findings 2 to 5). This one check turns four wrong solids into errors.
3. Drop the test `Knitting::crosses` (finding 10). It refuses 28% of the deletions of one face of a convex body, all of which come out right without it.

## Findings, worst first

"Tried" means that the repair was made in a private copy and the test then passed. Nothing in `src` was changed on this branch.

### Wrong solids without an error

**1. A small part becomes a whole ball.** A ball of radius 10 at the origin, intersected with a rod of radius 2 that starts at (10.5, 0, 0) and goes up, has 13.09 mm³. `offset_body` by -0.9 returns a ball of 3,156.55 mm³. `check` and `audit` accept it.

- Place: `Web::is_small`, events.rs 412, used at line 318.
- Cause: when the outline of a ball face shrinks to a point, the face is either gone or the whole ball. The code takes the sign of the area inside the outline, 1e-12 before the event. Here each of the two edges is 1e-6 mm long, twice the area is -3.5e-14 mm², and the corners are only good to 1e-8 mm. The sign is noise. It goes wrong in both directions, see findings 4 and 11.
- Repair: decide from something large. The outline at the last place where it is longer than about 1e-2 of its old length has the same answer, because the outline does not turn over before it vanishes. If the area there is not clearly larger than length times `FIT`, refuse.
- Test: `a_sliver_does_not_become_a_ball`.

**2. Deleting one end of a pocket leaves the pocket alone, inside out.** The same ball with a cone pocket at (-6, 0, -6.4), radius 1.8 to 2.34, height 1.8. `delete_faces` with the lower end returns -44.73 mm³ instead of 4,153.36, which is also what OpenCASCADE gives. With the pocket at (-4, 4.5, -6.4) and radius 1.83, the result is right in 30 of 60 directions and inside out in the other 30.

- Place: `healed`, heal.rs 408, and `close_faces` and `thin`, heal.rs 226 to 276.
- Cause: the first way, `Way::Holes`, fails with `Apart`. The second, `Way::Band`, closes the end face. The ball is then left with two edges that lead to the same cone. `look_back` solves both with the surfaces after the deletion and finds the same piece of the same curve for both. So the ball counts as a face without width and is taken out. A trace shows that `zip` takes the ball out right after the end face. Why the two edges look alike was read from the code and not measured.
- Repair: `thin` must compare the edges as they were before the wound (`seen`, or `base` of an edge that is not `fresh`), not as they are solved now. A face that had a width when the edit began cannot lose it in `delete_faces`, where nothing moves.
- Tests: `the_ball_stays_when_the_end_of_a_pocket_goes`, `turning_the_part_does_not_change_the_result`.

**3. A hollow outlives its part.** A box of 10 with a ball of radius 1 inside. `delete_faces` with the six sides returns a body of -4.19 mm³. The same happens to one lump of two.

- Place: `finish`, mod.rs 322, and `shells_stay`, verify.rs 900.
- Cause: the result has no touched face, so `verify` looks at nothing.
- Repair: look at every shell that lay inside a shell that is gone. As a trial, `finish` compared the sign of the volume of each shell with `is_within`. That turned this case and findings 2, 4 and 5 into errors. A final version should do so only when a shell came, went or moved, or it costs time on every edit.
- Test: `a_hollow_does_not_outlive_its_part`.

**4. A hollow ball loses its outside.** The ball with a hollow in the middle and a notch at the side, a rod of radius 1 at (10.5, 0, 0) going up. The floor of the notch rises by 4, past the place where the notch leaves the ball. The result is the hollow alone, -6.28 mm³. The cause is that of finding 1, the missing check that of finding 3. Test: `a_hollow_ball_keeps_its_outside`.

**5. A cavity ends up above the part.** A box of 10 with a cavity from 4 to 6. `offset_faces` moves the top by -7 and the floor of the cavity by 0.5 in one call. The result has 294 mm³: a box 3 high, and a negative box that floats above it.

- Place: `shells_stay`, verify.rs 900, at the comment "A shell with touched and untouched faces would have run into something".
- Cause: that holds when one side moves. Here both do, and at the end nothing touches. Only the end is looked at.
- Repair: compare inside and outside before and after for every shell with a touched face, not only for those that are touched as a whole.
- Test: `a_cavity_stays_inside`.

**6. A ring passes through itself.** `torus(10, 3)` offset by 8 has a minor radius of 11 and a major one of 10. The volume of 23,884 mm³ counts the lens in the middle twice. `check`, `audit` and OpenCASCADE accept it. `shell` by -8 does the same.

- Place: `offset_surface`, change.rs 130, which only looks at `THIN`. `primitives::torus` asks for major > minor, so the kernel has this rule already.
- Repair: return `None` or an error of its own when a whole ring gets `minor >= major`. A part of a ring, as a round has it, can be fine with a larger minor radius, so there the check has to look at the arc that is used. `audit` should learn it as well.
- Test: `a_ring_does_not_pass_through_itself`.

**7. A knob comes loose.** A plate with a ball of radius 1 whose centre is 0.5 above it. An offset by -0.5 returns the plate and a ball of radius 0.5 that floats above it. The point (5, 5, 4.75) is 0.90 from the old outside and was taken away. The two surfaces no longer meet at their concave edge, so "extended until they meet" has no answer. A dimple, which is the same shape in reverse, is refused with `Torn` there. The knob should be refused too, or the rule should be written down. Test: `a_knob_does_not_come_loose`.

### Panics

**8. "a live face has a surface".** A plate with a round dimple, a ball of radius 1 with its centre 0.5 above the top, offset by 1.1. The knob of finding 7 offset by -1.1 panics as well, and so do closed and open shells of both. In the random test of plates, where every eighth feature is a dimple, one plate in ten ended here.

- Place: `put_faces`, commit.rs 260.
- Cause: after the rim closed, the face goes on as a whole ball. `settle` looks for balls that shrink away only once, at the start, and only for faces that had no loops then.
- Repair: look again after each event for a `whole` face without a surface at `s = 1`. Tried, both tests pass.
- Tests: `a_dimple_fills_up`, `a_knob_shrinks_away`.

**9. A hole through a ring closes.** A rod of radius 1 through `torus(10, 3)` at (10, 0), offset by 1.1. In a debug build `torus_general`, intersect/surfaces.rs 741, stops with "cannot intersect" for a rod of radius 3e-6. In a release build it returns no curves and the edit comes out right. This is a fault of the kernel that the search for events runs into. `crossing` in solve.rs already leaves out cones whose tip is too small, and could do the same for thin rods and rings. Test: `a_hole_through_a_ring_closes`, which fails in debug builds only.

### Refusals of ordinary inputs

**10. Faces that could be deleted.** A box of 10, cut by x + y + z >= 3 and y + 2z >= 5. Deleting the side y = 0, which has five edges, is refused with `Unhealed`. One solid closes the gap, with 4244/3 mm³.

- Place: `Knitting::crosses`, heal.rs 1014. It refuses a split when two sides would meet within 30 times the length of the new edge. The number has no reason beside it, and the edges may well end before that point.
- How much it costs, for one face of a random convex body whose neighbours close the gap:

| Edges of the face | Right | Refused | Right without `crosses` |
|---|---|---|---|
| 3 | 212 | 0 | 212 |
| 4 | 326 | 43 | 369 |
| 5 | 300 | 140 | 440 |
| 6 | 128 | 154 | 282 |
| 7 and more | 51 | 65 | 116 |

- Repair: remove it. What it is meant to stop is seen by `loops_fit`, `crosses_itself` and `bounded`. Without it, all tests of the branch pass (see the table of faults put in on purpose), and shorter runs of the random tests here showed no new wrong result. OpenCASCADE returns this part unchanged and says nothing.
- Test: `a_side_with_five_edges_goes`.

**11. Pockets that leave a ball at the side.** The ball with the notch of finding 4, without the hollow: the floor rises by 4 and the answer is the whole ball. It is refused with "nothing would be left", which is wrong, and comes from finding 1. When the wall moves in by 0.6 instead, the edit is refused with `Apart`. OpenCASCADE deletes such a notch, and so does Heartwood, but neither movement works. Tests: `a_pocket_at_the_side_of_a_ball_closes`, `a_groove_at_the_side_of_a_ball_closes`.

**12. Shells outwards over a narrow hole.** A plate of 10 x 10 x 5 with a hole 1 wide, round or square, blind or through. `shell` by -1 with the top open is refused with `Torn`. By -0.4, where the hole stays open, it works. The outer skin alone is right, and so is `subtract` of the part from it. What fails is `Join::rim`, shell.rs 210. The hole of the inner skin has no partner in the outer one, so the top of the post that fills it is a piece of the open face by itself. `rim` only looks for separate pieces when the old face had more than one loop or an edge was cut, and neither is so here. It should always look when there are more than two loops, or one of the inner loops has no partner. The boolean that `shell` falls back on is not tried, because that happens after `Opening` only. Test: `a_thick_outer_shell_fills_a_narrow_hole`.

**13. Turns take a detour around the origin.** `Motion::at`, change.rs 70, turns about the origin and moves in a straight line, so faces swing out on the way. The turning line of drafts is known and being repaired. `move_faces` goes through the same function and needs it too. Turning the top of a chamfered box by 0.4 works at the origin and is refused at (1e6, 7e5, 0).

- A repair for both, tried: keep the axis `a` and the angle, split the shift into `t = along + across`, and return `along * s + R(a, (s - 1) * angle / 2) * across * sin(s * angle / 2) / sin(angle / 2)`. No turning point is needed, and nothing cancels for small angles.
- It matters at the origin too, because a wall that leans is turned by a large angle even for a small draft:

| Random convex bodies | Now | With the repair |
|---|---|---|
| Drafts refused although there is an answer | 17% | 6% |
| Drafts that lose a face which never shrank to nothing | 168 in 7,606 parts | 3 in 10,234, all at the limit of the measurement |
| Moves refused although there is an answer | 2.0% | 0.9% |

- Test: `a_face_turns_the_same_way_everywhere`.

### Inputs that should be turned down

**14.** `offset_body` by 1e8 and `offset_faces` by 1e300 return bodies beyond the limit of 10 km. **15.** `replace_surfaces` with a plane whose normal has the length 2 returns a body that `audit` calls unsound. A wrong frame in the neutral plane of `draft` ends in `Apart` or `NotDraftable` instead of `BadInput`. Tests: `bodies_stay_within_ten_kilometres`, `a_plane_needs_a_unit_normal`.

### Changes outside of `direct`

**16. `turning_points_of` takes waves for rounding.** The new rule in math/poly.rs accepts an error up to `1e4 * err + 1e-9 * range` when half the length does not make it smaller. That is also how a wave looks that is too fine for the first few pieces. With `err = 1e-7`, a sine 5e-5 high with 47 zeros gives 5. `crossings` in boolean/arrange.rs, line 973, passes the tolerance as `err`, so waves up to 1e-3 mm can be missed there. No boolean that fails because of this was found, since curves between simple surfaces have few waves. Repair: accept only after two halvings in a row without gain, and bound the accepted error by the tolerance and not by a multiple of it. Test: `waves_larger_than_the_error_are_found`.

`find_root`, `Loop::layout`, `Face::with_bbox` and the change of `audit_body` for shells that touch along an edge raised no objection. When no point of a shell is clear of the others, `audit_body` takes it for an outer one without saying so. For a hollow that is a false alarm.

## Things to decide

- **Faces that vanish on the way and are needed at the end.** 7% of the drafts of random convex bodies return a body without a face that the end surfaces would show again, and in 1.4% the volume differs by more than 1%. The module says that hidden parts do not come back, so this is as promised. But the result then depends on the way there, and a user who drafts two walls sees a third one disappear. An error or a note about faces that are lost would help.
- **A boss that is pushed below its face** becomes a pocket on a flat face, is refused on a rod, and cuts a wide flat into a ball. All three are defensible, but not together.
- **Messages.** Moving the top of a cylinder down by its full height is refused with `Tangency`, and a lens that shrinks away with `Apart`. Both mean `Vanishes`.
- **Constants with one size.** `NEAR` is 1e-4 mm and `SMOOTH` 1e-4. A step 1e-5 high whose upper wall moves out by 1 is refused, one of 5e-5 is not. No wrong solid came from this: steps from 1e-1 to 1e-5 beside other events all survived.
- **`stays_on_side`** (events.rs 176) looks at 33 points of an edge, against the rule that decisions come from bounds. `Curve` and `Surface` have exact turning points for this.

Decision 11 is kept: nothing in `direct` uses a mesh.

## What each function promises

What commercial kernels do is taken from the sources in note 05.

| Function | What a user would read | Kept? | Commercial kernels |
|---|---|---|---|
| `replace_surfaces` | The outside stays where it was, any kind of surface | Yes, with sound surfaces (15). "Where it was" is judged at one point | The same, and a sheet can be given |
| `offset_faces`, `offset_body` | Edges stay sharp, everything keeps its kind, exact | Yes for flat bodies and plates. No for ball faces (1, 4, 7, 8) and rings (6) | Also round edges, and folded zones are trimmed |
| `move_faces` | Neighbours follow | Yes, turns are refused too often (13) | The same |
| `draft` | The line in the neutral plane stays | Yes, with the known fault. Only planes and round walls along `pull` | Also about a parting line or along edges, and free walls |
| `delete_faces` | Neighbours grow until they meet | No (2, 3), and refused too often (10) | The same, and rounds with the help of their history |
| `shell`, `shell_with` | A wall of this thickness, open faces without one | Yes, except (6, 12) | The same, with side faces where an opening is smooth |
| `with_smooth_neighbours` | Everything that is reached across smooth edges | Yes, judged in the middle of each edge | The same |

Beside OpenCASCADE 8 (`cadquery-ocp`, offsets with sharp edges):

| Input | OpenCASCADE | Heartwood | Exact |
|---|---|---|---|
| Plate with a hole, offset past closing | 1345.72, "valid" | 1352 | 1352 |
| Plate with a dimple, offset 1.1 | 1069.27, "valid" | panic | 1071.65 |
| Plate with a knob, offset -1.1 | 169.63, "valid" | panic | 170.35 |
| Sliver of 13.09, offset -0.5 | 0, "valid" | 0.963 | not known in closed form |
| Sliver of 13.09, offset -0.9 | refused | 3156.55 | nothing |
| Plate with a pocket, shell -1.5, top open | refused | refused | 607.92 |
| Ball with a pocket, one end deleted | 4153.363 | -44.7 | not known in closed form |
| Ball with a notch, deleted | 4188.790 | 4188.790 | 4188.790 |
| Side with five edges, deleted | unchanged | refused | 1414.667 |

In this table OpenCASCADE does nothing right that Heartwood refuses, and one thing right that Heartwood gets wrong.

## How the time grows

Best of up to 15 runs, on 4 cores of a cloud machine. The last column is the growth of the last step as a power of the size.

| Edit | Sizes | Time in ms | Power |
|---|---|---|---|
| Holes, offset by 0.1 | 64, 256, 1024 | 0.28, 1.2, 5.1 | 1.0 |
| Holes, all close at once | 64, 256, 1024 | 1.1, 4.3, 18 | 1.0 |
| **Holes, each closes at its own time** | 64, 256, 1024 | 3.5, 40, 709 | 2.1 |
| **Holes, all deleted in one call** | 64, 256, 1024 | 0.7, 8.4, 138 | 2.0 |
| **Square bosses, all deleted in one call** | 64, 256, 576 | 5.0, 85, 462 | 2.1 |
| **Teeth of a comb that vanish one by one** | 64, 128, 256 | 29, 106, 415 | 2.0 |
| **Prism over n sides, offset** | 128, 512, 1024 | 0.7, 6.2, 21 | 1.8 |
| **Prism over n sides, shell with an open top** | 128, 512, 1024 | 1.5, 15, 54 | 1.8 |
| Holes, closed shell | 64, 256, 1024 | 1.3, 6.6, 83 | 1.8 |
| Cavities or lumps, offset or shell | 64, 256, 576 | 1.9 to 2.4, 8.6 to 11, 22 to 32 | 1.1 to 1.3 |

- Events one after the other: each round of `settle` calls `solve` and `folded` over the whole web, and `event` goes through all half edges in `sides`. Only what the last event touched, and the next failure of each edge in a heap, is needed.
- Deletions: `delete_faces` calls `healed` for each island, and `healed` clones the whole web. A deletion where nothing moves can treat each island in a web of its own.
- Sides of a prism, as far as the code shows: `clash` compares each side with the lid, and `one_side` and `near` go through all edges of the lid each time. The tree in `Look` is over loops only, so one loop with 1,000 edges gets none.
- `is_right` calls `face_mass` for each face, and that works out the box of the whole body each time. This does not show in the table yet.
- Rings: a ring of 6 faces with two pockets takes 1.8 to 2.1 s to be refused (offset by -1 and -1.83), and 57 to 148 ms for other distances. All samples of the stack were in `torus_general`, which `narrow` calls anew at each step of its search.

`volume` can run for ever on this branch: a ball of radius 10 cut by a block from (9.4, 3.4, -2.8), turned and moved by 365 m. `mass::integrate` halves up to 40 times without a limit on the work. Edits call it through `is_right`. The same test ran through 183,484 volumes on `kernel` at 8 ms or less each, so this is repaired there and the branch only has to be brought up to date. It is 184 commits behind.

## Tests

The tests of the branch are good at flat shapes, and the test that moves a side of a shape and builds the same part anew is the best of them. What is missing:

- Ball faces that lose their rim, in the random test. Its shapes are blocks, rods and cones, so findings 1, 2, 4, 7 and 8 are out of its reach.
- A size and a volume for every result. `sound` calls `check` and `audit`, and both accept findings 1 and 6.
- Two faces that move at once by different distances, results with a hollow, and more than one shell.
- Sizes. All random parts are built from bases of 8 to 40 mm.
- Refusals: the test counts them, but no test says which input must not be refused.
- Bad numbers. No test asks for `BadInput` or `BadFace`.

Faults put in on purpose, one at a time, and how many of the 35 tests noticed:

| Fault | Noticed by |
|---|---|
| Offset of a cone by d instead of d / cos | 4 tests |
| `stays_on_side` never refuses | 2 |
| **`is_small` always says yes** | none |
| `shells_stay` does nothing | 1 |
| `crosses_itself` is never true | 4 |
| **`voids_inside` in shell.rs does nothing** | none |
| `opens_plainly` is always true | 1 |
| **`Knitting::crosses` is never true** | none |
| `no_jump` is always content | 1, the random one |
| **Faces with a smooth edge are never searched for other contacts (`pierces`)** | none |
| `next_edge` swaps convex and concave | 2 |
| Corners shared by two parts are not found | 3 |
| **Holes of a flat face may lie in each other (`flat_fit`)** | none |
| `draft` takes the farther of the two normals | 2 |
| **`band` ignores how far the centres of two rings on a plane are apart** | none |
| **`Taper` jumps to the last angle at once** | none |

Seven of 16 go by unnoticed. For `is_small` and `crosses` findings 1 and 10 show what that hides. For the others, either another check catches the same inputs, and then one of the two can go, or a test is missing. Which of the two it is was not looked into.

Two of the missing tests are in the new file and pass: prisms over 5 to 8 sides with drafts and deleted sides against formulas, and random convex bodies against the volume that their half spaces have in common, worked out without the kernel. `round_bodies_keep_to_the_laws` is the random test for round bodies. It finds 11 wrong parts in 400 and can be switched on when they are gone.

## How it was tested

- Convex bodies from 0.1 to 1,000 mm, also turned, mirrored and up to 1 km away: about 12,000 parts with uniform and separate offsets, drafts, moves, deletions and shells, also within 1e-9 to 1e-1 of the distance at which a face vanishes. Every volume was that of the half spaces of the faces that were left.
- Plates with up to 6 features of 8 kinds, with features down to a millionth of the plate: 2,218 plates, with 7,611 offsets, 2,827 shells, 8,984 deletions and moves and 1,472 drafts against formulas. No volume was wrong. All panics came from dimples.
- About 2,600 parts of balls, cones, rods, blocks and rings at any angle, with laws: two halves of an offset, the order of the list, moving the input, shell against offset, and distances of points.
- Chains of four edits of any kind on about 2,300 parts.
- Offsets by 1e-3 and 1e-5 of about 1,490 round parts: two were refused.
