# Review a branch by trying to break it

You are the first person besides its builder who looks at this branch. Your message says which branch, which files, and where to push. You review, you do not repair: the builder is still at work and repairs what you find.

A wrong solid without an error is the worst result a kernel can give, a panic or a hang comes next, then a refusal of an ordinary input, then slowness. Look for them in this order.

1. Read the code of the branch completely, with the theory it rests on (docs/research, your message names the notes). For each function that decides something, ask: what does it assume, who guarantees that, and what happens when it is not so? Look above all for decisions made from samples, for two measurements of the same thing, for bounds that a comment claims without a reason, for tests with a tolerance that fits one size only, for cases that a `match` or an early return leaves out, and for errors that are swallowed.
2. Write down for every public function what it promises, as a user would read it, and compare it with what commercial kernels promise for the same operation.
3. Try to break it. Write a random test with a fixed seed of your own, not the builder's: sizes over many decades (1e-3 to 1e5), ratios up to 1e6, offsets from special positions between 1e-9 and 1e-1, turned, far from the origin (up to 1e6 mm), mirrored, small features beside large ones, inputs that touch themselves almost, chains of three or more operations, the results of booleans as inputs. Judge with `check`, `audit`, the volume from a closed form or from a judge that shares no code (triangles from formulas, sampling of a formula for inside and outside, Pappus and Steiner formulas), and with laws: an operation and its opposite, two ways to the same body, order that must not matter, moving the input moves the output.
4. Compare with OpenCASCADE where it helps (`pip install cadquery-ocp`): which ordinary inputs does it do that we refuse, and the reverse?
5. Reduce each finding to a test of a few lines with plain numbers, in the new file that your message names, each marked `#[ignore = "what is wrong"]`. Name the function and the line, and say what you would change.
6. Measure how the time grows with the number of faces and segments, and name everything that grows faster than it has to.
7. Read the tests of the branch: which promise has no test, and which test would still pass if the function were wrong? Break the code on purpose in ten places and see whether a test notices.

End with a report as your last message, and commit it as docs/research/review-<branch>.md on your branch: the findings in the order of the damage they do, each with its input, the cause, the place and the proposed repair; the refusals of ordinary inputs; the growth of the time; the tests that are missing; and a grade from 0 to 10 with the reason.
