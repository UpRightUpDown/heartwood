# Repair the drawings

Start from `origin/kernel` and work on the branch `claude/drawing-repairs`. The review is `docs/research/review-drawings.md`, with its tests in `crates/heartwood/tests/review_drawings.rs` and a patch of trial repairs at its end. You own `crates/heartwood/src/view` and `docs/research/19-drawings.md`. The faults A and B in `topo/chart.rs` belong to the builder of the booleans, so do not touch that file.

You have about two hours. Hand over at 06:30 UTC at the latest, with whatever is finished and tested by then. Work in this order, and push after each step:

1. Findings 1 to 8. A drawing that is wrong without an error is the worst result, and a refusal is better. The trial repairs show where to look, but several of them are still samples. Where the review names a bound, use the bound.
2. Make the count at the far end a second opinion: beside the line, away from it, and also for chains with one run. Refuse when the counts differ.
3. The refusals of plain blocks near an axis: leave out lines shorter than about ten tolerances in the picture before anything is counted.
4. The view from below, the size of dashes in DXF, the colour of hidden layers, `$EXTMIN` and `$EXTMAX`, and hidden smooth edges off by default.
5. Coinciding lines that grow with the square of their number. Put lines on one carrier into one group and walk through the group once.
6. Correct note 19: theorem 3 in the form that the review proves, and the numbers of wrong drawings.

Take the ignore mark off each test that passes. Run the judge of the review over at least 105,000 random drawings before and after, and report the counts. `digest` of the bodies must not change, because you touch no geometry.
