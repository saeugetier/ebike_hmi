"""ASA/TPU FDM cover; seal the seams, screw heads and display gasket."""

import math
import build123d as bd
from OCP.BRepBuilderAPI import BRepBuilderAPI_NurbsConvert
from bd_materials import plastics
from bd_materials.processes import fdm
from cad import model
from cad.build123d import leaves

from bike_hmi_3_features import SOURCE, extrusion, planar_boundaries, profile
from bike_hmi_assembly import HEADER_HEIGHT_INCREASE, bike_hmi_assembly
from bike_hmi_seal import housing_gasket_print


BOTTOM = 1.5
ROOF_BOTTOM = 13.0 + HEADER_HEIGHT_INCREASE
TOP = 14.6 + HEADER_HEIGHT_INCREASE
FRONT_START = -19.5
FRONT_END = -42.5
FRONT_TOP = 5.4 + HEADER_HEIGHT_INCREASE
EDGE_RADIUS = 2.0
SCREEN_CENTER = (-0.07617869, -0.01067760)
SCREEN_RADIUS = 17.8
SCREEN_APERTURE = SCREEN_RADIUS - 0.2
DISPLAY_GROOVE_RADIUS = 19.25
BUTTONS = ((-8.39, -26.93), (8.374, -26.93))
BUTTON_TARGET_Z = 9.495
BUTTON_BOND_WIDTH = 2.5
BUTTON_FLEX_WIDTH = 1.5
BUTTON_THICKNESS = 0.8
BUTTON_STEM_RADIUS = 1.5
BUTTON_EDGE_GAP = 0.2
SIDE_WIDTH = 14.0
SIDE_HEIGHT = 11.0
SIDE_CENTER_RAISE = 0.5
SIDE_RADIUS = 2.5
SIDE_BOND_WIDTH = 2.0
SIDE_THICKNESS = 0.85
SIDE_CONTACT_DEPTHS = (2.354, 2.346, 2.346)
SIDE_BUMP_HEIGHT = 0.6
SIDE_BUMP_SPAN_X = 6.6
SIDE_BUMP_SPAN_Y = 3.6
HOUSING_GROOVE_DEPTH = 0.6
# Avoid coincident edges in the shell boolean without changing the practical fit.
HOUSING_GROOVE_OFFSET = 0.0001
SIDE_BUTTONS = (
    (-28.46, -0.04, 7.19 + SIDE_CENTER_RAISE, 1, 0),
    (28.4, 0.12, 7.19 + SIDE_CENTER_RAISE, -1, 0),
    (0.28, 27.93, 7.19 + SIDE_CENTER_RAISE, 0, -1),
)
SCREW_MOUNTS = (
    (-15.3, 15.6, -17.6, 17.9),
    (15.0, 15.8, 17.3, 18.3),
    (-17.3325, -24.55, -22.0, -25.7),
    (17.4325, -24.45, 22.0, -25.6),
)
INSERT_BORE = 3.2
INSERT_DEPTH = 4.0
MOUNT_BOTTOM = 4.96
MOUNT_TOP = 9.56
MOUNT_RADIUS = 3.3
MOUNT_RIB_WIDTH = 3.6


def cylinder(radius, height, bottom=0):
    return bd.Pos(0, 0, bottom) * bd.Cylinder(
        radius, height, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )


def side_placement(button, outside=0):
    x, y, z, nx, ny = button
    tangent = (0, 1, 0) if nx else (1, 0, 0)
    plane = bd.Plane(origin=(x, y, z), x_dir=tangent, z_dir=(nx, ny, 0))
    return plane.location * bd.Pos(0, 0, -outside)


def side_actuation_offset(position):
    return -SIDE_CENTER_RAISE * (position[3] or -position[4])


def roof_height(y):
    slope = roof_slope()
    return TOP + slope * min(0, y - FRONT_START)


def roof_slope():
    return (TOP - FRONT_TOP) / (FRONT_START - FRONT_END)


def top_button_mount(x, y):
    slope = roof_slope()
    scale = math.sqrt(1 + slope * slope)
    depth = (roof_height(y) - BUTTON_TARGET_Z) / scale
    mount_y = y - depth * slope / scale
    plane = bd.Plane(origin=(x, mount_y, roof_height(mount_y)),
                     x_dir=(1, 0, 0), z_dir=(0, slope, -1))
    return plane.location, depth


def below_roof(offset=0):
    points = [
        (-50, -55, -25),
        (-50, 35, -25),
        (-50, 35, TOP - offset),
        (-50, FRONT_START, TOP - offset),
        (-50, -55, roof_height(-55) - offset),
    ]
    face = bd.Face(bd.Wire.make_polygon(points, close=True))
    return bd.extrude(face, amount=100, dir=(1, 0, 0))


