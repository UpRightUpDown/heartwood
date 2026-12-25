"""The parts of python/examples/parts a second time, with OpenCASCADE through cadquery.

Each function gives a list of solids. Lists of points that define a part come from the
file of that part, everything else is written again.
"""

import sys
from math import cos, pi, sin, sqrt
from pathlib import Path

import cadquery as cq
from cadquery import Solid, Vector, Workplane

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python/examples/parts"))

import axial_resistor as resistor_data
import bottle as bottle_data
import cam as cam_data
import crankshaft as crank_data
import flange_b165_weld_neck as b165_data
import flange_en1092_weld_neck as en1092_data
import hexagon_bolt as bolt_data
import hexagon_bolt_threaded as screw_data
import hexagon_nut as nut_data
import hexagon_nut_threaded as threaded_nut_data
import honeycomb_plate as honeycomb_data
import hose_barb as barb_data
import piston as piston_data
import pipe_reducer as reducer_data
import rack as rack_data
import ring_gear as ring_data
import shaft_with_keyways as shaft_data
import spur_gear as spur_data
import t_slot_profile as slot_data
import turbine_wheel as turbine_data
import v_belt_pulley as pulley_data

Z = (0, 0, 1)


def cyl(r, h, at=(0, 0, 0), along=Z):
    return Solid.makeCylinder(r, h, Vector(*at), Vector(*along))


def box(x, y, z, at=(0, 0, 0)):
    return Solid.makeBox(x, y, z, Vector(*at))


def ring(shape, count):
    return [shape.rotate(Vector(0, 0, 0), Vector(*Z), 360 / count * i) for i in range(count)]


def move(shape, x, y, z):
    return shape.moved(cq.Location(Vector(x, y, z)))


def cut(shape, *tools):
    return shape.cut(*tools).clean()


def fuse(shape, *others):
    return shape.fuse(*others).clean()


def solids(shape):
    return shape.Solids()


def draw(plane, steps):
    """Lines and arcs through a point, as the lists of the parts have them."""
    last = steps[-1]
    wire = plane.moveTo(*(last[1] if isinstance(last[0], tuple) else last))
    for i, step in enumerate(steps):
        if isinstance(step[0], tuple):
            wire = wire.threePointArc(*step)
        elif i < len(steps) - 1 or isinstance(last[0], tuple):
            wire = wire.lineTo(*step)
    return wire.close()


def turn(steps):
    return draw(Workplane("XZ"), steps).revolve(360, (0, 0, 0), (0, 1, 0)).val()


def prism(points, height, z=0):
    return Workplane("XY", (0, 0, z)).polyline(points).close().extrude(height).val()


def hexagon(flats):
    """The corners of a hexagon with this width across flats."""
    return [(flats / sqrt(3) * cos(i * pi / 3), flats / sqrt(3) * sin(i * pi / 3)) for i in range(6)]


def cone(a, b, h, at=(0, 0, 0)):
    return Solid.makeCone(a, b, h, Vector(*at), Vector(*Z))


def flange_en1092_weld_neck():
    return solids(cut(turn(en1092_data.SECTION), *ring(cyl(9, 18, (62.5, 0, 0)), 4)))


def flange_en1092_blind():
    disc = Workplane().circle(69).extrude(3).faces(">Z").workplane().circle(100).extrude(17)
    return solids(disc.faces(">Z").workplane().polarArray(80, 0, 360, 8).hole(18).val())


def flange_b165_slip_on():
    disc = fuse(cyl(114.5, 22.3), cyl(67.5, 33), cyl(78.6, 2, (0, 0, -2)))
    return solids(cut(disc, cyl(58.05, 35, (0, 0, -2)), *ring(cyl(9.55, 30, (95.25, 0, -4)), 8)))


def flange_b165_weld_neck():
    return solids(cut(turn(b165_data.SECTION), *ring(cyl(9.55, 25, (63.5, 0, 0)), 8)))


def pipe_elbow():
    pipe = Workplane("XY").circle(30.15).circle(27.25)
    return solids(pipe.revolve(90, (76, 0, 0), (76, 1, 0)).val())


