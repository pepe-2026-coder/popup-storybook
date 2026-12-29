"""A continuous forward dolly on a winding paper trail. One coordinate unit is about a metre."""
from bisect import bisect_right
from functools import lru_cache
import math
import random
import numpy as np
import skia as sk

from paper import AA, Card, ease, value, ink, shade, mapped, sin, cos, PI
from timeline import anchor


def road(s):
    return .78*sin(PI*s/12) + .17*sin(PI*s/6+.75)


@lru_cache(maxsize=2)
def meadow():
    # A repeating 16 by 24 m print. The road, gravel and tufts share a single ground plane.
    k = 112
    w, h = k*16, k*24
    rng = random.Random(813)
    s = sk.Surface(w, h)
    c = s.getCanvas()
    c.clear(0xffa7ad52)
    for i in range(850):
        x, y = rng.uniform(0,w), rng.uniform(0,h)
        a, b = rng.uniform(.2,1.9)*k, rng.uniform(.08,.78)*k
        paint = ink(rng.choice(['ffe385','31573c','97b054','e9ac45','4a753c']),rng.uniform(.04,.21))
        for at in (y-h,y,y+h):
            c.drawOval(sk.Rect.MakeXYWH(x-a,at-b,2*a,2*b),paint)
    def lane(y):
        d = 24-y/k
        return (8+road(d))*k, (.88+.118*sin(d*PI/4)+.051*cos(d*PI/3)+.029*sin(PI*d*1.5)+.016*cos(PI*d*3.5))*k
    ys = list(range(0,h+1,4))
    for band, col, a in [(1.26,'617037',.24),(1.14,'e4c86c',.7),(1.06,'866139',.61),
                         (1.04,'ffe39a',1),(1,'e6b16e',1),(.93,'f2c684',1),(.79,'f4cc84',.76)]:
        pts=[]
        for side in [-1,1]:
            for y in (ys if side<0 else ys[::-1]):
                x,r=lane(y)
                pts.append((x+side*r*band+2.3*sin(.057*y+side+band*36)*sin(PI*y/h),y))
        p=sk.Path()
        p.addPoly(pts,True)
        c.drawPath(p,ink(col,a))
    for i in range(10400):
        x,y=rng.uniform(0,w),rng.uniform(1,h-1)
        middle,r=lane(y)
        a=rng.uniform(1.1,6.2)
        if abs(x-middle)<r:
            col=rng.choice(['ae6a37','fff8cf','f2d597','bd7736'])
            c.drawOval(sk.Rect.MakeXYWH(x,y,a*2,a*.86),ink(col,rng.uniform(.12,.55)))
        else:
            col=rng.choice(['567337','304d2e','feec80','fff5b4','8a692d'])
            c.drawLine(x,y,x+a*.85,y-a*1.4,ink(col,.4,rng.uniform(1,3)))
            if rng.random()<.13:
                c.drawCircle(x,y,a*.65,ink(rng.choice(['ed962f','fdf5b7','fdf3db']),.95))
    # Tucked gravel and irregular edges break up the outline of the path.
    for _ in range(445):
        y=rng.uniform(5,h-5)
        x,r=lane(y)
        side=rng.choice([-1,1])
        x+=side*r*rng.uniform(.55,1.14)
        a=rng.uniform(.013,.068)*k
        def rock(dx,dy,col,alpha=1):
            pts=[(x+dx+a*u,y+dy+a*v) for u,v in [(-1,-.26),(-.38,-.87),(.58,-.56),(1,.03),(.56,.65),(-.49,.51)]]
            p=sk.Path()
            p.addPoly(pts,True)
            c.drawPath(p,ink(col,alpha))
        rock(a*.27,a*.37,'946031',.34)
        rock(0,0,rng.choice(['fdf0bf','ce9858','ebb465','ffe9ab','f2cb87']))
        c.drawLine(x-a*.82,y-a*.34,x-a*.23,y-a*.69,ink('fff6cc',.85,1.1))
    for _ in range(790):
        y=rng.uniform(12,h-12)
        x,r=lane(y)
        side=rng.choice([-1,1])
        x+=side*r*rng.uniform(1,1.31)
        a=rng.uniform(3,9)
        for sign in (-1,1):
            c.drawLine(x,y,x+sign*a*.5,y-a,ink(rng.choice(['405e32','badb6a','729238','586837']),.86,a*.4))
    im=s.makeImageSnapshot().toarray(colorType=sk.kRGBA_8888_ColorType)
    noise=np.random.default_rng(317).normal(0,7,(h,w,1)).astype(np.int16)
    im[:,:,:3]=np.clip(im[:,:,:3]+noise,0,255)
    return sk.Image.fromarray(im,colorType=sk.kRGBA_8888_ColorType)