def top_button_outline(index):
    x, y = BUTTONS[index]
    mount, _ = top_button_mount(x, y)
    mount_y = mount.position.Y
    outer = profile(planar_boundaries(SOURCE, 1.5)[0][1])
    inset = bd.offset(outer, amount=-3.0)
    split = (BUTTONS[0][0] + BUTTONS[1][0]) / 2
    split_x = split + (-0.75 if index == 0 else 0.75)
    outer_x = -30 if index == 0 else 30
    section = bd.Pos((outer_x + split_x) / 2, -33.7) * bd.Rectangle(
        abs(outer_x - split_x), 25.4
    )
    face = inset.intersect(section).faces()[0]
    corners = [v for v in face.vertices()
               if abs(v.Y + 21.0) < 0.0001 or abs(v.X - split_x) < 0.0001]
    face = face.fillet_2d(0.9, corners)
    scale = math.sqrt(1 + roof_slope() ** 2)
    return face.transform_geometry(bd.Matrix([
        [1, 0, 0, -x],
        [0, -scale, 0, mount_y * scale],
        [0, 0, -1, 0],
        [0, 0, 0, 1],
    ]))


def top_button_aperture(index):
    return step_compatible_offset(top_button_outline(index), -BUTTON_BOND_WIDTH)


def step_compatible_offset(face, amount):
    offset = bd.offset(face, amount=amount).faces()[0]
    return bd.Shape.cast(BRepBuilderAPI_NurbsConvert(offset.wrapped, True).Shape()).faces()[0]


def remove_tiny_edge(face):
    edges = list(face.outer_wire().edges())
    small = [i for i, edge in enumerate(edges) if edge.length < 0.0001]
    if not small:
        return face
    assert len(small) == 1 and 0 < small[0] < len(edges) - 1
    index = small[0]
    before, after = edges[index - 1], edges[index + 1]
    points = ([before.position_at(i / 40) for i in range(41)] +
              [after.position_at(i / 20) for i in range(1, 21)])
    joined = bd.Edge.make_spline(points, tangents=[before.tangent_at(0), after.tangent_at(1)])
    return bd.Face(bd.Wire([*edges[:index - 1], joined, *edges[index + 2:]]))


def top_button_pocket(index):
    return remove_tiny_edge(step_compatible_offset(top_button_outline(index), BUTTON_EDGE_GAP))


def top_button(index):
    _, depth = top_button_mount(*BUTTONS[index])
    slope = roof_slope()
    membrane = extrusion(top_button_outline(index), 0, BUTTON_THICKNESS)
    direction = 1 if index == 0 else -1
    arrow = [(-3.15, -0.35), (0, -3.3), (3.15, -0.35),
             (1.2, -0.35), (1.2, 3.3), (-1.2, 3.3), (-1.2, -0.35)]
    arrow_face = bd.Face(bd.Wire.make_polygon(
        [(x, y * direction, 0) for x, y in arrow], close=True
    ))
    membrane = membrane.cut(extrusion(arrow_face, -0.01, 0.41))
    base = step_compatible_offset(top_button_aperture(index), -BUTTON_FLEX_WIDTH)
    platform = extrusion(base, BUTTON_THICKNESS, 0.4)
    wide = (bd.Pos(-0.5 * direction, 0, 1.05) * bd.Circle(2.0)).faces()[0]
    tip = (bd.Plane.XY.offset(1.5) * bd.Circle(BUTTON_STEM_RADIUS)).faces()[0]
    taper = bd.loft([wide, tip], ruled=True)
    stem = cylinder(BUTTON_STEM_RADIUS, depth + 4 * slope, 1.2)
    points = [(-4, -4, 0), (-4, 4, 0),
              (-4, 4, depth - 4 * slope),
              (-4, -4, depth + 4 * slope)]
    limit = bd.extrude(bd.Face(bd.Wire.make_polygon(points, close=True)),
                       amount=8, dir=(1, 0, 0))
    membrane += platform + (taper + stem).intersect(limit)
    membrane.label = "Taster_oben_TPU_hoch" if index == 0 else "Taster_oben_TPU_runter"
    membrane.material = plastics.tpu(process=fdm(layer_height_mm=0.2))
    membrane.color = "#191f24"
    return membrane


def side_outline():
    return bd.RectangleRounded(SIDE_WIDTH, SIDE_HEIGHT, SIDE_RADIUS).faces()[0]


