# Path-traces IdleFrame's liquid plates in Blender Cycles (GPU, OptiX).
#
#   idleframe --dump-art art-src --height-only     (writes liquid-height.png, mercury-height.png)
#   blender -b --factory-startup -P art-src/liquid.py -- <liquid|liquid2|mercury> <height.png> <height px> <out> <px> [samples]
#
# A square plate, seen straight down: a dense grid displaced by the height
# map. "liquid" is one sheet of polished silver, folded; "mercury" is silver
# ribbons and drops standing in still black liquid. The app crops the middle
# to the screen's shape.

import bpy, sys, math

argv = sys.argv[sys.argv.index("--") + 1:]
kind, hmap, hpx, out, px = argv[0], argv[1], float(argv[2]), argv[3], int(argv[4])
samples = int(argv[5]) if len(argv) > 5 else 384

scene = bpy.context.scene
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)

img = bpy.data.images.load(hmap)
img.colorspace_settings.name = "Non-Color"
n = img.size[0]
k = 10.0 / n  # scene units per height-map pixel

bpy.ops.mesh.primitive_grid_add(x_subdivisions=min(3200, px*2), y_subdivisions=min(3200, px*2), size=10.0)
plate = bpy.context.view_layer.objects.active
tex = bpy.data.textures.new("h", "IMAGE")
tex.image = img
tex.extension = "EXTEND"
tex.use_interpolation = True
uvs = plate.data.uv_layers.active
d = plate.modifiers.new("d", "DISPLACE")
d.texture = tex
d.texture_coords = "UV"
d.mid_level = 0.0
d.strength = hpx * k * float(argv[6] if len(argv) > 6 else 1.0)
bpy.ops.object.modifier_apply(modifier="d")
bpy.ops.object.shade_smooth()

# ---- materials
def principled(name, color, metallic, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = color
    b.inputs["Metallic"].default_value = metallic
    b.inputs["Roughness"].default_value = rough
    return m, b

if kind == "liquid2":
    plate.rotation_euler.z = math.pi / 2
    mat, _ = principled("platinum", (0.91, 0.94, 0.99, 1), 1.0, 0.055)
elif kind == "liquid":
    mat, _ = principled("silver", (0.93, 0.92, 0.90, 1), 1.0, 0.025)
else:
    # silver where the height map rises, still black liquid elsewhere
    mat = bpy.data.materials.new("mercury")
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    outn = nt.nodes.new("ShaderNodeOutputMaterial")
    silver = nt.nodes.new("ShaderNodeBsdfPrincipled")
    silver.inputs["Base Color"].default_value = (0.93, 0.92, 0.90, 1)
    silver.inputs["Metallic"].default_value = 1.0
    silver.inputs["Roughness"].default_value = 0.05
    black = nt.nodes.new("ShaderNodeBsdfPrincipled")
    black.inputs["Base Color"].default_value = (0.002, 0.002, 0.002, 1)
    black.inputs["Roughness"].default_value = 0.03
    black.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1)
    black.inputs["Specular IOR Level"].default_value = 0.25
    geo = nt.nodes.new("ShaderNodeNewGeometry")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(geo.outputs["Position"], sep.inputs["Vector"])
    ramp = nt.nodes.new("ShaderNodeMapRange")
    ramp.inputs["From Min"].default_value = 0.0005
    ramp.inputs["From Max"].default_value = 0.004
    nt.links.new(sep.outputs["Z"], ramp.inputs["Value"])
    mix = nt.nodes.new("ShaderNodeMixShader")
    nt.links.new(ramp.outputs["Result"], mix.inputs["Fac"])
    nt.links.new(black.outputs["BSDF"], mix.inputs[1])
    nt.links.new(silver.outputs["BSDF"], mix.inputs[2])
    nt.links.new(mix.outputs["Shader"], outn.inputs["Surface"])
plate.data.materials.append(mat)

# ---- a dark studio: a dim gradient dome, a bright ring low down, softboxes
world = bpy.data.worlds.new("w")
scene.world = world
world.use_nodes = True
nt = world.node_tree
coord = nt.nodes.new("ShaderNodeTexCoord")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
nt.links.new(coord.outputs["Generated"], sep.inputs["Vector"])
mr = nt.nodes.new("ShaderNodeMapRange")
mr.inputs["From Min"].default_value = -1
mr.inputs["From Max"].default_value = 1
nt.links.new(sep.outputs["Z"], mr.inputs["Value"])
ramp = nt.nodes.new("ShaderNodeValToRGB")
cr = ramp.color_ramp
cr.interpolation = "EASE"
stops = [(0.0, 0.0), (0.5, 0.0), (0.53, 0.6), (0.6, 0.03), (0.8, 0.004), (1.0, 0.006)]
if kind == "liquid":
    # a little more dim fill so the folds keep some body between the lines
    stops = [(0.0, 0.0), (0.5, 0.0), (0.53, 0.5), (0.6, 0.02), (0.8, 0.003), (1.0, 0.005)]
