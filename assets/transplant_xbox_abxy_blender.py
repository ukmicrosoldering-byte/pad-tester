# Replace the A/B/X/Y nodes of a rigged Xbox glb with the Xbox One (white) model's coloured buttons.
# ARGS = [target_glb, donor_glb, out_glb]
import bpy
from mathutils import Vector, Matrix
tgt, donor, out = ARGS
NAMES=['btn_cross','btn_circle','btn_square','btn_triangle']
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=donor)
D={}
for o in list(bpy.data.objects):
    if o.type=='MESH' and o.name in NAMES: o.name='d_'+o.name; D[o.name[2:]]=o
    else: bpy.data.objects.remove(o)
bpy.ops.import_scene.gltf(filepath=tgt)
def wb(o):
    vs=[o.matrix_world@v.co for v in o.data.vertices]
    mn=Vector([min(v[i] for v in vs) for i in range(3)]); mx=Vector([max(v[i] for v in vs) for i in range(3)]); return mn,mx
for n in NAMES:
    t=bpy.data.objects[n]; d=D[n]
    tmn,tmx=wb(t); dmn,dmx=wb(d)
    s=((tmx.x-tmn.x)+(tmx.z-tmn.z))/((dmx.x-dmn.x)+(dmx.z-dmn.z))*0.97
    dc=(dmn+dmx)/2; tc=(tmn+tmx)/2
    me=d.data.copy(); me.transform(d.matrix_world)
    # centre on the target cap, front faces level with the target's front
    me.transform(Matrix.Translation(Vector((tc.x, tmn.y, tc.z)))@Matrix.Scale(s,4)@Matrix.Translation(-Vector((dc.x, dmn.y, dc.z))))
    loc=t.matrix_world.translation.copy()
    me.transform(Matrix.Translation(-loc))
    no=bpy.data.objects.new(n+'_new', me); bpy.context.scene.collection.objects.link(no)
    no.location=loc
    if t.parent: no.parent=t.parent
    bpy.data.objects.remove(t); no.name=n; no.data.name=n
    bpy.data.objects.remove(d)
    for pg in me.polygons: pg.use_smooth=True
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False)
print('DONE', [o.name for o in bpy.data.objects])