def side_aperture():
    return bd.RectangleRounded(SIDE_WIDTH - 2 * SIDE_BOND_WIDTH,
                               SIDE_HEIGHT - 2 * SIDE_BOND_WIDTH, 0.8).faces()[0]


def single_solid(shape):
    solids = shape if isinstance(shape, bd.ShapeList) else shape.solids()
    assert len(solids) == 1
    return solids[0]


def side_skin(envelope, position, outline):
    placement = side_placement(position)
    patch = placement * extrusion(outline, -1.0, 5.0)
    inward = bd.Pos(position[3] * SIDE_THICKNESS,
                    position[4] * SIDE_THICKNESS, 0)
    return single_solid(single_solid(patch.intersect(envelope)).cut(inward * envelope))


def side_button(index):
    position = SIDE_BUTTONS[index]
    contact_depth = SIDE_CONTACT_DEPTHS[index]
    offset = side_actuation_offset(position)
    envelope = rounded_shell(profile(planar_boundaries(SOURCE, 1.5)[0][1]))
    placement = side_placement(position)
    membrane = side_skin(envelope, position, side_outline())
    local_envelope = placement.inverse() * envelope
    center_probe = bd.Pos(0, offset, 0) * cylinder(0.05, 5.0, -1.0)
    surface = single_solid(local_envelope.intersect(center_probe)).bounding_box().min.Z
    bump = bd.Sphere(1).transform_geometry(bd.Matrix([
        [SIDE_BUMP_SPAN_X / 2, 0, 0, 0],
        [0, SIDE_BUMP_SPAN_Y / 2, 0, offset],
        [0, 0, SIDE_BUMP_HEIGHT + 0.15, surface + 0.15],
        [0, 0, 0, 1],
    ]))
    stem = placement * bd.Pos(0, offset, surface + 0.35) * bd.Box(
        2.4, 1.4, contact_depth - surface - 0.35,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    slope_root = surface + 0.70
    slope_length = (contact_depth - slope_root) * 1.1
    support_profile = bd.Face(bd.Wire.make_polygon([
        (-1.2, offset - 0.7, slope_root),
        (-1.2, offset - 0.7, contact_depth),
        (-1.2, offset - 0.7 - slope_length, slope_root),
    ], close=True))
    support = placement * bd.extrude(support_profile, amount=2.4, dir=(1, 0, 0))
    button = placement.inverse() * (membrane + stem + support) + bump
    assert len(button.solids()) == 1 and button.is_valid
    button = bd.Pos(0, 0, SIDE_HEIGHT / 2) * bd.Rot(90, 0, 0) * button
    button.label = "Taster_seitlich_TPU"
    button.material = plastics.tpu(process=fdm(layer_height_mm=0.2))
    button.color = "#191f24"
    return button


def rounded_shell(outer):
    # Smooth two front contour kinks so the large edge fillet can pass them;
    # the original outline is restored at the mating face below.
    front_corners = [v for v in outer.vertices() if abs(v.Y + 36.4266) < 0.001]
    rounded_outline = outer.fillet_2d(3.0, front_corners)
    shell = extrusion(rounded_outline, BOTTOM, TOP - BOTTOM).intersect(below_roof())
    upper_edges = [
        edge for edge in shell.edges()
        if all(abs(p.Z - roof_height(p.Y)) < 0.0001
               for p in (edge.position_at(t) for t in (0, 0.5, 1)))
        and not all(abs(edge.position_at(t).Y - FRONT_START) < 0.0001
                    for t in (0, 0.5, 1))
    ]
    rear_edges = [edge for edge in upper_edges if edge.center().Y >= FRONT_START]
    front_midpoints = [bd.Vertex(edge.position_at(0.5)) for edge in upper_edges
                       if edge.center().Y < FRONT_START]
    shell = bd.fillet(rear_edges, radius=EDGE_RADIUS)
    front_edges = [min(shell.edges(), key=lambda edge: edge.distance_to(point))
                   for point in front_midpoints]
    assert all(edge.distance_to(point) < 0.001 for edge, point in zip(front_edges, front_midpoints))
    shell = bd.fillet(front_edges, radius=EDGE_RADIUS)
    shell += extrusion(outer, BOTTOM, 1.0)
    return shell


@model
def cover_print():
    profiles = planar_boundaries(SOURCE, 1.5)
    inside = profile(profiles[2][1])
    outer = profile(profiles[0][1])
    shell = rounded_shell(outer)
    envelope = shell
    cavity = extrusion(inside, BOTTOM - 0.1, TOP - BOTTOM + 0.2).intersect(
        below_roof(TOP - ROOF_BOTTOM)
    )
    shell -= cavity

    for x, y, wall_x, wall_y in SCREW_MOUNTS:
        angle = math.degrees(math.atan2(wall_y - y, wall_x - x))
        length = math.hypot(wall_x - x, wall_y - y)
        boss = bd.Pos(x, y, 0) * cylinder(MOUNT_RADIUS, MOUNT_TOP - MOUNT_BOTTOM, MOUNT_BOTTOM)
        rib = (bd.Pos(x, y, MOUNT_BOTTOM) * bd.Rot(0, 0, angle) *
               bd.Box(length + 1.0, MOUNT_RIB_WIDTH, MOUNT_TOP - MOUNT_BOTTOM,
                      align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN)))
        shell += (boss + rib).intersect(envelope)

    for button in SIDE_BUTTONS:
        pad = side_placement(button) * extrusion(side_outline(), -1.0, 4.5)
        shell += single_solid(pad.intersect(envelope))

    sx, sy = SCREEN_CENTER
    cuts = [
        bd.Pos(sx, sy, 0) * cylinder(SCREEN_APERTURE, TOP - ROOF_BOTTOM + 0.2, ROOF_BOTTOM),
        bd.Pos(sx, sy, 0) * cylinder(DISPLAY_GROOVE_RADIUS, 0.8, ROOF_BOTTOM),
        bd.Pos(-21.7, -0.04, 5.675) * bd.Box(6.5, 9.0, 7.35),
        bd.Pos(21.7, 0.12, 5.675) * bd.Box(6.5, 9.0, 7.35),
    ]
    connector = next(part for part in leaves(bike_hmi_assembly().shape)
                     if part.label == "Display_Anschluss_Naeherung")
    bounds = connector.bounding_box()
    connector_section = bd.section(connector, section_by=bd.Plane.XY.offset(bounds.center().Z))
    connector_clearance = bd.offset(connector_section, amount=0.35, kind=bd.Kind.INTERSECTION)
    cuts.append(extrusion(connector_clearance, bounds.min.Z - bounds.center().Z - 0.2,
                          bounds.size.Z + 0.4))
    seal_loops = planar_boundaries(SOURCE, 0.0)
    groove_profile = profile(seal_loops[0][1]).cut(profile(seal_loops[1][1]))
    groove_profile = bd.offset(groove_profile, amount=HOUSING_GROOVE_OFFSET,
                               kind=bd.Kind.INTERSECTION)
    seal_groove = extrusion(groove_profile, BOTTOM - 0.01, HOUSING_GROOVE_DEPTH + 0.01)
    cuts.append(seal_groove)
    for x, y, _, _ in SCREW_MOUNTS:
        cuts.append(bd.Pos(x, y, 0) * cylinder(INSERT_BORE / 2, INSERT_DEPTH, MOUNT_BOTTOM))
    for index, (x, y) in enumerate(BUTTONS):
        mount, _ = top_button_mount(x, y)
        cuts.append(mount * extrusion(top_button_aperture(index), -0.1, 2.0))
        pocket = top_button_pocket(index)
        cuts.append(mount * extrusion(pocket, -0.1, BUTTON_THICKNESS + 0.1))
    for button in SIDE_BUTTONS:
        cuts.append(side_placement(button) * extrusion(side_aperture(), -1.0, 6.0))
        pocket = bd.RectangleRounded(SIDE_WIDTH + 2 * BUTTON_EDGE_GAP,
                                     SIDE_HEIGHT + 2 * BUTTON_EDGE_GAP,
                                     SIDE_RADIUS + BUTTON_EDGE_GAP).faces()[0]
        cuts.append(side_skin(envelope, button, pocket))
        x, y, _, nx, ny = button
        tx, ty = ((0, 1) if nx else (1, 0))
        depth = 2.12
        entry = bd.Face(bd.Wire.make_polygon([
            (x + tx * t + nx * depth, y + ty * t + ny * depth, z)
            for t, z in ((-2.7, 1.49), (2.7, 1.49), (2.3, 4.6),
                         (2.3, 8.3), (-2.3, 8.3), (-2.3, 4.6))
        ], close=True))
        cuts.append(bd.extrude(entry, amount=8, dir=(nx, ny, 0)))
        body_space = side_placement(button) * bd.Pos(0, 0, 3.6) * bd.Box(
            9, 16, 8, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        entry_height = bd.Pos(0, 0, 1.49) * bd.Box(
            100, 100, 6.81, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        cuts.extend(body_space.intersect(entry_height).solids())
    shell = shell.cut(*cuts)
    assert len(shell.solids()) == 1 and shell.is_valid
    printed = bd.Pos(0, 0, TOP) * bd.Rot(180, 0, 0) * shell
    printed.label = "Oberteil_ASA"
    printed.material = plastics.asa(process=fdm(layer_height_mm=0.2))
    printed.color = "#435a68"
    return printed


@model
def top_button_print():
    return top_button(0)


@model
def top_button_down_print():
    return top_button(1)


@model
def side_button_print():
    return side_button(0)


@model
def side_button_right_print():
    return side_button(1)


@model
def side_button_rear_print():
    return side_button(2)


@model
def display_seal_print():
    outer = cylinder(18.9, 2.3)
    inner_lip = cylinder(SCREEN_APERTURE, 1.17, -0.01)
    inner_clearance = cylinder(17.9, 1.17, 1.15)
    seal = outer.cut(inner_lip, inner_clearance)
    connector = next(part for part in leaves(bike_hmi_assembly().shape)
                     if part.label == "Display_Anschluss_Naeherung")
    bounds = connector.bounding_box()
    clearance = 0.2
    pocket = bd.Pos(bounds.center().X, bounds.center().Y, bounds.min.Z - clearance) * bd.Box(
        bounds.size.X + 2 * clearance, bounds.size.Y + 2 * clearance,
        bounds.size.Z + 2 * clearance,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    placement = bd.Pos(*SCREEN_CENTER, ROOF_BOTTOM + 0.8) * bd.Rot(180, 0, 0)
    seal = seal.cut(placement.inverse() * pocket)
    assert len(seal.solids()) == 1 and seal.is_valid
    seal.label = "Displaydichtung_TPU"
    seal.material = plastics.tpu(process=fdm(layer_height_mm=0.2))
    seal.color = "#191f24"
    return seal


def screw_hardware():
    hardware = []
    for index, (x, y, _, _) in enumerate(SCREW_MOUNTS, 1):
        insert = cylinder(INSERT_BORE / 2, INSERT_DEPTH, MOUNT_BOTTOM).cut(
            cylinder(1.05, INSERT_DEPTH + 0.02, MOUNT_BOTTOM - 0.01)
        )
        insert = bd.Pos(x, y, 0) * insert
        insert.label = f"M2_Gewindeeinsatz_{index}"
        insert.color = "#c69b50"
        screw = cylinder(1.0, 8.0, 0.7).fuse(cylinder(1.9, 2.0, -1.3))
        screw = bd.Pos(x, y, 0) * screw
        screw.label = f"M2x8_Schraube_{index}"
        screw.color = "#9ca4a7"
        hardware.extend((insert, screw))
    return hardware


@model
def bike_hmi_with_cover():
    base = bike_hmi_assembly().shape
    cover = bd.Pos(0, 0, TOP) * bd.Rot(180, 0, 0) * cover_print().shape
    cover.label = "Oberteil"
    seal = bd.Pos(*SCREEN_CENTER, ROOF_BOTTOM + 0.8) * bd.Rot(180, 0, 0) * display_seal_print().shape
    seal.label = "Displaydichtung"
    housing_profile = bd.section(housing_gasket_print().shape, section_by=bd.Plane.XY.offset(0.75))
    housing_seal = bd.extrude(housing_profile, amount=1.5 + HOUSING_GROOVE_DEPTH).translate(
        (0, 0, -0.75)
    )
    housing_seal.label = "Gehaeusedichtung_Montagedarstellung"
    housing_seal.color = "#191f24"
    buttons = []
    top_buttons = (top_button_print(), top_button_down_print())
    for i, (x, y) in enumerate(BUTTONS, 1):
        mount, _ = top_button_mount(x, y)
        button = mount * top_buttons[i - 1].shape
        button.label = f"Taster_oben_{i}"
        buttons.append(button)
    side_buttons = (side_button_print(), side_button_right_print(), side_button_rear_print())
    for i, position in enumerate(SIDE_BUTTONS, 1):
        button = (side_placement(position) * bd.Rot(-90, 0, 0) * bd.Pos(0, 0, -SIDE_HEIGHT / 2) *
                  side_buttons[i - 1].shape)
        button.label = f"Taster_seitlich_{i}"
        buttons.append(button)
    return bd.Compound(children=[base, cover, seal, housing_seal, *buttons, *screw_hardware()],
                       label="Bike_HMI_mit_Oberteil")


if __name__ == "__main__":
    cover_print()
    top_button_print()
    top_button_down_print()
    side_button_print()
    side_button_right_print()
    side_button_rear_print()
    display_seal_print()
    housing_gasket_print()
    bike_hmi_with_cover()
