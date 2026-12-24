# The flush plug again, with the whole scene turned off the axes. The result must not depend on that.
import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
def ask(f, want):
    try: v = f().volume - want; return f'{v:+10.3g}' + (' WRONG' if abs(v) > 1 else '')
    except Exception as e: return 'refused'
for h in (1e-9, 2e-9, 1e-8, 9e-8):
    for name, turn in [('along the axes', None), ('turned 0.001 rad', (1e-3, (1, 2, 3))), ('turned 0.7 rad', (.7, (1, 2, 3))), ('turned about z', (.7, (0, 0, 1)))]:
        m = (lambda b: b) if turn is None else (lambda b, t=turn: b.rotate(*t))
        a, p = m(blk((0,0,0),(100,100,10))), m(blk((20,20,5),(60,60,10+h)))
        r = m(hw.cylinder(10, 5+h).translate(40,40,5))
        print(f'h {h:.0e} {name:<18} plate+plug {ask(lambda: a+p, 1e5):<18} plate-plug {ask(lambda: a-p, 92000):<18} plate&plug {ask(lambda: a&p, 8000):<18} plate+round {ask(lambda: a+r, 1e5):<18} plate-round {ask(lambda: a-r, 1e5-500*3.141592653589793)}')
