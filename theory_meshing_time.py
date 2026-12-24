"""Time per triangle on one thread: smooth faces, plates and tubes with many
holes. Run: theory_meshing_time.py smooth|plate|tube"""
import sys, time, math, heartwood as hw
def show(name, b, c, a=0.5):
    """Wall time of the best run, and processor time over all runs: waking the
    worker thread costs milliseconds on a busy laptop."""
    t, cpu, runs, start = 1e9, time.process_time(), 0, time.perf_counter()
    while time.perf_counter() - start < 1.5:
        s = time.perf_counter(); m = b.mesh(chord=c, angle=a); t = min(t, time.perf_counter() - s); runs += 1
    cpu, k = (time.process_time() - cpu)/runs, len(m.triangles)
    print(f"{name}, chord {c}: {k} triangles, best {t*1e3:.2f} ms, {t*1e9/k:.0f} ns per triangle, processor {cpu*1e9/k:.0f} ns over {runs} runs, bad {len(m.bad_faces)}", flush=True)
def plate(k):
    b = hw.block(k, k, 1)
    for i in range(k):
        for j in range(k): b = b - hw.cylinder(0.3, 3, at=hw.Frame([i + 0.5, j + 0.5, -1]))
    return b
def tube(n, m):
    b = hw.cylinder(10, 2*m)
    for i in range(n):
        a = 2*math.pi*i/n
        for j in range(m): b = b - hw.cylinder(0.25, 4, at=hw.Frame([8*math.cos(a), 8*math.sin(a), 2*j + 1.0], [math.cos(a), math.sin(a), 0]))
    return b
w = sys.argv[1]
if w == 'smooth':
    for c in (1e-2, 1e-4): show('cylinder 5', hw.cylinder(5, 10), c)
    for c in (1e-2, 1e-3, 1e-4): show('ball 5', hw.sphere(5), c)
    for c in (1e-2, 1e-3): show('torus 5 2', hw.torus(5, 2), c)
if w == 'plate':
    for k in (4, 10, 20): show(f'plate with {k*k} holes', plate(k), 1e-2)
if w == 'tube':
    for n, m in ((8, 4), (16, 4), (16, 8), (16, 16), (24, 20)): show(f'cylinder with {n*m} blind holes', tube(n, m), 1e-2)
