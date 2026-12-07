# select faces whose projection in a view lies inside a pixel polygon and that are on (or near) the visible surface
import numpy as np
def pip(x, y, poly):
    poly=np.asarray(poly,float); inside=np.zeros(len(x),bool); n=len(poly)
    for i in range(n):
        x1,y1=poly[i]; x2,y2=poly[(i+1)%n]
        c=((y1>y)!=(y2>y)) & (x < (x2-x1)*(y-y1)/(y2-y1+1e-12)+x1)
        inside^=c
    return inside
def zbuf(px,py,dep,fac,W=1200,H=800,r=2):
    zb=np.full((H,W),np.inf); ix=np.round(px).astype(int); iy=np.round(py).astype(int)
    ok=fac&(ix>=r)&(ix<W-r)&(iy>=r)&(iy<H-r)
    for dx in range(-r,r+1):
        for dy in range(-r,r+1):
            np.minimum.at(zb,(iy[ok]+dy,ix[ok]+dx),dep[ok])
    return zb
def select(d, view, poly, tol):
    px,py,dep,fac=d[view+'_px'],d[view+'_py'],d[view+'_d'],d[view+'_facing']
    zb=zbuf(px,py,dep,fac)
    ix=np.clip(np.round(px).astype(int),0,1199); iy=np.clip(np.round(py).astype(int),0,799)
    return pip(px,py,poly) & (dep < zb[iy,ix]+tol)
