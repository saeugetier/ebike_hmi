"""Removable TPU printing frames for the three side buttons."""

import build123d as bd
from bd_materials import plastics
from bd_materials.processes import fdm
from cad import model

from bike_hmi_3_features import SOURCE, extrusion, planar_boundaries, profile
from bike_hmi_cover import (
    SIDE_BUTTONS, SIDE_HEIGHT, rounded_shell, side_button_print, side_button_rear_print,
    side_button_right_print, side_outline, side_placement,
)


FRAME_GAP = 0.8
FRAME_WIDTH = 1.6
FRAME_DEPTH = 3.6
WEB_THICKNESS = 0.4
WEB_OVERLAP = 0.13
def framed_button(button, index):
    outline = side_outline()
    opening = bd.offset(outline, amount=FRAME_GAP).faces()[0]
    outside = bd.offset(outline, amount=FRAME_GAP + FRAME_WIDTH).faces()[0]
    interface_inside = bd.offset(outline, amount=-WEB_OVERLAP).faces()[0]
    interface_outside = bd.offset(outline, amount=FRAME_GAP + WEB_OVERLAP).faces()[0]
    frame_profile = outside.cut(opening)
    web_profile = interface_outside.cut(interface_inside)
    placement = bd.Pos(0, 0, SIDE_HEIGHT / 2 + FRAME_GAP + FRAME_WIDTH) * bd.Rot(90, 0, 0)
    frame = bd.Pos(0, 0.8, 0) * placement * extrusion(frame_profile, 0, FRAME_DEPTH)
    position = SIDE_BUTTONS[index]
    mount = side_placement(position)
    envelope = rounded_shell(profile(planar_boundaries(SOURCE, 1.5)[0][1]))
    patch = mount * extrusion(web_profile, -1.0, 5.0)
    inward = bd.Pos(position[3] * WEB_THICKNESS, position[4] * WEB_THICKNESS, 0)
    clipped = patch.intersect(envelope)
    if isinstance(clipped, bd.ShapeList):
        clipped = bd.Compound(children=list(clipped))
    web = placement * (mount.inverse() * clipped.cut(inward * envelope))
    shifted = button.translate((0, 0, FRAME_GAP + FRAME_WIDTH))
    supports = [
        bd.Pos(x, -1.2, z) * bd.Box(0.8, 1.0, FRAME_GAP + 0.2)
        for x in (-2.25, 2.25)
        for z in (FRAME_WIDTH + FRAME_GAP / 2,
                  FRAME_WIDTH + FRAME_GAP + SIDE_HEIGHT + FRAME_GAP / 2)
    ]
    result = frame.fuse(web, *supports).fuse(shifted)
    assert len(result.solids()) == 1 and result.is_valid
    result.label = "Seitentaste_mit_Druckrahmen_TPU"
    result.material = plastics.tpu(process=fdm(layer_height_mm=0.2))
    result.color = "#333c43"
    return result


@model
def framed_side_left():
    return framed_button(side_button_print().shape, 0)


@model
def framed_side_right():
    return framed_button(side_button_right_print().shape, 1)


@model
def framed_side_rear():
    return framed_button(side_button_rear_print().shape, 2)


if __name__ == "__main__":
    framed_side_left()
    framed_side_right()
    framed_side_rear()
