# Switch Pro: split the rebuilt D-pad into its centre ("dpad") and four arms ("dpad_up/down/left/right") so only the
# pressed arm lights up. All five keep the same pivot, so the cross still rocks as one piece.
# ARGS = [in_glb, out_glb]
import bpy, bmesh
src,out=ARGS[:2]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
dp=bpy.data.objects['dpad']; W_IN=0.043*0.95*0.98
def which(c):
    x,z=c.x,c.z
    if abs(x)<W_IN and abs(z)<W_IN: return 'dpad'
    if abs(z)>=abs(x): return 'dpad_up' if z>0 else 'dpad_down'
    return 'dpad_right' if x>0 else 'dpad_left'
src_bm=bmesh.new(); src_bm.from_mesh(dp.data)
# cut along the four lines that bound the centre square, so each arm's edge is straight
from mathutils import Vector
for co,no in (((W_IN,0,0),(1,0,0)),((-W_IN,0,0),(1,0,0)),((0,0,W_IN),(0,0,1)),((0,0,-W_IN),(0,0,1))):
    g=list(src_bm.verts)+list(src_bm.edges)+list(src_bm.faces)
    bmesh.ops.bisect_plane(src_bm, geom=g, plane_co=Vector(co), plane_no=Vector(no))
bmesh.ops.triangulate(src_bm, faces=[f for f in src_bm.faces if len(f.verts)>4])
src_bm.faces.ensure_lookup_table()
groups={}
for f in src_bm.faces: groups.setdefault(which(f.calc_center_median()),[]).append(f.index)
for name,idx in groups.items():
    nb=src_bm.copy(); nb.faces.ensure_lookup_table()
    keep=set(idx); bmesh.ops.delete(nb, geom=[f for f in nb.faces if f.index not in keep], context='FACES')
    me=bpy.data.meshes.new(name); nb.to_mesh(me); nb.free()
    for m in dp.data.materials: me.materials.append(m)
    if name=='dpad':
        old=dp.data; dp.data=me
    else:
        ob=bpy.data.objects.new(name,me); bpy.context.scene.collection.objects.link(ob)
        ob.matrix_world=dp.matrix_world.copy()
    print('DPAD part',name,len(idx))
src_bm.free()
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False, export_image_format='JPEG')
