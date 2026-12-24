# Accuracy

This tool compares the numerical functions of the kernel with arithmetic of 256 bits, which are 77 digits, and searches for the inputs on which they do worst. The results are in [research note 18](../../docs/research/18-accuracy.md).

```sh
cd tools/accuracy
python3 open.py                                     # a copy of the kernel in which everything is public
cargo build --release
target/release/accuracy                             # names the groups
target/release/accuracy polynomials 5               # one group, 5 seconds for each function
target/release/accuracy sections 20 "plane and"     # only the functions with this in their name
target/release/accuracy curves 5 "" parts           # sizes of ordinary parts only
```

Run `open.py` again after every change of the kernel.

For each function the output has the number of inputs, how many of them broke the promise, and the worst input for each measure of the error. Inputs are lists of hexadecimal floats. How a list turns into a surface or a curve is said in `shape.rs` and `crossings.rs`. A frame is its origin, its `z` and a hint for its `x`.

- `score` is what the search makes larger, mostly the error over the rounding of the numbers that go in.
- `abs` is the error itself, in millimetres where it is a length.
- "Looseness" is a bound divided by the smallest one that would hold.

The program is not a member of the workspace, because it needs the crate `rug`, which builds the libraries GMP and MPFR from source with `m4`, `make` and a C compiler. The reference uses formulas of its own. The search is random, so a function that comes out clean is not proved right.
