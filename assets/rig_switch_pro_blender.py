# Rig the user's (single-piece, AI-generated) Switch Pro model: cut the moving parts out of the shell by region.
# ARGS = [fbx, out_glb]. Output convention: Blender face -Y, top +Z, origin of each node at its pivot.
import bpy, bmesh, math, numpy as np
from mathutils import Vector, Matrix
src, out = ARGS[:2]
MASKS=ARGS[2] if len(ARGS)>2 else '/tmp/claude-0/xbrig/masks.npz'
EDGE_SCRIPT=globals().get('EDGE_SCRIPT','/tmp/claude-0/xbrig/pro_edges.py')
STICK_C=[(-0.535,0.298),(0.220,0.022)]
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
me=o.data; nf=len(me.polygons)
C=np.zeros(nf*3); me.polygons.foreach_get('center',C); C=C.reshape(-1,3)
N=np.zeros(nf*3); me.polygons.foreach_get('normal',N); N=N.reshape(-1,3)
X,Y,Z=C[:,0],C[:,1],C[:,2]
front=Y<0
def round_part(cx,cz,r,eps=0.006):
    d=np.hypot(X-cx,Z-cz)
    ring=front&(d>r*1.25)&(d<r*1.7)&(N[:,1]<-0.4)
    surf=np.median(Y[ring])
    return front&(d<r)&(Y<surf-eps)
def cross(cx,cz,L,W,eps=0.004):
    dx,dz=np.abs(X-cx),np.abs(Z-cz)
    inside=((dx<W)&(dz<L))|((dz<W)&(dx<L))
    ring=front&(np.hypot(X-cx,Z-cz)>L*1.15)&(np.hypot(X-cx,Z-cz)<L*1.5)&(N[:,1]<-0.4)
    return front&inside&(Y<np.median(Y[ring])-eps)
def top(x0,x1,y0,y1,zmin):
    return (X>x0)&(X<x1)&(Y>y0)&(Y<y1)&(Z>zmin)&((N[:,2]>0.15)|(N[:,1]>0.3)|(np.abs(N[:,0])>0.5))
R={}
R['dpad']=cross(-0.281,0.033,0.125,0.043)
R['btn_circle']=round_part(0.660,0.283,0.062)   # A (east)
R['btn_cross']=round_part(0.503,0.151,0.062)    # B (south)
R['btn_triangle']=round_part(0.506,0.413,0.062) # X (north)
R['btn_square']=round_part(0.352,0.283,0.062)   # Y (west)
R['btn_create']=round_part(-0.242,0.440,0.04)   # minus
R['btn_options']=round_part(0.242,0.437,0.04,0.0005)   # plus
R['btn_ps']=round_part(0.129,0.302,0.046,-0.002)       # home
R['btn_share']=round_part(-0.157,0.289,0.042,0.002)    # capture (mapped to the Capture button)
# sticks, triggers and bumpers: masks painted on views of the same mesh (pro_masks.py), face order identical
MK=np.load(MASKS)
assert len(MK['C'])==nf, 'mask face count differs from the mesh'
for k in ('stick_l','stick_r','trig_l','trig_r','bump_l','bump_r'): R[k]=MK[k].copy()
ORDER=['stick_l','stick_r','trig_l','trig_r','bump_l','bump_r']
R={k:R[k] for k in ORDER+[k for k in R if k not in ORDER]}
taken=np.zeros(nf,bool)
for k,m in R.items(): m&=~taken; taken|=m; print('PART',k,int(m.sum()))
bm=bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table(); bm.verts.ensure_lookup_table(); bm.edges.ensure_lookup_table()
if globals().get('SMOOTH_EDGES', True):
    exec(open(EDGE_SCRIPT).read())
# split into objects
objs={}
for k,m in list(R.items())+[('body',~taken)]:
    nb=bm.copy(); nb.faces.ensure_lookup_table()
    dele=[nb.faces[i] for i in np.nonzero(~m)[0]]
    bmesh.ops.delete(nb, geom=dele, context='FACES')
    nm=bpy.data.meshes.new(k); nb.to_mesh(nm); nb.free()
    for mat in me.materials: nm.materials.append(mat)
    ob=bpy.data.objects.new(k,nm); bpy.context.scene.collection.objects.link(ob); objs[k]=ob
bm.free(); bpy.data.objects.remove(o)
# close the openings left in the shell (so nothing is see-through when a part moves); stick wells stay open for the dome
inner=bpy.data.materials.new('inner'); inner.use_nodes=True
bsdf=inner.node_tree.nodes.get('Principled BSDF'); bsdf.inputs['Base Color'].default_value=(0.012,0.012,0.014,1); bsdf.inputs['Roughness'].default_value=0.85
body=objs['body']; body.data.materials.append(inner); mi=len(body.data.materials)-1
bb=bmesh.new(); bb.from_mesh(body.data)
bnd=[e for e in bb.edges if e.is_boundary]
# group boundary edges into loops
seen=set(); loops=[]
for e in bnd:
    if e.index in seen: continue
    comp=[]; st=[e]; seen.add(e.index)
    while st:
        x=st.pop(); comp.append(x)
        for v in x.verts:
            for y in v.link_edges:
                if y.is_boundary and y.index not in seen: seen.add(y.index); st.append(y)
    loops.append(comp)
