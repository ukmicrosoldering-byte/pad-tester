# Build a clean base-colour texture for the Switch Pro: even black plastic with baked AO, plus crisp decals
# (Switch logo, wordmark, button legends) drawn flat and projected onto the front-facing texels.
import numpy as np, sys
from PIL import Image, ImageDraw, ImageFont, ImageFilter
texpos, ao_png, out = sys.argv[1:4]
d=np.load(texpos); P=d['P']; Nn=d['N']; S=P.shape[0]
ao=np.array(Image.open(ao_png).convert('L').resize((S,S)),np.float32)/255.0
# ---- decal sheet in source units: x in [-1,1], z in [-0.72,0.72]
K=2400.0; W=int(2*K); H=int(1.44*K)
def px(x,z): return ((x+1)*K, (0.72-z)*K)
dec=Image.new('L',(W,H),0)        # legend coverage (white-ish)
logo=Image.new('L',(W,H),0)       # printed logo coverage (grey)
dl=ImageDraw.Draw(dec); dg=ImageDraw.Draw(logo)
def rrect(dr,x0,z0,x1,z1,r,fill=255,outline=None,width=0):
    a=px(x0,z1); b=px(x1,z0); dr.rounded_rectangle([a,b],radius=r*K,fill=fill if outline is None else None,outline=outline,width=int(width*K))
def circ(dr,x,z,r,fill=255):
    a=px(x-r,z+r); b=px(x+r,z-r); dr.ellipse([a,b],fill=fill)
F='/usr/share/fonts/opentype/inter/'
def text(dr,s,x,z,h,font='Inter-Bold.otf',spacing=0.0):
    f=ImageFont.truetype(F+font,int(h*K*1.38))
    # centred on (x,z); optional extra letter spacing (units)
    widths=[dr.textlength(ch,font=f) for ch in s]; sp=spacing*K
    tw=sum(widths)+sp*(len(s)-1); cx,cy=px(x,z); xx=cx-tw/2
    for ch,w in zip(s,widths):
        dr.text((xx,cy),ch,font=f,fill=255,anchor='lm'); xx+=w+sp
# Switch logo (two halves): left outlined with a dot near the top, right filled with a cut-out dot lower down
L0,L1,Z0,Z1=-0.0733,-0.0005,0.445,0.583
rrect(dg,L0,Z0,L1,Z1,0.026,outline=255,width=0.0125)
circ(dg,-0.0367,0.547,0.0125)
R0,R1=0.0092,0.0733
rrect(dg,R0,Z0,R1,Z1,0.026)
circ(dg,0.0413,0.507,0.0125,fill=0)
text(dg,'NINTENDO',0.0,0.409,0.0135,'Inter-Medium.otf',spacing=0.0085)
text(dg,'SWITCH',0.0,0.374,0.034,'Inter-Bold.otf',spacing=0.002)
# face buttons
for ch,(x,z) in {'A':(0.660,0.283),'B':(0.503,0.151),'X':(0.506,0.413),'Y':(0.352,0.283)}.items():
    text(dl,ch,x,z,0.040,'Inter-SemiBold.otf')
# minus / plus
def bar(dr,x,z,w,h): a=px(x-w/2,z+h/2); b=px(x+w/2,z-h/2); dr.rounded_rectangle([a,b],radius=h*K/2,fill=255)
bar(dl,-0.242,0.440,0.030,0.0065)
bar(dl,0.242,0.437,0.030,0.0065); bar(dl,0.242,0.437,0.0065,0.030)
# home: small house outline
hx,hz,hs=0.129,0.302,0.017
pts=[px(hx-hs,hz-hs*0.9),px(hx-hs,hz+hs*0.15),px(hx,hz+hs*1.05),px(hx+hs,hz+hs*0.15),px(hx+hs,hz-hs*0.9)]
dl.line(pts+[pts[0]],fill=255,width=int(0.0045*K),joint='curve')
# capture: a filled circle
circ(dl,-0.157,0.289,0.0105)
# D-pad arrows
dx,dz=-0.281,0.033; a,s=0.082,0.012
for vx,vz in ((0,1),(0,-1),(1,0),(-1,0)):
    cx,cz=dx+vx*a,dz+vz*a; ux,uz=-vz,vx
    tri=[px(cx+vx*s,cz+vz*s),px(cx-vx*s*0.6+ux*s,cz-vz*s*0.6+uz*s),px(cx-vx*s*0.6-ux*s,cz-vz*s*0.6-uz*s)]
    dl.polygon(tri,fill=255)
dec=dec.filter(ImageFilter.GaussianBlur(1.2)); logo=logo.filter(ImageFilter.GaussianBlur(1.2))
decA=np.array(dec,np.float32)/255; logA=np.array(logo,np.float32)/255
dec.resize((W//4,H//4)).save(out.replace('.png','_decals.png'))
# ---- compose
ok=~np.isnan(P[:,:,0])
X=np.nan_to_num(P[:,:,0]); Z=np.nan_to_num(P[:,:,2]); NY=Nn[:,:,1]
u=np.clip(((X+1)*K).astype(int),0,W-1); v=np.clip(((0.72-Z)*K).astype(int),0,H-1)
front=ok&(np.nan_to_num(P[:,:,1])<0)
leg=np.where(front&(NY<-0.80),decA[v,u],0)
lg=np.where(front&(NY<-0.35),logA[v,u],0)
base=np.array([27,27,30],np.float32)/255
aof=0.35+0.65*np.clip(ao,0,1)**1.8
col=np.broadcast_to(base,(S,S,3)).copy()
# stick caps: a shade lighter than the shell, like the real grey-black caps, so they read against the dark well
Y_=np.nan_to_num(P[:,:,1])
for sx,sz in ((-0.535,0.298),(0.220,0.022)):
    cap=ok&(np.hypot(X-sx,Z-sz)<0.135)&(Y_<-0.30)
    col[cap]=np.array([46,46,50])/255
col=col*aof[:,:,None]
col=col*(1-lg[:,:,None])+np.array([0.36,0.36,0.38])[None,None,:]*aof[:,:,None]*lg[:,:,None]
col=col*(1-leg[:,:,None])+np.array([0.80,0.80,0.80])[None,None,:]*leg[:,:,None]
col[~ok]=base
img=(np.clip(col,0,1)**(1/1.0)*255).astype(np.uint8)
Image.fromarray(img).save(out)
print('legend texels',int((leg>0.5).sum()),'logo texels',int((lg>0.5).sum()))