def _tee(r):
    return fuse(cyl(r, 128, (-64, 0, 0), (1, 0, 0)), cyl(r, 64))


def pipe_tee():
    return solids(cut(_tee(30.15), _tee(27.25)))


def pipe_reducer():
    outside, inside = ([(0, 0), *o, (0, 90)] for o in (reducer_data.OUTSIDE, reducer_data.INSIDE))
    return solids(cut(turn(outside), turn(inside)))


def _lateral(r):
    return fuse(cyl(r, 230, (-80, 0, 0), (1, 0, 0)), cyl(r, 150, (0, 0, 0), (1, 0, 1)))


def pipe_lateral():
    return solids(cut(_lateral(30.15), _lateral(27.25)))


def hexagon_bolt():
    head = prism(hexagon(18), 6.9, 60.6)
    head = head.intersect(cone(8.5 + 6.9 * 3**0.5, 8.5, 6.9, (0, 0, 60.6)))
    return solids(fuse(head, turn(bolt_data.SHANK)))


def hexagon_bolt_threaded():
    head = prism(hexagon(16), 6.4, 40)
    head = head.intersect(cone(7.6 + 6.4 * 3**0.5, 7.6, 6.4, (0, 0, 40)))
    return solids(fuse(head, turn(screw_data.SHANK)))


def _nut(corners, hole, height, circle):
    wide = circle + height * 3**0.5
    nut = prism(corners, height).intersect(cone(wide, circle, height))
    return cut(nut.intersect(cone(circle, wide, height)), turn(hole))


def hexagon_nut():
    return solids(_nut(hexagon(18), nut_data.HOLE, 10.8, 8.5))


def hexagon_nut_threaded():
    return solids(_nut(hexagon(16), threaded_nut_data.HOLE, 8.4, 7.6))


def washer():
    return solids(Workplane().circle(12).circle(6.5).extrude(2.5).val())


def spring_washer():
    saw = box(12, 1.5, 10, (0, -0.75, -5)).rotate(Vector(0, 0, 0), Vector(1, 0, 0), 20)
    return solids(cut(Workplane().circle(10.55).circle(6.1).extrude(2.5).val(), move(saw, 0, 0, 1.25)))


def ball_bearing():
    a = sqrt(4.128**2 - (14.5 - 16.909) ** 2)
    inner = [(10, -7), (14.5, -7), (14.5, -a), ((12.781, 0), (14.5, a)), (14.5, 7), (10, 7)]
    b = sqrt(4.128**2 - (19 - 16.591) ** 2)
    outer = [(23.5, -7), (23.5, 7), (19, 7), (19, b), ((20.719, 0), (19, -b)), (19, -7)]
    cage = Workplane("XY", (0, 0, -5)).circle(17.75).circle(15.75).extrude(10).val()
    cage = cut(cage, *ring(cyl(4.1, 20, along=(1, 0, 0)), 8))
    balls = ring(Solid.makeSphere(3.969, Vector(16.75, 0, 0), Vector(*Z), -90, 90, 360), 8)
    return [turn(inner), turn(outer), *solids(cage), *balls]


def _tube(outer, inner, height):
    return Workplane("XY", (0, 0, -height / 2)).circle(outer).circle(inner).extrude(height).val()


def roller_bearing():
    outer = cut(_tube(23.5, 19, 14), _tube(20.75, 18, 9))
    cage = cut(_tube(18, 16, 12), *ring(cyl(3.85, 9.2, (17, 0, -4.6)), 11))
    rollers = ring(cyl(3.75, 9, (17, 0, -4.5)), 11)
    return [*solids(outer), _tube(13.25, 10, 14), *solids(cage), *rollers]


def v_belt_pulley():
    wheel = turn(pulley_data.SECTION)
    return solids(cut(wheel, cyl(14, 50), box(8, 17.3, 50, (-4, 0, 0))))


def spur_gear():
    wheel = draw(Workplane(), spur_data.TEETH).extrude(20).val()
    wheel = fuse(wheel, cyl(15, 12, (0, 0, 20)))
    return solids(cut(wheel, cyl(8, 32), box(5, 10.3, 32, (-2.5, 0, 0))))


