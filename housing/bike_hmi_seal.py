import build123d as bd
from bd_materials import plastics
from bd_materials.processes import fdm
from cad import model

from bike_hmi_3_features import SOURCE, planar_boundaries, profile


GASKET_HEIGHT = 2.25


@model
def housing_gasket_print():
    loops = planar_boundaries(SOURCE, 0.0)
    groove = profile(loops[0][1]).cut(profile(loops[1][1]))
    section = bd.offset(groove, amount=-0.1)
    gasket = bd.extrude(section, amount=GASKET_HEIGHT)
    section = bd.section(gasket, section_by=bd.Plane.XY.offset(0.75)).faces()[0]
    section = bd.Face(section.outer_wire(), section.inner_wires())
    gasket = bd.extrude(section, amount=GASKET_HEIGHT).translate((0, 0, -0.75))
    assert len(gasket.solids()) == 1 and gasket.is_valid
    gasket.label = "Gehaeusedichtung_TPU"
    gasket.color = "#191f24"
    gasket.material = plastics.tpu(process=fdm(layer_height_mm=0.2))
    return gasket


if __name__ == "__main__":
    housing_gasket_print()
