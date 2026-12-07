# Rig the user's "Xbox Inalambric Controller (White)" glb (Xbox One S) into Pad Tester parts.
# ARGS = [glb, out_glb]. Output convention as rig_xbox.py: Blender face -Y, top +Z, origin at each part's pivot.
import bpy, math, numpy as np
from mathutils import Vector, Matrix
src, out = ARGS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
o=[x for x in bpy.data.objects if x.type=='MESH'][0]
for x in list(bpy.data.objects):
    if x is not o: x.parent=None
bpy.context.view_layer.objects.active=o; o.select_set(True)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.separate(type='LOOSE'); bpy.ops.object.mode_set(mode='OBJECT')
parts=[x for x in bpy.data.objects if x.type=='MESH']
def cen(x): 
    vs=np.array([v.co[:] for v in x.data.vertices]); return (vs.min(0)+vs.max(0))/2
nv=lambda x: len(x.data.vertices)
caps=sorted([x for x in parts if nv(x)==854], key=lambda x: cen(x)[0]); assert len(caps)==2
dpad=[x for x in parts if nv(x)==1711][0]
abxy=[x for x in parts if 500<=nv(x)<=700 and cen(x)[0]>0.1]; assert len(abxy)==4, len(abxy)
pts=np.array([cen(x) for x in caps+abxy+[dpad]])
c0=pts.mean(0); u,s,vt=np.linalg.svd(pts-c0); n=vt[2]
body=max(parts,key=nv)
if np.dot(n, c0-cen(body))<0: n=-n
# the source model is mirror-symmetric about x = 0 and tilted only about the x axis
right=np.array([1.0,0,0]); n[0]=0; n/=np.linalg.norm(n)
up=np.cross(n,right)
bm=[x for x in parts if nv(x)==440]
if np.dot(up, np.mean([cen(x) for x in bm],0)-c0)<0: up=-up
R=np.array([right,up,n])   # source -> (x right, y top, z out)
allv=np.vstack([np.array([v.co[:] for v in x.data.vertices]) for x in parts])
q=(allv@R.T); width=q[:,0].max()-q[:,0].min(); mm=153.0/width
Mfr=Matrix([list(R[0])+[0],list(R[1])+[0],list(R[2])+[0],[0,0,0,1]])
for x in parts: x.data.transform(Matrix.Scale(mm,4)@Mfr)
def info(x):
    vs=np.array([v.co[:] for v in x.data.vertices]); mn=Vector(vs.min(0)); mx=Vector(vs.max(0))
    return dict(obj=x,mn=mn,mx=mx,c=(mn+mx)/2,s=mx-mn,n=nv(x))
P=[info(x) for x in parts]
cx=(min(p['mn'].x for p in P)+max(p['mx'].x for p in P))/2
I={id(p['obj']):p for p in P}
L=I[id(caps[0])]['c']; Rc=I[id(caps[1])]['c']; D=I[id(dpad)]['c']
AB=[I[id(x)]['c'] for x in abxy]; abc=sum(AB,Vector())/4
def d2(a,b):
    # also reject parts well behind the face feature (back shell, internals)
    return ((a.x-b.x)**2+(a.y-b.y)**2)**0.5 if a.z>b.z-14 else 1e9
guide=max([p for p in P if 470<=p['n']<=500 and abs(p['c'].x-cx)<5], key=lambda p:p['c'].y)
vm=[p for p in P if 380<=p['n']<=450 and 4<abs(p['c'].x-cx)<16 and p['c'].y>D.y]
seeds={}
for p in vm: seeds['btn_create' if p['c'].x<cx else 'btn_options']=p['c']
bumps=[p for p in P if p['n']==440]; trigs=[p for p in P if p['n']==366]
cls={}
for p in P:
    c=p['c']; sz=max(p['s'].x,p['s'].y); k='body'
    if p['n']==max(x['n'] for x in P): k='body'
    elif p in bumps: k='bump_l' if c.x<cx else 'bump_r'
    elif p in trigs: k='trig_l' if c.x<cx else 'trig_r'
    elif d2(c,L)<14 and sz<30: k='stick_l'
    elif d2(c,Rc)<14 and sz<30: k='stick_r'
    elif d2(c,D)<13 and sz<30: k='dpad'
    elif d2(c,guide['c'])<7 and sz<14: k='btn_ps'
    elif any(d2(c,v)<5 and sz<11 for v in seeds.values()): k=min(seeds,key=lambda s:d2(c,seeds[s]))
    elif d2(c,abc)<20 and sz<13:
        a=min(range(4),key=lambda i:d2(c,AB[i]))
        if d2(c,AB[a])<6:
            v=AB[a]-abc
            k=('btn_circle' if v.x>0 else 'btn_square') if abs(v.x)>abs(v.y) else ('btn_triangle' if v.y>0 else 'btn_cross')
    cls.setdefault(k,[]).append(p)
print('CLASSES',{k:len(v) for k,v in cls.items()})
k_=2.0/160.0
allmn=Vector([min(p['mn'][i] for p in P) for i in range(3)]); allmx=Vector([max(p['mx'][i] for p in P) for i in range(3)])
stick_top=max(I[id(caps[0])]['mx'].z, I[id(caps[1])]['mx'].z)
ymid=(allmn.y+allmx.y)/2
def src2b(v): return Vector(((v.x-cx)*k_, -(v.z-stick_top)*k_-0.41, (v.y-ymid)*k_))
M=Matrix.Translation(Vector((-cx*k_, stick_top*k_-0.41, -ymid*k_)))@Matrix.Rotation(math.radians(90),4,'X')@Matrix.Scale(k_,4)
for kname,ps in cls.items():
    objs=[p['obj'] for p in ps]
    bpy.ops.object.select_all(action='DESELECT')
    for x in objs: x.select_set(True)
    bpy.context.view_layer.objects.active=objs[0]
    if len(objs)>1: bpy.ops.object.join()
    j=bpy.context.view_layer.objects.active
    mn=Vector([min(p['mn'][i] for p in ps) for i in range(3)]); mx=Vector([max(p['mx'][i] for p in ps) for i in range(3)]); c=(mn+mx)/2
    if kname.startswith('stick'): piv=Vector((c.x,c.y,mx.z-24.0))
    elif kname.startswith('trig'): piv=Vector((c.x,mx.y,mx.z))
    elif kname=='body': piv=Vector((cx,ymid,stick_top+0.41/k_))
    else: piv=c
    pb=src2b(piv); j.data.transform(M); j.data.transform(Matrix.Translation(-pb)); j.location=pb
    j.name=kname; j.data.name=kname
for x in bpy.data.objects:
    if x.type=='MESH':
        for pg in x.data.polygons: pg.use_smooth=True
        for a in list(x.data.color_attributes): x.data.color_attributes.remove(a)
    elif x.type=='EMPTY': bpy.data.objects.remove(x)
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False)
for x in bpy.data.objects:
    if x.type=='MESH':
        vs=[x.matrix_world@v.co for v in x.data.vertices]
        print('NODE',x.name,len(x.data.polygons),[round(min(v[i] for v in vs),3) for i in range(3)],[round(max(v[i] for v in vs),3) for i in range(3)])
