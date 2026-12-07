# Xbox One / Series / Elite: split the D-pad into its centre ("dpad") and four arms ("dpad_up/down/left/right") so only
# the pressed direction lights up. All five keep the same pivot, so the pad still rocks as one piece.
# Cross D-pads (One, Series) are cut along the lines bounding the centre square; the Elite's round dish is cut along
# its diagonals, with a small centre disc left dark.
# ARGS = [in_glb, out_glb, mode]   mode = cross | cross:<centre half-width / radius> | dish
# (Series X|S: its D-pad is a cross on a round dish, so 'cross:0.33'; the arms take the dish corners by diagonal)
import bpy, bmesh, math
from mathutils import Vector
src,out,mode=ARGS[:3]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
dp=bpy.data.objects['dpad']
vs=[v.co for v in dp.data.vertices]
R=max(max(abs(v.x),abs(v.z)) for v in vs)
bm=bmesh.new(); bm.from_mesh(dp.data)
if mode.startswith('cross'):
    # arm half-width: the widest |z| among vertices out on the left/right arms, unless given
    W=float(mode.split(':')[1])*R if ':' in mode else max(abs(v.z) for v in vs if abs(v.x)>0.75*R)
    print('cross R',R,'arm half width',W)
    planes=(((W,0,0),(1,0,0)),((-W,0,0),(1,0,0)),((0,0,W),(0,0,1)),((0,0,-W),(0,0,1)))
    def which(c):
        if abs(c.x)<W and abs(c.z)<W: return 'dpad'
        if abs(c.z)>=abs(c.x): return 'dpad_up' if c.z>0 else 'dpad_down'
        return 'dpad_right' if c.x>0 else 'dpad_left'
else:
    RC=0.0  # the Elite dish has no separate centre: the four wedges meet in the middle
    print('dish R',R,'centre',RC)
    planes=(((0,0,0),(1,0,1)),((0,0,0),(1,0,-1)))
    def which(c):
        if abs(c.z)>=abs(c.x): return 'dpad_up' if c.z>0 else 'dpad_down'
        return 'dpad_right' if c.x>0 else 'dpad_left'
for co,no in planes:
    g=list(bm.verts)+list(bm.edges)+list(bm.faces)
    bmesh.ops.bisect_plane(bm, geom=g, plane_co=Vector(co), plane_no=Vector(no).normalized())
bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts)>4])
bm.faces.ensure_lookup_table()
groups={}
for f in bm.faces: groups.setdefault(which(f.calc_center_median()),[]).append(f.index)
for name,idx in groups.items():
    nb=bm.copy(); nb.faces.ensure_lookup_table()
    keep=set(idx); bmesh.ops.delete(nb, geom=[f for f in nb.faces if f.index not in keep], context='FACES')
    me=bpy.data.meshes.new(name); nb.to_mesh(me); nb.free()
    for m in dp.data.materials: me.materials.append(m)
    if name=='dpad':
        dp.data=me
    else:
        ob=bpy.data.objects.new(name,me); bpy.context.scene.collection.objects.link(ob)
        ob.matrix_world=dp.matrix_world.copy()
    print('DPAD part',name,len(idx))
if 'dpad' not in groups:
    # no centre faces at all: keep an empty pivot-holder so the model still has its "dpad" node
    me=bpy.data.meshes.new('dpad'); dp.data=me
bm.free()
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False, export_image_format='JPEG')
