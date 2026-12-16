# Draws spam's built-in wallpapers (720x480 PNGs). Run from the repo root:
#   python3 crates/spam-settings/assets-src/wallpapers.py
# Needs numpy and Pillow. Seeded, so it redraws the same images.
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont
W,H=720,480
rng=np.random.default_rng(7)
yy,xx=np.mgrid[0:H,0:W].astype(np.float32)
def vignette(a,s=0.35):
    d=np.sqrt(((xx-W/2)/(W/2))**2+((yy-H/2)/(H/2))**2)
    return a*(1-s*np.clip(d-0.3,0,1))[...,None]
def grain(a,amt=4):
    return a+rng.normal(0,amt,(H,W,1))
def save(a,name):
    Image.fromarray(np.clip(a,0,255).astype(np.uint8)).save(f'card/System/wallpapers/{name}.png')
def smooth_noise(scale,octaves=4):
    out=np.zeros((H,W),np.float32); amp=1
    for o in range(octaves):
        s=max(2,int(scale/(2**o)))
        n=rng.random((H//s+2,W//s+2)).astype(np.float32)
        im=Image.fromarray((n*255).astype(np.uint8)).resize((W+s,H+s),Image.BICUBIC)
        out+=amp*np.asarray(im,np.float32)[:H,:W]/255; amp*=0.5
    return out/ (2-2*0.5**octaves)
# 1 Slate: spam dark with grain
base=np.array([11,14,17],np.float32)
a=np.ones((H,W,3))*base*1.6; a=grain(vignette(a,0.5),3); save(a,'Spam Slate')
# 2 Blueprint
a=np.ones((H,W,3))*np.array([14,34,62]); im=Image.fromarray(a.astype(np.uint8)); d=ImageDraw.Draw(im)
for x in range(0,W,12): d.line([(x,0),(x,H)],fill=(22,46,80) if x%60 else (34,64,104))
for y in range(0,H,12): d.line([(0,y),(W,y)],fill=(22,46,80) if y%60 else (34,64,104))
a=grain(vignette(np.asarray(im,np.float32),0.45),2); save(a,'Spam Blueprint')
# 3 Felt (green table)
n=smooth_noise(6,3); a=np.stack([18+10*n,58+18*n,40+12*n],-1); a=grain(vignette(a,0.55),5); save(a,'Spam Felt')
# 4 Sunset gradient
t=(yy/H)[...,None]; top=np.array([38,22,64]); mid=np.array([120,46,92]); bot=np.array([214,110,70])
a=np.where(t<0.6, top+(mid-top)*(t/0.6), mid+(bot-mid)*((t-0.6)/0.4)); a=grain(vignette(a*0.8,0.4),2.5); save(a,'Spam Sunset')
# 5 Synth grid (night)
a=np.ones((H,W,3))*np.array([12,10,28]); im=Image.fromarray(a.astype(np.uint8)); d=ImageDraw.Draw(im)
hz=210
for i in range(hz): c=int(12+30*(i/hz)**3); d.line([(0,i),(W,i)],fill=(c,10,28+int(c*0.8)))
for k in range(1,22):
    y=hz+(H-hz)*(k/21)**2.2; d.line([(0,y),(W,y)],fill=(150,40,140),width=1)
for k in range(-20,21):
    d.line([(W/2+k*6,hz),(W/2+k*90,H)],fill=(150,40,140),width=1)
im=im.filter(ImageFilter.GaussianBlur(0.6)); a=grain(vignette(np.asarray(im,np.float32),0.4),2); save(a,'Spam Night Grid')
# 6 Topographic contours
n=smooth_noise(160,4); lv=(n*22)%1; line=np.exp(-((lv-0.5)/0.04)**2)
a=np.stack([20+40*line,24+52*line,22+36*line],-1)+np.stack([n*10]*3,-1); a=grain(vignette(a,0.5),2); save(a,'Spam Topo')
# 7 Carbon weave
c=((xx//6+yy//6)%2).astype(np.float32); s=((xx%6)/6 if True else 0)
sh=np.where(c>0,(xx%6)/6,(yy%6)/6)
v=18+16*np.sin(sh*np.pi); a=np.stack([v,v,v*1.08],-1); a=grain(vignette(a,0.55),2); save(a,'Spam Carbon')