def ring_gear():
    gear = draw(Workplane(), ring_data.GAPS).extrude(15).val()
    return solids(cut(cyl(48, 15), gear, *ring(cyl(2.75, 15, (43, 0, 0)), 6)))


def rack():
    bar = Workplane("XZ").polyline(rack_data.OUTLINE).close().extrude(-20)
    tools = []
    for i in range(3):
        x = 20 + 42 * i
        tools += [cyl(3.3, 20, (x, 0, 7.5), (0, 1, 0)), cyl(5.5, 6.5, (x, 0, 7.5), (0, 1, 0))]
    return solids(cut(bar.val(), *tools))


def sprocket():
    wheel = fuse(cyl(37, 7.2), cyl(22.5, 28))
    pitch = 12.7 / 2 / sin(pi / 17)
    return solids(cut(wheel, *ring(cyl(4.3, 7.2, (pitch, 0, 0)), 17), cyl(10, 28)))


def shaft_with_keyways():
    hole = turn(shaft_data.HOLE)
    far = hole.mirror("XY", (0, 0, 75))
    small = Workplane("YZ", (8, 0, 25)).slot2D(40, 8, 90).extrude(10).val()
    large = Workplane("YZ", (12.5, 0, 105)).slot2D(40, 10, 90).extrude(10).val()
    return solids(cut(turn(shaft_data.SHAFT), hole, far, small, large))


def spline_shaft():
    splined = fuse(cyl(21, 80), *ring(box(23, 8, 80, (0, -4, 0)), 8)).intersect(cyl(23, 80))
    return solids(fuse(splined, cyl(18, 25, (0, 0, 80)), cyl(18, 15, (0, 0, -15))))


def bearing_housing():
    y = (0, 1, 0)
    base = Workplane("XZ").polyline([(-80, 0), (80, 0), (80, 15), (40, 15), (40, 45)])
    base = base.threePointArc((0, 85), (-40, 45)).lineTo(-40, 15).lineTo(-80, 15).close()
    tools = [cyl(23.5, 14, (0, 13, 45), y), cyl(14, 40, (0, 0, 45), y)]
    for x in (-31, 31):
        tools += [cyl(4.5, 90, (x, 20, 0)), cyl(7.5, 35, (x, 20, 55))]
    feet = Workplane().pushPoints([(-62, 20), (62, 20)]).slot2D(19, 11).extrude(15)
    whole = cut(base.extrude(-40).val(), *tools, *feet.vals())
    slab = box(200, 100, 45, (-100, -50, 0))
    return solids(whole.intersect(slab).clean()) + solids(cut(whole, slab))


def crankshaft():
    pieces, z = [cyl(25, 28)], 28
    for side in (1, -1, -1, 1):
        steps = [
            ((s[0][0] * side, s[0][1] * side), (s[1][0] * side, s[1][1] * side))
            if isinstance(s[0], tuple) else (s[0] * side, s[1] * side)
            for s in crank_data.WEB
        ]
        for at in (z, z + 38):
            pieces.append(draw(Workplane("XY", (0, 0, at)), steps).extrude(12).val())
        pieces += [cyl(22, 26, (0, 35 * side, z + 12)), cyl(25, 28, (0, 0, z + 50))]
        z += 78
    return solids(fuse(*pieces))


def connecting_rod():
    rod = fuse(cyl(32, 22, (0, 0, -11)), cyl(16, 18, (140, 0, -9)), box(140, 20, 14, (0, -10, -7)))
    pockets = [
        Workplane("XY", (78.5, 0, z)).slot2D(79, 12).extrude(4).val() for z in (3, -7)
    ]
    screws = [cyl(4, 80, (-40, y, 0), (1, 0, 0)) for y in (-27, 27)]
    bores = [cyl(22.5, 22, (0, 0, -11)), cyl(10, 18, (140, 0, -9))]
    return solids(cut(rod, *bores, *pockets, *screws))


def piston():
    x = (1, 0, 0)
    bosses = [cyl(17, 24, (15, 0, 25), x), cyl(17, 24, (-39, 0, 25), x)]
    return solids(cut(fuse(turn(piston_data.SECTION), *bosses), cyl(10.5, 90, (-45, 0, 25), x)))


