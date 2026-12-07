# Blender (bpy 5.3) script: split the DualSense model into movable parts, set pivots, export GLB.
import bpy, mathutils
from collections import defaultdict
W = '/home/user/dsmodel/work/'
bpy.ops.wm.open_mainfile(filepath=W + 'split.blend')

# ---- materials with the PBR texture set ----
def tex(nt, name, cs):
    n = nt.nodes.new('ShaderNodeTexImage')
    n.image = bpy.data.images.load(W + 'tex/' + name + '.jpg', check_existing=True)
    n.image.colorspace_settings.name = cs
    return n
for mid in ['1001', '1011', '1002']:
    mat = bpy.data.materials.get(mid) or bpy.data.materials.new(mid)
    mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    out = nt.nodes.new('ShaderNodeOutputMaterial'); bsdf = nt.nodes.new('ShaderNodeBsdfPrincipled')
    nt.links.new(bsdf.outputs[0], out.inputs[0])
    nt.links.new(tex(nt, mid + '_albedo', 'sRGB').outputs[0], bsdf.inputs['Base Color'])
    nt.links.new(tex(nt, mid + '_roughness', 'Non-Color').outputs[0], bsdf.inputs['Roughness'])
    nt.links.new(tex(nt, mid + '_metallic', 'Non-Color').outputs[0], bsdf.inputs['Metallic'])
    nm = nt.nodes.new('ShaderNodeNormalMap')
    nt.links.new(tex(nt, mid + '_normal', 'Non-Color').outputs[0], nm.inputs['Color'])
    nt.links.new(nm.outputs[0], bsdf.inputs['Normal'])
    if mid == '1001':
        nt.links.new(tex(nt, mid + '_opacity', 'Non-Color').outputs[0], bsdf.inputs['Alpha'])
        try: mat.surface_render_method = 'BLENDED'
        except Exception: pass
    if mid == '1011':
        nt.links.new(tex(nt, mid + '_emissive', 'sRGB').outputs[0], bsdf.inputs['Emission Color'])
        bsdf.inputs['Emission Strength'].default_value = 1.0

def bbox(o):
    vs = [o.matrix_world @ v.co for v in o.data.vertices]
    mn = mathutils.Vector([min(v[i] for v in vs) for i in range(3)]); mx = mathutils.Vector([max(v[i] for v in vs) for i in range(3)])
    return mn, mx

def classify(o):
    mat = o.material_slots[0].material.name[:4] if o.material_slots else ''
    mn, mx = bbox(o); c = (mn + mx) / 2; s = mx - mn
    x, y, z = c; ax = abs(x); side = 'l' if x < 0 else 'r'
    if abs(ax - 0.318) < 0.03 and abs(z) < 0.04 and y < -0.25: return 'stick_' + side
    if mat == '1001':
        if -0.76 < x < -0.48 and 0.14 < z < 0.41 and y < -0.26:
            if z > 0.33: return 'btn_up'
            if z < 0.22: return 'btn_down'
            return 'btn_right' if x > -0.57 else 'btn_left'
        if 0.44 < x < 0.81 and 0.1 < z < 0.46 and y < -0.26:
            if z > 0.4: return 'btn_triangle'
            if z < 0.16: return 'btn_cross'
            return 'btn_square' if x < 0.55 else 'btn_circle'
        if abs(ax - 0.614) < 0.03 and y > 0.05 and z > 0.4: return 'trig_' + side
        if abs(ax - 0.619) < 0.03 and y < -0.05 and z > 0.5: return 'bump_' + side
        if abs(ax - 0.467) < 0.03 and z > 0.45: return 'btn_create' if x < 0 else 'btn_options'
        if ax < 0.08 and -0.06 < z < 0.07 and y < -0.23: return 'btn_ps'
        if ax < 0.06 and abs(z + 0.102) < 0.012 and y < -0.2 and s.x < 0.15: return 'btn_mute'
        if s.x > 0.8 and z > 0.45: return 'lightbar'
        if abs(z - 0.134) < 0.012 and s.x > 0.18: return 'player_leds'
    if mat == '1011' and s.x > 0.75 and 0.35 < z < 0.46 and y < -0.245: return 'touchpad'
    return 'body'

groups = defaultdict(list)
for o in list(bpy.data.objects):
    if o.type == 'MESH' and len(o.data.vertices): groups[classify(o)].append(o)
print({k: len(v) for k, v in sorted(groups.items())})

for name, objs in groups.items():
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1: bpy.ops.object.join()
    o = bpy.context.view_layer.objects.active; o.name = name; o.data.name = name
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    mn, mx = bbox(o); c = (mn + mx) / 2
    # pivot points (Blender space: x right, -y out of the face, z up)
    if name.startswith('stick_'): piv = mathutils.Vector((c.x, -0.19, c.z))          # ball joint inside the shell
    elif name.startswith('trig_'): piv = mathutils.Vector((c.x, mn.y + 0.03, mx.z - 0.045))  # hinge at the top-front edge
    elif name.startswith('bump_'): piv = mathutils.Vector((c.x, c.y + 0.05, c.z))
    elif name == 'body': piv = mathutils.Vector((0, 0, 0))
    else: piv = c
    bpy.context.scene.cursor.location = piv
    bpy.ops.object.origin_set(type='ORIGIN_CURSOR')
    bpy.ops.object.shade_smooth_by_angle(angle=0.7)
    print(f"{name:14} pivot=({piv.x:+.3f},{piv.y:+.3f},{piv.z:+.3f}) min=({mn.x:+.3f},{mn.y:+.3f},{mn.z:+.3f}) max=({mx.x:+.3f},{mx.y:+.3f},{mx.z:+.3f})")

bpy.ops.wm.save_as_mainfile(filepath=W + 'dualsense_rigged.blend')
bpy.ops.export_scene.gltf(filepath=W + 'dualsense.glb', export_format='GLB', export_yup=True, export_apply=True,
                          export_image_format='AUTO', export_jpeg_quality=88, export_normals=True, export_tangents=True)
