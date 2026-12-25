"""Times the same calls as overhead.rs and overhead.c, through the package."""

import timeit

import heartwood as hw

a = hw.block(2, 2, 2)
b = hw.block(2, 2, 2, at=(1, 1, 1))


def measure(name, calls, f):
    """The fastest of many rounds, which is the one that nothing disturbed."""
    best = min(timeit.repeat(f, number=calls, repeat=200)) / calls
    print(f"{name:<10} {1e6 * best:9.3f} us")


measure("counts", 1000, lambda: a.is_empty)
measure("union", 100, lambda: a + b)
