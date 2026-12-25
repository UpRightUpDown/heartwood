# Sources for the Python package, the C interface and the command line

The standards and documentation that these parts follow, and what each decided. No code was copied.
The pages could not be opened from the machine where this was written, so the links and what is
said about each page are from memory.

| Part | Source | What it decided |
|---|---|---|
| Pictures (`heartwood-io/src/picture.rs`) | [Portable Network Graphics, third edition](https://www.w3.org/TR/png-3/); [RFC 1950](https://www.rfc-editor.org/rfc/rfc1950) and [RFC 1951](https://www.rfc-editor.org/rfc/rfc1951) for the compressed data | The format of the file |
| Wheel (`python/build_wheel`) | [PEP 427](https://peps.python.org/pep-0427/), [PEP 517](https://peps.python.org/pep-0517/), [PEP 660](https://peps.python.org/pep-0660/) | A build without any tool from elsewhere |
| Name of the wheel | [PEP 600](https://peps.python.org/pep-0600/) | `manylinux_2_34` says which glibc a system needs at least. The number is read from the library. |
| Types | [PEP 561](https://peps.python.org/pep-0561/) | The file `py.typed` |
| Processes made with `fork` | [POSIX, `pthread_atfork`](https://pubs.opengroup.org/onlinepubs/9799919799/functions/pthread_atfork.html); the documentation of [`rayon::ThreadPoolBuilder::use_current_thread`](https://docs.rs/rayon/latest/rayon/struct.ThreadPoolBuilder.html) | A thread of the new process is a pool of its own |
| Names of functions | [What a new reader of the package stumbled over](python-stranger.md), and the documentation of [CadQuery](https://cadquery.readthedocs.io), [build123d](https://build123d.readthedocs.io) and [OpenSCAD](https://openscad.org/documentation.html) | `hole` with `counterbore` and `countersink`, `regular_polygon`, diameters by name |

## One wheel for every Python

The package calls the library through `ctypes`, so no part of it depends on the version of
Python. The tag is `py3-none-` and the system. A module written against the interface of
CPython would need a wheel for each version, or its limited interface.

## A fork while threads are at work

`fork` copies only the thread that calls it. In the new process, work that is given to the
pool of threads waits forever. `multiprocessing` uses `fork` on Linux up to Python 3.13, so a
program that measured one body and then sent bodies to a `Pool` did not end. The library now
notices the `fork`, and each thread of the new process works alone.
