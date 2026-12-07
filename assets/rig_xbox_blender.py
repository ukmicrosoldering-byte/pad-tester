# Rig an Xbox controller from the user's xbox_controllers_set_bw FBX into named, pivoted parts (Pad Tester glTF convention:
# Blender face -Y, top +Z; one node per movable part with its origin at the pivot).
# ARGS = [fbx, object_name, variant ('one'|'series'|'elite'), out_glb]
import bpy, bmesh, mathutils, math, collections
from mathutils import Vector, Matrix
fbx, objname, variant, out = ARGS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=fbx)
for o in list(bpy.data.objects):
    if o.type!='MESH' or o.name!=objname: bpy.data.objects.remove(o)
o=bpy.data.objects[objname]
bpy.context.view_layer.objects.active=o; o.select_set(True)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
# work in millimetres
o.data.transform(Matrix.Scale(1000,4))
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.separate(type='LOOSE'); bpy.ops.object.mode_set(mode='OBJECT')
parts=[x for x in bpy.data.objects if x.type=='MESH']
def info(x):
    vs=[v.co for v in x.data.vertices]
    mn=Vector([min(v[i] for v in vs) for i in range(3)]); mx=Vector([max(v[i] for v in vs) for i in range(3)])
    mats=collections.Counter(x.data.materials[p.material_index].name.split('_bw_')[-1] if x.data.materials else '' for p in x.data.polygons)
    return dict(obj=x, mn=mn, mx=mx, c=(mn+mx)/2, s=mx-mn, n=len(x.data.polygons), mat=mats.most_common(1)[0][0] if mats else '')
P=[info(x) for x in parts]
body_big=max(P,key=lambda p:p['n'])
cx=body_big['c'].x; zmin=min(p['mn'].z for p in P)
sticks=sorted([p for p in P if 'sticks' in p['mat'] and p['n']>300], key=lambda p:p['c'].x)
assert len(sticks)==2, [p['mat'] for p in P]
L,R=sticks[0]['c'],sticks[1]['c']
dpad_c=Vector((cx-(R.x-cx), R.y)); abxy_c=Vector((cx+(cx-L.x), L.y)); guide_c=Vector((cx, L.y+14.5))
def dxy(p,c): return ((p['c'].x-c.x)**2+(p['c'].y-c.y)**2)**0.5
cls={}
for p in P:
    zr=p['c'].z-zmin; m=p['mat']; sz=max(p['s'].x,p['s'].y); dx=p['c'].x-cx
    k='body'
    if p is body_big: k='body'
    elif dxy(p,L)<13 and zr>30 and sz<30: k='stick_l'
    elif dxy(p,R)<13 and zr>30 and sz<30: k='stick_r'
    elif dxy(p,dpad_c)<9 and zr>38 and sz<30 and 'gold' not in m: k='dpad'
    elif dxy(p,abxy_c)<17 and zr>35 and sz<15:
        v=p['c'].xy-abxy_c
        if abs(v.x)>abs(v.y): k='btn_circle' if v.x>0 else 'btn_square'
        else: k='btn_triangle' if v.y>0 else 'btn_cross'
    elif dxy(p,guide_c)<9 and zr>38 and sz<14: k='btn_ps'
    elif 6<abs(dx)<15 and -22<p['c'].y-guide_c.y<-10 and zr>38 and sz<10: k='btn_create' if dx<0 else 'btn_options'
    elif 'triggers' in m and 26<p['s'].x<40 and abs(dx)>25 and zr>20: k='bump_l' if dx<0 else 'bump_r'
    elif 'triggers' in m and zr<24 and abs(dx)>35 and p['n']>100: k='trig_l' if dx<0 else 'trig_r'
    elif variant=='series' and abs(dx)<3 and -30<p['c'].y-guide_c.y<-20 and p['n']<200 and zr>38 and sz<14: k='btn_share'
    elif variant=='elite' and abs(dx)<3 and -28<p['c'].y-guide_c.y<-18 and 'glossy' in m and p['n']<200 and zr>38: k='btn_profile'
    elif variant=='elite' and 'metal' in m and zr<26 and 22<abs(dx)<36 and p['n']>300:
        upper = p['s'].y<15
        k = ('pad_p1' if upper else 'pad_p2') if dx>0 else ('pad_p3' if upper else 'pad_p4')
    cls.setdefault(k,[]).append(p)
