import tempfile
import unittest
from pathlib import Path

import numpy as np
import trimesh

from build_outputs import clean_stl


class CleanStlTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.path = Path(self.directory.name) / "part.stl"

    def test_removes_degenerate_triangle(self):
        mesh = trimesh.creation.box()
        mesh.faces = np.vstack((mesh.faces, [0, 0, 1]))
        mesh.export(self.path)

        clean_stl(self.path)

        cleaned = trimesh.load(self.path, force="mesh")
        self.assertTrue(cleaned.is_watertight)
        self.assertEqual(len(cleaned.faces), 12)

    def test_welds_nearly_coincident_seam(self):
        mesh = trimesh.creation.box()
        vertices = np.vstack((mesh.vertices, mesh.vertices[0] + [0.000001, 0, 0]))
        faces = mesh.faces.copy()
        face, corner = np.argwhere(faces == 0)[0]
        faces[face, corner] = len(vertices) - 1
        trimesh.Trimesh(vertices=vertices, faces=faces, process=False).export(self.path)

        clean_stl(self.path)

        cleaned = trimesh.load(self.path, force="mesh")
        self.assertTrue(cleaned.is_watertight)
        self.assertEqual(len(cleaned.split(only_watertight=False)), 1)

    def test_refuses_open_mesh_without_overwriting(self):
        mesh = trimesh.creation.box()
        mesh.update_faces(np.arange(len(mesh.faces) - 1))
        mesh.export(self.path)
        original = self.path.read_bytes()

        with self.assertRaises(ValueError):
            clean_stl(self.path)

        self.assertEqual(self.path.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
