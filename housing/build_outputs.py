"""Build the current CAD deliverables without changing slicer files."""

import argparse
import os
from pathlib import Path
import tempfile

import trimesh
from cad import model

from bike_hmi_3_features import bike_hmi_3_features
from bike_hmi_assembly import bike_hmi_assembly, federkontaktstift
from bike_hmi_cover import (
    bike_hmi_with_cover,
    cover_print,
    display_seal_print,
    side_button_print,
    side_button_rear_print,
    side_button_right_print,
    top_button_down_print,
    top_button_print,
)
from bike_hmi_seal import housing_gasket_print
from bike_hmi_side_frame import framed_side_left, framed_side_rear, framed_side_right


ROOT = Path(__file__).resolve().parent
INPUTS = ("bike_hmi_3.stl", "CAN Extension.xbf", "RP2040-LCD-1.28.xbf")
EXPORTS = (
    (bike_hmi_3_features, "bike_hmi_3_features", ("step", "stl")),
    (bike_hmi_assembly, "bike_hmi_assembly", ("step",)),
    (bike_hmi_with_cover, "bike_hmi_mit_oberteil", ("step",)),
    (cover_print, "bike_hmi_oberteil", ("step", "stl")),
    (housing_gasket_print, "bike_hmi_dichtring_originalnut", ("step", "stl")),
    (display_seal_print, "bike_hmi_displaydichtung", ("step", "stl")),
    (top_button_print, "bike_hmi_taster_oben_hoch", ("step", "stl")),
    (top_button_down_print, "bike_hmi_taster_oben_runter", ("step", "stl")),
    (side_button_print, "bike_hmi_taster_seitlich_links", ("step", "stl")),
    (side_button_right_print, "bike_hmi_taster_seitlich_rechts", ("step", "stl")),
    (side_button_rear_print, "bike_hmi_taster_seitlich_hinten", ("step", "stl")),
    (framed_side_left, "bike_hmi_seitentaste_links_rahmen", ("step", "stl")),
    (framed_side_right, "bike_hmi_seitentaste_rechts_rahmen", ("stl",)),
    (framed_side_rear, "bike_hmi_seitentaste_hinten_rahmen", ("step", "stl")),
    (federkontaktstift, "federkontaktstift", ("step",)),
)


def clean_stl(path):
    mesh = trimesh.load(path, force="mesh")
    original_volume = mesh.volume
    before = len(mesh.faces)
    mesh.update_faces(mesh.nondegenerate_faces())
    mesh.remove_unreferenced_vertices()
    if not mesh.is_watertight:
        # Merge vertices within the mesh's 0.0001 mm coordinate precision.
        mesh.merge_vertices(digits_vertex=4)
        mesh.update_faces(mesh.nondegenerate_faces())
        mesh.remove_unreferenced_vertices()
    if (not mesh.is_watertight or not mesh.is_winding_consistent or mesh.volume <= 0
            or len(mesh.split(only_watertight=False)) != 1
            or abs(mesh.volume - original_volume) > max(1e-5, abs(original_volume) * 1e-6)):
        raise ValueError(f"{path.name}: STL cleanup did not produce one closed, consistent solid")
    mesh.export(path)
    print(f"  {path.name}: {before - len(mesh.faces)} degenerate triangles removed; closed mesh")


def main():
    parser = argparse.ArgumentParser(description="Build the current HMI STEP and STL files.")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "output",
                        help="output directory (default: output beside this script)")
    args = parser.parse_args()
    missing = [name for name in INPUTS if not (ROOT / name).is_file()]
    if missing:
        parser.error("missing input files: " + ", ".join(missing))

    output = args.output_dir.resolve()
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".cad-build-", dir=output) as temp:
        staging = Path(temp)
        paths = []
        for build, name, formats in EXPORTS:
            handle = build()
            for kind in formats:
                path = staging / f"{name}.{kind}"
                if kind == "stl":
                    model.export(handle, path, tolerance=0.02)
                    clean_stl(path)
                else:
                    model.export(handle, path)
                paths.append(path)
        for path in paths:
            os.replace(path, output / path.name)
    print(f"Exported {len(paths)} files to {output}")
    print("G-code and slicer projects were not generated or modified.")


if __name__ == "__main__":
    main()