if globals().get('DEBUG'):
    for p in cls.get('body',[]):
        dx=p['c'].x-cx; dy=p['c'].y-guide_c.y; zr=p['c'].z-zmin
        if abs(dx)<25 and -45<dy<5 and zr>25: print('MID',round(dx,1),round(dy,1),round(zr,1),[round(v,1) for v in p['s']],p['n'],p['mat'])
    for k in ['btn_cross','stick_l','dpad','btn_ps','btn_create']:
        for p in cls.get(k,[]): print('PART',k,p['n'],[round(v,1) for v in p['s']],p['mat'])
print('CLASSES',{k:len(v) for k,v in cls.items()})
# materials by source material name
TEX='/tmp/claude-0/models/xbtex_small/xbox_controllers_set_bw_'
def mat(name,col,rough,metal=0.0,emis=None,nrm=None):
    if name in bpy.data.materials and bpy.data.materials[name].get('pt'): return bpy.data.materials[name]
    m=bpy.data.materials.new(name); m['pt']=1; m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF']
    if nrm:
        # surface detail from the model's own normal maps (grip texture, trigger ridges)
        nt=m.node_tree; t=nt.nodes.new('ShaderNodeTexImage'); t.image=bpy.data.images.load(TEX+nrm); t.image.colorspace_settings.name='Non-Color'
        nm=nt.nodes.new('ShaderNodeNormalMap'); nt.links.new(t.outputs['Color'],nm.inputs['Color']); nt.links.new(nm.outputs['Normal'],b.inputs['Normal'])
    b.inputs['Base Color'].default_value=(*col,1); b.inputs['Roughness'].default_value=rough; b.inputs['Metallic'].default_value=metal
    if emis: b.inputs['Emission Color'].default_value=(*emis,1); b.inputs['Emission Strength'].default_value=1.0
    return m
white=variant=='one'
shell=mat('shell',(0.80,0.81,0.82) if white else (0.016,0.016,0.018),0.5)
black=mat('black',(0.012,0.012,0.013),0.45)
gloss=mat('gloss',(0.01,0.01,0.011),0.18)
rubber=mat('rubber',(0.03,0.03,0.032),0.85)
silver=mat('silver',(0.62,0.63,0.65),0.3,1.0)
gold=mat('gold',(0.9,0.7,0.3),0.3,1.0)
logo=mat('logo',(0.9,0.9,0.92),0.3)
glass=mat('glass',(0.02,0.02,0.025),0.08)
glass.node_tree.nodes['Principled BSDF'].inputs['Alpha'].default_value=0.35
try: glass.surface_render_method='BLENDED'
except Exception: glass.blend_method='BLEND'
stickm=mat('stick',(0.05,0.05,0.055) if not white else (0.06,0.06,0.065),0.8)
lettc={'btn_cross':(0.15,0.7,0.1),'btn_circle':(0.85,0.08,0.06),'btn_square':(0.05,0.3,0.9),'btn_triangle':(0.95,0.7,0.05)}
def pick(srcname, k):
    n=srcname
    if 'letters' in n:
        if variant=='elite': return mat('lett_grey',(0.55,0.56,0.58),0.4)
        return mat('lett_'+k,lettc.get(k,(0.8,0.8,0.8)),0.35,emis=tuple(c*0.4 for c in lettc.get(k,(0.8,0.8,0.8))))
    if 'buttons_glass' in n: return glass
    if n.endswith('_buttons'): return gloss
    if 'body' in n: return shell
    if 'triggers' in n:
        if variant=='elite': return mat('trig_e',(0.012,0.012,0.013),0.45)
        return mat('trig_o',(0.80,0.81,0.82) if white else (0.012,0.012,0.013),0.45)
    if 'grips' in n: return rubber
    if 'sticks' in n: return stickm
    if 'cross' in n: return black
    if 'glossy' in n and 'metal' not in n: return gloss
    if 'black_plastic' in n: return black
    if 'metal' in n: return silver
    if 'gold' in n: return gold
    if 'light' in n: return logo
    return shell
