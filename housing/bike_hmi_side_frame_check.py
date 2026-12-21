import build123d as bd

from bike_hmi_cover import (
    SIDE_HEIGHT, side_button_print, side_button_rear_print,
    side_button_right_print, side_outline,
)
from bike_hmi_side_frame import (
    FRAME_GAP, FRAME_WIDTH, WEB_OVERLAP,
    framed_side_left, framed_side_rear, framed_side_right,
)


def volume(shape):
    if shape is None:
        return 0
    if isinstance(shape, (list, tuple, bd.ShapeList)):
        return sum(volume(item) for item in shape)
    return sum(solid.volume for solid in shape.solids())


if __name__ == "__main__":
    shift = FRAME_GAP + FRAME_WIDTH
    outline = side_outline()
    clearance = bd.offset(outline, amount=-WEB_OVERLAP - 0.02).faces()[0]
    inner = bd.Pos(0, 0, SIDE_HEIGHT / 2 + shift) * bd.Rot(90, 0, 0) * bd.extrude(clearance, amount=6)
    inner = inner.translate((0, 2, 0))
    for raw, framed in (
        (side_button_print, framed_side_left),
        (side_button_right_print, framed_side_right),
        (side_button_rear_print, framed_side_rear),
    ):
        button = raw().shape.translate((0, 0, shift))
        combined = framed().shape
        assert abs(combined.bounding_box().min.Z) < 1e-6
        assert volume(button.cut(combined)) < 1e-5
        inside = combined.intersect(inner)
        assert sum(volume(part.cut(button)) for part in
                   (inside if isinstance(inside, bd.ShapeList) else [inside])) < 1e-5
        misses = 0
        fault_misses = 0
        for edge in outline.outer_wire().edges():
            for i in range(1, 6):
                point = edge.position_at(i / 6)
                tangent = edge.tangent_at(i / 6)
                nx, nz = tangent.Y, -tangent.X
                if nx * point.X + nz * point.Y < 0:
                    nx, nz = -nx, -nz
                z = point.Y + SIDE_HEIGHT / 2 + shift
                bridged = False
                for j in range(81):
                    y = -3 + j * 0.05
                    inner_point = bd.Vector(point.X - nx * 0.05, y, z - nz * 0.05)
                    outer_point = bd.Vector(point.X + nx * 0.05, y, z + nz * 0.05)
                    if button.is_inside(inner_point) and combined.is_inside(outer_point):
                        bridged = True
                        break
                misses += not bridged
                fault_misses += not button.is_inside(outer_point)
        print(f"{framed.__name__}: {misses} interface samples miss the button")
        assert not misses
        assert fault_misses
