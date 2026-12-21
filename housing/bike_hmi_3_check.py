import build123d as bd
from bike_hmi_3_features import bike_hmi_3_features


if __name__ == "__main__":
    shape = bike_hmi_3_features().shape
    solids = shape.solids()
    assert len(solids) == 1
    solid = solids[0]
    assert solid.is_valid
    for point in [(25.5, 0, 0.75), (25.5, 0, 0.05), (0, -34.2, -1.0)]:
        assert not solid.is_inside(bd.Vector(*point)), point
    for point in [(25.5, 0, -0.05), (23.95, 0, 0.75), (27, 0, 0.75), (0, -34.2, 0)]:
        assert solid.is_inside(bd.Vector(*point)), point
    for z in (-1.0, 0.2):
        assert solid.is_inside(bd.Vector(-6.0, 2.25, z))
    assert not solid.is_inside(bd.Vector(-6.0, 2.25, 0.5))
    for x, y in [(-15.3, 15.6), (15.0, 15.8), (-17.3325, -24.55), (17.4325, -24.45),
                 (-17.837, -10.487), (17.837, -10.487), (-17.837, 11.013), (17.837, 11.013)]:
        assert not solid.is_inside(bd.Vector(x, y, -1.0)), (x, y)
        assert not solid.is_inside(bd.Vector(x, y, 0.5)), (x, y)
    for x, y in [(-15.3, 15.6), (15.0, 15.8), (-17.3325, -24.55), (17.4325, -24.45)]:
        for dx, dy in [(1, 0), (0, 1), (-1, 0), (0, -1)]:
            assert not solid.is_inside(bd.Vector(x + dx * 2.05, y + dy * 2.05, -1.0))
            assert solid.is_inside(bd.Vector(x + dx * 2.15, y + dy * 2.15, -1.0))
        assert solid.is_inside(bd.Vector(x + 1.25, y, 1.0))
    print("One valid solid; gasket channel and eight stepped bores checked.")
