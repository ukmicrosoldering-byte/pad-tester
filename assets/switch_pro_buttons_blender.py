# Switch Pro: rebuild the face buttons, D-pad, minus/plus, Home and Capture as clean solids with their legends centred
# (own small legend atlas), and give each opening a clean collar plus a closed dark well, like the sticks.
# ARGS = [in_glb, out_glb, atlas_png]
import bpy, bmesh, math, numpy as np
from mathutils import Vector, Matrix
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
import sys; sys.path.append("/usr/local/lib/python3.13/site-packages")
from PIL import Image, ImageDraw, ImageFont, ImageFilter
src, out, atlas_png = ARGS[:3]
s=0.95
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
obj={o.name:o for o in bpy.data.objects if o.type=='MESH'}
body=obj['body']; assert body.matrix_world==Matrix.Identity(4)
mats=list(body.data.materials)
mi=next(i for i,m in enumerate(mats) if m and m.name.startswith('inner'))
bm=bmesh.new(); bm.from_mesh(body.data)
bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
bm.normal_update()
tree0=BVHTree.FromBMesh(bm)
uvl=bm.loops.layers.uv.active
_fl=list(bm.faces); KD=KDTree(len(_fl)); FUV=[]
for i,f in enumerate(_fl):
    KD.insert(f.calc_center_median(),i); FUV.append(sum((l[uvl].uv for l in f.loops),Vector((0,0)))/len(f.loops))
KD.balance()
_bm_img=next(m for m in mats if m and m.node_tree and any(n.type=='TEX_IMAGE' for n in m.node_tree.nodes))
_im=next(n.image for n in _bm_img.node_tree.nodes if n.type=='TEX_IMAGE')
_p=bpy.path.abspath(_im.filepath) if _im.filepath else None
_tmp='/tmp/claude-0/xbrig/_bodytex.png'; _im.save_render(_tmp) if not (_p and __import__('os').path.exists(_p)) else None
TEX=np.array(Image.open(_p if (_p and __import__('os').path.exists(_p)) else _tmp).convert('RGB'),np.int32); TH_,TW_=TEX.shape[:2]
def surf_y(x,z,y0):
    h=tree0.ray_cast(Vector((x,y0-0.3,z)),Vector((0,1,0)))
    return h[0].y if h[0] else y0
# ---------------- shapes (world units, hole outline = level 0)
def sd_circle(R): return lambda x,z: math.hypot(x,z)-R
def sd_rbox(hx,hz,r):
    def f(x,z):
        dx=abs(x)-(hx-r); dz=abs(z)-(hz-r)
        return math.hypot(max(dx,0),max(dz,0))+min(max(dx,dz),0)-r
    return f
def sd_cross(L,W,rc,rf):
    a=sd_rbox(L,W,rc); b=sd_rbox(W,L,rc)
    def f(x,z):
        A=a(x,z); B=b(x,z); h=min(max(0.5+0.5*(B-A)/rf,0),1)
        return B*(1-h)+A*h-rf*h*(1-h)
    return f
def ray_r(sdf,th,level,rmax=0.4):
    lo,hi=0.0,rmax; c,sn=math.cos(th),math.sin(th)
    for _ in range(40):
        m=(lo+hi)/2
        if sdf(m*c,m*sn)<level: lo=m
        else: hi=m
    return (lo+hi)/2
