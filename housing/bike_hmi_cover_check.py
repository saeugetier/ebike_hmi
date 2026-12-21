import build123d as bd
from OCP.BRepAdaptor import BRepAdaptor_Surface
from cad.build123d import leaves

from bike_hmi_3_features import SOURCE, bike_hmi_3_features, circle_through, extrusion, planar_boundaries, profile
from bike_hmi_cover import (
    BUTTONS, HOUSING_GROOVE_DEPTH, HOUSING_GROOVE_OFFSET, INSERT_BORE, INSERT_DEPTH, MOUNT_BOTTOM, MOUNT_RADIUS, SCREW_MOUNTS, SIDE_BUTTONS,
    SIDE_BUMP_HEIGHT, SIDE_CONTACT_DEPTHS, SIDE_THICKNESS,
    DISPLAY_GROOVE_RADIUS, ROOF_BOTTOM, TOP, SCREEN_CENTER, SCREEN_RADIUS,
    below_roof, bike_hmi_with_cover, cylinder, roof_height, rounded_shell,
    side_actuation_offset, side_aperture, side_outline, side_placement, side_skin, top_button_down_print,
    top_button_aperture, top_button_mount, top_button_outline, top_button_pocket, top_button_print,
)
from bike_hmi_seal import housing_gasket_print


def solids(shape):
    if shape is None:
        return []
    if isinstance(shape, (list, tuple, bd.ShapeList)):
        return [solid for item in shape for solid in solids(item)]
    return list(shape.solids())


def volume(shape):
    return sum(s.volume for s in solids(shape))


def one(parts, label):
    found = [part for part in parts if part.label == label]
    assert len(found) == 1, (label, len(found))
    return found[0]


