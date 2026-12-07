# Switch Pro: replace the cut-out stick caps with the user's thumbstick STL (black), rebuild each stick opening as a
# clean round collar (the AI scan's crinkled rubber ring is removed), and line it with a closed dark well so nothing
# behind the shell shows when the stick tilts.
# ARGS = [in_glb, stl, out_glb]
import bpy, bmesh, math, struct, numpy as np
from mathutils import Vector, Matrix
from mathutils.bvhtree import BVHTree
src, stl, out = ARGS[:3]
R_IN=globals().get('R_IN',0.106)        # opening radius (both sticks the same, like the real controller)
R_OUT=globals().get('R_OUT',0.155)      # collar rebuilt out to here
CAP_FRAC=globals().get('CAP_FRAC',0.86) # cap radius as a fraction of the opening
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
obj={o.name:o for o in bpy.data.objects if o.type=='MESH'}
body=obj['body']
assert body.matrix_world==Matrix.Identity(4)
mats=list(body.data.materials)
mi=next(i for i,m in enumerate(mats) if m and m.name.startswith('inner'))
# ---- STL (mm, base of the skirt at z=0, cap top at z=max)
b=open(stl,'rb').read(); n=struct.unpack('<I',b[80:84])[0]
A=np.frombuffer(b[84:84+50*n],dtype=np.dtype([('n','<3f4'),('v','<9f4'),('a','<u2')]))
SV=A['v'].reshape(-1,3).astype(np.float64)
SV[:,0]-=SV[:,0].mean(); SV[:,1]-=SV[:,1].mean(); SV[:,2]-=SV[:,2].min()
H=SV[:,2].max(); r_stl=np.hypot(SV[:,0],SV[:,1])
cap_r_mm=r_stl[SV[:,2]>H*0.7].max()
print('STL height',round(H,2),'cap r',round(cap_r_mm,2),'skirt r',round(r_stl[SV[:,2]<1].max(),2))
blk=bpy.data.materials.new('stick_black'); blk.use_nodes=True
bs=blk.node_tree.nodes.get('Principled BSDF'); bs.inputs['Base Color'].default_value=(0.016,0.016,0.018,1); bs.inputs['Roughness'].default_value=0.6
# ---- body
bm=bmesh.new(); bm.from_mesh(body.data)
bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)   # glTF splits vertices along UV seams
bm.normal_update()
tree0=BVHTree.FromBMesh(bm)
uvl=bm.loops.layers.uv.active
def surf_y(x,z,y0):
    h=tree0.ray_cast(Vector((x,y0-0.3,z)),Vector((0,1,0)))
    return h[0].y if h[0] else y0
def order_loop(edges):
    vs={}
    for e in edges:
        a,c=e.verts; vs.setdefault(a,[]).append(c); vs.setdefault(c,[]).append(a)
    start=next(iter(vs)); seq=[start]; prev=None; cur=start
    while True:
        nx=[w for w in vs[cur] if w is not prev]
        if not nx or nx[0] is start or len(seq)>len(vs): break
        prev,cur=cur,nx[0]; seq.append(cur)
    return seq
# shell plastic colour lookup: UV of each textured face, found by position
from mathutils.kdtree import KDTree
_fl=[f for f in bm.faces]
KD=KDTree(len(_fl)); FUV=[]
for i,f in enumerate(_fl):
    KD.insert(f.calc_center_median(),i); FUV.append(sum((l[uvl].uv for l in f.loops),Vector((0,0)))/len(f.loops))
