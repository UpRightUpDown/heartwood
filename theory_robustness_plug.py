import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
def t(name, f, want):
    try: b = f(); print(f'  {name:<34} volume off by {b.volume - want:+.3e} faces {len(b.faces)} {"WRONG" if abs(b.volume-want) > 1 else ""}')
    except Exception as e: print(f'  {name:<34} refused {e}')
a = blk((0,0,0),(100,100,10))
for h in (0, 1e-10, 1e-9, 2e-9, 4e-9, 4.1e-9, 5e-9, 9e-9, 1e-8, 5e-8, -1e-9, -1e-8, -5e-8, -9e-8):
    print(f'h = {h:.1e}')
    p = blk((20,20,5),(60,60,10+h)); w = 1e5
    t('plate + plug', lambda: a + p, w)
    t('plug + plate', lambda: p + a, w)
    q = blk((20,20,5),(60,60,10+h)).rotate(.3,(0,0,1))
    t('plate + turned plug', lambda: a + blk((30,30,5),(60,60,10+h)).rotate(.1,(0,0,1),(45,45,0)), w)
    t('plate + round plug', lambda: a + hw.cylinder(10, 5+h).translate(40,40,5), w)
    t('plate - plug', lambda: a - p, w - 1600*(5+h) if h < 0 else w - 8000)
    t('plate & plug', lambda: a & p, 1600*5)
    t('tall plug through the side', lambda: a + blk((20,-5,5),(60,60,10+h)), w + 40*5*5)