def heat_sink():
    fins = [box(1.75, 75, 32, (6.55 * i, 0, 8)) for i in range(16)]
    holes = [cyl(1.7, 8, (x, y, 0)) for x in (17.3, 82.8) for y in (10, 65)]
    return solids(cut(fuse(box(100, 75, 8), *fins), *holes))


def _leaf(knuckles, gaps):
    y = (0, 1, 0)
    body = cut(box(25, 60, 2, (0, 0, 1)), *[box(3.5, 12.4, 2, (0, a - 0.2, 1)) for a in gaps])
    body = fuse(body, *[cyl(3, 12, (0, a, 0), y) for a in knuckles])
    screws = [cone(1.75, 3.75, 2, (a, b, 1)) for a, b in ((17, 10), (11, 30), (17, 50))]
    return cut(body, cyl(1.5, 60, (0, 0, 0), y), *screws)


def hinge():
    left, right = _leaf([0, 24, 48], [12, 36]), _leaf([12, 36], [0, 24, 48]).mirror("YZ")
    pin = fuse(cyl(1.5, 60, along=(0, 1, 0)), cyl(2.5, 1.5, along=(0, -1, 0)))
    return solids(left) + solids(right) + solids(pin)


def angle_bracket():
    bent = Workplane("XZ").moveTo(0, 60).lineTo(0, 5).radiusArc((5, 0), -5).lineTo(40, 0)
    bent = bent.lineTo(40, 2).lineTo(5, 2).radiusArc((2, 5), 3).lineTo(2, 60).close().extrude(-50)
    holes = [cyl(2.75, 2, (x, y, 0)) for x in (15, 30) for y in (12, 38)]
    slot = Workplane("YZ", (0, 25, 35)).slot2D(26.5, 6.5, 90).extrude(2).val()
    return solids(cut(bent.val(), *holes, slot))


def pipe_clamp():
    s = Workplane("XZ").moveTo(-32, 0).lineTo(-14.5, 0).radiusArc((-11, 3.5), -3.5).lineTo(-11, 8)
    s = s.threePointArc((0, 19), (11, 8)).lineTo(11, 3.5).radiusArc((14.5, 0), -3.5).lineTo(32, 0)
    s = s.lineTo(32, 1.5).lineTo(14.5, 1.5).radiusArc((12.5, 3.5), 2).lineTo(12.5, 8)
    s = s.threePointArc((0, 20.5), (-12.5, 8)).lineTo(-12.5, 3.5).radiusArc((-14.5, 1.5), 2)
    clamp = s.lineTo(-32, 1.5).close().extrude(20).val()
    return solids(cut(clamp, cyl(2.6, 1.5, (-24, -10, 0)), cyl(2.6, 1.5, (24, -10, 0))))


def _rounded(x, y, r, h, z=0.0):
    return Workplane("XY", (60, 40, z)).rect(x, y).extrude(h).edges("|Z").fillet(r).val()


def enclosure():
    shell = cut(_rounded(120, 80, 6, 35), _rounded(115, 75, 3.5, 40, 2.5))
    places = [(x, y) for x in (12, 108) for y in (12, 68)]
    ribs = [box(1.5, 75, 8, (x, 2.5, 2.5)) for x in (40, 80)] + [box(115, 1.5, 6, (2.5, 40, 2.5))]
    shell = fuse(shell, *[cyl(4, 25, (x, y, 2.5)) for x, y in places], *ribs)
    vents = Workplane("XZ").pushPoints([(25 + 5 * i, 22) for i in range(15)])
    vents = vents.slot2D(14.5, 2.5, 90).extrude(-2.5).vals()
    holes = [cyl(1.6, 20, (x, y, 7.5)) for x, y in places]
    return solids(cut(shell, *vents, *holes, cyl(6, 2.5, (117.5, 40, 20), (1, 0, 0))))


