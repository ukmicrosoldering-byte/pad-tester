# Rasterize the mesh triangles into UV space: per texel 3D position and face normal (source frame).
import numpy as np, sys
d=np.load(sys.argv[1]); out=sys.argv[2]; S=int(sys.argv[3])
uv=d['uv']; co=d['co']; nr=d['n']
P=np.full((S,S,3),np.nan,np.float32); Nm=np.zeros((S,S,3),np.float32)
# texel centre (col+0.5)/S = u ; row: v = 1-(row+0.5)/S
tx=uv[:,:,0]*S-0.5; ty=(1-uv[:,:,1])*S-0.5
x0=np.floor(tx.min(1)).astype(int); x1=np.ceil(tx.max(1)).astype(int)
y0=np.floor(ty.min(1)).astype(int); y1=np.ceil(ty.max(1)).astype(int)
B=8
small=((x1-x0)<B)&((y1-y0)<B)
def fill(ids, B):
    gx,gy=np.meshgrid(np.arange(B),np.arange(B)); gx=gx.ravel(); gy=gy.ravel()
    for s in range(0,len(ids),20000):
        t=ids[s:s+20000]
        px=x0[t,None]+gx[None]; py=y0[t,None]+gy[None]
        ax,ay=tx[t,0,None],ty[t,0,None]; bx,by=tx[t,1,None],ty[t,1,None]; cx,cy=tx[t,2,None],ty[t,2,None]
        den=(by-cy)*(ax-cx)+(cx-bx)*(ay-cy); den=np.where(np.abs(den)<1e-12,1e-12,den)
        l1=((by-cy)*(px-cx)+(cx-bx)*(py-cy))/den; l2=((cy-ay)*(px-cx)+(ax-cx)*(py-cy))/den; l3=1-l1-l2
        e=-1e-3
        ok=(l1>=e)&(l2>=e)&(l3>=e)&(px>=0)&(px<S)&(py>=0)&(py<S)
        ti,si=np.nonzero(ok)
        T=t[ti]; L=np.stack([l1[ti,si],l2[ti,si],l3[ti,si]],1)
        pos=(co[T]*L[:,:,None]).sum(1)
        P[py[ti,si],px[ti,si]]=pos; Nm[py[ti,si],px[ti,si]]=nr[T]
fill(np.nonzero(small)[0],B)
big=np.nonzero(~small)[0]
print('small',small.sum(),'big',len(big), 'max bbox',int(max((x1-x0).max(),(y1-y0).max())))
for t in big:
    bw=max(x1[t]-x0[t],y1[t]-y0[t])+1
    fill(np.array([t]),min(bw,S))
# dilate coverage a few texels so bilinear lookups at seams have data
for it in range(10):
    m=np.isnan(P[:,:,0])
    for dy,dx in ((0,1),(0,-1),(1,0),(-1,0)):
        src=np.roll(np.roll(P,dy,0),dx,1); srcn=np.roll(np.roll(Nm,dy,0),dx,1)
        take=m&~np.isnan(src[:,:,0]); P[take]=src[take]; Nm[take]=srcn[take]; m=np.isnan(P[:,:,0])
np.savez(out,P=P,N=Nm)
print('covered',(~np.isnan(P[:,:,0])).mean())
