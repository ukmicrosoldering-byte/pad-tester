# Clean and smooth the cut outlines of every part (runs inside rig_pro.py, before the split).
# 1) masks: keep the largest connected piece, absorb small unselected islands enclosed by it
# 2) outline: order the part/shell boundary loop, snap round parts to a true circle, smooth the rest along the loop
# 3) relax the two rings of vertices next to the outline so no triangle folds over
# The boundary vertices are shared by the part and the shell, so both sides move together and stay sealed.
import numpy as np, math
from collections import deque
nfaces=len(bm.faces)
adj=[[] for _ in range(nfaces)]
for e in bm.edges:
    lf=[f.index for f in e.link_faces]
    for i in lf:
        for j in lf:
            if i!=j: adj[i].append(j)
owner=np.full(nfaces,-1)
keys=list(R.keys())
for pi,k in enumerate(keys): owner[R[k]]=pi
def components(mask):
    lab=np.full(nfaces,-1); comps=[]
    for s0 in np.nonzero(mask)[0]:
        if lab[s0]>=0: continue
        q=deque([s0]); lab[s0]=len(comps); c=[s0]
        while q:
            i=q.popleft()
            for j in adj[i]:
                if mask[j] and lab[j]<0: lab[j]=len(comps); q.append(j); c.append(j)
        comps.append(c)
    return comps
for pi,k in enumerate(keys):
    m=owner==pi
    if m.sum()==0: continue
    cs=components(m); big=max(cs,key=len)
    for c in cs:
        if c is not big: owner[c]=-1
    m=owner==pi
    # enclosed islands of shell faces: BFS from the rim; a piece that never reaches a face beyond the part's
    # padded bounds (and is small) is a hole in the selection
    cc=C[m]; lo=cc.min(0); hi=cc.max(0); pad=(hi-lo)*0.15+0.01
    inb=np.all((C>lo-pad)&(C<hi+pad),axis=1)
    free=(owner==-1)
    seen=np.zeros(nfaces,bool); added=0
    rim=set(j for i in np.nonzero(m)[0] for j in adj[i] if free[j])
    for s0 in rim:
        if seen[s0]: continue
        q=deque([s0]); seen[s0]=True; comp=[s0]; leaks=False
        while q and len(comp)<m.sum()*0.3:
            i=q.popleft()
            for j in adj[i]:
                if free[j] and not seen[j]:
                    if not inb[j]: leaks=True; break
                    seen[j]=True; q.append(j); comp.append(j)
            if leaks: break
        if not leaks and not q:
            owner[comp]=pi; added+=len(comp)
    print('CLEAN',k,'kept',len(big),'of',sum(len(c) for c in cs),'filled',added)
for pi,k in enumerate(keys): R[k]=owner==pi
taken=owner>=0
# ---- outlines
ROUND={'btn_circle','btn_cross','btn_triangle','btn_square','btn_create','btn_options','btn_ps','stick_l','stick_r'}
SIG={'dpad':0.006,'btn_share':0.006,'trig_l':0.03,'trig_r':0.03,'bump_l':0.03,'bump_r':0.03}  # v17: shoulders smoothed harder (Ging: trim rough cuts)
V=np.array([v.co[:] for v in bm.verts])
vadj=[[] for _ in range(len(bm.verts))]
for e in bm.edges:
    a,b=e.verts[0].index,e.verts[1].index; vadj[a].append(b); vadj[b].append(a)