if __name__ == "__main__":
    parts = leaves(bike_hmi_with_cover().shape)
    cover = one(parts, "Oberteil")
    seal = one(parts, "Displaydichtung")
    screen = next(p for p in parts if p.label == "Cylinder" and
                  abs(p.bounding_box().size.X - 35.6) < 0.01)
    switches = [p for p in parts if p.label.startswith("SW_Push_")]
    actuators = [p for p in parts if p.label == "Actuator"]
    assert len(switches) == 2 and len(actuators) == 3

    for kind, targets, count in (("Taster_oben", switches, 2), ("Taster_seitlich", actuators, 3)):
        for index in range(1, count + 1):
            button = one(parts, f"{kind}_{index}")
            gap = min(button.distance_to(target) for target in targets)
            if kind == "Taster_oben":
                assert 0.18 < gap < 0.22, (kind, index, gap)
            else:
                target = min(targets, key=button.distance_to)
                assert gap < 1e-5 and volume(button.intersect(target)) < 1e-6
            print(f"{kind}_{index}: {gap:.3f} mm contact gap")

    for index, (x, y) in enumerate(BUTTONS):
        mount, _ = top_button_mount(x, y)
        actual = mount.inverse() * one(parts, f"Taster_oben_{index + 1}")
        assert abs(actual.bounding_box().min.Z) < 1e-5
        surface_probe = bd.Pos(0, 6, 0) * cylinder(0.1, 0.02, 0.01)
        assert volume(actual.intersect(surface_probe)) > surface_probe.volume * 0.99
        outline = top_button_outline(index)
        pad = extrusion(outline, 0.82, 0.03)
        aperture = top_button_aperture(index)
        assert abs(outline.outer_wire().distance_to(aperture.outer_wire()) - 2.5) < 0.01
        wrong_aperture = bd.offset(outline, amount=-1.5).faces()[0]
        assert abs(outline.outer_wire().distance_to(wrong_aperture.outer_wire()) - 2.5) > 0.01
        inner = bd.offset(aperture, amount=-0.05).faces()[0]
        opening = mount * extrusion(inner, 0.01, 1.8)
        assert volume(cover.intersect(opening)) < 1e-5
        assert volume(cover.fuse(opening).intersect(opening)) > 1
        clearance = bd.offset(aperture, amount=0.05).faces()[0]
        hole = extrusion(clearance, 0.81, 0.05)
        landing = mount * pad.cut(hole)
        assert volume(cover.intersect(landing)) > landing.volume * 0.999
        fault = mount * bd.Pos(0, -8, 0) * cylinder(0.35, 0.1, 0.8)
        assert volume(cover.cut(fault).intersect(landing)) < landing.volume * 0.999

    for index, button in enumerate((top_button_print().shape, top_button_down_print().shape)):
        stem_radii = [BRepAdaptor_Surface(face.wrapped).Cylinder().Radius()
                      for face in button.faces() if face.geom_type == bd.GeomType.CYLINDER]
        assert any(abs(radius - 1.5) < 0.001 for radius in stem_radii)
        section_z = 0.8001
        section = bd.section(button, section_by=bd.Plane.XY.offset(section_z)).faces()[0]
        aperture_edge = top_button_aperture(index).outer_wire().translate((0, 0, section_z))
        assert abs(aperture_edge.distance_to(section.outer_wire()) - 1.5) < 0.01
        enlarged = bd.offset(section, amount=0.5).faces()[0]
        assert aperture_edge.distance_to(enlarged.outer_wire()) < 1.1
        direction = 1 if index == 0 else -1
        wide_base = bd.Pos(-4 * direction, 0, 0) * cylinder(0.1, 0.1, 0.9)
        assert volume(button.intersect(wide_base)) > 0.003
        notch = bd.Pos(1.8, -direction, 0) * cylinder(0.1, 0.1, 0.05)
        reverse = bd.Pos(1.8, direction, 0) * cylinder(0.1, 0.1, 0.05)
        near_bottom = bd.Pos(1.8, -direction, 0) * cylinder(0.1, 0.001, 0.398)
        below_bottom = bd.Pos(1.8, -direction, 0) * cylinder(0.1, 0.001, 0.401)
        backing = bd.Pos(1.8, -direction, 0) * cylinder(0.1, 0.1, 0.41)
        assert volume(button.intersect(notch)) < 1e-6
        assert volume(button.intersect(reverse)) > 0.003
        assert volume(button.intersect(near_bottom)) < 1e-6
        assert volume(button.intersect(below_bottom)) > below_bottom.volume * 0.99
        assert volume(button.intersect(backing)) > 0.003

    for index, (x, y) in enumerate(BUTTONS, 1):
        button = one(parts, f"Taster_oben_{index}")
        switch = min(switches, key=lambda target: target.distance_to(button))
        contact_slice = bd.Pos(x, y, 9.28) * bd.Box(
            6, 6, 0.04, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        pressed = bd.Pos(0, 0, -0.21) * button
        contact = solids(pressed.intersect(switch))
        assert sum(volume(part.intersect(contact_slice)) for part in contact) > 1e-5

    screen_gap = seal.distance_to(screen)
    print(f"Display seal gap: {screen_gap:.6f} mm")
    assert 0.098 < screen_gap < 0.102, screen_gap
    assert volume(cover.intersect(screen)) < 1e-6
    connector = one(parts, "Display_Anschluss_Naeherung")
    assert volume(cover.intersect(connector)) < 1e-6
    assert cover.distance_to(connector) > 0.19
    assert volume(seal.intersect(connector)) < 1e-6
    connector_gap = seal.distance_to(connector)
    assert connector_gap > 0.19, connector_gap
    assert volume(seal.intersect(connector.translate((0, 0, 0.21)))) > 1e-5
    lip_section = bd.section(seal, section_by=bd.Plane.XY.offset(ROOF_BOTTOM)).faces()
    assert len(lip_section) == 1 and len(lip_section[0].inner_wires()) == 1
    print(f"Display connector gap: {connector_gap:.3f} mm; upper sealing lip is continuous.")
    sx, sy = SCREEN_CENTER
    for radius, expected_empty in ((DISPLAY_GROOVE_RADIUS - 0.02, True),
                                   (DISPLAY_GROOVE_RADIUS + 0.02, False)):
        probe = bd.Pos(sx + radius, sy, 0) * cylinder(0.005, 0.02, ROOF_BOTTOM + 0.4)
        occupied = volume(cover.intersect(probe))
        assert (occupied < 1e-7 if expected_empty else occupied > probe.volume * 0.99)
    assert abs(DISPLAY_GROOVE_RADIUS - 18.9 - 0.35) < 1e-6
    print("Display groove radial clearance: 0.350 mm, nominal.")
    for dx, dy in ((0.3, 0), (-0.3, 0), (0, 0.3), (0, -0.3)):
        moved_seal = seal.translate((dx, dy, 0))
        moved_screen = screen.translate((dx, dy, 0))
        moved_connector = connector.translate((dx, dy, 0))
        intersections = tuple(volume(cover.intersect(part)) for part in
                              (moved_seal, moved_screen, moved_connector))
        print(f"Display shift ({dx:+.1f}, {dy:+.1f}) mm, cover intersections "
              f"(seal, screen, connector): {intersections}")
        assert max(intersections) < 1e-5
    hole = bd.Pos(sx, sy, TOP - 0.6) * bd.Cylinder(
        SCREEN_RADIUS - 0.2, 0.2, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    assert volume(cover.intersect(hole)) < 1e-5
    oversized_hole = bd.Pos(sx, sy, TOP - 0.6) * bd.Cylinder(
        SCREEN_RADIUS - 0.1, 0.2, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    assert volume(cover.intersect(oversized_hole)) > 1
    ring_outer = bd.Pos(sx, sy, TOP - 0.6) * bd.Cylinder(
        SCREEN_RADIUS, 0.2, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    assert volume(cover.intersect(ring_outer)) > 4

    loops = planar_boundaries(SOURCE, 0.0)
    lower = one(parts, "Gehaeuse")
    original_lower = bike_hmi_3_features().shape
    assert volume(lower.cut(original_lower)) < 1e-5
    assert volume(original_lower.cut(lower)) < 1e-5
    channel = extrusion(profile(loops[0][1]), 0, 1.5).cut(
        extrusion(profile(loops[1][1]), 0, 1.5)
    )
    gasket = housing_gasket_print().shape
    assert abs(gasket.bounding_box().size.Z - 2.25) < 0.001
    gasket_section = bd.section(gasket, section_by=bd.Plane.XY.offset(0.75)).faces()[0]
    assert abs(gasket_section.outer_wire().distance_to(gasket_section.inner_wires()[0]) - 1.4) < 0.01
    assembled_gasket = one(parts, "Gehaeusedichtung_Montagedarstellung")
    upper_profile = bd.offset(profile(loops[0][1]).cut(profile(loops[1][1])),
                              amount=HOUSING_GROOVE_OFFSET, kind=bd.Kind.INTERSECTION)
    upper_face = upper_profile.faces()[0]
    gasket_in_plane = gasket_section.translate((0, 0, -0.75))
    for groove_edge, gasket_edge in (
        (upper_face.outer_wire(), gasket_in_plane.outer_wire()),
        (upper_face.inner_wires()[0], gasket_in_plane.inner_wires()[0]),
    ):
        assert abs(groove_edge.distance_to(gasket_edge) - 0.1) < 0.001
    upper_channel = extrusion(upper_profile, 1.5, HOUSING_GROOVE_DEPTH)
    both_channels = channel.fuse(upper_channel)
    assert volume(assembled_gasket.cut(both_channels)) < 1e-4
    assert volume(assembled_gasket.intersect(cover)) < 1e-4
    assert volume(cover.intersect(upper_channel)) < 1e-5
    assert volume(cover.fuse(upper_channel).intersect(upper_channel)) > 1
    assert volume(cover.intersect(upper_channel.translate((0, 0, HOUSING_GROOVE_DEPTH)))) > 1
    available_volume = volume(both_channels)
    fill_ratio = gasket.volume / available_volume
    compression = gasket.bounding_box().size.Z - (1.5 + HOUSING_GROOVE_DEPTH)
    assert fill_ratio < 1
    assert abs(compression - 0.15) < 0.001
    print(f"Uncompressed gasket volume / combined groove volume: {fill_ratio:.2%}.")
    print(f"Nominal gasket compression: {compression:.3f} mm.")
    gasket_top = bd.extrude(gasket_section, amount=0.05).translate((0, 0, 0.75))
    gasket_top = gasket_top.translate((0, 0, HOUSING_GROOVE_DEPTH))
    gasket_support = volume(cover.intersect(gasket_top)) / gasket_top.volume
    print(f"Gasket upper-face support: {gasket_support:.2%}; unsupported areas are not sealed by compression.")
    bounds = [(part, part.bounding_box()) for part in parts
              if not part.label.startswith(("M2_Gewindeeinsatz_", "M2x8_Schraube_"))]
    for index, (x, y, _, _) in enumerate(SCREW_MOUNTS, 1):
        insert = one(parts, f"M2_Gewindeeinsatz_{index}")
        assert abs(insert.bounding_box().size.Z - 4.0) < 1e-6
        assert volume(cover.intersect(insert)) < 1e-5
        insert_space = bd.Pos(x, y, 0) * cylinder(INSERT_BORE / 2 - 0.01, INSERT_DEPTH - 0.02,
                                                 MOUNT_BOTTOM + 0.01)
        assert volume(cover.intersect(insert_space)) < 1e-5
        assert volume(cover.fuse(insert_space).intersect(insert_space)) > 1
        cap = bd.Pos(x, y, 0) * cylinder(1.3, 0.2, MOUNT_BOTTOM + INSERT_DEPTH + 0.1)
        assert volume(cover.intersect(cap)) > cap.volume * 0.99

        shaft = bd.Pos(x, y, 0) * cylinder(1.05, 8.0, 0.7)
        head = bd.Pos(x, y, 0) * cylinder(1.9, 2.2, -1.5)
        for part, box in bounds:
            if (box.max.X < x - 1.9 or box.min.X > x + 1.9 or
                    box.max.Y < y - 1.9 or box.min.Y > y + 1.9 or
                    box.max.Z < -1.5 or box.min.Z > 8.7):
                continue
            assert volume(part.intersect(shaft)) < 1e-5, (x, y, part.label, "shaft")
            assert volume(part.intersect(head)) < 1e-5, (x, y, part.label, "head")
        obstructed = bd.Pos(x, y, 0) * cylinder(0.5, 0.2, 5.0)
        assert volume(obstructed.intersect(shaft)) > 0.1
    for index, (x, y, _, _) in enumerate(SCREW_MOUNTS[2:], 1):
        post = solids(cover.intersect(bd.Pos(x, y, 0) * cylinder(MOUNT_RADIUS, 4.6, MOUNT_BOTTOM)))
        button = one(parts, f"Taster_oben_{index}")
        pressed = button.translate((0, 0, -0.45))
        assert min(part.distance_to(pressed) for part in post) > 0.2
    assert abs(cover.bounding_box().min.Y - lower.bounding_box().min.Y) < 0.001
    for y in (-33.0, -34.0):
        probe = bd.Pos(0, y, 0) * bd.Cylinder(
            0.05, 16, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        section = cover.intersect(probe)
        assert abs(max(s.bounding_box().max.Z for s in solids(section)) - roof_height(y)) < 0.1
    top_profiles = planar_boundaries(SOURCE, 1.5)
    original_outline = profile(top_profiles[0][1])
    rounded_envelope = rounded_shell(original_outline)
    assert abs(side_outline().bounding_box().size.Y - 11.0) < 0.001
    assert abs(side_aperture().bounding_box().size.Y - 7.0) < 0.001
    assert abs(side_outline().outer_wire().distance_to(side_aperture().outer_wire()) - 2.0) < 0.01
    for index, position in enumerate(SIDE_BUTTONS, 1):
        button = one(parts, f"Taster_seitlich_{index}")
        assert volume(button.intersect(assembled_gasket)) < 1e-6
        mount = side_placement(position)
        offset = side_actuation_offset(position)
        skin = side_skin(rounded_envelope, position, side_outline())
        assert volume(skin.cut(button)) < 1e-4
        local = mount.inverse() * button
        local_envelope = mount.inverse() * rounded_envelope
        center = bd.Pos(0, offset, 0) * cylinder(0.01, 5, -1)
        original_surface = min(s.bounding_box().min.Z for s in solids(local_envelope.intersect(center)))
        raised_surface = min(s.bounding_box().min.Z for s in solids(local.intersect(center)))
        assert abs(original_surface - raised_surface - SIDE_BUMP_HEIGHT) < 0.01
        raised = button.cut(rounded_envelope)
        assert volume(raised) > 0.5
        assert volume(raised.cut(mount * extrusion(side_aperture(), -1, 6))) < 1e-4
        shifted = bd.Pos(position[3] * 0.1, position[4] * 0.1, 0) * button
        assert volume(skin.cut(shifted)) > 1

        rim = skin.cut(mount * extrusion(side_aperture(), -1, 6))
        landing = bd.Pos(position[3] * 0.04, position[4] * 0.04, 0) * rim
        assert volume(cover.intersect(landing)) > volume(rim) * 0.04 / SIDE_THICKNESS * 0.99
        section_z = SIDE_CONTACT_DEPTHS[index - 1] - 0.02
        section = bd.section(local, section_by=bd.Plane.XY.offset(section_z))
        aperture = side_aperture().translate((0, 0, section_z))
        stem = section.intersect(aperture).faces()
        assert len(stem) == 1
        assert aperture.outer_wire().distance_to(stem[0].outer_wire()) > 2.2
        slope_probe = bd.Pos(0, offset - 0.92, SIDE_CONTACT_DEPTHS[index - 1] - 0.4) * bd.Box(0.1, 0.1, 0.1)
        assert volume(local.intersect(slope_probe)) > slope_probe.volume * 0.99
        assert volume((mount.inverse() * skin).intersect(slope_probe)) < 1e-6
        pressed = bd.Pos(position[3] * 0.01, position[4] * 0.01, 0) * button
        assert sum(volume(pressed.intersect(target)) for target in actuators) > 1e-5

    switch_parts = [p for p in parts if p.label in ("Actuator", "Cover")]
    assert len(switch_parts) == 6
    assembly_parts = [cover] + [one(parts, f"Taster_seitlich_{i}") for i in range(1, 4)]
    for switch in switch_parts:
        bounds = switch.bounding_box()
        swept = bd.Pos(bounds.center().X, bounds.center().Y, 1.5) * bd.Box(
            bounds.size.X + 0.2, bounds.size.Y + 0.2, bounds.max.Z - 1.5,
            align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
        )
        for part in assembly_parts:
            path = swept
            if (switch.label == "Actuator" and part.label.startswith("Taster_seitlich_")
                    and part.distance_to(switch) < 1e-5):
                path = bd.Pos(bounds.center().X, bounds.center().Y, 1.5) * bd.Box(
                    bounds.size.X, bounds.size.Y, bounds.max.Z - 1.5,
                    align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
                )
            assert volume(part.intersect(path)) < 1e-5, (part.label, switch.label)
        planted = bd.Pos(bounds.center().X, bounds.center().Y, 2.0) * bd.Box(0.2, 0.2, 0.2)
        assert volume(planted.intersect(swept)) > 0.007
    board = one(parts, "CAN Extension_PCB")
    bounds = board.bounding_box()
    board_profile = bd.section(board, section_by=bd.Plane.XY.offset(bounds.center().Z))
    board_sweep = bd.extrude(board_profile, amount=bounds.max.Z - 1.5).translate(
        (0, 0, 1.5 - bounds.center().Z)
    )
    assert volume(board.cut(board_sweep)) < 1e-4
    for part in assembly_parts:
        assert volume(part.intersect(board_sweep)) < 1e-5, part.label
    print("Side switch and PCB vertical swept paths are clear; actuator contacts have no clearance.")
    seam = bd.section(rounded_envelope, section_by=bd.Plane.XY.offset(1.55)).faces()[0]
    original_seam = original_outline.translate((0, 0, 1.55))
    assert (seam - original_seam).area < 1e-6 and (original_seam - seam).area < 1e-6
    cross = bd.section(rounded_envelope, section_by=bd.Plane.XZ)
    rounded_edges = [edge for edge in cross.edges()
                     if edge.geom_type == bd.GeomType.BSPLINE and edge.center().Z > 13]
    assert len(rounded_edges) == 2
    for edge in rounded_edges:
        points = [edge.position_at(t) for t in (0, 0.5, 1)]
        _, _, radius = circle_through(*[(p.X, p.Z) for p in points])
        assert abs(radius - 2.0) < 0.001 and abs(radius - 0.4) > 1
    for _, points in top_profiles[4:6]:
        slot = extrusion(profile(points), 1.51, 10)
        roof = solids(slot.intersect(below_roof().cut(below_roof(0.2))))
        roof = [piece for part in roof for piece in solids(part.intersect(rounded_envelope))]
        openings = [
            top_button_mount(x, y)[0] * extrusion(top_button_pocket(index), -0.1, 2.0)
            for index, (x, y) in enumerate(BUTTONS)
        ]
        roof = [piece for part in roof for piece in solids(part.cut(*openings))]
        roof_volume = volume(roof)
        assert roof_volume > 0
        assert sum(volume(cover.intersect(part)) for part in roof) > roof_volume * 0.999
        assert sum(volume(cover.cut(slot).intersect(part)) for part in roof) < roof_volume * 0.001
    misplaced = bd.Pos(0, 0, -0.3) * one(parts, "Taster_oben_1")
    assert min(misplaced.distance_to(target) for target in switches) < 0.18
    print("Display overlap 0.2 mm; seal gap 0.1 mm.")