KD.balance()
res={}
for k in ('stick_l','stick_r'):
    so=obj[k]; ws=[so.matrix_world@v.co for v in so.data.vertices]
    c0=sum(ws,Vector())/len(ws); front=min(v.y for v in ws)
    # the cut opening: boundary edges within the old stick's radius
    bnd=[e for e in bm.edges if e.is_boundary and all(math.hypot(v.co.x-c0.x,v.co.z-c0.z)<0.16 and v.co.y<front+0.2 for v in e.verts)]
    P=np.array([[v.co.x,v.co.z] for e in bnd for v in e.verts]); cx,cz=P.mean(0)
    # remove the crinkled ring: front-facing body faces inside R_OUT
    bm.faces.ensure_lookup_table()
    dead=[f for f in bm.faces if f.calc_center_median().y<front+0.2 and any(math.hypot(v.co.x-cx,v.co.z-cz)<R_OUT for v in f.verts)]
    tex_mat=max(set(f.material_index for f in dead), key=[f.material_index for f in dead].count)
    rim_y=float(np.median([v.co.y for f in dead for v in f.verts if R_OUT*0.9<math.hypot(v.co.x-cx,v.co.z-cz)]))
    bmesh.ops.delete(bm, geom=dead, context='FACES')
    loose=[v for v in bm.verts if not v.link_faces]; bmesh.ops.delete(bm, geom=loose, context='VERTS')
    bm.edges.ensure_lookup_table()
    bnd=[e for e in bm.edges if e.is_boundary and all(math.hypot(v.co.x-cx,v.co.z-cz)<R_OUT*1.5 for v in e.verts)]
    bset=set(bnd)
    # group into loops; the collar's outer edge is the biggest loop sitting near R_OUT
    seen=set(); groups=[]
    for e in bnd:
        if e in seen: continue
        comp=[]; st=[e]; seen.add(e)
        while st:
            x=st.pop(); comp.append(x)
            for v in x.verts:
                for y in v.link_edges:
                    if y.is_boundary and y not in seen and y in bset: seen.add(y); st.append(y)
        groups.append(comp)
    for g in groups: print('  loop',len(g),round(float(np.median([math.hypot(v.co.x-cx,v.co.z-cz) for e in g for v in e.verts])),3))
    outer=order_loop(max(groups,key=len))
    # outer loop: counter-clockwise, starting at angle 0, angles forced to increase (no folds), snapped onto a circle
    ang=[math.atan2(v.co.z-cz,v.co.x-cx) for v in outer]
    tot=sum((ang[(i+1)%len(ang)]-ang[i]+math.pi)%(2*math.pi)-math.pi for i in range(len(ang)))
    if tot<0: outer.reverse(); ang.reverse()
    ang=[a%(2*math.pi) for a in ang]
    i0=int(np.argmin(ang)); outer=outer[i0:]+outer[:i0]; ang=ang[i0:]+ang[:i0]
    for i in range(1,len(ang)):
        if ang[i]<ang[i-1]: ang[i]=ang[i-1]
    # the shell's cut edge is left where it is (moving it folds triangles); the new collar overlaps and hides it
    rmax=max(math.hypot(v.co.x-cx,v.co.z-cz) for v in outer)
    # the face around the stick as a plane (the collar continues it, flat)
    Q=np.array([[v.co.x,v.co.z,1.0] for v in outer]); Yq=np.array([v.co.y for v in outer])
    pl=np.linalg.lstsq(Q,Yq,rcond=None)[0]
    plane_y=lambda x,z: float(pl[0]*x+pl[1]*z+pl[2])
    # UV for new vertices: the outer vertex's own UV (texture there is plain shell plastic)
    def uv_of(v):
        for l in v.link_loops: return l[uvl].uv.copy()
        return Vector((0,0))
    ouv=[uv_of(v) for v in outer]
    NI=192
    # rings: outer -> flat collar (R_IN+0.014) -> rounded lip (R_IN) -> well wall -> bottom
    def ring(r,dy):
        out_=[]
        for i in range(NI):
            a=2*math.pi*i/NI; x,z=cx+r*math.cos(a),cz+r*math.sin(a)
            out_.append(bm.verts.new((x,plane_y(x,z)+dy,z)))
        return out_
    tuck=ring(rmax+0.03,0.012)
    flat_o=ring(rmax+0.004,-0.004)
    flat=ring(R_IN+0.016,-0.004)
    lip=ring(R_IN+0.004,0.004)
    edge=ring(R_IN,0.012)
    hit=tree0.ray_cast(Vector((cx,rim_y+0.03,cz)),Vector((0,1,0)))
    y_bot=min((hit[0].y-0.015) if hit[0] else rim_y+0.3, rim_y+0.4)
    botr=[bm.verts.new((v.co.x,y_bot,v.co.z)) for v in edge]
    ctr=bm.verts.new((cx,y_bot,cz))
    # sample the plain shell a little outside the collar (the old crinkled ring is lighter in the texture)
    UVA=[]
    for t in range(72):
        a=2*math.pi*t/72; x,z=cx+(rmax+0.055)*math.cos(a),cz+(rmax+0.055)*math.sin(a)
        UVA.append(FUV[KD.find(Vector((x,surf_y(x,z,rim_y),z)))[1]])
    def nearest_uv(a): return UVA[int(round(a/(2*math.pi)*72))%72]
    newf=[]; flatset=set()
    def face(vs,mat,want):
        try: f=bm.faces.new(vs)
        except ValueError: return
        f.material_index=mat; f.normal_update()
        if f.normal.dot(want(f))<0: f.normal_flip()
        newf.append(f)
    tow=lambda f: Vector((0,-1,0))
    M=len(outer)
    for t in range(NI):
        u=(t+1)%NI
        face((tuck[t],tuck[u],flat_o[u],flat_o[t]),tex_mat,lambda f: Vector((f.calc_center_median().x-cx,-1.0,f.calc_center_median().z-cz)))
        face((flat_o[t],flat_o[u],flat[u],flat[t]),tex_mat,tow); flatset.add(newf[-1])
        face((flat[t],flat[u],lip[u],lip[t]),tex_mat,tow)
        face((lip[t],lip[u],edge[u],edge[t]),tex_mat,lambda f: Vector((cx-f.calc_center_median().x,-1.0,cz-f.calc_center_median().z)))
        face((edge[t],edge[u],botr[u],botr[t]),mi,lambda f: Vector((cx-f.calc_center_median().x,0,cz-f.calc_center_median().z)))
        face((botr[t],botr[u],ctr),mi,tow)
    for f in newf:
        for l in f.loops:
            a=math.atan2(l.vert.co.z-cz,l.vert.co.x-cx)%(2*math.pi); l[uvl].uv=nearest_uv(a)
        f.smooth = f.material_index!=mi and f not in flatset
    res[k]=(cx,cz,front,rim_y,y_bot)
    print('HOLE',k,'centre',round(cx,3),round(cz,3),'outer verts',M,'rim',round(rim_y,3),'well bottom',round(y_bot,3),'cap front',round(front,3))