# legend atlas: 4x4 cells of 256 px
CELL=256; NC=4
atlas=Image.new('RGB',(CELL*NC,CELL*NC),(30,30,34))
dr=ImageDraw.Draw(atlas)
FNT='/usr/share/fonts/opentype/inter/Inter-SemiBold.otf'
cells={}
def cell_of(name):
    if name not in cells: cells[name]=len(cells)
    i=cells[name]; return (i%NC)*CELL,(i//NC)*CELL
def draw_legend(name,E):
    # cell spans 2E world units; helpers take world offsets from the button centre
    x0,y0=cell_of(name); k=CELL/(2*E)
    P=lambda dx,dz:(x0+CELL/2+dx*k, y0+CELL/2-dz*k)
    col=(212,212,212)
    if name in ('btn_circle','btn_cross','btn_triangle','btn_square'):
        ch={'btn_circle':'A','btn_cross':'B','btn_triangle':'X','btn_square':'Y'}[name]
        f=ImageFont.truetype(FNT,int(0.040*s*k*1.38)); dr.text(P(0,0),ch,font=f,fill=col,anchor='mm')
    elif name=='btn_create':
        a,b=P(-0.0145*s,0.0032*s),P(0.0145*s,-0.0032*s); dr.rounded_rectangle([a,b],radius=0.0032*s*k,fill=col)
    elif name=='btn_options':
        for w,h in ((0.0145,0.0032),(0.0032,0.0145)):
            a,b=P(-w*s,h*s),P(w*s,-h*s); dr.rounded_rectangle([a,b],radius=0.0032*s*k,fill=col)
    elif name=='btn_ps':
        hs=0.016*s
        pts=[P(-hs,-hs*0.9),P(-hs,hs*0.15),P(0,hs*1.05),P(hs,hs*0.15),P(hs,-hs*0.9)]
        dr.line(pts+[pts[0]],fill=col,width=int(0.0042*s*k),joint='curve')
    elif name=='btn_share':
        r=0.0105*s; a,b=P(-r,r),P(r,-r); dr.ellipse([a,b],outline=(150,150,155),width=max(2,int(0.0025*s*k)))
    elif name=='dpad':
        a_,sz=0.082*s,0.012*s
        for vx,vz in ((0,1),(0,-1),(1,0),(-1,0)):
            cx,cz=vx*a_,vz*a_; ux,uz=-vz,vx
            dr.polygon([P(cx+vx*sz,cz+vz*sz),P(cx-vx*sz*0.6+ux*sz,cz-vz*sz*0.6+uz*sz),P(cx-vx*sz*0.6-ux*sz,cz-vz*sz*0.6-uz*sz)],fill=col)
    return x0,y0
# per part: shape, gap, how far the old crinkled ring is removed, dome height, depth of the well
PARTS={
 'btn_circle':('circle',0.004,0.02,0.010), 'btn_cross':('circle',0.004,0.02,0.010),
 'btn_triangle':('circle',0.004,0.02,0.010), 'btn_square':('circle',0.004,0.02,0.010),
 'btn_create':('circle',0.003,0.022,0.004), 'btn_options':('circle',0.003,0.022,0.004),
 'btn_ps':('circle',0.003,0.005,0.004), 'btn_share':('rbox',0.003,0.018,0.002),
 'dpad':('cross',0.004,0.014,0.0),
}
btnmat=bpy.data.materials.new('buttons'); btnmat.use_nodes=True
nt=btnmat.node_tree; bsdf=nt.nodes.get('Principled BSDF'); bsdf.inputs['Roughness'].default_value=0.55
img_node=nt.nodes.new('ShaderNodeTexImage')
nt.links.new(img_node.outputs['Color'],bsdf.inputs['Base Color'])
def body_loop_near(cx,cz,front,rad):
    bnd=[e for e in bm.edges if e.is_boundary and all(math.hypot(v.co.x-cx,v.co.z-cz)<rad and v.co.y<front+0.15 for v in e.verts)]
    return bnd
for name,(kind,gap,clear,dome) in PARTS.items():
    po=obj[name]
    W=[po.matrix_world@v.co for v in po.data.vertices]
    top=min(v.y for v in W)
    # the part's own cut outline (its boundary) gives the true centre and size
    pb=bmesh.new(); pb.from_mesh(po.data); pb.transform(po.matrix_world)
    bmesh.ops.remove_doubles(pb, verts=pb.verts, dist=1e-5)
    B=np.array([[v.co.x,v.co.z] for v in pb.verts if v.is_boundary]); pb.free()
    cx,cz=(B[:,0].min()+B[:,0].max())/2,(B[:,1].min()+B[:,1].max())/2
    if kind=='circle':
        R=float(np.median(np.hypot(B[:,0]-cx,B[:,1]-cz))); sdf=sd_circle(R); E=R
    elif kind=='rbox':
        hx=(B[:,0].max()-B[:,0].min())/2; hz=(B[:,1].max()-B[:,1].min())/2; hh=(hx+hz)/2
        sdf=sd_rbox(hh,hh,0.32*hh); E=hh*1.15
    else:
        sdf=sd_cross(0.125*s,0.043*s,0.007*s,0.006*s); E=0.125*s
    NI=360 if kind=='cross' else 160
    TH=[2*math.pi*i/NI for i in range(NI)]
    # ---- refine the shell near the opening so the cleared area hugs the button (the decimated shell is coarse here)
    for _ in range(2):
        near=[e for e in bm.edges if e.calc_length()>0.006 and all(f.calc_center_median().y<top+0.12 for f in e.link_faces) and any(sdf(v.co.x-cx,v.co.z-cz)<clear+0.03 for v in e.verts)]
        if not near: break
        r_=bmesh.ops.subdivide_edges(bm, edges=near, cuts=1, use_grid_fill=False)
        fs=set(f for g in r_['geom'] if isinstance(g,bmesh.types.BMEdge) for f in g.link_faces)
        bmesh.ops.triangulate(bm, faces=[f for f in fs if len(f.verts)>3])
    # ---- remove the old crinkled surround
    dead=[f for f in bm.faces if f.calc_center_median().y<top+0.12 and any(sdf(v.co.x-cx,v.co.z-cz)<clear for v in f.verts)]
    if not dead: print('SKIP',name); continue
    tex_mat=max(set(f.material_index for f in dead), key=[f.material_index for f in dead].count)
    bmesh.ops.delete(bm, geom=dead, context='FACES')
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
    bnd=[e for e in bm.edges if e.is_boundary and all(sdf(v.co.x-cx,v.co.z-cz)<clear+0.03 and v.co.y<top+0.15 for v in e.verts)]
    bset=set(bnd); seen=set(); groups=[]
    for e in bnd:
        if e in seen: continue
        comp=[]; st=[e]; seen.add(e)
        while st:
            x=st.pop(); comp.append(x)
            for v in x.verts:
                for y in v.link_edges:
                    if y in bset and y not in seen: seen.add(y); st.append(y)
        groups.append(comp)
    # the loop that surrounds this opening: biggest loop whose vertices sit just outside the cleared area
    def score(g):
        d=[sdf(v.co.x-cx,v.co.z-cz) for e in g for v in e.verts]
        return len(g) if (np.median(d)<clear+0.012 and min(d)>clear-0.004) else -1
    best=max(groups,key=score)
    OV=list(set(v for e in best for v in e.verts))
    rmax=max(sdf(v.co.x-cx,v.co.z-cz) for v in OV)
    Q=np.array([[v.co.x,v.co.z,1.0] for v in OV]); Yq=np.array([v.co.y for v in OV])
    pl=np.linalg.lstsq(Q,Yq,rcond=None)[0]; plane=lambda x,z: float(pl[0]*x+pl[1]*z+pl[2])
    def ring(level,dy,yfix=None):
        vs=[]
        for th in TH:
            r=ray_r(sdf,th,level); x,z=cx+r*math.cos(th),cz+r*math.sin(th)
            vs.append(bm.verts.new((x,(yfix if yfix is not None else plane(x,z))+dy,z)))
        return vs
    tuck=ring(rmax+0.016,0.012); flo=ring(rmax+0.005,-0.0035); fl=ring(gap+0.004,-0.0035)
    lip=ring(gap+0.0012,0.0008); edg=ring(gap,0.004)
    yb=max(plane(cx,cz),top)+0.07
    bot=[bm.verts.new((v.co.x,yb,v.co.z)) for v in edg]; ctr=bm.verts.new((cx,yb,cz))
    UVA=[]
    for th in TH[::4]:
        r=ray_r(sdf,th,rmax+0.03); x,z=cx+r*math.cos(th),cz+r*math.sin(th)
        UVA.append(FUV[KD.find(Vector((x,surf_y(x,z,top),z)))[1]])
    # skip samples that land on printed logo/lettering: keep the ones whose texel is close to the median shell colour
    cols=np.array([TEX[min(int((1-uv.y)*TH_),TH_-1)%TH_, min(int(uv.x*TW_),TW_-1)%TW_] for uv in UVA],np.float32)
    med=np.median(cols,0); good=[i for i,c_ in enumerate(cols) if np.abs(c_-med).max()<10]
    # one plain-plastic texel for the whole collar (neighbouring samples can straddle a texture seam -> hairlines)
    best_i=int(np.argmin(np.abs(cols-med).max(1)))
    UVA=[UVA[best_i]]*len(UVA)
    new=[]; flat=set()
    def face(vs,mat,want,fl_=False):
        try: f=bm.faces.new(vs)
        except ValueError: return
        f.material_index=mat; f.normal_update()
        if f.normal.dot(want(f))<0: f.normal_flip()
        new.append(f)
        if fl_: flat.add(f)
    up=lambda f: Vector((0,-1,0))
    inward=lambda f: Vector((cx-f.calc_center_median().x,0,cz-f.calc_center_median().z))
    outward_up=lambda f: Vector((f.calc_center_median().x-cx,-1.0,f.calc_center_median().z-cz))
    for t in range(NI):
        u=(t+1)%NI
        face((tuck[t],tuck[u],flo[u],flo[t]),tex_mat,outward_up)
        face((flo[t],flo[u],fl[u],fl[t]),tex_mat,up,True)
        face((fl[t],fl[u],lip[u],lip[t]),tex_mat,lambda f: Vector((cx-f.calc_center_median().x,-1.0,cz-f.calc_center_median().z)))
        face((lip[t],lip[u],edg[u],edg[t]),tex_mat,inward)
        face((edg[t],edg[u],bot[u],bot[t]),mi,inward)
        face((bot[t],bot[u],ctr),mi,up)
    for f in new:
        for l in f.loops:
            a=math.atan2(l.vert.co.z-cz,l.vert.co.x-cx)%(2*math.pi); l[uvl].uv=UVA[int(round(a/(2*math.pi)*len(UVA)))%len(UVA)]
        f.smooth=f.material_index!=mi and f not in flat
    # ---- the new button (object-local around its pivot)
    piv=po.matrix_world.translation.copy()
    nb=bmesh.new(); nuv=nb.loops.layers.uv.new('UVMap')
    ytop=top
    rim=[]; levels=[(0.0,0.0045)]  # (sdf offset from -gap, y offset)
    def bring(level,yf):
        vs=[]
        for th in TH:
            r=ray_r(sdf,th,level); x,z=cx+r*math.cos(th),cz+r*math.sin(th); vs.append(nb.verts.new((x,yf(x,z,r,th),z)))
        return vs
    Rb=lambda th: ray_r(sdf,th,-gap)
    side_b=bring(-gap,lambda x,z,r,th: yb-0.004)
    side_t=bring(-gap,lambda x,z,r,th: ytop+0.0045)
    bev=bring(-gap-0.0045,lambda x,z,r,th: ytop)
    rings=[bev]
    for fr in (0.8,0.6,0.4,0.2):
        vs=[]
        for i,th in enumerate(TH):
            v0=bev[i].co; x=cx+(v0.x-cx)*fr; z=cz+(v0.z-cz)*fr
            vs.append(nb.verts.new((x,ytop-dome*(1-fr*fr),z)))
        rings.append(vs)
    c_top=nb.verts.new((cx,ytop-dome,cz))
    bf=[]
    def nface(vs,want):
        f=nb.faces.new(vs); f.normal_update()
        if f.normal.dot(want)<0: f.normal_flip()
        bf.append(f); return f
    for t in range(NI):
        u=(t+1)%NI
        m=Vector((cx,0,cz))
        nface((side_b[t],side_b[u],side_t[u],side_t[t]),Vector((side_t[t].co.x-cx,0,side_t[t].co.z-cz)))
        nface((side_t[t],side_t[u],bev[u],bev[t]),Vector((side_t[t].co.x-cx,-1,side_t[t].co.z-cz)))
        for a_,b_ in zip(rings[:-1],rings[1:]): nface((a_[t],a_[u],b_[u],b_[t]),Vector((0,-1,0)))
        nface((rings[-1][t],rings[-1][u],c_top),Vector((0,-1,0)))
    x0,y0=draw_legend(name,E*1.08)
    k=CELL/(2*E*1.08)
    for f in bf:
        for l in f.loops:
            px=x0+CELL/2+(l.vert.co.x-cx)*k; py=y0+CELL/2-(l.vert.co.z-cz)*k
            l[nuv].uv=(px/(CELL*NC), 1-py/(CELL*NC))
        f.smooth=True
    nb.transform(Matrix.Translation(-piv))
    me=bpy.data.meshes.new(name+'_clean'); nb.to_mesh(me); nb.free()
    me.materials.append(btnmat)
    old=po.data; po.data=me; bpy.data.meshes.remove(old)
    print('BUTTON %-12s centre %.4f %.4f  E %.4f top %.4f plane %.4f collar to %.4f'%(name,cx/s,cz/s,E/s,top,plane(cx,cz),rmax+0.008))
bm.to_mesh(body.data); bm.free()
atlas=atlas.filter(ImageFilter.GaussianBlur(0.6)); atlas.save(atlas_png)
img_node.image=bpy.data.images.load(atlas_png)
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False, export_image_format='JPEG')
