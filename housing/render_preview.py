import math
from pathlib import Path

import bpy
from mathutils import Vector

from cad.blender import load

HERE = Path(__file__).resolve().parent
scene = bpy.context.scene
model = load(HERE / "output" / "bike_hmi_mit_oberteil.glb")

scene.render.resolution_x = 1200
scene.render.resolution_y = 900
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "PNG"
scene.render.filepath = str(HERE / "output" / "bike_hmi_mit_oberteil.png")
scene.render.engine = "CYCLES"
scene.cycles.samples = 16
scene.cycles.use_denoising = True
scene.cycles.denoiser = "OPENIMAGEDENOISE"
scene.render.compositor_device = "CPU"
scene.view_settings.view_transform = "Standard"
scene.view_settings.look = "Medium High Contrast"

aim = bpy.data.objects.new("aim", None)
aim.location = model.center
camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
camera.data.lens = 85
view = math.tan(camera.data.angle / 2) * min(1, scene.render.resolution_y / scene.render.resolution_x)
distance = model.size.length / 2 / view * 1.15
camera.location = model.center + distance * Vector((1, -1, 0.6)).normalized()
camera.constraints.new("TRACK_TO").target = aim

scene.collection.objects.link(aim)
scene.collection.objects.link(camera)
scene.camera = camera

bpy.ops.mesh.primitive_plane_add(
    size=10 * model.size.length,
    location=(model.center.x, model.center.y, model.box[0].z),
)
floor = bpy.context.object
floor.name = "render_floor"
floor_material = bpy.data.materials.new("render_floor")
floor_material.diffuse_color = (0.88, 0.90, 0.92, 1.0)
floor_material.roughness = 0.65
floor.data.materials.append(floor_material)

world = bpy.data.worlds.new("world")
world.use_nodes = True
background = world.node_tree.nodes["Background"]
background.inputs["Color"].default_value = (0.88, 0.90, 0.92, 1.0)
background.inputs["Strength"].default_value = 0.5
scene.world = world

for name, direction, power, size in (
    ("key", (1, -1, 1), 4, 0.5),
    ("fill", (-1, -1, 0.3), 1, 1.0),
    ("rim", (0, 1, 0.8), 3, 0.3),
):
    light = bpy.data.objects.new(name, bpy.data.lights.new(name, "AREA"))
    light.data.energy = power * (distance ** 2)
    light.data.size = size * distance
    light.location = model.center + distance * Vector(direction).normalized()
    light.constraints.new("TRACK_TO").target = aim
    scene.collection.objects.link(light)

prefs = bpy.context.preferences.addons["cycles"].preferences
prefs.compute_device_type = "NONE"
scene.cycles.device = "CPU"

bpy.ops.render.render(write_still=True)
