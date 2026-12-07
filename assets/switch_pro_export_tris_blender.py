import bpy, numpy as np
src,out=ARGS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=src)
o=[x for x in bpy.data.objects if x.type=='MESH'][0]
bpy.context.view_layer.objects.active=o; o.select_set(True); bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
_uvf=globals().get('UVFILE')
if _uvf: o.data.uv_layers.active.data.foreach_set('uv', np.load(_uvf)); o.data.update()
me=o.data; me.calc_loop_triangles(); nt=len(me.loop_triangles)
lt=np.zeros(nt*3,int); me.loop_triangles.foreach_get('loops',lt)
vt=np.zeros(nt*3,int); me.loop_triangles.foreach_get('vertices',vt)
uv=np.zeros(len(me.loops)*2); me.uv_layers.active.data.foreach_get('uv',uv); uv=uv.reshape(-1,2)
co=np.zeros(len(me.vertices)*3); me.vertices.foreach_get('co',co); co=co.reshape(-1,3)
tn=np.zeros(nt*3); me.loop_triangles.foreach_get('normal',tn)
np.savez(out,uv=uv[lt].reshape(-1,3,2),co=co[vt].reshape(-1,3,3),n=tn.reshape(-1,3)); print('TRIS',nt)