class View:
    """Positive travel follows world -Z. Actual perspective, no rescaling of a finished view."""
    def __init__(self, size, pos, leg, t):
        self.w,self.h=size
        def param(name,default):
            return value(leg.get(name,default),t,leg)
        self.s=pos
        self.f=self.h*param('focal',.92)
        self.hz=self.h*param('horizon',.37)
        self.eye=param('eye',1.56)
        self.x=road(pos)+param('side',0)
        self.pan=(road(pos+5)+param('aim',0)-self.x)/5

    def point(self,x,y,z):
        d=max(.18,-z-self.s)
        return self.w*.5+self.f*((x-self.x)/d-self.pan), self.hz+self.f*(self.eye-y)/d


def forward(track,t):
    # Cubic Hermite interpolation with monotone tangents, keeping momentum at intermediate keys.
    i=max(0,min(len(track)-2,bisect_right(track,(t,math.inf))-1))
    def slope(j):
        j=min(max(0,j),len(track)-2)
        (a,x),(b,y)=track[j:j+2]
        return (y-x)/(b-a)
    def tangent(j):
        l,r=slope(j-1),slope(j)
        return 2*l*r/(l+r) if l*r else 0
    (a,x),(b,y)=track[i:i+2]
    u=max(0,min(1,(t-a)/(b-a)))
    return x+(y-x)*ease(u)+(b-a)*u*(1-u)*((1-u)*tangent(i)-u*tangent(i+1))


