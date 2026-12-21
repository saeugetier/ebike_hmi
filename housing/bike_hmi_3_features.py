import collections
import math
import struct
from pathlib import Path

import build123d as bd
from bd_materials import plastics
from bd_materials.processes import fdm
from cad import model


SOURCE = Path(__file__).with_name("bike_hmi_3.stl")
FIT_TOLERANCE = 0.002
CONTACT_HOLES = ((-17.837, -10.487), (17.837, -10.487),
                 (-17.837, 11.013), (17.837, 11.013))


def planar_boundaries(path, height):
    edges = collections.Counter()
    with path.open("rb") as source:
        source.read(80)
        count = struct.unpack("<I", source.read(4))[0]
        for _ in range(count):
            source.read(12)
            triangle = [struct.unpack("<3f", source.read(12)) for _ in range(3)]
            source.read(2)
            if max(p[2] for p in triangle) - min(p[2] for p in triangle) > 0.0001:
                continue
            if abs(triangle[0][2] - height) > 0.0001:
                continue
            points = [(round(p[0], 5), round(p[1], 5)) for p in triangle]
            for a, b in zip(points, points[1:] + points[:1]):
                if a != b:
                    edges[tuple(sorted((a, b)))] += 1

    adjacency = collections.defaultdict(list)
    remaining = set()
    for (a, b), count in edges.items():
        if count == 1:
            adjacency[a].append(b)
            adjacency[b].append(a)
            remaining.add((a, b))

    loops = []
    while remaining:
        start, current = min(remaining)
        remaining.remove((start, current))
        points = [start, current]
        closed = False
        while True:
            candidates = sorted(
                point for point in adjacency[current]
                if tuple(sorted((current, point))) in remaining
            )
            if not candidates:
                break
            nxt = candidates[0]
            remaining.remove(tuple(sorted((current, nxt))))
            if nxt == start:
                closed = True
                break
            points.append(nxt)
            current = nxt
        if closed and len(points) > 3:
            area = abs(sum(
                points[i][0] * points[(i + 1) % len(points)][1]
                - points[(i + 1) % len(points)][0] * points[i][1]
                for i in range(len(points))
            )) / 2
            loops.append((area, points))
    return sorted(loops, key=lambda loop: -loop[0])


def circle_through(a, b, c):
    d = 2 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]))
    if abs(d) < 1e-8:
        return None
    aa = a[0] ** 2 + a[1] ** 2
    bb = b[0] ** 2 + b[1] ** 2
    cc = c[0] ** 2 + c[1] ** 2
    x = (aa * (b[1] - c[1]) + bb * (c[1] - a[1]) + cc * (a[1] - b[1])) / d
    y = (aa * (c[0] - b[0]) + bb * (a[0] - c[0]) + cc * (b[0] - a[0])) / d
    return x, y, math.hypot(a[0] - x, a[1] - y)