if kind == "liquid2":
    # Broad luminous ceiling with a dark flag down the middle, separated
    # from the tight rim lights. Spread silver over the shoulders of the folds.
    stops = [(0., 0.001), (0.48, 0.002), (0.52, 0.75), (0.56, 0.035),
             (0.64, 0.006), (0.78, 0.24), (0.825, 0.53), (0.85, 0.15),
             (0.92, 0.012), (1., 0.004)]
if kind == "mercury":
    # a brighter sky overhead: the ribbons' tops mirror it as silver, while
    # the black liquid reflects only a few percent of it
    stops = [(0.0, 0.0), (0.5, 0.0), (0.53, 0.7), (0.6, 0.08), (0.8, 0.16), (1.0, 0.35)]
cr.elements[0].position, cr.elements[0].color = stops[0][0], (stops[0][1],) * 3 + (1,)
cr.elements[1].position, cr.elements[1].color = stops[-1][0], (stops[-1][1],) * 3 + (1,)
for pos, v in stops[1:-1]:
    e = cr.elements.new(pos)
    e.color = (v, v, v, 1)
nt.links.new(mr.outputs["Result"], ramp.inputs["Fac"])
nt.links.new(ramp.outputs["Color"], nt.nodes["Background"].inputs["Color"])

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

if kind == "liquid2":
    softbox("sail", (-7, 8, 7), (13, 3.2), 850, (math.radians(-45), math.radians(-35), 0))
    softbox("reflector", (9, -2, 5), (2.2, 15), 610, (0, math.radians(60), 0))
    softbox("rim", (-5, 9, 6), (12, 0.25), 400, (math.radians(-50), math.radians(-30), 0))
    softbox("strip", (2, -10, 4), (14, 0.55), 480, (math.radians(65), 0, 0))
elif kind == "liquid":
    # narrow strip lights: on a mirror they draw crisp bright lines, where
    # broad softboxes would spread into soft, out-of-focus patches
    softbox("key", (-7, 8, 7), (12, 0.5), 1500, (math.radians(-45), math.radians(-35), 0))
    softbox("key2", (-5, 9, 6), (12, 0.25), 700, (math.radians(-50), math.radians(-30), 0))
    softbox("strip", (9, -2, 5), (0.35, 14), 900, (0, math.radians(60), 0))
    softbox("back", (2, -10, 4), (14, 0.4), 600, (math.radians(65), 0, 0))
else:
    softbox("key", (-7, 8, 7), (10, 3), 3200, (math.radians(-45), math.radians(-35), 0))
    softbox("strip", (9, -2, 5), (1.0, 14), 1400, (0, math.radians(60), 0))
    softbox("back", (2, -10, 4), (14, 1.5), 900, (math.radians(65), 0, 0))


cam = bpy.data.cameras.new("c")
cam.type = "ORTHO"
cam.ortho_scale = 10.0
cam.clip_end = 100
co = bpy.data.objects.new("c", cam)
co.location = (0, 0, 30)
scene.collection.objects.link(co)
scene.camera = co

r = scene.render
r.engine = "CYCLES"
r.resolution_x = r.resolution_y = px
r.resolution_percentage = 100
r.image_settings.file_format = "JPEG" if out.lower().endswith(".jpg") else "PNG"
r.image_settings.quality = 98
r.image_settings.color_mode = "RGB"
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "AgX - Medium High Contrast"
scene.view_settings.exposure = 0.4
c = scene.cycles
c.device = "GPU"
prefs = bpy.context.preferences.addons["cycles"].preferences
prefs.compute_device_type = "OPTIX"
prefs.get_devices()
for dv in prefs.devices:
    dv.use = dv.type == "OPTIX"
c.samples = samples
if kind == "liquid2":
    c.sample_clamp_indirect = 2.5
    c.adaptive_threshold = 0.003
    c.adaptive_min_samples = min(64, samples)
c.use_denoising = True
c.denoiser = "OPTIX"
c.max_bounces = 10
c.glossy_bounces = 8
r.filepath = out
bpy.ops.render.render(write_still=True)
print("wrote", out)
