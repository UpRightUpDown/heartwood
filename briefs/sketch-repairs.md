# Repair the sketches

Start from `origin/claude/review-sketch` and work on the branch `claude/sketch-repairs`. The review is `docs/research/review-sketch.md`, with its tests in `crates/heartwood/tests/review_sketch.rs`. You own `crates/heartwood/src/sketch`, its functions in the C interface and in Python, and `docs/research/20-sketches.md`.

1. Repair findings 1 to 7 first, since they give wrong profiles without an error. The review tried repairs for six of them in a copy and describes each. Treat them as hints: before you take one, prove in a comment or in the note that the new rule is right in every case, or refuse where it is not. For finding 1, what lies in what, the proof matters most, as no later check can see a wrong answer. An independent second answer, for example from a line to the other side, is cheap and turns a wrong result into a refusal.
2. Then the refusals and the times: thin ellipses, tight splines, the limit of twelve rounds, and many curves through one point.
3. Then the gaps in the interface: tags, error numbers and shapes that do not reach the program.
4. Write a random test that is harsher than the review's: grids, tangents, offsets of 1e-9 to 1e-4 from special positions, turned and far away, and chains of booleans and offsets. Judge it with a judge that shares no code with the module, such as the exact area from Green's formula for the inputs and inclusion and exclusion for unions. Run it for at least an hour, and put a short version into the tests.
5. Compare time and results with Clipper2 on polygons and with what other libraries for sketches in the plane can do with arcs. Say where they are ahead. The goal is at most two thirds of the best one's time and memory for the same exactness.

Then turn every number in the review's table into what it is now, with the date, at the end of the note.
