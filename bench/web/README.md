# Heartwood and other kernels in WebAssembly

These programs measure what a page would see: solid modelling kernels as WebAssembly modules, called from JavaScript. They run in Node, which has the same engine as Chrome. The cases come from [bench/baselines](../baselines/cases.md), and so do their exact volumes.

The results are in [results/table.md](results/table.md). [Note 22](../../docs/research/22-webassembly.md) says what they mean and what was done about them.

## Repeat it

```sh
cd js && npm install && npm run build     # builds Heartwood, about three minutes
cd ../bench/web && npm install            # fetches the other kernels
node run.mjs                              # about 45 minutes on a quiet computer
node table.mjs
```

`npm install` runs no scripts of the packages if you add `--ignore-scripts`, and they need none.

Two kernels in Rust have no package for JavaScript. Their runners for the native benchmark also build for WASI. This adds them:

```sh
rustup target add wasm32-wasip1
mkdir -p ../../target/rivals

# truck
(cd ../baselines/runners/truck && CARGO_TARGET_DIR=../../../../target/truck \
  cargo build --release --target wasm32-wasip1)
cp ../../target/truck/wasm32-wasip1/release/bench-truck.wasm ../../target/rivals/truck.wasm

# springrep, in a folder with the adapter that bench/baselines/kernels.json names
RUSTUP_TOOLCHAIN=stable RUSTFLAGS="-C target-feature=+simd128" cargo \
  --config 'patch.crates-io.brep-protocol.path="HEARTWOOD/bench/baselines/protocol"' \
  build --release --target wasm32-wasip1
# copy its springrep-adapter.wasm to target/rivals/springrep.wasm

RIVALS_WASM=../../target/rivals node run.mjs --kernels springrep,truck
```

`node run.mjs --kernels heartwood --cases C1,C15` runs a part and keeps all other rows. `HEARTWOOD_WASM=FILE` measures another module of Heartwood, and with `--out FILE` the results go elsewhere.

## What is measured

- **Each case has a process of its own**, so no kernel gains or loses from the case before.
- **The first call** is timed after the kernel has started. In it, the engine compiles the functions that it needs. A visitor feels this one.
- **After warm-up** means the median of the calls after the first one, for a second or at least five calls. The inputs are built anew for each call and not timed. A case that takes over a minute in all is stopped.
- **A call is timed as a whole**, with all that a page has to do for it: lists of tools, copies of triangles, and temporary objects that have to be deleted. opencascade.js has no call that returns a mesh, so its triangles are fetched one by one, as its users do it. libcascade writes them into a file in its memory, which is one call.
- **All kernels read the same STEP file** in C17/import. OCCT 8 writes it, because most files come from OpenCASCADE and its relatives. The two kernels in Rust are the exception: their runners read what they wrote. In C27 the files are those of `bench/baselines/steps`.
- **A mesh has its number of triangles** beside the time, because a kernel that makes more of them has more to do. All get the same options.
- **A section** is the area for Heartwood and brepkit, and only the curves for OpenCASCADE, which has no call for the rest. So its result is not checked.
- **OCCT 8 in libcascade** keeps no history and does not look for solids that are inside out, which makes it quicker. occt-wasm has no such options.
- **Each result is checked** against the exact volume. Kernels of triangles have 128 segments to a circle and may be off by 0.2%.
- **The size** counts the module and the scripts that start it, as the packages have them.
- **The memory** is that of the WebAssembly module. It only grows, so its size after the repeats is the peak.

## The kernels

| Name | Package | Licence |
|---|---|---|
| OCCT 8 | [`occt-wasm`](https://www.npmjs.com/package/occt-wasm) 5.28.0 | LGPL-2.1 with exception |
| OCCT 7 | [`opencascade.js`](https://www.npmjs.com/package/opencascade.js) 2.0.0-beta | LGPL-2.1 |
| OCCT 8 | [`libcascade`](https://www.npmjs.com/package/libcascade) 3.1.0, which continues opencascade.js | LGPL-2.1 with exception |
| Margo | [`@margoengine/brep`](https://www.npmjs.com/package/@margoengine/brep) 1.0.1, plain JavaScript | Apache-2.0 |
| brepkit | [`brepkit-wasm`](https://www.npmjs.com/package/brepkit-wasm) 4.12.12 | AGPL-3.0 |
| solidcore | [`formcad`](https://www.npmjs.com/package/formcad) 0.40.0 | Apache-2.0 |
| Golf | [`@design-once/golf-js`](https://www.npmjs.com/package/@design-once/golf-js) 0.3.6 | MIT or Apache-2.0 |
| springrep | [`springrep`](https://crates.io/crates/springrep) 2.6.1, built for WASI | MIT or Apache-2.0 |
| truck | [truck](https://github.com/ricosjp/truck) at 32d7780, built for WASI | Apache-2.0 |
| Manifold | [`manifold-3d`](https://www.npmjs.com/package/manifold-3d) 4.0.0, triangles | Apache-2.0 |
| JSCAD | [`@jscad/modeling`](https://www.npmjs.com/package/@jscad/modeling) 2.13.0, triangles, plain JavaScript | MIT |

Not measured: `cadaclysm`, whose licence has to be accepted before use and is not an open one, and `replicad`, `brepjs` and `bitbybit`, which use OpenCASCADE. `occt-import-js` only reads files. The packages `truck` and `cadmium` on npm are not the kernels of these names.

## The same bits as the native program

```sh
rustup target add wasm32-wasip1
node bench/web/digest.mjs --opt
```

This builds `heartwood-bench` for this computer and for WebAssembly with the settings of the module, lets both work out the 9,000 results of `heartwood-bench digest`, and compares them line by line. It takes two minutes. `wasi.mjs` runs any program for WASI in this way, for example the native benchmark:

```sh
node bench/web/wasi.mjs target/wasm32-wasip1/web/heartwood-bench.wasm rows time C4
```
