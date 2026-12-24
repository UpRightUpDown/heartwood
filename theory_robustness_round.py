import heartwood as hw
a = hw.block(100,100,10)
for h in (0, 1e-9, 2e-9, 1e-8, 9e-8, 2e-7):
    r = hw.cylinder(10, 5+h).translate(40,40,5)
    for name, f in [('plate - round', lambda: a-r), ('plate & round', lambda: a&r), ('plate + round', lambda: a+r)]:
        try:
            b = f()
            top = [x for x in b.faces if abs(x.center.z-10) < 1e-6] if hasattr(b.faces[0], 'center') else []
            line = [len(b.ray((40,40,30),(0,0,-1)))] if hasattr(b,'ray') else ''
            print(f'h {h:.0e} {name} faces {len(b.faces)} volume {b.volume:.9f} lumps {len(b.shells) if hasattr(b,"shells") else "?"} hits down the middle {line}')
        except Exception as e: print(f'h {h:.0e} {name} {type(e).__name__} {e}')
print([x for x in dir(a) if x[0] != '_'])
