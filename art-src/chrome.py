# Path-traces one chrome piece of IdleFrame in Blender Cycles (GPU, OptiX).
#
#   idleframe --dump-art art-src --long 2400     (writes <piece>.ply)
#   blender -b --factory-startup -P art-src/chrome.py -- <piece.ply> <out.png> <width> <height> [samples]
#
# The mesh is the piece's exact smooth-union surface (branches flow into each
# other with small rounded fillets), one unit per output pixel, y down. It is
# rendered as polished silver in a studio, straight down, on a transparent
# background, so the picture covers exactly the piece's bounds.

import bpy, json, sys, math, os
from mathutils import Vector

argv = sys.argv[sys.argv.index("--") + 1:]
src, out, W, H = argv[0], argv[1], float(argv[2]), float(argv[3])
samples = int(argv[4]) if len(argv) > 4 else 512

scene = bpy.context.scene
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)

bpy.ops.wm.ply_import(filepath=src)
piece = bpy.context.view_layer.objects.active
# pixels (y down) to scene units (y up), centred, ~10 units across
k = 10.0 / max(W, H)
piece.scale = (k, -k, k)
piece.location = (-W / 2 * k, H / 2 * k, 0)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
bpy.ops.object.mode_set(mode="EDIT")
bpy.ops.mesh.select_all(action="SELECT")
bpy.ops.mesh.normals_make_consistent(inside=False)
bpy.ops.object.mode_set(mode="OBJECT")
bpy.ops.object.shade_smooth()
print("faces", len(piece.data.polygons))
w, h = W * k, H * k

# ---- silver
mat = bpy.data.materials.new("silver")
mat.use_nodes = True
b = mat.node_tree.nodes["Principled BSDF"]
b.inputs["Base Color"].default_value = (0.92, 0.91, 0.89, 1)
b.inputs["Metallic"].default_value = 1.0
b.inputs["Roughness"].default_value = 0.07
piece.data.materials.append(mat)

# ---- studio: a gradient dome for the reflections (bright overhead, a dark
# band, a bright ring low down, a dark floor), plus softboxes
world = bpy.data.worlds.new("w")
scene.world = world
world.use_nodes = True
nt = world.node_tree
coord = nt.nodes.new("ShaderNodeTexCoord")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
nt.links.new(coord.outputs["Generated"], sep.inputs["Vector"])
ramp = nt.nodes.new("ShaderNodeValToRGB")
cr = ramp.color_ramp
cr.interpolation = "EASE"
stops = [(0.0, 0.0), (0.45, 0.005), (0.5, 0.02), (0.53, 0.9), (0.6, 0.12), (0.75, 0.05), (0.9, 0.35), (1.0, 0.7)]
cr.elements[0].position, cr.elements[0].color = stops[0][0], (stops[0][1],) * 3 + (1,)
cr.elements[1].position, cr.elements[1].color = stops[-1][0], (stops[-1][1],) * 3 + (1,)
for pos, v in stops[1:-1]:
    e = cr.elements.new(pos)
    e.color = (v, v, v, 1)
# Z of the direction, -1..1 -> 0..1
mr = nt.nodes.new("ShaderNodeMapRange")
mr.inputs["From Min"].default_value = -1
mr.inputs["From Max"].default_value = 1
nt.links.new(sep.outputs["Z"], mr.inputs["Value"])
nt.links.new(mr.outputs["Result"], ramp.inputs["Fac"])
bg = nt.nodes["Background"]
bg.inputs["Strength"].default_value = 1.0
nt.links.new(ramp.outputs["Color"], bg.inputs["Color"])

def softbox(name, loc, size, power, rot):
    l = bpy.data.lights.new(name, "AREA")
    l.shape = "RECTANGLE"
    l.size, l.size_y = size
    l.energy = power
    o = bpy.data.objects.new(name, l)
    o.location = loc
    o.rotation_euler = rot
    scene.collection.objects.link(o)
    o.visible_camera = False

softbox("key", (-6, 7, 9), (9, 4), 2600, (math.radians(-38), math.radians(-30), 0))
softbox("fill", (8, 3, 6), (3, 8), 900, (math.radians(-20), math.radians(50), 0))
softbox("rim", (0, -9, 5), (12, 1.2), 1500, (math.radians(60), 0, 0))
softbox("top", (0, 0, 14), (5, 5), 700, (0, 0, 0))

# ---- camera: straight down, framing the piece
cam = bpy.data.cameras.new("c")
cam.type = "ORTHO"
cam.ortho_scale = max(w, h)
co = bpy.data.objects.new("c", cam)
co.location = (0, 0, 30)
scene.collection.objects.link(co)
scene.camera = co
cam.clip_end = 100

r = scene.render
r.engine = "CYCLES"
r.film_transparent = True
r.resolution_x, r.resolution_y = round(W), round(H)
r.resolution_percentage = 100
r.image_settings.file_format = "PNG"
r.image_settings.color_mode = "RGBA"
r.image_settings.color_depth = "8"
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "AgX - Medium High Contrast"
scene.view_settings.exposure = 0.6

cy_ = scene.cycles
cy_.device = "GPU"
prefs = bpy.context.preferences.addons["cycles"].preferences
prefs.compute_device_type = "OPTIX"
prefs.get_devices()
for d in prefs.devices:
    d.use = d.type == "OPTIX"
cy_.samples = samples
cy_.use_denoising = True
cy_.denoiser = "OPTIX"
cy_.max_bounces = 12
cy_.glossy_bounces = 8
cy_.filter_width = 1.5

r.filepath = out
bpy.ops.render.render(write_still=True)
print("wrote", out)
