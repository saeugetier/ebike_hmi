from pathlib import Path

import build123d as bd
from bd_materials import plastics
from bd_materials.processes import fdm
from cad import model, xbf
from cad.build123d import leaves

from bike_hmi_3_features import CONTACT_HOLES, bike_hmi_3_features


HERE = Path(__file__).resolve().parent

# The PCB's four mounting holes align with the lid's bosses at this translation.
CAN_POSITION = (-190.0, 92.45, 3.4)

# The higher header support preserves the 0.05 mm housing gap.
HEADER_HEIGHT_INCREASE = 2.215
DISPLAY_POSITION = (-18.0085, -0.228, 10.445 + HEADER_HEIGHT_INCREASE)
CONTACT_PCB_Z = 3.4


@model
def federkontaktstift():
    body = bd.Cylinder(1.25, 4.5, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    tip = bd.Pos(0, 0, 4.5) * bd.Cylinder(
        1, 2, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
    )
    top_edge = tip.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    tip = bd.fillet(top_edge, radius=0.5)
    pin = body.fuse(tip)
    pin.label = "Federkontaktstift"
    pin.color = "#d4ad4b"
    return pin


def place_components(shape, position, flipped=False):
    placement = bd.Pos(*position)
    if flipped:
        placement = placement * bd.Rot(180, 0, 0)
    return [placement * component for component in leaves(shape)]


def raise_header_support(header):
    plane = bd.Plane.XY.offset(5.5)
    lower = header.split(plane, keep=bd.Keep.BOTTOM)
    upper = header.split(plane, keep=bd.Keep.TOP).translate((0, 0, HEADER_HEIGHT_INCREASE))
    middle = bd.extrude(bd.section(header, section_by=plane), amount=HEADER_HEIGHT_INCREASE)
    result = lower.fuse(middle, upper)
    assert len(result.solids()) == 1 and result.is_valid
    result.label = header.label
    result.color = header.color
    return result


def open_socket_entries(components):
    result = []
    sockets_opened = 0
    for component in components:
        box = component.bounding_box()
        if (component.label == "Extruded" and
                abs(box.size.X - 3.0) < 0.01 and
                abs(box.size.Y - 13.1) < 0.01 and
                abs(box.size.Z - 4.5) < 0.01):
            center = box.center()
            # The vendor socket is a solid box; these pockets are approximations,
            # not the manufacturer's internal contact geometry.
            cutters = [
                bd.Pos(center.X + x, center.Y + (row - 4.5) * 1.27, box.min.Z + 3.55 / 2)
                * bd.Box(0.5, 0.5, 3.55)
                for x in (-0.635, 0.635)
                for row in range(10)
            ]
            socket = component.cut(*cutters)
            socket.label = component.label
            socket.color = component.color
            component = socket
            sockets_opened += 1
        result.append(component)
    assert sockets_opened == 2, f"Expected two display sockets, found {sockets_opened}"
    return result


def display_connection_envelope(components):
    board = next(component for component in components if component.label == "Board"
                 and component.bounding_box().size.X > 30)
    screen = next(component for component in components if component.label == "Cylinder"
                  and abs(component.bounding_box().size.X - 35.6) < 0.01)
    board_box = board.bounding_box()
    screen_box = screen.bounding_box()
    board_section = bd.section(board, section_by=bd.Plane.XY.offset(board_box.center().Z))
    front_corners = [v for v in board_section.faces()[0].outer_wire().vertices()
                     if abs(v.Y - board_box.min.Y) < 0.001]
    assert len(front_corners) == 2
    front_corners.sort(key=lambda v: v.X)
    cx, cy = screen_box.center().X, screen_box.center().Y
    radius = screen_box.size.X / 2

    def shoulder(corner):
        sides = []
        for edge in board_section.faces()[0].outer_wire().edges():
            start, end = edge.position_at(0), edge.position_at(1)
            if (start - corner.center()).length < 0.001 and end.Y > corner.Y + 0.001:
                sides.append(end)
            elif (end - corner.center()).length < 0.001 and start.Y > corner.Y + 0.001:
                sides.append(start)
        assert len(sides) == 1
        return sides[0]

    top = min(shoulder(corner).Y for corner in front_corners)
    front = bd.Pos(0, top - 25, board_box.center().Z) * bd.Rectangle(80, 50)
    outline = bd.Face(board_section.faces()[0].outer_wire())
    front_area = outline.intersect(front.faces()[0])
    circle = bd.Pos(cx, cy, board_box.center().Z) * bd.Circle(radius)
    footprint = bd.Compound(children=list(front_area)).cut(circle)
    extension = bd.extrude(footprint, amount=screen_box.max.Z - 0.2 - board_box.max.Z).translate(
        (0, 0, board_box.max.Z - board_box.center().Z)
    )
    assert len(extension.solids()) == 1 and extension.is_valid
    extension.label = "Display_Anschluss_Naeherung"
    extension.color = "#3e4548"
    return extension


@model
def bike_hmi_assembly():
    housing = bike_hmi_3_features().shape
    housing.label = "Gehaeuse"
    housing.material = plastics.asa(process=fdm(layer_height_mm=0.2))
    housing.color = "#8ea7b8"

    can_source = xbf.read(HERE / "CAN Extension.xbf")
    can_parts = place_components(can_source, CAN_POSITION)
    can_parts = [raise_header_support(part)
                 if part.label == "PinHeader_2x10_P127mm_Vertical_SMD" else part
                 for part in can_parts]
    can = bd.Compound(children=can_parts, label="CAN_Extension")
    display_source = xbf.read(HERE / "RP2040-LCD-1.28.xbf")
    display_parts = open_socket_entries(
        place_components(display_source, DISPLAY_POSITION, flipped=True)
    )
    display = bd.Compound(children=[*display_parts, display_connection_envelope(display_parts)],
                          label="RP2040_Display")
    pins = []
    for i, (x, y) in enumerate(CONTACT_HOLES, 1):
        pin = bd.Pos(x, y, CONTACT_PCB_Z) * bd.Rot(180, 0, 0) * federkontaktstift().shape
        pin.label = f"Federkontaktstift_{i}"
        pins.append(pin)
    return bd.Compound(children=[housing, can, display, *pins], label="Bike_HMI")


if __name__ == "__main__":
    federkontaktstift()
    bike_hmi_assembly()