bm.to_mesh(body.data); bm.free()
# ---- new sticks
kk=R_IN*CAP_FRAC/cap_r_mm
for k,(cx,cz,front,rim_y,y_bot) in res.items():
    old=obj[k]; nm=old.name
    me=bpy.data.meshes.new(nm+'_stl')
    # STL z (skirt -> cap) becomes -Y (into the shell -> out towards the viewer)
    V=np.stack([SV[:,0]*kk, -(SV[:,2]-H)*kk, SV[:,1]*kk],1)
    sbm=bmesh.new(); vv=[sbm.verts.new(p) for p in V]
    for t in range(n):
        try: sbm.faces.new((vv[3*t],vv[3*t+1],vv[3*t+2]))
        except ValueError: pass
    bmesh.ops.remove_doubles(sbm, verts=sbm.verts, dist=1e-6)
    bmesh.ops.recalc_face_normals(sbm, faces=sbm.faces)
    front=front-globals().get('LIFT',0.025)   # stand a little prouder of the shell so a full tilt clears the collar
    base=front+H*kk                       # skirt base, deepest point
    piv=Vector((cx, base, cz))            # pivot at the centre of the skirt base, under the shell
    sbm.transform(Matrix.Translation(Vector((0,front,0))-Vector((0,base,0))))
    sbm.to_mesh(me); sbm.free()
    for pg in me.polygons: pg.use_smooth=True
    me.materials.append(blk)
    try: me.set_sharp_from_angle(angle=math.radians(35))
    except Exception: pass
    bpy.data.objects.remove(old)
    ob=bpy.data.objects.new(nm,me); bpy.context.scene.collection.objects.link(ob); ob.location=piv
    print('STICK',nm,'scale',round(kk,5),'cap r',round(cap_r_mm*kk,4),'skirt r',round(13*kk,4),'top',round(front,3),'base',round(base,3),'rim',round(rim_y,3))
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False)