def fits_arc(points):
    circle = circle_through(points[0], points[len(points) // 2], points[-1])
    if circle is None:
        return False
    x, y, radius = circle
    if radius > 10000:
        return False
    if any(abs(math.hypot(p[0] - x, p[1] - y) - radius) > FIT_TOLERANCE for p in points):
        return False
    angles = [math.atan2(p[1] - y, p[0] - x) for p in points]
    steps = [math.atan2(math.sin(b - a), math.cos(b - a)) for a, b in zip(angles, angles[1:])]
    return abs(sum(steps)) < math.pi and (all(s >= -1e-5 for s in steps) or all(s <= 1e-5 for s in steps))


def fits_line(points):
    a, b = points[0], points[-1]
    length = math.hypot(b[0] - a[0], b[1] - a[1])
    if length < 1e-8:
        return False
    return all(
        abs((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / length
        <= FIT_TOLERANCE
        for p in points
    )


def profile(points):
    points = points + points[:1]
    edges = []
    i = 0
    while i < len(points) - 1:
        line_end = i + 1
        for j in range(i + 2, len(points)):
            if not fits_line(points[i:j + 1]):
                break
            line_end = j
        arc_end = i + 1
        for j in range(i + 3, len(points)):
            if not fits_arc(points[i:j + 1]):
                break
            arc_end = j
        if arc_end > line_end and arc_end >= i + 3:
            middle = points[(i + arc_end) // 2]
            edges.append(bd.Edge.make_three_point_arc(points[i], middle, points[arc_end]))
            i = arc_end
        else:
            edges.append(bd.Edge.make_line(points[i], points[line_end]))
            i = line_end
    wire = bd.Wire(edges)
    return bd.Face(wire)


def extrusion(face, bottom, height):
    return bd.extrude(face, amount=height, dir=(0, 0, 1)).translate((0, 0, bottom))


def cylinder(x, y, radius, bottom, height):
    return bd.Cylinder(
        radius, height, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ).translate((x, y, bottom))


@model
def bike_hmi_3_features():
    top = planar_boundaries(SOURCE, 1.5)
    groove = planar_boundaries(SOURCE, 0.0)
    bottom = planar_boundaries(SOURCE, -1.5)
    pocket = planar_boundaries(SOURCE, -0.6)
    pads = planar_boundaries(SOURCE, 1.2)
    if len(top) < 6 or len(groove) < 2 or len(bottom) < 3 or not pocket or len(pads) < 2:
        raise ValueError("STL profile boundaries are incomplete")

    outer = profile(top[0][1])
    groove_outer = profile(groove[0][1])
    groove_inner = profile(groove[1][1])
    cavity = profile(top[3][1])
    part = extrusion(outer, -1.5, 3.0)

    channel = extrusion(groove_outer, 0, 1.6) - extrusion(groove_inner, -0.1, 1.8)
    part = part - channel - extrusion(cavity, 0.3, 1.3)

    tall = [(-15.3, 15.6, 2.85), (15.0, 15.8, 2.915),
            (-17.3325, -24.55, 2.7), (17.4325, -24.45, 2.7)]
    small = [(x, y, 2.7) for x, y in CONTACT_HOLES]
    for x, y, radius in tall:
        part += cylinder(x, y, radius, 0.3, 3.1)
    for x, y, radius in small[:2]:
        part += cylinder(x, y, radius, 0.3, 0.9)
    for _, pad in pads[:2]:
        part += extrusion(profile(pad), 0.3, 0.9)
    for x, y, _ in tall[2:]:
        flare = bd.Cone(3.7, 2.7, 1.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
        part += flare.translate((x, y, 0.3))

    # The underside is a circular boss with two small side tabs.
    underside = cylinder(0, 0, 13.3, -5.9, 4.4)
    tabs = cylinder(0, 0, 14.4, -5.9, 2.0) & bd.Box(
        30, 7.6, 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ).translate((0, 0, -5.9))
    underside += tabs
    part += underside

    cuts = []
    for x, y, _ in tall:
        cuts.append(cylinder(x, y, 1.2, -1.6, 5.2))
        cuts.append(cylinder(x, y, 2.1, -1.6, 2.3))
    for x, y, _ in small:
        cuts.append(cylinder(x, y, 1.2, -1.6, 3.0))
        cuts.append(cylinder(x, y, 1.9, -1.6, 1.7))
    for _, slot in top[4:6]:
        cuts.append(extrusion(profile(slot), -1.6, 3.2))
    lower_pocket = profile(bottom[2][1]).translate((0, 0, -1.5))
    upper_pocket = profile(pocket[0][1]).translate((0, 0, -0.6))
    cuts.append(bd.loft([lower_pocket, upper_pocket], ruled=True))
    cuts.append(cylinder(0, -34.2, 1.7, -1.51, 1.11))
    part = part - cuts

    part.label = "bike_hmi_3_features"
    part.material = plastics.asa(process=fdm(layer_height_mm=0.2))
    part.color = "#8ea7b8"
    return part


if __name__ == "__main__":
    bike_hmi_3_features()
