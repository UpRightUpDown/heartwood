# Review the C interface, the Python package and the command line as a user and as an attacker

Follow `briefs/review.md`. Under review is `origin/kernel`: `crates/heartwood-capi`, `crates/heartwood-io`, `crates/heartwood-cli` and `python`. Three branches met there today: holes, choosing, patterns and images by one builder, drawings by a second, repairs by a third. So look above all at the places where they meet. Two functions that do the same, two words for one thing, one word for two things, an option that one path has and another lacks, and errors that say different things about the same fault are findings. Your branch is `claude/review-interfaces-2`, your tests go into `crates/heartwood-capi/tests/review_two.rs` and `python/tests/test_review_two.py`, and your report into `docs/research/review-interfaces-2.md`.

In addition to that brief:

- Install the package from a wheel into a fresh environment, and build ten real parts from the readme alone, without reading the code: a flange, an enclosure with a lid, a bracket with slots, a manifold block, a gear, a hinge, a pipe fitting, a heat sink, a threaded cap (as far as it goes), and an assembly with copies that is checked for clashes. Write down each time you were stuck, guessed wrong, or got an error that did not help. Do the same for three of them in C and with the command line.
- Compare the interface with CadQuery, build123d and the documentation of commercial kernels: what does somebody expect to find that is missing? Rank it by how often it is needed.
- Look for an answer that is wrong without an error, above all in the functions that choose faces and edges, in the notes about tools that did nothing, and in units.
- Look at the security of files from strangers: the size of what a file can ask for, names with control characters, paths, and links.
