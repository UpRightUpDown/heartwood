# Repair what the second review of the interfaces found

Start from `origin/kernel` and work on the branch `claude/interface-repairs`. The review is `docs/research/review-interfaces-2.md`, with its tests in `crates/heartwood-capi/tests/review_two.rs` and `python/tests/test_review_two.py`. You own `crates/heartwood-capi`, `crates/heartwood-io`, `crates/heartwood-cli` and `python`. Other builders add functions to the same files, so keep each repair small and in a commit of its own. `js/` belongs to somebody else.

You have about two hours. Hand over at 06:30 UTC at the latest, with whatever is finished and tested by then. Findings 1, 5 and 13 are repaired on `origin/kernel` in part: `heartwood_io::effect::fault_in` is the one test for faulty solids. Check that they are gone, also for `image`, `draw` and `save`. Then, in this order, pushing after each:

1. Finding 2: a hole starts where a ray from above meets the body first at its place, and a head that removes nothing is said. One function in the C interface for Python and the command line.
2. Finding 3: connect the reports of the kernel (`Made`, `Report`, `Trace` in `crates/heartwood`) to every boolean. If the kernel cannot give one yet, take the option and the promise out.
3. Finding 4: a tool that did nothing is always named, also in `hw_boolean` and `hw_subtract` if they can carry notes, and otherwise the header says that they do not.
4. Finding 11, the place in an error, and finding 7, degrees that are taken for radians.
5. Findings 8 and 9: one way to write files, `-o -` for all, endings that do not fit are refused, private files stay private, links stay links, control characters are escaped in JSON.
6. Finding 10: one limit on the work for all commands, given in bytes.
7. Findings 6 and 12, and from "one word for two things" the direction of `eye` and `view`, `closest` for a point inside, and points of two numbers in `translate`.

Take the ignore marks and expected failures off the tests that pass. Install mypy and run the whole Python suite, since it is skipped without a word when it is missing.
