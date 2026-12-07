import bpy
src,out,res,samples=ARGS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=src)
o=[x for x in bpy.data.objects if x.type=='MESH'][0]
for x in list(bpy.data.objects):
    if x is not o: bpy.data.objects.remove(x)
bpy.context.view_layer.objects.active=o; o.select_set(True)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)

import numpy as _np
_uvf=globals().get('UVFILE')
if _uvf: o.data.uv_layers.active.data.foreach_set('uv', _np.load(_uvf)); o.data.update()
sc=bpy.context.scene; sc.render.engine='CYCLES'; sc.cycles.device='CPU'; sc.cycles.samples=int(samples)
sc.world=bpy.data.worlds.new('w')
img=bpy.data.images.new('ao',int(res),int(res),alpha=False)
for m in o.data.materials:
    m.use_nodes=True; nt=m.node_tree
    n=nt.nodes.new('ShaderNodeTexImage'); n.image=img; nt.nodes.active=n; n.select=True
sc.render.bake.margin=16
sc.cycles.bake_type='AO'
sc.world.light_settings.distance=0.15
bpy.ops.object.bake(type='AO')
img.filepath_raw=out; img.file_format='PNG'; img.save()
print('BAKED')
