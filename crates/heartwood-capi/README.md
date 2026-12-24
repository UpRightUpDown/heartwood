# heartwood-capi

The C interface of Heartwood, as a shared and a static library. The header
[`include/heartwood.h`](include/heartwood.h) describes every function, and works
from C99 and C++.

```c
#include <heartwood.h>
#include <stdio.h>

int main(void) {
    HwBody *block, *drill, *part;
    HwMass mass;

    hw_block(NULL, 20, 10, 5, &block);
    hw_cylinder(NULL, 3, 5, &drill);
    if (hw_subtract(block, drill, &part) != HW_OK || hw_mass(part, &mass) != HW_OK) {
        fprintf(stderr, "%s\n", hw_last_error());
        return 1;
    }
    printf("%.3f mm3\n", mass.volume);

    hw_free(part);
    hw_free(drill);
    hw_free(block);
    return 0;
}
```

It prints `964.657 mm3`: the drill stands on a corner of the block and takes a
quarter of a cylinder away.

[`examples/plate.c`](examples/plate.c) draws a profile, extrudes it, and saves the
body as STEP and STL.

The header has a part for each of these: primitives, booleans, transforms, drawings and
sweeps, mass and questions about points and rays, distances and clashes, topology, meshes,
sections, STEP files, and Heartwood's own files with many versions of a model.

## Build the library

Run `cargo build --release -p heartwood-capi`. Cargo writes these files to
`target/release`:

| System | Shared library | Static library |
|---|---|---|
| Linux | `libheartwood_capi.so` | `libheartwood_capi.a` |
| macOS | `libheartwood_capi.dylib` | `libheartwood_capi.a` |
| Windows | `heartwood_capi.dll`, linked through `heartwood_capi.dll.lib` | `heartwood_capi.lib` |

To compile a program on Linux or macOS, run:

```sh
cc program.c -Icrates/heartwood-capi/include -Ltarget/release -lheartwood_capi -lm
```

On Windows, define `HEARTWOOD_DLL` when you link the shared library:

```bat
cl /MD /DHEARTWOOD_DLL /Icrates\heartwood-capi\include program.c target\release\heartwood_capi.dll.lib
```

The static library needs `ntdll.lib`, `userenv.lib`, `ws2_32.lib`, `dbghelp.lib`
and `synchronization.lib` as well on Windows, and `-lpthread -ldl` on Linux.

## Build for WebAssembly

Run `cargo build --profile web --target wasm32-unknown-unknown --no-default-features
-p heartwood-capi`. The module imports nothing, so a page can load it without any
tools. [`js`](../../js) has a package for JavaScript on top of it, and
[`examples/web`](../../examples/web) a page.

## What the library checks

A call with a null pointer, a number that is not finite, a wrong size or an object
that was freed before gives an error and does nothing else. A panic inside the
library becomes `HW_ERROR_INTERNAL`. The start of the header lists the mistakes that
no library can detect, such as an array that is shorter than its count.

`tests/hostile.rs` calls every function with random and wrong arguments. The start
of `src/lib.rs` says how to add a function.
