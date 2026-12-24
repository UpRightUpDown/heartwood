# Heartwood in a web page

The page makes a pipe flange, cuts its bore and bolt holes, meshes it and draws it
with WebGL 2. All of that happens in the browser. You can change the sizes, select a
face to see what it is, and save the part as STEP or STL.

It uses no build tools and loads nothing from other sites.

## Run it

1. Add the WebAssembly target to Rust, once:

   ```console
   rustup target add wasm32-unknown-unknown
   ```

2. Build the kernel in the root folder of the project:

   ```console
   cargo build --profile web --target wasm32-unknown-unknown --no-default-features -p heartwood-capi
   ```

3. Start a web server in the same folder. Browsers do not load modules from `file:`
   addresses, so a server is needed. Any server works, for example the one that comes
   with Python:

   ```console
   python -m http.server
   ```

4. Open <http://localhost:8000/examples/web/>.

To put the page on a site of your own, copy this folder and place
`target/wasm32-unknown-unknown/web/heartwood_capi.wasm` in it.

## Files

| File | What it holds |
|---|---|
| `heartwood.js` | A small wrapper around the C interface. Copy it into your own page. |
| `flange.js` | The part: cylinders, a union and a cut. |
| `view.js` | Drawing with WebGL, turning, zooming, and rays for selecting a face. |
| `page.js`, `index.html` | The page itself. |
| `test.mjs` | Tests of the wrapper and the part. Run them with `node examples/web/test.mjs`. |

## Use the wrapper

```js
import { load } from "./heartwood.js";

const kernel = await load("heartwood_capi.wasm");
const block = kernel.block(40, 30, 10);
const hole = kernel.cylinder(5, 10, [20, 15, 0]);
const part = block.subtract(hole);
console.log(part.mass.volume); // 11214.601836602551
```

Every operation gives a new body and leaves its inputs alone. JavaScript does not
release the memory of the kernel for you, so call `free()` on a body that you no longer
need. A mistake, such as a negative radius, throws a `HeartwoodError` with the text of
the kernel.

The wrapper covers what the page needs. The module exports every function of
[`heartwood.h`](../../crates/heartwood-capi/include/heartwood.h), and `Kernel.make`,
`Kernel.call` and `Kernel.list` reach them by name. To make a cone, for example:

```js
import { Body } from "./heartwood.js";

const cone = kernel.make(Body, "hw_cone", null, 10, 4, 20); // radii 10 and 4, height 20
```

## Limits

- The module runs on one thread, so a long boolean stops the page until it is done. Load
  the module in a worker when your parts are large.
- A fault inside the kernel stops the module for good. The wrapper then throws the same
  error for every later call, and the page has to load the module again.
