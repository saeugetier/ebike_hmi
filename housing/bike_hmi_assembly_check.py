import math

import build123d as bd
from cad.build123d import leaves
from bike_hmi_3_features import CONTACT_HOLES, bike_hmi_3_features
from bike_hmi_assembly import HEADER_HEIGHT_INCREASE, bike_hmi_assembly
from bike_hmi_cover import bike_hmi_with_cover


def assert_clear(a, b):
    overlap = a.intersect(b)
    volume = sum(s.volume for s in overlap.solids()) if overlap is not None else 0
    assert volume < 1e-6, (a.label, b.label, volume)


if __name__ == "__main__":
    parts = leaves(bike_hmi_assembly().shape)
    crystal = next(part for part in parts if part.label == "Crystal_SMD_HC49-SD")
    display_component = next(part for part in parts if part.label == "10")
    pcb = next(part for part in parts
               if 47.9 < part.bounding_box().size.X < 48.1
               and 58.1 < part.bounding_box().size.Y < 58.4
               and 1.4 < part.bounding_box().size.Z < 1.6)
    headers = [part for part in parts if part.label == "PinHeader_2x10_P127mm_Vertical_SMD"]
    sockets = [part for part in parts if part.label == "Extruded" and
               abs(part.bounding_box().size.X - 3.0) < 0.01 and
               abs(part.bounding_box().size.Y - 13.1) < 0.01]

    assert len(headers) == len(sockets) == 2
    connector = next(part for part in parts if part.label == "Display_Anschluss_Naeherung")
    screen = next(part for part in parts if part.label == "Cylinder" and
                  abs(part.bounding_box().size.X - 35.6) < 0.01)
    assert abs(screen.bounding_box().max.Z - pcb.bounding_box().max.Z - 9.75) < 0.001
    assert abs(screen.bounding_box().max.Z - connector.bounding_box().max.Z - 0.2) < 0.001
    assert connector.bounding_box().min.Y < screen.bounding_box().min.Y
    screen_center = screen.bounding_box().center()
    radius = screen.bounding_box().size.X / 2
    cross = bd.section(connector, section_by=bd.Plane.XY.offset(connector.bounding_box().center().Z))
    board = next(part for part in parts if part.label == "Board" and part.bounding_box().size.X > 30)
    board_section = bd.section(board, section_by=bd.Plane.XY.offset(board.bounding_box().center().Z))
    connector_profile = cross.faces()[0].translate((0, 0, board.bounding_box().center().Z -
                                                    connector.bounding_box().center().Z))
    assert connector_profile.cut(bd.Face(board_section.faces()[0].outer_wire())).area < 1e-5
    intersection_count = 0
    for edge in cross.edges():
        if edge.geom_type != bd.GeomType.LINE:
            continue
        start, end = edge.position_at(0), edge.position_at(1)
        for point in (start, end):
            rx, ry = point.X - screen_center.X, point.Y - screen_center.Y
            if abs(math.hypot(rx, ry) - radius) < 1e-4:
                intersection_count += 1
    assert intersection_count == 2, intersection_count
    assert abs(pcb.bounding_box().min.Z - 3.4) < 0.01
    for header, socket in zip(sorted(headers, key=lambda p: p.center().X),
                              sorted(sockets, key=lambda p: p.center().X)):
        h, s = header.bounding_box().center(), socket.bounding_box().center()
        assert math.hypot(h.X - s.X, h.Y - s.Y) < 0.01
        assert abs(socket.bounding_box().min.Z - 5.945 - HEADER_HEIGHT_INCREASE) < 0.001
        assert abs(header.bounding_box().max.Z - 9.395 - HEADER_HEIGHT_INCREASE) < 0.001
        overlap = header.intersect(socket)
        overlap_volume = sum(solid.volume for solid in overlap.solids()) if hasattr(overlap, "solids") else 0
        assert overlap_volume < 1e-6, overlap_volume

    clearance = crystal.distance_to(display_component)
    assert clearance >= 0.049, clearance
    housing = next(part for part in parts if part.label == "Gehaeuse")
    drills = [bd.Pos(x, y, -1.6) * bd.Cylinder(
        1.25, 3.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    ) for x, y in CONTACT_HOLES]
    drilled_housing = housing.cut(*drills)
    full_parts = leaves(bike_hmi_with_cover().shape)
    pins = [part for part in full_parts if part.label.startswith("Federkontaktstift_")]
    assert len(pins) == len(CONTACT_HOLES) == 4
    for pin, (x, y) in zip(sorted(pins, key=lambda p: p.label), CONTACT_HOLES):
        assert not housing.is_inside(bd.Vector(x + 1.19, y, 0.5))
        assert housing.is_inside(bd.Vector(x + 1.21, y, 0.5))
        assert not drilled_housing.is_inside(bd.Vector(x + 1.24, y, 0.5))
        assert drilled_housing.is_inside(bd.Vector(x + 1.26, y, 0.5))
        box = pin.bounding_box()
        assert abs(box.center().X - x) < 1e-5 and abs(box.center().Y - y) < 1e-5
        assert abs(box.max.Z - pcb.bounding_box().min.Z) < 1e-5
        assert abs(box.min.Z + 3.1) < 1e-5 and abs(box.size.Z - 6.5) < 1e-5
        for z, diameter in ((2, 2.5), (-1.6, 2.0)):
            section = bd.section(pin, section_by=bd.Plane.XY.offset(z))
            assert abs(section.bounding_box().size.X - diameter) < 1e-5
        overlap = pin.intersect(housing)
        assert overlap is not None and sum(s.volume for s in overlap.solids()) > 0
        assert_clear(pin, drilled_housing)
        assert_clear(pin, pcb)
        assert box.min.Z < -1.5
        for component in full_parts:
            if component.label.startswith("Federkontaktstift_") or component.label == "Gehaeuse":
                continue
            other = component.bounding_box()
            if (other.max.X < box.min.X or other.min.X > box.max.X or
                other.max.Y < box.min.Y or other.min.Y > box.max.Y or
                other.max.Z < box.min.Z or other.min.Z > box.max.Z):
                continue
            assert_clear(pin, component)
    try:
        assert_clear(pins[0].translate((0.3, 0, 0)), drilled_housing)
    except AssertionError:
        pass
    else:
        raise AssertionError("A deliberately misaligned pin must collide with the housing")
    original = bike_hmi_3_features().shape
    assert abs(original.volume - housing.volume) < 1e-5
    print("Four contact pins: dimensions, PCB contact height and fit after 2.5 mm drilling checked.")
    print(f"PCB seat and both socket axes and overlaps checked; crystal clearance {clearance:.3f} mm.")