def enclosure_lid():
    lip = cut(_rounded(114.6, 74.6, 3.3, 3, -3), _rounded(111.6, 71.6, 1.8, 3, -3))
    tools = [_rounded(50, 30, 2, 2.5)]
    for x in (12, 108):
        for y in (12, 68):
            tools += [cyl(1.7, 1, (x, y, 0)), cone(1.7, 3.2, 1.5, (x, y, 1))]
    return solids(cut(fuse(_rounded(120, 80, 6, 2.5), lip), *tools))


def manifold_block():
    x, y = (1, 0, 0), (0, 1, 0)
    tools = [cyl(8, 160, (0, 22, 25), x), cyl(8, 160, (0, 58, 25), x), cyl(8, 36, (130, 22, 25), y)]
    for a in (25, 60, 95):
        for b in (22, 58):
            tools += [cyl(6, 25, (a, b, 25)), cyl(10, 12, (a, b, 38))]
    tools += [cyl(4.25, 50, (a, b, 0)) for a in (8, 152) for b in (8, 72)]
    return solids(cut(box(160, 80, 50), *tools))


def turbine_wheel():
    plane = cq.Plane((59, 0, 0), xDir=(0, 0, 1), normal=(1, 0, 0))
    blade = Workplane(plane).moveTo(-8, 0).threePointArc((0, 3.2), (8, 0))
    blade = blade.threePointArc((0, 1.2), (-8, 0)).close().extrude(26).val()
    return solids(fuse(turn(turbine_data.DISC), *ring(blade, 36)))


def bottle():
    outside, inside = ([(0, 200), *o] for o in (bottle_data.OUTSIDE, bottle_data.INSIDE))
    return solids(cut(turn(outside), turn(inside)))


def compression_spring():
    helix = cq.Wire.makeHelix(5, 40, 10)
    section = Workplane(cq.Plane((10, 0, 0), normal=(0, 10, 5 / (2 * pi)))).circle(1)
    return solids(section.sweep(Workplane(helix), isFrenet=True).val())


def chain_link():
    path = Workplane().moveTo(0, 9.6).lineTo(12.8, 9.6).threePointArc((22.4, 0), (12.8, -9.6))
    path = path.lineTo(0, -9.6).threePointArc((-9.6, 0), (0, 9.6)).close()
    return solids(Workplane("YZ", (0, 9.6, 0)).circle(4).sweep(path).val())


def _plate(x, z, thick, hole):
    s = Workplane("XY", (x, 0, z)).moveTo(0, -5.6).threePointArc((6.35, -4.2), (12.7, -5.6))
    s = s.threePointArc((18.3, 0), (12.7, 5.6)).threePointArc((6.35, 4.2), (0, 5.6))
    s = s.threePointArc((-5.6, 0), (0, -5.6)).close()
    return s.pushPoints([(0, 0), (12.7, 0)]).circle(hole).extrude(thick).val()


def roller_chain_link():
    def tube(x, outer, inner, height):
        return move(_tube(outer, inner, height), x, 0, 0)

    pins = [cyl(2.225, 17, (x, 0, -8.5)) for x in (0, 12.7)]
    outer = fuse(_plate(0, 5.8, 1.5, 2.225), _plate(0, -7.3, 1.5, 2.225), *pins)
    bushes = [tube(x, 3, 2.25, 11.4) for x in (12.7, 25.4)]
    inner = fuse(_plate(12.7, 4.1, 1.6, 3), _plate(12.7, -5.7, 1.6, 3), *bushes)
    return solids(outer) + solids(inner) + [tube(x, 4.25, 3.05, 7.7) for x in (12.7, 25.4)]


def soic8():
    s = Workplane("XZ", (0, -1.7, 0)).moveTo(1.95, 0.975).lineTo(2.15, 0.975)
    s = s.radiusArc((2.4, 0.725), 0.25).lineTo(2.4, 0.4).radiusArc((2.6, 0.2), -0.2)
    s = s.lineTo(3, 0.2).lineTo(3, 0).lineTo(2.6, 0).radiusArc((2.2, 0.4), 0.4)
    s = s.lineTo(2.2, 0.725).radiusArc((2.15, 0.775), -0.05).lineTo(1.95, 0.775).close()
    lead = s.extrude(0.41).val()
    leads = [move(lead, 0, 1.27 * i, 0) for i in range(4)]
    body = cut(box(3.9, 4.9, 1.5, (-1.95, -2.45, 0.15)), cyl(0.3, 0.1, (-1.3, -1.8, 1.55)))
    return solids(fuse(body, *leads, *[one.mirror("YZ") for one in leads]))


