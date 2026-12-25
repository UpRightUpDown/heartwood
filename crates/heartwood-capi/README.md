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

The header has a part for each of these: primitives, booleans, holes, fillets and chamfers, transforms, drawings
and sweeps, mass and questions about points and rays, distances and clashes, topology,
choosing faces and edges, meshes, pictures, sections, STEP files, and Heartwood's own files
with many versions of a model.

## C++

[`include/heartwood.hpp`](include/heartwood.hpp) has types that own their objects, for C++11
and later. They release what they hold at the end of their scope, and turn a status into an
exception with its sentence. Everything in `heartwood.h` still works beside them, because
each type gives its object with `get()`. [`tests/owning.cpp`](tests/owning.cpp) shows
how they are used.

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

`tests/hostile.rs` calls every function with random and wrong arguments, and
`tests/threads.rs` uses the same objects from many threads at the same moment. The start of
`src/lib.rs` says how to add a function.

In a process made with `fork`, the kernel does its work in one thread, because the other
threads of the old process are not there. The results are the same.

Three tools look for mistakes that a test alone does not show. The first two need a nightly
Rust, and the last needs `valgrind`:

```sh
target=x86_64-unknown-linux-gnu
RUSTFLAGS=-Zsanitizer=address cargo +nightly test --profile quick -p heartwood-capi \
    --target $target --test hostile --test copies --test native --test threads
RUSTFLAGS=-Zsanitizer=thread HEARTWOOD_FUZZ=8000 HEARTWOOD_PATIENCE=200 \
    cargo +nightly test -Zbuild-std --profile quick -p heartwood-capi \
    --target $target --test hostile --test copies --test native --test threads

cargo test --profile quick -p heartwood-capi --test c_programs
cargo build --profile quick -p heartwood-capi
cd target/tmp/c_programs
LD_LIBRARY_PATH=../../quick valgrind --leak-check=full ./api_shared
LD_LIBRARY_PATH=../../quick valgrind --leak-check=full ./owning_shared
```

`valgrind` calls the table of objects and the threads of the pool "possibly lost". Both stay
until the program ends.
