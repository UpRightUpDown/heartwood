"""One join whose tops differ by d, then one cut whose plane meets the joined face at a small angle."""
import sys, math
import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
ds = [0, 1e-9, 5e-9, 1e-8, 2e-8, 5e-8, 9e-8]
print('R = refused at all four tolerances, c = the answer fails check(1e-7), w = volume wrong by more than 1e-3 mm3, . = right')
for order in ('A+B', 'B+A'):
    print(order, 'height of the step, d'); print('   angle ' + ''.join(f'{d:>8.0e}' for d in ds))
    for a in (.3, .1, .05, .03, .01, .003, .001, 3e-4, 1e-4, 3e-5, 1e-5):
        row = ''
        for d in ds:
            A, B = blk((0, 0, 0), (10, 10, 10)), blk((10, 0, 0), (20, 10, 10 + d))
            b = A + B if order == 'A+B' else B + A
            t = hw.block(400, 40, 40).translate(-200, -7, 0).rotate(a, (0, 1, 0)).translate(12.3, 0, 10)
            exact = 2000 - 0.5 * 100 * 0  # the slope takes the part of the top right of x = 12.3
            h = (20 - 12.3) * math.tan(a)
            exact = 2000 - 0.5 * 7.7 * h * 10
            try:
                r = b - t
                s = ''
                try: r.check(1e-7)
                except Exception: s += 'c'
                if abs(r.volume - exact) > 1e-3: s += 'w'
                row += f'{s or ".":>8}'
            except Exception as e: row += f'{"R":>8}'
        print(f'{a:>8.0e} {row}')