def pin_header():
    cells = [move(box(2.54, 5.08, 2.54, (-1.27, -1.27, 0)), 2.54 * i, 0, 0) for i in range(8)]
    base = fuse(*[
        Workplane(obj=c).edges("|Z").chamfer(0.5).val() for c in cells
    ])
    end = Workplane("XY", (0, 0, 8)).rect(0.64, 0.64).extrude(0.5, taper=0.4 * 180 / pi).val()
    pin = fuse(box(0.64, 0.64, 11, (-0.32, -0.32, -3)), end, end.mirror("XY", (0, 0, 2.5)))
    pins = [move(pin, 2.54 * i, 2.54 * j, 0) for i in range(8) for j in range(2)]
    return solids(fuse(base, *pins))


def axial_resistor():
    body = draw(Workplane("XY"), resistor_data.BODY).revolve(360, (0, 0, 0), (0, 1, 0)).val()
    body = body.rotate(Vector(0, 0, 0), Vector(0, 0, 1), -90)
    path = Workplane("XZ").moveTo(3.25, 0).lineTo(4, 0).radiusArc((5, -1), 1).lineTo(5, -6)
    wire = Workplane("YZ", (3.25, 0, 0)).circle(0.3).sweep(path).val()
    return solids(fuse(body, wire, wire.mirror("YZ")))


def chip_resistor():
    ceramic = box(1.5, 0.8, 0.41, (-0.75, -0.4, 0.02))
    end = cut(box(0.32, 0.8, 0.45, (-0.8, -0.4, 0)), ceramic)
    glass = box(0.96, 0.7, 0.03, (-0.48, -0.35, 0.43))
    return [ceramic, *solids(end), *solids(end.mirror("YZ")), glass]


def circuit_board():
    board = Workplane().center(80, 50).rect(160, 100).extrude(1.6).edges("|Z").fillet(3).faces(">Z").workplane(origin=(0, 0))
    vias = [(18 + 5.08 * i, 18 + 3.3 * j) for i in range(25) for j in range(20)]
    board = board.pushPoints(vias).hole(0.9).faces(">Z").workplane(origin=(80, 50))
    return solids(board.rect(150, 90, forConstruction=True).vertices().hole(3.2).val())


def honeycomb_plate():
    plane = cq.Plane((0, 0, 0), xDir=(0, 1, 0), normal=Z)
    cells = Workplane(plane).pushPoints([(y, -x) for x, y in honeycomb_data.CELLS])
    cells = cells.polygon(6, 16 / 3**0.5).extrude(10).solids().vals()
    return solids(cut(box(146, 98, 10), *cells))


def hose_barb():
    head = prism(hexagon(17), 7, 13)
    return solids(cut(fuse(head, turn(barb_data.BARB), turn(barb_data.STUB)), cyl(3.5, 7, (0, 0, 13))))


def handwheel():
    spokes = ring(cyl(6, 90, along=(1, 0, 0)), 3)
    wheel = fuse(cyl(20, 40, (0, 0, -20)), *spokes, Solid.makeTorus(90, 10))
    return solids(cut(wheel, cyl(8, 40, (0, 0, -20))))


def t_slot_profile():
    return solids(Workplane().polyline(slot_data.OUTLINE).close().circle(2.1).extrude(250).val())


def eye_bolt():
    eye = Solid.makeTorus(21, 6, Vector(0, 0, 34), Vector(0, 1, 0))
    return solids(fuse(eye, cyl(5.5, 13), cone(15, 11, 5), cyl(6, 20.5, (0, 0, -20.5))))


def cam():
    plate = fuse(draw(Workplane(), cam_data.OUTLINE).extrude(12).val(), cyl(14, 25))
    return solids(cut(plate, cyl(8, 25), box(5, 10.3, 25, (-2.5, 0, 0))))
