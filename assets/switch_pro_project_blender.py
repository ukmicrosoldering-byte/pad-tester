# project face centres of the source Pro mesh into named ortho views; saves pixel coords + depth + visibility
import bpy, numpy as np
from mathutils import Vector
from bpy_extras.object_utils import world_to_camera_view
src, out = ARGS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=src)
o=[x for x in bpy.data.objects if x.type=='MESH'][0]
bpy.context.view_layer.objects.active=o; o.select_set(True); bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
me=o.data; nf=len(me.polygons)
C=np.zeros(nf*3); me.polygons.foreach_get('center',C); C=C.reshape(-1,3)
N=np.zeros(nf*3); me.polygons.foreach_get('normal',N); N=N.reshape(-1,3)
sc=bpy.context.scene; sc.render.resolution_x=1200; sc.render.resolution_y=800
cam=bpy.data.objects.new('c',bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera=cam; cam.data.type='ORTHO'
res={'C':C,'N':N}
for nm,loc,target,osc in VIEWS:
    cam.location=Vector(loc); d=Vector(target)-cam.location; cam.rotation_euler=d.to_track_quat('-Z','Y').to_euler(); cam.data.ortho_scale=osc
    bpy.context.view_layer.update()
    M=np.array(cam.matrix_world.inverted())
    P=(M[:3,:3]@C.T).T+M[:3,3]
    # ortho: x,y in camera units; frame width = osc
    W,H=1200,800; s=W/osc
    px=W/2+P[:,0]*s; py=H/2-P[:,1]*s; depth=-P[:,2]
    dn=np.array(d.normalized())
    res[nm+'_px']=px; res[nm+'_py']=py; res[nm+'_d']=depth; res[nm+'_facing']=(N@dn)<0
np.savez(out,**res)