# scale to Pad Tester units (DualSense: 2.0 units = 160 mm, so a 153 mm Xbox pad is ~1.91 wide) and rotate: face -Y, top +Z
k=2.0/160.0
allmn=Vector([min(p['mn'][i] for p in P) for i in range(3)]); allmx=Vector([max(p['mx'][i] for p in P) for i in range(3)])
stick_top=max(sticks[0]['mx'].z, sticks[1]['mx'].z)
# source (x, y=top, z=out) -> blender (x, -z, y)
def src2b(v): return Vector(((v.x-cx)*k, -(v.z-stick_top)*k-0.41, (v.y-(allmn.y+allmx.y)/2)*k))
M=Matrix.Translation(Vector((-cx*k, stick_top*k-0.41, -(allmn.y+allmx.y)/2*k))) @ Matrix.Rotation(math.radians(90),4,'X') @ Matrix.Scale(k,4)
for kname, ps in cls.items():
    objs=[p['obj'] for p in ps]
    for x in objs:
        for i,sl in enumerate(x.material_slots):
            if sl.material: sl.material=pick(sl.material.name,kname)
    # the source was modelled for TurboSmooth (a low-poly cage): smooth it like the original renders
    for p_ in ps:
        x=p_['obj']; mm=p_['mat']
        if 'letters' in mm or 'light' in mm: continue
        lv = 1 if p_['n']>400 else 2
        md=x.modifiers.new('ss','SUBSURF'); md.levels=lv; md.render_levels=lv
        try: md.boundary_smooth='PRESERVE_CORNERS'
        except Exception: pass
        bpy.context.view_layer.objects.active=x
        bpy.ops.object.modifier_apply(modifier='ss')
    bpy.ops.object.select_all(action='DESELECT')
    for x in objs: x.select_set(True)
    bpy.context.view_layer.objects.active=objs[0]
    if len(objs)>1: bpy.ops.object.join()
    j=bpy.context.view_layer.objects.active
    mn=Vector([min(p['mn'][i] for p in ps) for i in range(3)]); mx=Vector([max(p['mx'][i] for p in ps) for i in range(3)])
    c=(mn+mx)/2
    if kname.startswith('stick'): piv=Vector((c.x,c.y,mx.z-24.0))
    elif kname.startswith('trig'): piv=Vector((c.x,mx.y,mx.z))
    elif kname=='body': piv=Vector((cx,(allmn.y+allmx.y)/2,stick_top+0.41/k))
    else: piv=c
    pb=src2b(piv)
    j.data.transform(M)
    j.data.transform(Matrix.Translation(-pb))
    j.location=pb
    j.name=kname; j.data.name=kname
    bpy.ops.object.shade_smooth() if False else None
for x in bpy.data.objects:
    if x.type=='MESH':
        for pg in x.data.polygons: pg.use_smooth=True
        x.data.set_sharp_from_angle(angle=math.radians(40)) if hasattr(x.data,'set_sharp_from_angle') else None
for x in bpy.data.objects:
    if x.type=='MESH':
        for a in list(x.data.color_attributes): x.data.color_attributes.remove(a)
bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', export_yup=True, export_apply=False)
for x in bpy.data.objects:
    if x.type=='MESH':
        vs=[x.matrix_world@v.co for v in x.data.vertices]
        print('NODE',x.name,len(x.data.polygons),[round(min(v[i] for v in vs),3) for i in range(3)],[round(max(v[i] for v in vs),3) for i in range(3)])