moved=set()
for pi,k in enumerate(keys):
    # boundary edges: one side in the part, the other side not
    bedges=[]
    for e in bm.edges:
        lf=e.link_faces
        if len(lf)!=2: continue
        a=owner[lf[0].index]==pi; b=owner[lf[1].index]==pi
        if a!=b: bedges.append((e.verts[0].index,e.verts[1].index))
    nb={}
    for a,b in bedges: nb.setdefault(a,[]).append(b); nb.setdefault(b,[]).append(a)
    # walk loops (skip vertices where the boundary branches)
    used=set(); loops=[]
    for s0 in nb:
        if s0 in used or len(nb[s0])!=2: continue
        loop=[s0]; used.add(s0); prev=None; cur=s0
        while True:
            nxt=[x for x in nb[cur] if x!=prev]
            if not nxt: break
            n=nxt[0]
            if n==s0: break
            if n in used or len(nb[n])!=2: loop=None; break
            used.add(n); loop.append(n); prev,cur=cur,n
        if loop and len(loop)>=12: loops.append(loop)
    if not loops: print('EDGE',k,'no loop'); continue
    loop=max(loops,key=len); idx=np.array(loop); P=V[idx]
    c=P.mean(0); U,S,Wt=np.linalg.svd(P-c); ax=Wt[:2]; nrm=Wt[2]
    if k=='dpad': ax=np.array([[1.0,0,0],[0,0,1.0]]); nrm=np.array([0,1.0,0])
    q=(P-c)@ax.T; h=(P-c)@nrm
    seg=np.linalg.norm(np.roll(P,-1,0)-P,axis=1); el=np.median(seg)
    if k in ROUND:
        r=np.linalg.norm(q,axis=1); cen=q.mean(0); r=np.linalg.norm(q-cen,axis=1); R0=np.median(r)
        qn=cen+(q-cen)/r[:,None]*R0
        hs=h
    elif k=='dpad':
        # snap to a clean cross: union of two rounded bars, small fillets in the inner corners
        # the cut mask is this exact cross (rig_pro.py cross(-0.281, 0.033, 0.125, 0.043))
        cen=np.array([-0.281-c[0], 0.033-c[2]]); dq=q-cen; L,Wd=0.125,0.043
        rc=0.007; rf=0.006
        def box(p,hx,hz):
            d=np.abs(p)-np.array([hx-rc,hz-rc]); return np.linalg.norm(np.maximum(d,0),axis=1)+np.minimum(np.maximum(d[:,0],d[:,1]),0)-rc
        def sdf(p):
            a_=box(p,L,Wd); b_=box(p,Wd,L); h=np.clip(0.5+0.5*(b_-a_)/rf,0,1)
            return b_*(1-h)+a_*h-rf*h*(1-h)
        qn=dq.copy()
        for _ in range(6):
            e=1e-4; f=sdf(qn)
            g=np.stack([(sdf(qn+[e,0])-f)/e,(sdf(qn+[0,e])-f)/e],1); g/=np.linalg.norm(g,axis=1,keepdims=True)+1e-12
            qn=qn-f[:,None]*g
        qn=qn+cen; hs=h
        print('DPAD L %.4f W %.4f'%(L,Wd))
    else:
        s_=SIG[k]; L=np.concatenate([[0],np.cumsum(seg)]); tot=L[-1]; L=L[:-1]
        qn=np.zeros_like(q); hs=np.zeros_like(h)
        for i in range(len(q)):
            d=np.abs(L-L[i]); d=np.minimum(d,tot-d); w=np.exp(-0.5*(d/s_)**2); w/=w.sum()
            qn[i]=w@q; hs[i]=w@h
    # keep the depth offset mostly (only remove its staircase noise), cap each move
    soft=k.startswith(('trig','bump'))
    Pn=c+qn@ax+((hs if soft else 0.5*h+0.5*hs))[:,None]*nrm
    dv=Pn-P; dl=np.linalg.norm(dv,axis=1); cap=(6 if soft else 3)*el
    dv[dl>cap]*= (cap/dl[dl>cap])[:,None]
    V[idx]=P+dv; moved.update(loop)
    print('EDGE',k,'loop',len(loop),'of',len(loops),'mean move %.4f max %.4f (edge %.4f)'%(dl.mean(),dl.max(),el))
# relax the rings next to the outlines (Laplacian, outline fixed)
ring=set()
fr=set(moved)
for _ in range(3):
    nxt=set(j for i in fr for j in vadj[i])-moved-ring
    ring|=nxt; fr=nxt
ring=np.array(sorted(ring))
for _ in range(6):
    newp=np.array([V[vadj[i]].mean(0) for i in ring])
    V[ring]=0.5*V[ring]+0.5*newp
for i,v in enumerate(bm.verts): v.co=V[i]
bm.normal_update()
