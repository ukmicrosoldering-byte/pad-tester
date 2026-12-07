# The source model mirrors its UVs (left and right halves share texels), so an asymmetric logo can't be painted.
# Give it a fresh non-overlapping unwrap and save the per-loop UVs.
import bpy, numpy as np
src,out=ARGS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=src)
o=[x for x in bpy.data.objects if x.type=='MESH'][0]
bpy.context.view_layer.objects.active=o; o.select_set(True)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
bpy.ops.uv.smart_project(angle_limit=1.15, island_margin=0.002, area_weight=0.0, correct_aspect=True, scale_to_bounds=True)
bpy.ops.object.mode_set(mode='OBJECT')
me=o.data; uv=np.zeros(len(me.loops)*2); me.uv_layers.active.data.foreach_get('uv',uv)
np.save(out,uv); print('UNWRAP',len(me.loops))
