"""A clock that counts only the time for which this process has a processor.

On a busy machine wall time favours short runs: they fit between two interruptions and long runs do not.
Processor time treats all kernels alike. On a quiet machine and one thread both clocks agree."""
import ctypes, os, sys, time


def counter():
    """Counts up while the process runs, in units of `rate`."""
    if sys.platform != "win32":
        return time.process_time
    # The usual clock of Windows moves in steps of 16 ms, so count cycles.
    k, n = ctypes.WinDLL("kernel32"), ctypes.c_uint64()
    k.GetCurrentProcess.restype = ctypes.c_void_p
    k.QueryProcessCycleTime.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint64)]
    me, out = k.GetCurrentProcess(), ctypes.byref(n)
    def cycles():
        k.QueryProcessCycleTime(me, out)
        return n.value
    return cycles


def rate():
    """Counts per second of a process that is not interrupted."""
    if sys.platform != "win32":
        return 1.0
    count, best = counter(), 0.0
    # Any interruption makes the count look slow. A busy machine leaves no long stretch without one, so
    # the best of many short ones counts.
    for _ in range(300):
        t, c = time.perf_counter(), count()
        while time.perf_counter() - t < 0.0005:
            pass
        best = max(best, (count() - c) / (time.perf_counter() - t))
    return best


def pin(core):
    """Keeps this process on one core. Must come before a kernel starts threads of its own."""
    import psutil
    if core is not None and hasattr(psutil.Process, "cpu_affinity"):
        psutil.Process().cpu_affinity([core])


def fastest_core():
    """The core that does a fixed piece of work in the least processor time. Laptops mix fast and slow
    cores. `None` where a process cannot be kept on one core."""
    import psutil
    if not hasattr(psutil.Process, "cpu_affinity"):
        return None
    me, count, found = psutil.Process(), counter(), []
    all_ = me.cpu_affinity()
    for core in all_:
        me.cpu_affinity([core])
        time.sleep(0.001)
        def once():
            c = count()
            sum(i * i for i in range(100_000))
            return count() - c
        found.append((min(once() for _ in range(5)), core))
    me.cpu_affinity(all_)
    return min(found)[1]
