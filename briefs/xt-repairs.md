# Repair the reader for Parasolid files

Start from `origin/kernel` and work on the branch `claude/xt-repairs`. The review is `docs/research/review-xt.md`, with its tests in `crates/heartwood-xt/tests/review_xt.rs` and its writer in `review_writer`. You own `crates/heartwood-xt`. In `crates/heartwood-step` another builder is at work, so change only what the findings below name there, in small commits of their own.

You have about two hours. Hand over at 06:30 UTC at the latest, with whatever is finished and tested by then. Work in this order, and push after each finding:

1. Finding 1, the sense of a trimmed curve's basis and of the second fin. It turns ordinary files into wrong solids without a word.
2. Findings 6 and 7, user fields and the versions 11004 to 12103.
3. Findings 3 and 4: a solid needs a volume above the error of its sum, a face an area above zero, control points stay below `HUGE`, and a chart goes round once.
4. Finding 2, the tolerances in the file. A gap that is said is a warning, and one that is not said is a fault.
5. Finding 10, the hang, and 11, work without a limit.
6. Finding 5: add points near a saddle until a bound keeps the curve on one side, or refuse.
7. Findings 8, 9 and 12 as far as the time allows.

Take the ignore mark off each test that passes. Turn the styles `ODD` and `TOLERANT` of the writer into random tests with a fixed seed. Compare the volumes of public files before and after if they can be reached, each in a new empty folder, and put none of them into the repository. A review that found 5 of 10 waits at the end, so correct `docs/research/20-parasolid-files.md` or whichever note describes the reader: what it claims has to hold.
