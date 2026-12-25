# Instructions for agents

Heartwood is a kernel for solid models with exact boundaries. Read [how it works](docs/how-it-works.md) before you change the kernel, and the [decisions](docs/plan.md#decisions) before you change how something is represented.

## Where things are

| Directory | What is in it |
|---|---|
| `crates/heartwood` | The kernel. The only crate with geometry in it. |
| `crates/heartwood-step` | Reads and writes STEP files. |
| `crates/heartwood-xt` | Reads Parasolid files (`.x_t`, `.x_b`). |
| `crates/heartwood-io` | Picks a file format, writes meshes. Used by the C interface and the command line. |
| `crates/heartwood-capi` | The C interface, which is also the WebAssembly module. |
| `crates/heartwood-cli` | The program `heartwood`. |
| `crates/heartwood-bench` | Runs the benchmark cases and the random tests on Heartwood. |
| `crates/kernel-bench` | Measures any kernel on the cases of `bench/baselines/cases.json`. |
| `python` | The Python package, on top of the C interface. |
| `js` | The package for JavaScript, on top of the WebAssembly module. |
| `examples/web` | A page that cuts holes in the browser. |
| `bench` | The cases, the runners of 20 other kernels, a test suite by others, 88 mechanical parts, and a campaign over 10,728 real STEP files. |
| `tools` | `remote`, which runs commands on GitHub's machines. |
| `docs/research` | What papers and other kernels do, with sources. |

## Commands

```sh
cargo test --profile quick -p heartwood --lib boolean::   # the tests of one module
cargo test --profile quick -p heartwood --test boolean    # one file of tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo test --workspace                                    # everything, also C and Python
cargo run --release -p heartwood-bench -- C1 C4/N8        # the time of some cases
cargo run --release -p heartwood-bench -- fuzz            # random booleans, checked and audited
cargo run --release -p heartwood-bench -- digest          # a hash of 9,000 results, to see if a change alters bits
```

### Run long commands on GitHub's machines

`tools/remote` runs commands on GitHub's machines, with the files as they are in your worktree. You need no commit for it. Each command gets 4 cores of its own and all of them run at once, for free. The whole test suite takes about 3 minutes there. On a computer where several agents build, it has taken more than half an hour.

```sh
tools/remote "cargo test --locked --profile quick --workspace --no-fail-fast" \
             "cargo clippy --locked --workspace --all-targets -- -D warnings"
tools/remote -o windows-latest "cargo test --locked --profile quick -p heartwood-capi"
```

- Send every test suite, clippy run, random test and long search there. Run `cargo check` and single small tests on your own computer.
- Give each part a command of its own when the parts do not depend on each other. GitHub runs 20 commands at once for all agents together.
- Start it in the background and go on with work that needs no build.
- Measure times for the benchmark on a quiet computer, never there. The machines differ by about 30%. To see whether a change helps, run the old and the new version one after the other in one command.
- A program that calls Windows needs `-o windows-latest`.
- Everyone can read the files and the output, so send nothing secret.

If your branch does not have the script yet, use the one of another branch:

```sh
git fetch origin && git show origin/remote-runs:tools/remote > target/remote.sh
bash target/remote.sh "cargo test --profile quick -p heartwood --lib"
```

## Rules of the kernel

- A wrong solid is the worst result, and an error is better. An operation that cannot decide returns a typed error that says why in plain words. It never repairs, guesses or panics on bad input.
- Measure a contact once and give it a number. Later steps use the number. Two measurements of one thing can disagree.
- Decide from bounds and signs, not from samples. A search that samples in the hope of a hit misses the small loop.
- Follow the tolerance: points closer than `TOL` are the same point. A new constant needs a comment that says what it bounds.
- Results are the same bits on every machine and with any number of threads. Use `math::libm` functions through the module `math`, never `f64::sin`. Never let the order of a hash map or of threads reach the result.
- An operation leaves faces it did not touch as they are, with their numbers, and its time follows the size of the change. Write to a body only where it changes.
- `check` and `audit` are the judges. A new operation is tested with both, and with a volume from a closed form.

## Tests

- A repair starts with a test that fails. Reduce the input to the few numbers that matter.
- Test an operation at the origin, turned by any angle, far from the origin, and with its operands swapped.
- New operations also go into a random test with a fixed seed.

## Adding a function

1. Write it in `crates/heartwood`, with a comment that says what it returns and when it refuses.
2. Add it to the C interface. `crates/heartwood-capi/src/lib.rs` shows the steps with an example, and tests name each line that is missing.
3. Add it to the Python package, and to the command line if it makes sense in a shell.
4. Add a case with the exact answer to `bench/baselines/make_cases.py`, and the function to `crates/heartwood-bench/src/kernel.rs` and to the other runners that have it.

## Rules of the project

- Copy no code from other projects, whatever their licence. Read papers and documentation, and name the source in `docs/research`.
- Offsets and shells never go through a mesh, because of a patent. Decision 11 has the details.
- Write comments and documents in plain, whole sentences. Say why, where the code cannot.