filled=0
for comp in loops:
    if len(comp)<8: continue
    c=sum((v.co for e in comp for v in e.verts), Vector())/(2*len(comp))
    # only the shoulder openings (triggers, bumpers): the face buttons sit in shallow wells that stay open
    if c.z < 0.35: continue
    # v17: a smooth dark cup (rings shrinking towards a point inside the shell) instead of a flat ngon fill,
    # whose triangulation of this curved opening made jagged spikes that showed when the trigger was pressed
    vs={}
    for e in comp:
        a_,c_=e.verts; vs.setdefault(a_,[]).append(c_); vs.setdefault(c_,[]).append(a_)
    seq=[next(iter(vs))]; prev=None
    while True:
        nx=[w for w in vs[seq[-1]] if w is not prev]
        if not nx or nx[0] is seq[0] or len(seq)>len(vs): break
        prev=seq[-1]; seq.append(nx[0])
    if len(seq)!=len(vs):
        r=bmesh.ops.holes_fill(bb, edges=comp, sides=0)
        for f in r['faces']: f.material_index=mi
        t=bmesh.ops.triangulate(bb, faces=r['faces'], quad_method='BEAUTY', ngon_method='BEAUTY')
        for f in t['faces']: f.material_index=mi
        filled+=1; continue
    inward=(Vector((0,0,c.z*0.3))-c).normalized()
    depth=0.09
    rings=[seq]
    for k_,(sc_,dp) in enumerate(((0.75,0.45),(0.45,0.8))):
        rings.append([bb.verts.new(c+(v.co-c)*sc_+inward*depth*dp) for v in seq])
    apex=bb.verts.new(c+inward*depth)
    nn=len(seq); newf=[]
    for r0,r1 in zip(rings[:-1],rings[1:]):
        for i in range(nn):
            j=(i+1)%nn
            try: newf.append(bb.faces.new((r0[i],r0[j],r1[j],r1[i])))
            except ValueError: pass
    for i in range(nn):
        try: newf.append(bb.faces.new((rings[-1][i],rings[-1][(i+1)%nn],apex)))
        except ValueError: pass
    # face the outside (towards the opening)
    for f in newf:
        f.material_index=mi; f.normal_update()
        if f.normal.dot(-inward)<0: f.normal_flip()
    filled+=1
print('FILLED',filled,'of',len(loops))
bb.to_mesh(body.data); bb.free()

# scale: 152 mm wide in Pad Tester units (DualSense 160 mm = 2.0)
s=1.9/2.0
stick_front=min(min(v.co.y for v in objs[k].data.vertices) for k in ('stick_l','stick_r'))
zs=[v.co.z for v in objs['body'].data.vertices]; zmid=(min(zs)+max(zs))/2
M=Matrix.Translation(Vector((0,-0.41-stick_front*s,-zmid*s)))@Matrix.Scale(s,4)
for k,ob in objs.items():
    ob.data.transform(M)
    vs=[v.co for v in ob.data.vertices]
    if not vs: continue
    mn=Vector([min(v[i] for v in vs) for i in range(3)]); mx=Vector([max(v[i] for v in vs) for i in range(3)]); c=(mn+mx)/2
    if k.startswith('stick'): piv=Vector((c.x, mn.y+0.16, c.z))  # shallow ball joint: the Pro shell is thin, a deeper dome would poke out the back
    elif k.startswith('trig'): piv=Vector((c.x, mn.y, mx.z))
    elif k=='body': piv=Vector((0,0,0))
    else: piv=c
    ob.data.transform(Matrix.Translation(-piv)); ob.location=piv
    for pg in ob.data.polygons: pg.use_smooth=True
    print('NODE',k,len(ob.data.polygons),[round(x,3) for x in mn],[round(x,3) for x in mx])
for k,ob in objs.items():
    if len(ob.data.polygons)>6000:
        # the scan-style source is very dense; thin it out (the texture carries the detail)
        md=ob.modifiers.new('dec','DECIMATE'); md.ratio=0.35 if k=='body' else 0.5
        bpy.context.view_layer.objects.active=ob; bpy.ops.object.modifier_apply(modifier='dec')
if globals().get('DEBUG'):
    sc=bpy.context.scene; sc.render.engine='BLENDER_WORKBENCH'; sc.render.resolution_x=900; sc.render.resolution_y=650
    sc.display.shading.color_type='RANDOM'
    cam=bpy.data.objects.new('c',bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera=cam
    cam.data.type='ORTHO'; cam.data.ortho_scale=2.1
    for nm_,loc,rot in [('f',(0,-5,0),(math.pi/2,0,0)),('t',(0,0,5),(0,0,0))]:
        cam.location=loc; cam.rotation_euler=rot; sc.render.filepath='/tmp/claude-0/renders/prorig_%s.png'%nm_; bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(cam)
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False)
