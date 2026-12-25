# Drag a hole through a part

The page shows a plate with several hundred faces and a large hole that you can drag through it. At every step the kernel cuts the hole anew, meshes the result and draws it with WebGL 2. The page says how long each cut took. You can change the sizes, select a face to see what it is, and save the part as STEP or STL.

All of that happens in the browser. The kernel runs in a worker, so the page never waits for it. The page uses no build tools and loads nothing from other sites.

## Run it

1. Add the WebAssembly target to Rust, once:

   ```console
   rustup target add wasm32-unknown-unknown
   ```

2. Build the kernel in the root folder of the project:

   ```console
   cargo build --profile web --target wasm32-unknown-unknown --no-default-features -p heartwood-capi
   ```

3. Start a web server in the same folder. Browsers do not load modules from `file:` addresses, so a server is needed. Any server works, for example the one that comes with Python:

   ```console
   python -m http.server
   ```

4. Open <http://localhost:8000/examples/web/>.

If you have built [the package](../../js), the page takes the smaller module from there.

## Files

| File | What it holds |
|---|---|
| `part.js` | The part: a tray with posts and countersunk holes, and the hole that moves. |
| `part.worker.js` | What the worker does for the page: cut, find a face, write a file. |
| `page.js`, `index.html` | The page itself. |
| `view.js` | Drawing with WebGL, turning, zooming and dragging. |
| `test.mjs` | Tests of the part and of the package. Run them with `node examples/web/test.mjs`. |

[The package for JavaScript](../../js) has the kernel for pages of your own.
