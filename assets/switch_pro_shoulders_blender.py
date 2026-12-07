# Switch Pro: smooth the scan's crinkled grooves around ZL/ZR/L/R (shell band around each cut and the parts' own
# surfaces), keeping the cut outlines where they are so the parts still meet the shell.
# ARGS = [in_glb, out_glb]
import bpy, bmesh, math, numpy as np
from mathutils import Vector
from mathutils.kdtree import KDTree
src,out=ARGS[:2]
BAND=globals().get('BAND',0.1); IT=globals().get('IT',16)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
obj={o.name:o for o in bpy.data.objects if o.type=='MESH'}
def smooth(ob, sel_fn, iters, lam=0.5):
    bm=bmesh.new(); bm.from_mesh(ob.data)
    # weld UV-seam splits temporarily via position map so seams move together
    co={}
    for v in bm.verts: co.setdefault(tuple(round(c,6) for c in v.co),[]).append(v)
    groups=list(co.values())
    gid={v:i for i,g in enumerate(groups) for v in g}
    nbr=[set() for _ in groups]; fixed=[False]*len(groups)
    for e in bm.edges:
        a,b=gid[e.verts[0]],gid[e.verts[1]]
        if a!=b: nbr[a].add(b); nbr[b].add(a)
    # boundary = an edge used by one face, after welding
    ecount={}
    for f in bm.faces:
        ids=[gid[v] for v in f.verts]
        for i in range(len(ids)):
            k=tuple(sorted((ids[i],ids[(i+1)%len(ids)]))); ecount[k]=ecount.get(k,0)+1
    for (a,b),c in ecount.items():
        if c==1: fixed[a]=fixed[b]=True
    W=ob.matrix_world
    P=np.array([tuple(g[0].co) for g in groups])
    PW=np.array([tuple(W@g[0].co) for g in groups])
    act=[i for i in range(len(groups)) if not fixed[i] and sel_fn(PW[i])]
    for _ in range(iters):
        newp=P.copy()
        for i in act:
            nb=list(nbr[i])
            if nb: newp[i]=P[i]*(1-lam)+P[nb].mean(0)*lam
        # Taubin step back to limit shrinking
        P2=newp.copy()
        for i in act:
            nb=list(nbr[i])
            if nb: P2[i]=newp[i]*(1+0.53)-newp[nb].mean(0)*0.53
        P=P2
    for i,g in enumerate(groups):
        for v in g: v.co=Vector(P[i])
    bm.to_mesh(ob.data); bm.free()
    return len(act)
# outline points of the shoulder parts (world)
pts=[]
for k in ('trig_l','trig_r','bump_l','bump_r'):
    ob=obj[k]; bm=bmesh.new(); bm.from_mesh(ob.data); bm.transform(ob.matrix_world)
    bmesh.ops.remove_doubles(bm,verts=bm.verts,dist=1e-6)
    pts+= [tuple(v.co) for v in bm.verts if v.is_boundary]; bm.free()
kd=KDTree(len(pts))
for i,p in enumerate(pts): kd.insert(p,i)
kd.balance()
n=smooth(obj['body'], lambda p: kd.find(p)[2]<BAND, IT)
print('SHELL smoothed',n)
for k in ('trig_l','trig_r','bump_l','bump_r'):
    print('PART',k,smooth(obj[k], lambda p: True, IT))
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False, export_image_format='JPEG')
