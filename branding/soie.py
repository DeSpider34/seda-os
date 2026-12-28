"""Calcule les fonds de soie de Seda OS (numpy et opencv)."""
from pathlib import Path
import numpy as np, cv2
from couleurs import COULEURS, tons
SORTIE=Path(__file__).parent.parent/"rootfs/usr/share/backgrounds/seda"
W,H=3840,2400
y,x=np.mgrid[0:H,0:W].astype(np.float32); u=x/H; v=y/H
def soie(seed,ang,freq,warp,lum,gamma=1.0,vig=0.0,mask=None):
    """Lumière du tissu, de 0 à 1. La même pour toutes les couleurs."""
    r=np.random.default_rng(seed)
    a=np.deg2rad(ang); s=u*np.cos(a)+v*np.sin(a); t=-u*np.sin(a)+v*np.cos(a)
    w=np.zeros_like(u)
    for k in range(4):
        fx,fy=r.uniform(.5,1.7,2)*(1+.35*k); p=r.uniform(0,6.28,2)
        w+=np.sin(fx*s*2.2+p[0]+1.3*np.sin(fy*t*2.0+p[1]))/(1+k)
    q=t+warp*w
    h=np.zeros_like(u)
    for k,(m,am) in enumerate(((1,1),(1.9,.42),(3.3,.17),(6.1,.045))):
        h+=am*np.sin(freq*m*q+r.uniform(0,6.28)+.7*np.sin(1.4*s*(k+1)+r.uniform(0,6.28)))
    h*=.11
    gy,gx=np.gradient(h,1/H)
    n=1/np.sqrt(gx*gx+gy*gy+1); lx,ly,lz=lum
    d=np.clip((-gx*lx-gy*ly+lz)*n,0,1)
    hx,hy,hz=lx*.5,ly*.5,(lz+1)*.5; L=np.sqrt(hx*hx+hy*hy+hz*hz)
    sp=np.clip((-gx*hx-gy*hy+hz)*n/L,0,1)
    z=np.clip(.72*d**1.5+.38*sp**22,0,1)**gamma
    if mask is not None: z=z*mask
    if vig: z*=1-vig*np.clip((v-.0)*.0+((u-.8)**2*.5+(v-.5)**2),0,1)
    return z.astype(np.float32)
def teindre(z,pal):
    st=[p for p,_ in pal]; t=np.linspace(0,1,4096)
    cs=np.array([[int(c[i:i+2],16) for i in(5,3,1)] for _,c in pal],np.float32)
    table=np.stack([np.interp(t,st,cs[:,i]) for i in range(3)],-1).astype(np.float32)
    im=table[(z*4095).astype(np.int32)]
    im+=GRAIN
    return np.clip(im,0,255).astype(np.uint8)
GRAIN=np.random.default_rng(7).normal(0,1.1,(H,W,1)).astype(np.float32)
SORTIE.mkdir(parents=True,exist_ok=True)
for mode,z in(('sombre',soie(11,-24,5.2,.21,(-.55,-.6,.58),1.15,.25)),('clair',soie(5,-18,4.2,.2,(-.45,-.6,.66),.8))):
    for nom,*_ in COULEURS:
        t=tons(nom)['soie_nuit' if mode=='sombre' else 'soie_aube']
        suffixe='' if nom=='violet' else '-'+nom
        cv2.imwrite(str(SORTIE/f'seda-{mode}{suffixe}.jpg'),teindre(z,t),[cv2.IMWRITE_JPEG_QUALITY,91])