class Trail:
    def __init__(self, stage, config):
        self.size=stage.size
        self.images=stage.images
        self.skies=stage.skies
        self.fps=stage.fps
        self.map=self.skies[config['ground']] if config.get('ground') else meadow()
        self.flora=config.get('flora',{})
        self.legs=[]
        self.starts=[]
        legs=config['legs']
        starts=[leg['start']-1 for leg in legs]+[len(stage.shots)]
        if starts[0]!=0 or any(i>=j for i,j in zip(starts,starts[1:])):
            raise ValueError('Each trail leg starts on a distinct 1-based shot, beginning with shot 1.')
        for i, spec in enumerate(legs):
            shots=stage.shots[starts[i]:starts[i+1]]
            first=shots[0]['_first']
            self.starts.append(first)
            leg=dict(spec,_first=first,_seconds=sum(s['_frames'] for s in shots)/self.fps)
            leg['_anchors']={key:(s['_first']-first)/self.fps+v for s in shots for key,v in s['_anchors'].items()}
            leg['sky']=spec.get('sky',stage.scenes[starts[i]]['sky'])
            track=[(anchor(a,leg),d) for a,d in leg['travel']]
            if len(track)<2 or any(a>=b or x>y for (a,x),(b,y) in zip(track,track[1:])):
                raise ValueError('Trail time must increase and travel cannot reverse')
            leg['_track']=track
            leg['_decor']=self.decorate(leg,i)
            self.legs.append(leg)

    def decorate(self,leg,index):
        start=leg['_track'][0][1]
        end=leg['_track'][-1][1]+27
        rng=random.Random(leg.get('seed',342+index))
        objects=[]
        for sign in [-1,1]:
            d=start+2+rng.random()
            while d<end:
                trees=self.flora.get(leg.get('biome','field'),[])
                if trees:
                    h=rng.uniform(3.6,6.4)
                    tree=rng.choice(trees)
                    w=h*self.images[tree].width()/self.images[tree].height()
                    inner=rng.uniform(1.72,3.25) if leg.get('biome')=='forest' else rng.uniform(2.55,5.2)
                    objects.append(dict(asset=tree,h=h,at=d,x=sign*(inner+w*.43),flip=rng.random()<.5))
                d+=rng.uniform(2.5,4.9) if leg.get('biome')=='forest' else rng.uniform(3.8,6.4)
            d=start+rng.uniform(1.2,3)
            while d<end:
                h=rng.uniform(.35,1.1)
                if self.flora.get('flowers'):
                    objects.append(dict(asset=rng.choice(self.flora['flowers']),h=h,at=d,
                                     x=sign*(rng.uniform(1.05,1.86)+h*.51),flip=rng.random()<.5,
                                     angle=rng.uniform(-20,20),shadow=.6))
                d+=rng.uniform(1.35,3.1)
        return objects

    def backdrop(self,c,view,leg):
        w,h=self.size
        sky=self.skies[leg['sky']]
        sh=h*.81
        sw=sh*sky.width()/sky.height()
        x=min(0,max(w-sw,(w-sw)*.5-h*.48*view.pan))
        y=view.hz-sh*.685
        c.clear(0xfff1d091)
        c.drawImageRect(sky,sk.Rect.MakeXYWH(x,y,sw,sh),AA)
        # Clip the closest tile before projecting it, so it never goes behind the eye.
        near=view.s+max(.4,view.f*view.eye/(h-view.hz)-.16)
        begin=math.floor(near/24)*24
        for z in (begin+48,begin+24,begin):
            img=self.map
            if z<near:
                n=min(img.height(),math.ceil((z+24-near)*img.height()/24))
                img=img.makeSubset(sk.IRect.MakeWH(img.width(),n))
            bottom=z+24-24*img.height()/self.map.height()
            pts=[view.point(x,0,-d) for x,d in [(-8,z+24),(8,z+24),(8,bottom),(-8,bottom)]]
            mapped(c,img,pts)
        y=view.hz
        c.drawRect(sk.Rect.MakeLTRB(0,y-h*.06,w,y+h*.21),
                   shade((0,y-h*.06),(0,y+h*.21),[0x00ffe5a3,0xedffe7ae,0x00ffe8a9],[0,.315,1]))
        if leg.get('biome')=='forest':
            c.drawRect(sk.Rect.MakeLTRB(0,y,w,h),shade((0,y),(0,h),[0x183d5150,0x82374339]))

    def paint(self,c,frame,opening=0):
        i=bisect_right(self.starts,frame)-1
        leg=self.legs[i]
        t=(frame-leg['_first'])/self.fps
        view=View(self.size,forward(leg['_track'],t),leg,t)
        if opening:
            # Recompose in world space so the moving foreground and the horizon agree.
            view.hz+=max(0,.537*view.h-view.hz)*opening
        self.backdrop(c,view,leg)
        cards=[]
        for obj in leg['_decor']+leg['cards']:
            if not anchor(obj.get('from',0),leg)<=t<anchor(obj.get('to',1),leg):
                continue
            s=value(obj['at'],t,leg)
            d=s-view.s
            if d<.55 or d>32:
                continue
            x=road(s)+value(obj.get('x',0),t,leg)
            card=Card(dict(obj,z=-s,x=x),self.images,leg,t,1)
            if abs((x-view.x)-view.pan*d)>d*.35+card.w*.7+card.h*.55:
                continue
            card.alpha*=ease((d-.55)/.55)*ease((32-d)/13)
            cards.append(card)
        cards.sort(key=lambda q:q.depth)
        for card in cards:
            card.ground(c,view)
        for card in cards:
            card.draw(c,view)
        if 'tint' in leg:
            c.drawPaint(ink(leg['tint'][0],value(leg['tint'][1],t,leg)))
        # Tiny seed heads crossing the lens give near-field motion in the travel direction.
        w,h=self.size
        now=frame/self.fps
        for n in range(46):
            s0=(n*5.39-view.s)%13
            if s0<1: continue
            x=road(view.s+s0)+2.17*sin(n*61)+.28*sin(now+n)
            y=1.62+1.65*cos(n*53)+.22*sin(now*.8+n*3)
            px,py=view.point(x,y,-view.s-s0)
            r=max(.8,h*.008/s0)
            opacity=(.38+.28*cos(n+1.5*now))*ease(s0-1)*ease((13-s0)*.5)
            c.drawCircle(px,py,r,ink('fff7bd',opacity))
