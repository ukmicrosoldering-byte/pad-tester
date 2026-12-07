# build part masks for the Switch Pro mesh from painted polygons + radial cuts; saves masks npz
import sys; sys.path.insert(0,'/tmp/claude-0/xbrig')
import numpy as np
from paint_sel import select, pip
d=np.load('/tmp/claude-0/xbrig/proj.npz'); C=d['C']; N=d['N']; X,Y,Z=C.T
M={}
# shoulder parts, painted in the rear view (triggers) and top view (bumpers)
M['trig_r']=select(d,'rear',[(208,272),(390,245),(355,368),(245,382),(210,365)],0.03)&(Z>0.35)
M['trig_l']=select(d,'rear',[(812,255),(1000,272),(988,400),(858,388),(818,322)],0.03)&(Z>0.35)
M['bump_l']=select(d,'top',[(185,405),(380,380),(440,490),(190,495)],0.03)&(Z>0.38)
M['bump_r']=select(d,'top',[(1012,405),(818,380),(762,490),(1005,495)],0.03)&(Z>0.38)
def cap(seed, rcap, ycut):
    # stick caps: centre from the front-most faces, then everything inside the cap radius in front of the well floor
    cx,cz=seed
    near=(np.hypot(X-cx,Z-cz)<0.09)&(Y<-0.345)
    cx,cz=X[near].mean(),Z[near].mean()
    return (np.hypot(X-cx,Z-cz)<rcap)&(Y<ycut)&(Y<0), (cx,cz)
M['stick_l'],cl=cap((-0.536,0.297),0.122,-0.312)
M['stick_r'],cr=cap((0.226,0.022),0.122,-0.30)
print('stick centres',cl,cr)
np.savez('/tmp/claude-0/xbrig/masks.npz',C=C,N=N,**M)
for k,v in M.items(): print(k,int(v.sum()),'x %.2f..%.2f'%(X[v].min(),X[v].max()))
