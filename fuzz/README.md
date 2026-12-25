# Fuzzing

These targets make inputs at random and keep those that reach new code. They look for
inputs that make Heartwood panic, hang, touch memory that is not its own, or give a wrong
solid. [REPORT.md](REPORT.md) says what the first long run found.

| Target | What an input is | What is checked |
|---|---|---|
| `step` | A STEP file. A mutator changes references, numbers, flags, lists and names of whole lines `#12=NAME(...)`, so that most files stay readable. | Reading, checking, meshing, writing, and reading again. |
| `native` | A file in Heartwood's own format. Lengths and check values are made right again after each change. | The same, a cut, and adding a version. |
| `script` | Up to 16 kernel operations on up to six bodies. | `check` and `audit` after each step, volumes that have to add up, and answers that have to agree with each other. |
| `capi` | Up to 24 calls of the C interface, with handles that are null, freed or of another kind. Every array has exactly the promised length. | Statuses, objects that leak, and memory with AddressSanitizer. |

This directory is a workspace of its own, so its dependencies do not reach the main
`Cargo.lock`.

## Run a target

You need a nightly toolchain and `cargo install cargo-fuzz`. Run this in the main
directory:

```sh
(cd fuzz && cargo run --example seeds)          # writes the inputs to start from
cargo +nightly fuzz build -s none script        # step, native and script are safe Rust
cargo +nightly fuzz build capi                  # with AddressSanitizer
fuzz/run.sh script 600 4                        # ten minutes with four processes
```

`fuzz/seeds` has 360 small inputs from the first long run, 180 kB in all. `run.sh` starts
from them and from `fuzz/corpus`, where it also puts what it finds interesting.

`run.sh` goes on after a fault. It keeps the smallest input for every cause in
`fuzz/findings/TARGET/CAUSE/input`, with a text and a few other inputs beside it. Inputs
that took too long or too much memory are in `fuzz/artifacts/TARGET`. At the end it fails
if there is a cause that [known.txt](known.txt) does not have.

## Look at a finding

```sh
P=fuzz/target/x86_64-unknown-linux-gnu/release/script
HEARTWOOD_SHOW=1 $P INPUT                       # prints every step with its numbers
HEARTWOOD_ONLY="contains is wrong" $P INPUT     # ends only for this cause
HEARTWOOD_ONLY="contains is wrong" cargo +nightly fuzz tmin -s none script INPUT
```

Then write a test with the few numbers that matter. Faults of the kernel that wait for a
repair are in `crates/heartwood/tests/found_by_fuzzing.rs`.

A new operation belongs into `src/script.rs`, and a new function of the C interface at the
end of the list in `src/capi.rs`. Numbers for operations come from `src/bytes.rs`.

## Which code was reached

```sh
cargo +nightly fuzz coverage script
```

It prints where it puts the profile, which `llvm-cov report` and `llvm-cov show` read.

## Memory checkers for the tests

```sh
# ThreadSanitizer, or AddressSanitizer with `address`
RUSTFLAGS=-Zsanitizer=thread cargo +nightly test -Zbuild-std \
    --target x86_64-unknown-linux-gnu -p heartwood -p heartwood-capi --test threads --test shared_objects

# Miri, which is about a thousand times slower than the processor
MIRIFLAGS="-Zmiri-disable-isolation -Zmiri-tree-borrows -Zmiri-ignore-leaks" HEARTWOOD_FUZZ=300 \
    cargo +nightly miri test -p heartwood-capi --test hostile
```

Miri cannot run the assembly in the crate `libm`. Before you start it, set
`libm = { version = "0.2", default-features = false }` in `crates/heartwood/Cargo.toml` of
a copy of the repository. Without `-Zmiri-tree-borrows`, add `--no-default-features`,
because the queue of `rayon` breaks the older rules for borrows.

## A job for GitHub Actions

It runs every Sunday, five minutes for each target. To use it, save it as
`.github/workflows/fuzz.yml`.

```yaml
name: fuzz
on:
  schedule:
    - cron: "17 3 * * 0"
  workflow_dispatch:
permissions:
  contents: read
jobs:
  fuzz:
    runs-on: ubuntu-latest
    timeout-minutes: 45
    strategy:
      fail-fast: false
      matrix:
        include:
          - { target: step, sanitizer: none }
          - { target: native, sanitizer: none }
          - { target: script, sanitizer: none }
          - { target: capi, sanitizer: address }
    steps:
      - uses: actions/checkout@v4
      - run: rustup toolchain install nightly --profile minimal
      - run: cargo install --locked cargo-fuzz
      # What was found interesting in the weeks before.
      - uses: actions/cache@v4
        with:
          path: fuzz/corpus
          key: corpus-${{ matrix.target }}-${{ github.run_id }}
          restore-keys: corpus-${{ matrix.target }}-
      - run: cd fuzz && cargo run --example seeds
      - run: cargo +nightly fuzz build -s ${{ matrix.sanitizer }} ${{ matrix.target }}
      - run: fuzz/run.sh ${{ matrix.target }} 300 4
      # Keeps only inputs that add something.
      - if: always()
        run: |
          mkdir -p fuzz/smaller
          fuzz/target/x86_64-unknown-linux-gnu/release/${{ matrix.target }} \
            -merge=1 -timeout=20 fuzz/smaller fuzz/corpus/${{ matrix.target }} &&
            rm -r fuzz/corpus/${{ matrix.target }} &&
            mv fuzz/smaller fuzz/corpus/${{ matrix.target }}
      - if: always()
        uses: actions/upload-artifact@v4
        with:
          name: findings-${{ matrix.target }}
          path: |
            fuzz/findings
            fuzz/artifacts
```
